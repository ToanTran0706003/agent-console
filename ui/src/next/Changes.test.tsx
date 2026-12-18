import { act, fireEvent, waitFor, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { setLanguage } from "../i18n";
import { previewFake } from "../ipc/preview";
import { renderWithApi } from "../test/render";
import { useSettings } from "../state/settings";
import App from "./App";
import { ChangesView } from "./ChangesView";
import { FilesView } from "./FilesView";
import { useChanges } from "../state/changes";
import { useSessions } from "../state/sessions";
afterEach(() => {
  vi.useRealTimers();
  localStorage.removeItem("ac.next.rightOpen");
});

it("marks a retained Git snapshot stale after a failed refresh", async () => {
  const api = previewFake("changes");
  renderWithApi(<ChangesView sessionId="s-run" />, api);
  act(() => setLanguage("en"));
  await screen.findByRole("group", { name: "Staged" });
  api.failNext("gitStatus", "read failed");
  await act(() => useChanges.getState().load(api, "s-run", { manual: true }));
  expect(screen.getByText("Git status may be out of date")).toBeVisible();
  expect(screen.getByRole("group", { name: "Staged" })).toBeVisible();
});

it("remote Git stays stale until explicit Retry and does not poll", async () => {
  const api = previewFake("changes");
  const { rerender } = renderWithApi(<div />, api);
  useSessions.getState().upsert({ ...api.sessions.find(s => s.id === "s-run")!, host_id: "ssh:build" });
  vi.useFakeTimers();
  rerender(<ChangesView sessionId="s-run" />);
  act(() => setLanguage("en"));
  await act(() => vi.advanceTimersByTimeAsync(6000));
  expect(api.calls.filter(c => c.name === "gitStatus")).toHaveLength(0);
  expect(screen.getByText("Git status may be out of date")).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  await act(() => vi.advanceTimersByTimeAsync(0));
  expect(api.calls.filter(c => c.name === "gitStatus")).toHaveLength(1);
  vi.useRealTimers();
});

async function setup(remote = false) {
  const api = previewFake("changes");
  api.seed.settings.language = "en";
  if (remote) api.seed.sessions.find(s => s.id === "s-run")!.host_id = "wsl:Ubuntu";
  await api.tabsOpen({ kind: "session", session_id: "s-run", target: null });
  const { user } = renderWithApi(<App />, api);
  await user.click(await screen.findByRole("button", { name: "Toggle right panel" }));
  const pane = within(await screen.findByRole("complementary"));
  const show = async (name: "Changes" | "Files") => user.click(await pane.findByRole("button", {
    name: name === "Changes" ? "Source Control" : "Explorer",
  }));
  return { api, pane, user, show };
}
async function refreshChanges(user: ReturnType<typeof renderWithApi>["user"]) {
  await user.click(screen.getByRole("button", { name: "More source control actions" }));
  await user.click(screen.getByRole("menuitem", { name: "Refresh" }));
}

// S-DT-4, S-DT-5, S-DT-10
it("file_toolbar_orders_and_filters", async () => {
  const api = previewFake("changes");
  api.seed.filesBySession["s-run"] = { ".gitignore": "dist/", "README.md": "# Readme" };
  api.seed.gitStatusBySession["s-run"]!.files.push({
    path: ".gitignore", index: "M", worktree: ".", renamed_from: null,
  });
  const { user } = renderWithApi(<FilesView sessionId="s-run" />, api);
  act(() => setLanguage("en"));
  await screen.findByRole("treeitem", { name: /^\.gitignore/ });

  const search = screen.getByRole("button", { name: "Search files" });
  await user.tab();
  expect(search).toHaveFocus();
  await user.tab();
  expect(screen.getByRole("button", { name: "Collapse all" })).toHaveFocus();
  await user.tab();
  expect(screen.getByRole("button", { name: "Refresh" })).toHaveFocus();
  await user.tab();
  expect(screen.getByRole("button", { name: "More file actions" })).toHaveFocus();

  await user.click(search);
  await user.type(screen.getByRole("searchbox", { name: "Filter by name" }), "gitignore");
  const results = within(screen.getByRole("region", { name: "File search results" }));
  expect(await results.findByRole("treeitem", { name: /^\.gitignore/ })).toBeVisible();
  expect(screen.queryByRole("treeitem", { name: "README.md" })).not.toBeInTheDocument();
});

it.each(["empty", "no match", "read error"] as const)("Files shows a distinct %s state", async state => {
  const api = previewFake("changes");
  api.seed.filesBySession["s-run"] = state === "no match" ? { "README.md": "# Readme" } : {};
  if (state === "read error") vi.spyOn(api, "filesList").mockRejectedValue(new Error("Read failed"));
  const { user } = renderWithApi(<FilesView sessionId="s-run" />, api);
  act(() => setLanguage("en"));
  if (state === "no match") {
    await screen.findByRole("treeitem", { name: "README.md" });
    await user.click(screen.getByRole("button", { name: "Search files" }));
    await user.type(screen.getByRole("searchbox", { name: "Filter by name" }), "missing");
  }
  const labels = {
    empty: "This folder is empty",
    "no match": "No file matches",
    "read error": "Could not load the file list",
  };
  expect(await screen.findByText(labels[state])).toBeVisible();
  for (const label of Object.values(labels).filter(label => label !== labels[state])) {
    expect(screen.queryByText(label)).not.toBeInTheDocument();
  }
});

it("bulk_actions_use_reviewed_group", async () => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  const changes = within(await pane.findByRole("group", { name: "Changes" }));
  expect(changes.queryByRole("button", { name: "Stage all changes" })).toBeInTheDocument();

  await user.click(pane.getByRole("button", { name: "Filter paths" }));
  const field = pane.getByRole("searchbox", { name: "Filter paths" });
  expect(field).toHaveFocus();
  await user.type(field, "REPORT.SQL");
  expect(pane.queryByRole("button", { name: "Stage all changes" })).not.toBeInTheDocument();
  expect(pane.queryByRole("button", { name: "Unstage all staged files" })).not.toBeInTheDocument();
  expect(pane.queryByRole("button", { name: "Discard changes in this group" })).not.toBeInTheDocument();
  expect(pane.queryByRole("group", { name: "Untracked" })).not.toBeInTheDocument();
  expect(changes.getByRole("button", { name: /^src\/queries\/report.sql,/ })).toBeVisible();
  await user.keyboard("{Escape}");
  expect(pane.getByRole("button", { name: "Filter paths" })).toHaveFocus();
  expect(api.calls.filter(c => c.name === "gitStage" || c.name === "gitUnstage")).toHaveLength(0);

  let finish!: () => void;
  const pending = new Promise<void>(done => { finish = done; });
  const gitStage = api.gitStage.bind(api);
  const stage = vi.spyOn(api, "gitStage").mockImplementationOnce(async (...args) => {
    await pending;
    return gitStage(...args);
  });
  const stageAll = changes.getByRole("button", { name: "Stage all changes" });
  const unstageAll = within(pane.getByRole("group", { name: "Staged" })).getByRole("button", { name: "Unstage all staged files" });
  fireEvent.click(stageAll);
  fireEvent.click(stageAll);
  expect(stageAll).toBeDisabled();
  expect(unstageAll).toBeDisabled();
  await waitFor(() => expect(stage).toHaveBeenCalledExactlyOnceWith(
    "s-run", ["src/queries/orders.sql", "src/queries/report.sql"],
  ));
  fireEvent.click(unstageAll);
  expect(api.calls.filter(c => c.name === "gitUnstage")).toHaveLength(0);
  await act(async () => finish());
  await user.click(unstageAll);
  await waitFor(() => expect(api.calls.filter(c => c.name === "gitUnstage").map(c => c.args)).toEqual([
    ["s-run", ["src/queries/orders.sql", "src/queries/report.sql"]],
  ]));
});
it.each(["branch", "membership"] as const)("rejects a bulk stage after the %s changed", async changed => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  const stage = await pane.findByRole("button", { name: "Stage all changes" });
  const latest = api.seed.gitStatusBySession["s-run"]!;
  if (changed === "branch") latest.branch = "different-branch";
  else latest.files.push({ path: "new-edit.txt", index: ".", worktree: "M", renamed_from: null });
  await user.click(stage);
  await screen.findByText("The branch or files changed. Review the group and try again.");
  expect(api.calls.filter(c => c.name === "gitStage")).toHaveLength(0);
});
it("drops a bulk stage when the view switches sessions during review", async () => {
  const api = previewFake("changes");
  const status = api.seed.gitStatusBySession["s-run"]!;
  api.seed.gitStatusBySession["s-wait"] = structuredClone(status);
  const { user, rerender } = renderWithApi(<ChangesView sessionId="s-run" />, api);
  act(() => setLanguage("en"));
  const stage = await screen.findByRole("button", { name: "Stage all changes" });
  let finish!: (fresh: typeof status) => void;
  vi.spyOn(api, "gitStatus").mockReturnValueOnce(new Promise(done => { finish = done; }));
  await user.click(stage);
  rerender(<ChangesView sessionId="s-wait" />);
  await act(async () => finish(structuredClone(status)));
  expect(api.calls.filter(c => c.name === "gitStage")).toHaveLength(0);
});

it("opens independent staged and unstaged versions of the same path", async () => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  const paths = await pane.findAllByRole("button", { name: /^src\/queries\/orders.sql,/ });
  expect(paths).toHaveLength(2);
  await user.click(paths[0]!);
  await screen.findByText(/added by the stage/);
  expect(screen.queryByText(/^diff --git/)).toBeNull();
  const stagedTab = screen.getByRole("tab", { name: /^Staged · orders.sql/ });
  expect(stagedTab).toBeVisible();
  await user.hover(stagedTab);
  expect(await screen.findByRole("tooltip")).toHaveTextContent(/src[\\/]queries[\\/]orders\.sql/);
  await user.click(paths[1]!);
  await screen.findByText(/added in the worktree/);
  expect(screen.queryByText(/added by the stage/)).toBeNull();
  expect(api.calls.filter(c => c.name === "gitDiff").map(c => c.args[2])).toContain(true);
});

it("rejects a discard after a branch change and cancels on Escape", async () => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  const discard = await pane.findByRole("button", { name: "Discard changes in src/queries/report.sql" });
  api.seed.gitStatusBySession["s-run"]!.branch = "(detached)";
  await user.click(discard);
  await pane.findByText("Detached HEAD");
  expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  await user.click(discard);
  const dialog = await screen.findByRole("alertdialog", { name: "Discard changes?" });
  expect(within(dialog).getByRole("button", { name: "Cancel" })).toHaveFocus();
  await user.keyboard("{Escape}");
  expect(dialog).not.toBeInTheDocument();
  expect(discard).toHaveFocus();
  expect(api.calls.some(c => c.name === "gitDiscard")).toBe(false);
});

it("discard_group_reviews_exact_paths_and_submits_once", async () => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  const changes = within(await pane.findByRole("group", { name: "Changes" }));
  const entry = changes.queryByRole("button", { name: "Discard changes in this group" });
  expect(entry).toBeInTheDocument();
  await user.click(entry!);
  const dialog = within(await screen.findByRole("alertdialog", { name: "Discard changes?" }));
  expect(dialog.getAllByRole("listitem").map(item => item.textContent)).toEqual([
    "src/queries/orders.sql", "src/queries/report.sql",
  ]);
  expect(dialog.getByRole("button", { name: "Cancel" })).toHaveFocus();
  await user.keyboard("{Enter}");
  expect(api.calls.filter(c => c.name === "gitDiscard")).toHaveLength(0);
  expect(entry).toHaveFocus();

  await user.click(entry!);
  const discard = within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Discard" });
  const status = api.seed.gitStatusBySession["s-run"]!;
  let finish!: (fresh: typeof status) => void;
  vi.spyOn(api, "gitStatus").mockReturnValueOnce(new Promise(done => { finish = done; }));
  fireEvent.click(discard);
  fireEvent.click(discard);
  expect(discard).toBeDisabled();
  expect(api.calls.filter(c => c.name === "gitDiscard")).toHaveLength(0);
  await act(async () => finish(structuredClone(status)));
  expect(api.calls.filter(c => c.name === "gitDiscard").map(c => c.args)).toEqual([
    ["s-run", ["src/queries/orders.sql", "src/queries/report.sql"]],
  ]);
  expect(pane.getByRole("group", { name: "Staged" })).toBeVisible();
  expect(pane.getByRole("group", { name: "Untracked" })).toBeVisible();
});

it.each(["branch", "membership", "status"] as const)("refuses discard when reviewed %s changes", async kind => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  await user.click(await pane.findByRole("button", { name: "Discard changes in this group" }));
  const dialog = within(await screen.findByRole("alertdialog"));
  const latest = api.seed.gitStatusBySession["s-run"]!;
  if (kind === "branch") latest.branch = "another-branch";
  else if (kind === "membership") latest.files.push({ path: "new-edit.txt", index: ".", worktree: "M", renamed_from: null });
  else latest.files[1]!.worktree = "D";
  const discard = dialog.getByRole("button", { name: "Discard" });
  await user.click(discard);
  expect(await dialog.findByRole("alert")).toHaveTextContent("The branch or files changed.");
  expect(discard).toBeDisabled();
  await waitFor(() => expect(dialog.getByRole("button", { name: "Cancel" })).toHaveFocus());
  await user.click(discard);
  expect(api.calls.filter(c => c.name === "gitDiscard")).toHaveLength(0);
});

it("drops discard when the session changes during the final status check", async () => {
  const api = previewFake("changes");
  const status = api.seed.gitStatusBySession["s-run"]!;
  api.seed.gitStatusBySession["s-wait"] = structuredClone(status);
  const { user, rerender } = renderWithApi(<ChangesView sessionId="s-run" />, api);
  act(() => setLanguage("en"));
  await user.click(await screen.findByRole("button", { name: "Discard changes in this group" }));
  const dialog = await screen.findByRole("alertdialog");
  let finish!: (fresh: typeof status) => void;
  vi.spyOn(api, "gitStatus").mockReturnValueOnce(new Promise(done => { finish = done; }));
  await user.click(within(dialog).getByRole("button", { name: "Discard" }));
  rerender(<ChangesView sessionId="s-wait" />);
  expect(dialog).not.toBeInTheDocument();
  await act(async () => finish(structuredClone(status)));
  expect(api.calls.filter(c => c.name === "gitDiscard")).toHaveLength(0);
});

it("deletes only the reviewed untracked group", async () => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  const untracked = within(await pane.findByRole("group", { name: "Untracked" }));
  await user.click(untracked.getByRole("button", { name: "Delete untracked files in this group" }));
  const dialog = within(await screen.findByRole("alertdialog", { name: "Delete untracked files?" }));
  expect(dialog.getByRole("listitem")).toHaveTextContent("docs/ghi chú truy vấn.md");
  await user.click(dialog.getByRole("button", { name: "Delete" }));
  expect(api.calls.filter(c => c.name === "gitDiscard").map(c => c.args)).toEqual([
    ["s-run", ["docs/ghi chú truy vấn.md"]],
  ]);
  expect(pane.getByRole("group", { name: "Changes" })).toBeVisible();
});

it("rechecks before discard and refreshes even after a failed write", async () => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  const discard = await pane.findByRole("button", { name: "Discard changes in src/queries/report.sql" });
  api.failNext("gitDiscard", "permission denied");
  const start = api.calls.length;
  await user.click(discard);
  const dialog = within(await screen.findByRole("alertdialog", { name: "Discard changes?" }));
  expect(dialog.getAllByRole("listitem").map(item => item.textContent)).toEqual(["src/queries/report.sql"]);
  await user.click(dialog.getByRole("button", { name: "Discard" }));
  await pane.findByRole("alert");
  expect(api.calls.slice(start).filter(c => c.name.startsWith("git")).map(c => c.name))
    .toEqual(["gitStatus", "gitStatus", "gitDiscard", "gitStatus"]);
  expect(discard).toBeEnabled();
});

it("commit_before_groups_survives_clean", async () => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  const input = await pane.findByRole("textbox", { name: "Commit message" });
  const submit = pane.getByRole("button", { name: "Commit" });
  const copy = pane.getByRole("button", { name: "Copy git command" });
  const header = pane.getByRole("heading", { name: /^Staged/ });
  expect(submit.compareDocumentPosition(header) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(submit).toBeDisabled();
  await user.type(input, "   ");
  expect(submit).toBeDisabled();
  expect(copy).toBeDisabled();
  await user.clear(input);
  await user.type(input, "Draft while the list changes");
  expect(submit).toBeEnabled();

  api.seed.gitStatusBySession["s-run"]!.files = [];
  await refreshChanges(user);
  await waitFor(() => expect(header).not.toBeInTheDocument());
  expect(submit).toBeVisible();
  expect(submit).toBeDisabled();
  expect(pane.getByRole("textbox", { name: "Commit message" })).toHaveValue("Draft while the list changes");
  expect(copy).toBeEnabled();
  await user.click(copy);
  expect(await navigator.clipboard.readText()).toBe("git commit -m 'Draft while the list changes'");

  await user.clear(input);
  expect(pane.queryByRole("textbox", { name: "Commit message" })).not.toBeInTheDocument();
  expect(submit).toBeVisible();
  expect(copy).toBeDisabled();
});

it("ignores a late suggestion, retains a pending or failed commit and refreshes once after success", async () => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  let resolve!: (value: string) => void;
  vi.spyOn(api, "commitMessageSuggest").mockReturnValue(new Promise(done => { resolve = done; }));
  const input = await pane.findByRole("textbox", { name: "Commit message" });
  const suggest = pane.getByRole("button", { name: "Generate commit message with AI" });
  await user.click(suggest);
  expect(suggest).toHaveAttribute("aria-busy", "true");
  expect(suggest).toBeDisabled();
  expect(pane.queryByRole("button", { name: /stop/i })).not.toBeInTheDocument();
  await user.type(input, "my message");
  await act(async () => resolve("late"));
  expect(input).toHaveValue("my message");
  expect(suggest).toBeEnabled();
  const submit = pane.getByRole("button", { name: "Commit" });
  api.failNext("gitCommit", "author missing");
  await user.click(submit);
  const error = await pane.findByRole("alert");
  expect(submit.compareDocumentPosition(error) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(input).toHaveValue("my message");
  let finish!: () => void;
  const pending = new Promise<void>(done => { finish = done; });
  const gitCommit = api.gitCommit.bind(api);
  const commit = vi.spyOn(api, "gitCommit").mockImplementationOnce(async (...args) => {
    await pending;
    return gitCommit(...args);
  });
  const start = api.calls.length;
  fireEvent.click(submit);
  fireEvent.click(submit);
  expect(commit).toHaveBeenCalledTimes(1);
  expect(submit).toBeDisabled();
  expect(submit).toHaveAttribute("aria-busy", "true");
  expect(input).toHaveAttribute("readonly");
  expect(input).toHaveValue("my message");
  await act(async () => finish());
  await waitFor(() => expect(input).toHaveValue(""));
  expect(submit).toHaveAttribute("aria-busy", "false");
  expect(api.calls.slice(start).filter(c => c.name.startsWith("git")).map(c => c.name)).toEqual(["gitCommit", "gitStatus"]);
});

it("asks for another review when the displayed index changed before commit", async () => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  const input = await pane.findByRole("textbox", { name: "Commit message" });
  await user.type(input, "keep this draft");
  api.seed.gitStatusBySession["s-run"]!.files.push({ path: "after-review.txt", index: "A", worktree: ".", renamed_from: null });
  await user.click(pane.getByRole("button", { name: "Commit" }));
  expect(await pane.findByRole("alert")).toHaveTextContent("Changes changed since your review. Review them again before committing.");
  expect(input).toHaveValue("keep this draft");
  await pane.findByRole("button", { name: "after-review.txt, Added" });
  expect(api.calls.filter(call => call.name === "gitCommit")).toHaveLength(1);
  expect(api.calls.filter(call => call.name === "gitCommitUndo")).toHaveLength(0);
});

function mockDifferentCommit(api: ReturnType<typeof previewFake>, refreshFails = false) {
  const commit = api.gitCommit.bind(api);
  return vi.spyOn(api, "gitCommit").mockImplementationOnce(async (...args) => {
    const result = await commit(...args);
    if (refreshFails) api.failNext("gitStatus", "[git] status failed");
    return { ...result, matches_review: false, differing_paths: ["hooks/added.txt"] };
  });
}

it("keeps the commit and review for explicit Undo even if status refresh fails", async () => {
  const { api, pane, user, show } = await setup();
  const commit = mockDifferentCommit(api, true);
  await show("Changes");
  const input = await pane.findByRole("textbox", { name: "Commit message" });
  await user.type(input, "reviewed changes");
  await user.click(pane.getByRole("button", { name: "Commit" }));
  await pane.findByText("This commit differs from what you reviewed.");
  expect(pane.getByText("hooks/added.txt")).toBeVisible();
  await waitFor(() => expect(input).toHaveValue(""));
  const undo = pane.getByRole("button", { name: "Undo commit" });
  await user.click(undo);
  let dialog = within(await screen.findByRole("alertdialog", { name: "Undo commit" }));
  expect(dialog.getByRole("button", { name: "Cancel" })).toHaveFocus();
  await user.click(dialog.getByRole("button", { name: "Cancel" }));
  expect(api.calls.filter(call => call.name === "gitCommitUndo")).toHaveLength(0);
  await user.click(undo);
  dialog = within(await screen.findByRole("alertdialog", { name: "Undo commit" }));
  const [result] = await Promise.all(commit.mock.results.map(call => call.value));
  const review = commit.mock.calls[0]![2];
  await user.click(dialog.getByRole("button", { name: "Undo commit" }));
  expect(api.calls.filter(call => call.name === "gitCommitUndo")).toEqual([
    { name: "gitCommitUndo", args: ["s-run", result!.commit, review] },
  ]);
  expect(pane.queryByText("This commit differs from what you reviewed.")).not.toBeInTheDocument();
});

it("explains why Undo is unavailable for a detached review", async () => {
  const { api, pane, user, show } = await setup();
  api.seed.gitStatusBySession["s-run"]!.branch = "(detached)";
  mockDifferentCommit(api);
  await show("Changes");
  await user.type(await pane.findByRole("textbox", { name: "Commit message" }), "detached review");
  await user.click(pane.getByRole("button", { name: "Commit" }));
  expect(await pane.findByText("Undo is unavailable because HEAD was detached at review.")).toBeVisible();
  expect(pane.queryByRole("button", { name: "Undo commit" })).not.toBeInTheDocument();
});

it("shows a moved branch warning and removes the Undo action", async () => {
  const { api, pane, user, show } = await setup();
  mockDifferentCommit(api);
  api.failNext("gitCommitUndo", "[commit_undo_branch_moved] git: The reviewed branch moved");
  await show("Changes");
  await user.type(await pane.findByRole("textbox", { name: "Commit message" }), "reviewed changes");
  await user.click(pane.getByRole("button", { name: "Commit" }));
  await user.click(await pane.findByRole("button", { name: "Undo commit" }));
  const dialog = within(await screen.findByRole("alertdialog", { name: "Undo commit" }));
  await user.click(dialog.getByRole("button", { name: "Undo commit" }));
  expect(await pane.findByText("The reviewed branch moved. Nothing was changed.")).toBeVisible();
  expect(pane.queryByRole("button", { name: "Undo commit" })).not.toBeInTheDocument();
  expect(api.calls.filter(call => call.name === "gitCommitUndo")).toHaveLength(1);
});

it("keeps an uncertain remote commit blocked until manual refresh", async () => {
  const { api, pane, user, show } = await setup(true);
  await show("Changes");
  await user.click(await pane.findByRole("button", { name: "Try again" }));
  const input = await pane.findByRole("textbox", { name: "Commit message" });
  await user.type(input, "remote draft");
  api.failNext("gitCommit", "[remote_commit_uncertain] git: Remote commit outcome is uncertain");
  const reads = api.calls.filter(call => call.name === "gitStatus").length;
  const button = pane.getByRole("button", { name: "Commit" });
  await user.click(button);
  expect(await pane.findByRole("alert")).toHaveTextContent("Commit outcome unknown");
  expect(input).toHaveValue("remote draft");
  expect(button).toBeDisabled();
  expect(api.calls.filter(call => call.name === "gitStatus")).toHaveLength(reads);
  await refreshChanges(user);
  await waitFor(() => expect(button).toBeEnabled());
  expect(api.calls.filter(call => call.name === "gitCommit")).toHaveLength(1);
});

it.each(["branch", "session"] as const)("drops a pending commit message suggestion after switching %s", async context => {
  const api = previewFake("changes");
  const status = api.seed.gitStatusBySession["s-run"]!;
  api.seed.gitStatusBySession["s-wait"] = structuredClone(status);
  const { user, rerender } = renderWithApi(<ChangesView sessionId="s-run" />, api);
  act(() => {
    setLanguage("en");
    useSettings.getState().set(api.seed.settings);
  });
  let finish!: (value: string) => void;
  const suggest = vi.spyOn(api, "commitMessageSuggest")
    .mockReturnValueOnce(new Promise(done => { finish = done; }))
    .mockResolvedValueOnce("Suggestion for the current context");
  const trigger = await screen.findByRole("button", { name: "Generate commit message with AI" });
  await user.click(trigger);
  expect(suggest).toHaveBeenCalledExactlyOnceWith("s-run");
  expect(trigger).toHaveAttribute("aria-busy", "true");

  if (context === "branch") {
    status.branch = "another-branch";
    await refreshChanges(user);
    await screen.findByText("another-branch");
  } else {
    rerender(<ChangesView sessionId="s-wait" />);
  }
  const editor = await screen.findByRole("textbox", { name: "Commit message" });
  expect(editor).toHaveValue("");
  await act(async () => finish("Suggestion for the previous context"));
  expect(editor).toHaveValue("");
  await user.click(screen.getByRole("button", { name: "Generate commit message with AI" }));
  expect(suggest).toHaveBeenLastCalledWith(context === "session" ? "s-wait" : "s-run");
  await waitFor(() => expect(editor).toHaveValue("Suggestion for the current context"));
});

it("scopes commit drafts to the session and branch when a commit completes late", async () => {
  const api = previewFake("changes");
  const status = api.seed.gitStatusBySession["s-run"]!;
  api.seed.gitStatusBySession["s-wait"] = structuredClone(status);
  const { user, rerender } = renderWithApi(<ChangesView sessionId="s-run" />, api);
  act(() => setLanguage("en"));

  let finish!: () => void;
  const pending = new Promise<void>(done => { finish = done; });
  const gitCommit = api.gitCommit.bind(api);
  vi.spyOn(api, "gitCommit").mockImplementationOnce(async (...args) => {
    await pending;
    return gitCommit(...args);
  });
  await user.type(await screen.findByRole("textbox", { name: "Commit message" }), "First session draft");
  await user.click(screen.getByRole("button", { name: "Commit" }));

  rerender(<ChangesView sessionId="s-wait" />);
  const editor = await screen.findByRole("textbox", { name: "Commit message" });
  expect(editor).toHaveValue("");
  await user.type(editor, "Second session draft");
  await act(async () => finish());
  expect(editor).toHaveValue("Second session draft");

  api.seed.gitStatusBySession["s-wait"]!.branch = "another-branch";
  await refreshChanges(user);
  await screen.findByText("another-branch");
  expect(screen.getByRole("textbox", { name: "Commit message" })).toHaveValue("");
});

it("drops an old diff response after changing selection", async () => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  let resolve!: (value: string) => void;
  vi.spyOn(api, "gitDiff").mockReturnValueOnce(new Promise(done => { resolve = done; }));
  await user.click((await pane.findAllByRole("button", { name: /^src\/queries\/orders/ }))[0]!);
  await user.click(pane.getByRole("button", { name: /^src\/queries\/report/ }));
  await screen.findByText(/added in the worktree/);
  await act(async () => resolve("@@ -1 +1 @@\n+stale diff"));
  expect(screen.queryByText("stale diff")).toBeNull();
});

it.each([false, true])("opens a file on the right host and only exposes local folders (remote %s)", async remote => {
  const { api, pane, user, show } = await setup(remote);
  await show("Files");
  if (remote) await user.click(await pane.findByRole("button", { name: "Try again" }));
  await user.click(await pane.findByRole("treeitem", { name: /package.json/ }));
  const header = within(await screen.findByRole("tabpanel"));
  await user.click(await header.findByRole("button", { name: "Open in VS Code" }));
  const session = api.seed.sessions.find(s => s.id === "s-run")!;
  expect(api.calls.find(c => c.name === "openInEditorAt")?.args.slice(0, 3)).toEqual([session.host_id, expect.stringContaining("package.json"), 1]);
  const folder = header.queryByRole("button", { name: "Show in folder" });
  if (remote) expect(folder).toBeNull();
  else {
    await user.click(folder!);
    expect(api.calls.find(c => c.name === "openFolder")?.args).toEqual([session.cwd]);
  }
});

it("updates the diff tab side after staging and drops a previous branch preview", async () => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  await user.click(await pane.findByRole("button", { name: /^src\/queries\/report/ }));
  await screen.findByText(/added in the worktree/);
  await user.click(pane.getByRole("button", { name: "Stage src/queries/report.sql" }));
  await screen.findByText(/added by the stage/);
  expect(screen.getByRole("tab", { name: /^Staged · report.sql/ })).toBeVisible();
  api.seed.gitStatusBySession["s-run"]!.branch = "other";
  vi.spyOn(api, "gitDiff").mockReturnValue(new Promise(() => {}));
  await refreshChanges(user);
  await pane.findByText("other");
  expect(screen.queryByText(/added by the stage/)).toBeNull();
});

it("labels a binary diff and refuses oversized or binary file contents", async () => {
  const { api, pane, user, show } = await setup();
  vi.spyOn(api, "gitDiff").mockResolvedValue("Binary files a/orders and b/orders differ");
  await show("Changes");
  await user.click(await pane.findByRole("button", { name: /^src\/queries\/report/ }));
  await screen.findByText(/Binary file. No text diff/);
  await show("Files");
  for (const [dir, file, note] of [["assets", "app.exe", /This is a binary file/], ["data", "dump.sql", /larger than 1 MB/]] as const) {
    await user.click(await pane.findByRole("treeitem", { name: dir }));
    await user.click(await pane.findByRole("treeitem", { name: file }));
    await screen.findByText(note);
  }
});

it("prevents confirmation after a failed status check", async () => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  const discard = await pane.findByRole("button", { name: "Discard changes in src/queries/report.sql" });
  api.failNext("gitStatus", "[git] status failed");
  await user.click(discard);
  await pane.findByRole("alert");
  expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  expect(api.calls.some(c => c.name === "gitDiscard")).toBe(false);
});

it("discards nothing when the final status check fails", async () => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  await user.click(await pane.findByRole("button", { name: "Discard changes in this group" }));
  const dialog = await screen.findByRole("alertdialog");
  api.failNext("gitStatus", "[git] status failed");
  await user.click(within(dialog).getByRole("button", { name: "Discard" }));
  await pane.findByRole("alert");
  expect(dialog).not.toBeInTheDocument();
  expect(api.calls.filter(c => c.name === "gitDiscard")).toHaveLength(0);
  expect(pane.getByRole("button", { name: "Discard changes in this group" })).toBeEnabled();
});

it("warns that discarding an untracked file deletes it before any write", async () => {
  const { api, user, pane, show } = await setup();
  await show("Changes");
  const button = await pane.findByRole("button", { name: "Delete untracked file docs/ghi chú truy vấn.md" });
  await user.hover(button);
  expect(await screen.findByRole("tooltip")).toHaveTextContent("Delete untracked file docs/ghi chú truy vấn.md");
  await user.click(button);
  const dialog = within(await screen.findByRole("alertdialog", { name: "Delete untracked files?" }));
  expect(dialog.getByRole("listitem")).toHaveTextContent("docs/ghi chú truy vấn.md");
  expect(dialog.getByRole("button", { name: "Delete" })).toBeVisible();
  expect(api.calls.some(c => c.name === "gitDiscard")).toBe(false);
});
