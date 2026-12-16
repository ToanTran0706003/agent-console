import { act, fireEvent, waitFor, screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { previewFake } from "../ipc/preview";
import { renderWithApi } from "../test/render";
import App from "./App";

async function setup(remote = false) {
  const api = previewFake("changes");
  api.seed.settings.language = "en";
  if (remote) api.seed.sessions.find(s => s.id === "s-run")!.host_id = "wsl:Ubuntu";
  await api.tabsOpen({ kind: "session", session_id: "s-run", target: null });
  const { user } = renderWithApi(<App />, api);
  const pane = within(await screen.findByRole("complementary"));
  const show = async (name: string) => user.click(await pane.findByRole("button", { name }));
  return { api, pane, user, show };
}

it("opens independent staged and unstaged versions of the same path", async () => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  const paths = await pane.findAllByRole("button", { name: /^src\/queries\/orders.sql,/ });
  expect(paths).toHaveLength(2);
  await user.click(paths[0]!);
  await screen.findByText(/added by the stage/);
  expect(screen.queryByText(/^diff --git/)).toBeNull();
  expect(screen.getByRole("tab", { name: /^Staged · orders.sql/ }).title).toContain("src/queries/orders.sql");
  expect(screen.getByRole("tab", { name: /^Staged · orders.sql/ })).toBeVisible();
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
  expect(discard).not.toHaveAccessibleName(/Click again/);
  await user.click(discard);
  await waitFor(() => expect(discard).toHaveAccessibleName(/Click again/));
  await user.keyboard("{Escape}");
  expect(discard).not.toHaveAccessibleName(/Click again/);
  expect(api.calls.some(c => c.name === "gitDiscard")).toBe(false);
});

it("rechecks before discard and refreshes even after a failed write", async () => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  const discard = await pane.findByRole("button", { name: "Discard changes in src/queries/report.sql" });
  api.failNext("gitDiscard", "permission denied");
  const start = api.calls.length;
  await user.click(discard);
  await user.click(await pane.findByRole("button", { name: /Click again to discard/ }));
  await pane.findByRole("alert");
  expect(api.calls.slice(start).filter(c => c.name.startsWith("git")).map(c => c.name))
    .toEqual(["gitStatus", "gitDiscard", "gitStatus"]);
  expect(discard).toBeEnabled();
});

it("ignores a late suggestion, retains a failed commit and refreshes once after success", async () => {
  const { api, pane, user, show } = await setup();
  await show("Changes");
  let resolve!: (value: string) => void;
  vi.spyOn(api, "commitMessageSuggest").mockReturnValue(new Promise(done => { resolve = done; }));
  const input = await pane.findByRole("textbox", { name: "Commit message" });
  await user.click(pane.getByRole("button", { name: "Generate commit message with AI" }));
  await user.type(input, "my message");
  await act(async () => resolve("late"));
  expect(input).toHaveValue("my message");
  const submit = pane.getByRole("button", { name: "Commit" });
  api.failNext("gitCommit", "author missing");
  await user.click(submit);
  await pane.findByRole("alert");
  expect(input).toHaveValue("my message");
  const start = api.calls.length;
  fireEvent.click(submit);
  fireEvent.click(submit);
  await waitFor(() => expect(input).toHaveValue(""));
  expect(api.calls.slice(start).filter(c => c.name.startsWith("git")).map(c => c.name)).toEqual(["gitCommit", "gitStatus"]);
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
  await user.click(pane.getByRole("button", { name: "Refresh" }));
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
  expect(discard).not.toHaveAccessibleName(/Click again/);
  expect(api.calls.some(c => c.name === "gitDiscard")).toBe(false);
});

it("warns that discarding an untracked file deletes it before any write", async () => {
  const { api, user, pane, show } = await setup();
  await show("Changes");
  const button = await pane.findByRole("button", { name: "Delete untracked file docs/ghi chú truy vấn.md" });
  await user.hover(button);
  expect(await screen.findByRole("tooltip")).toHaveTextContent("Delete untracked file docs/ghi chú truy vấn.md");
  await user.click(button);
  await waitFor(() => expect(button).toHaveAccessibleName("Click again to delete file docs/ghi chú truy vấn.md"));
  expect(api.calls.some(c => c.name === "gitDiscard")).toBe(false);
});
