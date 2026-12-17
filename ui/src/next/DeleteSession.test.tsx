import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { ArchiveFailure } from "../bindings/ArchiveFailure";
import type { DeletePreview } from "../bindings/DeletePreview";
import type { LocalOnlyFiles } from "../bindings/LocalOnlyFiles";
import { FakeApi } from "../ipc/fake";
import { previewFake } from "../ipc/preview";
import { renderWithApi } from "../test/render";
import App from "./App";

const id = "s-a3";
const branchProof = { target: "refs/heads/main", base: "a".repeat(40), result: "b".repeat(40), branch_tip: "c".repeat(40) };
const localFiles: LocalOnlyFiles = { paths: [".env", "local.db"], total: 2, complete: true };
const changes = ["README.md", ...Array.from({ length: 19 }, (_, i) => `f${String(i).padStart(2, "0")}.txt`)];
const confirm = (name = "Delete session") => within(screen.getByRole("dialog")).getByRole("button", { name });
const acknowledge = () => within(screen.getByRole("dialog")).getByRole("checkbox", { name: "Delete these files too" });
const calls = (api: FakeApi) => api.calls.filter(call => call.name === "sessionDelete").map(call => call.args);

afterEach(() => localStorage.removeItem(`ac.deletePending.${id}`));

async function open(api: FakeApi, target = id) {
  const session = api.sessions.find(item => item.id === target)!;
  api.seed.settings.language = "en";
  const { user } = renderWithApi(<App />, api);
  const row = await screen.findByRole("button", { name: session.title });
  fireEvent.contextMenu(row);
  const menu = screen.queryByRole("menu");
  expect(menu?.getAttribute("role")).toBe("menu");
  await user.click(within(menu!).getByRole("menuitem", { name: session.worktree ? "Delete session" : "Remove session" }));
  return { row, session, user };
}

test("waits for the target preview and confirms the branch and local-only files exactly once", async () => {
  const api = new FakeApi();
  api.setDeletePreview(id, { local_files: localFiles, branch_proof: branchProof });
  const preview = api.sessionDeletePreview.bind(api);
  let answer!: () => void;
  vi.spyOn(api, "sessionDeletePreview").mockImplementationOnce(() => new Promise(resolve => {
    answer = () => resolve(preview(id));
  }));
  const { session, user } = await open(api);
  const dialog = screen.getByRole("dialog", { name: "Delete session" });
  expect(dialog).toHaveAccessibleDescription(`Delete the session “${session.title}” and its worktree ${session.cwd}?`);
  expect(confirm()).toHaveClass("btn-destructive");
  expect(confirm()).toBeDisabled();
  expect(confirm("Cancel")).toHaveFocus();
  expect(within(dialog).getByText("Checking for local-only files…")).toBeVisible();
  await act(async () => answer());
  expect(within(dialog).getByText(".env")).toBeVisible();
  expect(within(dialog).getByText("local.db")).toBeVisible();
  expect(within(dialog).getByText("2 local-only files are not in Git. Deleting the worktree deletes them too:")).toBeVisible();
  const branch = within(dialog).getByRole("checkbox", { name: `Also delete branch ${session.worktree!.branch} if merged` });
  expect(branch).not.toBeChecked();
  expect(confirm()).toBeDisabled();
  await user.click(branch);
  await user.click(acknowledge());
  expect(confirm()).toBeEnabled();

  const remove = api.sessionDeleteReviewed.bind(api);
  let complete!: () => void;
  const spy = vi.spyOn(api, "sessionDeleteReviewed").mockImplementationOnce((...args) => new Promise(resolve => {
    complete = () => resolve(remove(...args));
  }));
  await user.dblClick(confirm());
  expect(spy).toHaveBeenCalledExactlyOnceWith(id, true, localFiles, branchProof);
  expect(confirm("Cancel")).toBeDisabled();
  await user.keyboard("{Escape}");
  expect(dialog).toBeVisible();
  await act(async () => complete());
  expect(dialog).not.toBeInTheDocument();
  expect(api.sessions).not.toContain(session);
});

test("reports the branch was kept when the source tip changes after review", async () => {
  const api = new FakeApi();
  api.setDeletePreview(id, { branch_proof: branchProof });
  const { session, user } = await open(api);
  await user.click(await screen.findByRole("checkbox", { name: `Also delete branch ${session.worktree!.branch} if merged` }));
  api.setDeletePreview(id, { branch_proof: { ...branchProof, branch_tip: "d".repeat(40) } });
  await user.click(confirm());
  expect(await screen.findByText("Session deleted; branch kept: The branch changed since preview.")).toBeVisible();
  expect(calls(api)).toEqual([[id, true, undefined, branchProof]]);
  expect(api.sessions).not.toContain(session);
});

test.each(["Cancel", "Escape"])("%s preserves a working session, its dirty work and local-only files", async action => {
  const api = new FakeApi();
  api.sessions.find(item => item.id === id)!.state = "working";
  api.setDeletePreview(id, { local_files: localFiles, uncommitted: ["notes.txt"], uncommitted_total: 1 });
  const { row, session, user } = await open(api);
  const dialog = screen.getByRole("dialog");
  expect(await within(dialog).findByText("notes.txt")).toBeVisible();
  expect(within(dialog).getByText("local.db")).toBeVisible();
  expect(dialog).toHaveAccessibleDescription(`Delete the session “${session.title}” and its worktree ${session.cwd}?`);
  await user.click(acknowledge());
  if (action === "Escape") await user.keyboard("{Escape}");
  else await user.click(confirm("Cancel"));
  expect(dialog).not.toBeInTheDocument();
  expect(row).toHaveFocus();
  expect(calls(api)).toEqual([]);
  expect(api.calls.filter(call => ["sessionSleep", "sessionStop", "ptyKill", "tabsClose"].includes(call.name))).toEqual([]);
  expect(api.sessions).toContain(session);
});

test("shows a dirty refusal in the dialog, names the first five paths and refreshes the list", async () => {
  const api = new FakeApi();
  api.setDeletePreview(id, { uncommitted: changes, uncommitted_total: 26 });
  const { row, user } = await open(api);
  const dialog = within(screen.getByRole("dialog"));
  expect(await dialog.findByText("26 uncommitted changes. Commit or discard them in Changes before you delete the worktree:")).toBeVisible();
  expect(dialog.getByText("f18.txt")).toBeVisible();
  expect(dialog.getByText("and 6 more")).toBeVisible();
  expect(dialog.queryByRole("checkbox", { name: "Delete these files too" })).toBeNull();
  expect(confirm()).toBeEnabled();

  const remove = api.sessionDeleteReviewed.bind(api);
  vi.spyOn(api, "sessionDeleteReviewed").mockImplementationOnce(async (...args) => {
    try { return await remove(...args); }
    finally { api.setDeletePreview(id, { uncommitted: ["README.md"], uncommitted_total: 1 }); }
  });
  await user.click(confirm());
  expect(await dialog.findByText("1 uncommitted change. Commit or discard it in Changes before you delete the worktree:")).toBeVisible();
  expect(dialog.getByRole("alert")).toHaveTextContent("README.md, f00.txt, f01.txt, f02.txt, f03.txt (+21)");
  expect(dialog.queryByText("f18.txt")).toBeNull();
  expect(dialog.queryByText("and 6 more")).toBeNull();
  expect(row).toBeVisible();
  api.setDeletePreview(id, {});
  await user.click(confirm());
  expect(row).not.toBeInTheDocument();
});

test("lists the first 50 local-only paths and labels truncated and incomplete results", async () => {
  const api = new FakeApi();
  const paths = Array.from({ length: 50 }, (_, i) => `logs/run-${String(i).padStart(2, "0")}.log`);
  api.setDeletePreview(id, { local_files: { paths, total: 60, complete: false } });
  await open(api);
  const dialog = within(screen.getByRole("dialog"));
  expect(await dialog.findByText("60 local-only files are not in Git. Deleting the worktree deletes them too:")).toBeVisible();
  expect(dialog.getByText("logs/run-49.log")).toBeVisible();
  expect(dialog.getByText("and 10 more")).toBeVisible();
  expect(dialog.getByText("and maybe more: only the first 5,000 were checked")).toBeVisible();
  expect(confirm()).toBeDisabled();
});

test("a clean worktree can be deleted without a local-files acknowledgement", async () => {
  const api = new FakeApi();
  const { user } = await open(api);
  await waitFor(() => expect(confirm()).toBeEnabled());
  expect(screen.queryByRole("checkbox", { name: "Delete these files too" })).toBeNull();
  await user.click(confirm());
  expect(calls(api)).toEqual([[id, false]]);
});

test.each(["before confirmation", "during deletion"])("local-only files changing %s revoke consent", async timing => {
  const api = new FakeApi();
  api.setDeletePreview(id, { local_files: localFiles });
  const { row, user } = await open(api);
  await user.click(await screen.findByRole("checkbox", { name: "Delete these files too" }));
  const updated = { paths: [".env", "local.db", "other.db"], total: 3, complete: true };
  if (timing === "before confirmation") api.setDeletePreview(id, { local_files: updated });
  else {
    const remove = api.sessionDeleteReviewed.bind(api);
    vi.spyOn(api, "sessionDeleteReviewed").mockImplementationOnce((...args) => {
      api.setDeletePreview(id, { local_files: updated });
      return remove(...args);
    });
  }
  await user.click(confirm());
  const dialog = within(screen.getByRole("dialog"));
  expect(await dialog.findByText("other.db")).toBeVisible();
  expect(dialog.getByText("The local-only files changed. Check the list again.")).toBeVisible();
  expect(acknowledge()).not.toBeChecked();
  expect(confirm()).toBeDisabled();
  expect(row).toBeVisible();
  const refused = timing === "during deletion" ? [[id, false, localFiles]] : [];
  expect(calls(api)).toEqual(refused);
  expect(api.sessions.some(item => item.id === id)).toBe(true);
  await user.click(acknowledge());
  await user.click(confirm());
  expect(calls(api)).toEqual([...refused, [id, false, updated]]);
});

test("a cancelled preview cannot populate the next session's dialog", async () => {
  const api = new FakeApi();
  api.setDeletePreview(id, { local_files: localFiles });
  api.setDeletePreview("s-a1", { local_files: { paths: ["only-current.env"], total: 1, complete: true } });
  const preview = api.sessionDeletePreview.bind(api);
  let answer!: () => void;
  vi.spyOn(api, "sessionDeletePreview").mockImplementationOnce(target => new Promise(resolve => {
    answer = () => resolve(preview(target));
  }));
  const { user } = await open(api);
  await user.keyboard("{Escape}");
  fireEvent.contextMenu(screen.getByRole("button", { name: "Sửa lỗi đơn hàng" }));
  await user.click(screen.getByRole("menuitem", { name: "Delete session" }));
  const dialog = within(screen.getByRole("dialog"));
  expect(await dialog.findByText("only-current.env")).toBeVisible();
  await act(async () => answer());
  expect(dialog.getByText("only-current.env")).toBeVisible();
  expect(dialog.queryByText("local.db")).toBeNull();
  expect(confirm()).toBeDisabled();
  expect(calls(api)).toEqual([]);
});

test("a dirty refusal invalidates the local-only acknowledgement", async () => {
  const api = new FakeApi();
  api.setDeletePreview(id, { local_files: localFiles });
  const { user } = await open(api);
  await user.click(await screen.findByRole("checkbox", { name: "Delete these files too" }));
  const remove = api.sessionDeleteReviewed.bind(api);
  vi.spyOn(api, "sessionDeleteReviewed").mockImplementationOnce((...args) => {
    api.setDeletePreview(id, { local_files: localFiles, uncommitted: ["notes.txt"], uncommitted_total: 1 });
    return remove(...args);
  });
  await user.click(confirm());
  expect(await within(screen.getByRole("dialog")).findByText("notes.txt")).toBeVisible();
  expect(acknowledge()).not.toBeChecked();
  expect(confirm()).toBeDisabled();
});

test("a failed preview disables Delete and offers Retry", async () => {
  const api = new FakeApi();
  api.failNext("sessionDeletePreview", "[git] git: fatal: not a git repository");
  const { user } = await open(api);
  const dialog = within(screen.getByRole("dialog"));
  expect(await dialog.findByText(/^Couldn't check for local-only files: /)).toBeVisible();
  expect(confirm()).toBeDisabled();
  expect(calls(api)).toEqual([]);
  await user.click(dialog.getByRole("button", { name: "Retry" }));
  await waitFor(() => expect(confirm()).toBeEnabled());
  expect(api.calls.filter(call => call.name === "sessionDeletePreview")).toHaveLength(2);
});

test("a failed deletion keeps the dialog and session and requires a fresh preview and acknowledgement", async () => {
  const api = new FakeApi();
  api.setDeletePreview(id, { local_files: localFiles });
  api.failNext("sessionDelete", "[deadline_exceeded] timeout");
  const { row, session, user } = await open(api);
  const dialog = within(screen.getByRole("dialog"));
  await user.click(await dialog.findByRole("checkbox", { name: "Delete these files too" }));
  await user.click(confirm());
  expect(await dialog.findByRole("alert")).toHaveTextContent("timeout");
  expect(dialog.getByText("Deletion did not finish. Your session is kept. Retry deletion after checking the error.")).toBeVisible();
  expect(row).toBeVisible();
  expect(api.sessions).toContain(session);
  expect(api.calls.filter(call => call.name === "sessionDeletePreview")).toHaveLength(3);
  expect(acknowledge()).not.toBeChecked();
  await user.click(acknowledge());
  await user.click(confirm());
  expect(row).not.toBeInTheDocument();
});

test("a broken worktree leaves its folder and branch on disk", async () => {
  const api = new FakeApi();
  const livePreview = api.sessionDeletePreview.bind(api);
  let answer!: (result: DeletePreview | Promise<DeletePreview>) => void;
  vi.spyOn(api, "sessionDeletePreview").mockImplementationOnce(() => new Promise(resolve => { answer = resolve; }));
  const { session, user } = await open(api);
  const dialog = screen.getByRole("dialog");
  expect(confirm()).toBeDisabled();
  api.setDeletePreview(id, { broken: true });
  await act(async () => answer(livePreview(id)));
  expect(dialog).toHaveAccessibleDescription(`Git can no longer read this worktree: the repo was moved or renamed, or the worktree was removed from Git. Delete removes the session from Termplex and leaves the folder ${session.worktree!.path} on disk.`);
  expect(within(dialog).queryByRole("checkbox")).toBeNull();
  await user.click(confirm());
  expect(calls(api)).toEqual([[id, false]]);
  expect(await screen.findByText(`Session deleted. The folder stays at ${session.worktree!.path}.`)).toBeVisible();
});

test("a worktree that becomes broken before confirmation cannot receive the checked branch choice", async () => {
  const api = new FakeApi();
  const { session, user } = await open(api);
  await user.click(await screen.findByRole("checkbox", { name: `Also delete branch ${session.worktree!.branch} if merged` }));
  api.setDeletePreview(id, { broken: true });
  await user.click(confirm());
  expect(calls(api)).toEqual([]);
  expect(screen.queryByRole("checkbox")).toBeNull();
  await user.click(confirm());
  expect(calls(api)).toEqual([[id, false]]);
});

test("removing a folder session uses the Remove action and leaves its files alone", async () => {
  const api = new FakeApi();
  api.sessions.find(item => item.id === id)!.worktree = null;
  const { user } = await open(api);
  expect(screen.getByRole("dialog", { name: "Remove session" })).toBeVisible();
  expect(confirm("Remove session")).toHaveClass("btn-destructive");
  expect(screen.queryByRole("button", { name: /^Delete/ })).not.toBeInTheDocument();
  await user.click(confirm("Remove session"));
  expect(calls(api)).toEqual([[id, false]]);
  expect(api.calls.some(call => call.name === "sessionDeletePreview")).toBe(false);
});

test("a shared worktree stays with its other session", async () => {
  const api = previewFake("worktree-card");
  const { session, user } = await open(api, "s-run-codex");
  const dialog = screen.getByRole("dialog");
  expect(dialog).toHaveAccessibleDescription(/the worktree stays/i);
  expect(within(dialog).queryByRole("checkbox")).toBeNull();
  await user.click(confirm());
  expect(calls(api)).toEqual([[session.id, false]]);
  expect(api.sessions.some(item => item.id === "s-run")).toBe(true);
});

const archiveTitle = "Archive failed. Deletion is paused.";
const archiveQuestion = "Delete without this archive?";
const archiveError = "Archive script failed (exit code 9).";
const archiveFailure: ArchiveFailure = { job_id: "job-1", attempt: 1, error: { kind: "exit_code", code: 9 }, delete_branch: false };

const cleanupMessage = "Checkout cleanup failed. The session is kept so you can retry.";

test("shows leftover cleanup from a reopened dialog and retries deletion once", async () => {
  const api = new FakeApi();
  const path = api.sessions.find(item => item.id === id)!.worktree!.path;
  vi.spyOn(api, "sessionDeletePreview").mockRejectedValue(new Error(`[worktree_cleanup_pending] ${path}`));
  const { row, user } = await open(api);

  const alert = await screen.findByRole("alert");
  expect(alert).toHaveTextContent(cleanupMessage);
  expect(alert).toHaveTextContent(path);
  expect(row).toBeVisible();
  expect(confirm()).toBeEnabled();
  await user.click(confirm());
  expect(calls(api)).toEqual([[id, false]]);
  expect(row).not.toBeInTheDocument();
});

test("keeps Delete available when Git just left the checkout behind", async () => {
  const api = new FakeApi();
  const path = api.sessions.find(item => item.id === id)!.worktree!.path;
  const remove = api.sessionDeleteReviewed.bind(api);
  api.failNext("sessionDelete", `[worktree_cleanup_pending] ${path}`);
  vi.spyOn(api, "sessionDeleteReviewed").mockImplementationOnce((...args) => {
    vi.spyOn(api, "sessionDeletePreview").mockRejectedValue(new Error(`[worktree_cleanup_pending] ${path}`));
    return remove(...args);
  });
  const { user } = await open(api);
  await waitFor(() => expect(confirm()).toBeEnabled());
  await user.click(confirm());

  expect(await screen.findByText(cleanupMessage)).toBeVisible();
  await waitFor(() => expect(confirm()).toBeEnabled());
  await user.click(confirm());
  expect(calls(api)).toEqual([[id, false], [id, false]]);
});

function blockedArchive(existing = true) {
  const api = new FakeApi();
  const waive = vi.spyOn(api, "deletionWaiveArchive");
  if (existing) {
    api.setDeletePreview(id, { archive_failure: archiveFailure });
  } else {
    const remove = api.sessionDeleteReviewed.bind(api);
    vi.spyOn(api, "sessionDeleteReviewed").mockImplementationOnce(async (...args) => {
      api.setDeletePreview(id, { archive_failure: archiveFailure });
      return remove(...args);
    });
  }
  return { api, waive, nextAttempt: () => api.setDeletePreview(id, { archive_failure: { ...archiveFailure, attempt: 2 } }) };
}

test("shows the archive error and keeps ordinary Delete blocked", async () => {
  const { api } = blockedArchive();
  const { row } = await open(api);
  const alert = await screen.findByRole("alert");
  expect(alert).toHaveTextContent(archiveTitle);
  expect(alert).toHaveTextContent(archiveError);
  expect(confirm()).toBeDisabled();
  expect(row).toBeVisible();
  expect(calls(api)).toEqual([]);
});

test("an archive failure after Delete shows the same block without closing the dialog", async () => {
  const { api } = blockedArchive(false);
  const { user, row } = await open(api);
  await waitFor(() => expect(confirm()).toBeEnabled());
  await user.click(confirm());
  expect(await screen.findByText(archiveTitle)).toBeVisible();
  expect(confirm()).toBeDisabled();
  expect(row).toBeVisible();
});

test("requires a second confirmation of the exact archive waiver", async () => {
  const { api, waive } = blockedArchive();
  const { user, row } = await open(api);
  await user.click(await screen.findByRole("button", { name: archiveQuestion }));
  const dialog = screen.getByRole("dialog", { name: archiveQuestion });
  expect(dialog).toHaveAccessibleDescription("This waives only the failed archive shown here. The checkout will be removed.");
  expect(within(dialog).getByRole("button", { name: "Cancel" })).toHaveFocus();
  expect(waive).not.toHaveBeenCalled();
  await user.click(within(dialog).getByRole("button", { name: "Delete session" }));
  expect(waive).toHaveBeenCalledExactlyOnceWith("job-1", 1);
  expect(row).not.toBeInTheDocument();
});

test("cancelling the second confirmation keeps Delete blocked", async () => {
  const { api, waive } = blockedArchive();
  const { user } = await open(api);
  await user.click(await screen.findByRole("button", { name: archiveQuestion }));
  const dialog = screen.getByRole("dialog", { name: archiveQuestion });
  await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
  expect(await screen.findByText(archiveTitle)).toBeVisible();
  expect(confirm()).toBeDisabled();
  expect(waive).not.toHaveBeenCalled();
  expect(calls(api)).toEqual([]);
});

test("a stale attempt is refused and the refreshed attempt needs its own confirmation", async () => {
  const { api, waive, nextAttempt } = blockedArchive();
  const { row, user } = await open(api);
  await user.click(await screen.findByRole("button", { name: archiveQuestion }));
  nextAttempt();
  await user.click(confirm());
  expect(waive).toHaveBeenCalledExactlyOnceWith("job-1", 1);
  expect(await screen.findByText("session changed during deletion; preview again")).toBeVisible();
  expect(confirm()).toBeDisabled();
  expect(row).toBeVisible();
  await user.click(await screen.findByRole("button", { name: archiveQuestion }));
  await user.click(confirm());
  expect(waive).toHaveBeenLastCalledWith("job-1", 2);
});
