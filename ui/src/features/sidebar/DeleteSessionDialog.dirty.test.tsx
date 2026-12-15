import { screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { Flash } from "../../ui/flash";
import { DeleteSessionDialog } from "./DeleteSessionDialog";

beforeEach(() => setLanguage("en"));

/** The first 20 of 26 uncommitted changes, in Git's order: the edited tracked file, then the untracked ones. */
const twenty = ["README.md", ...Array.from({ length: 19 }, (_, i) => `f${String(i).padStart(2, "0")}.txt`)];

// S-SB-7: a worktree with uncommitted changes lists them (the first 20, with the total); Delete stays enabled since Git
// decides, and its refusal shows the list as it is now instead of a flash
test("lists_uncommitted_changes_and_a_refusal_reloads_them_without_a_flash", async () => {
  const api = new FakeApi();
  const session = api.sessions.find(s => s.id === "s-a3")!;
  api.setDeletePreview(session.id, { uncommitted: twenty, uncommitted_total: 26 });
  const onClose = vi.fn();
  const { user } = renderWithApi(<><DeleteSessionDialog session={session} onClose={onClose} /><Flash /></>, api);
  expect(await screen.findByText("26 uncommitted changes. Commit or discard them in Changes before you delete the worktree:")).toBeVisible();
  expect(screen.getByText("README.md")).toBeVisible();
  expect(screen.getByText("f18.txt")).toBeVisible();
  expect(screen.getByText("and 6 more")).toBeVisible();
  expect(screen.queryByRole("checkbox", { name: "Delete these files too" })).toBeNull();
  const remove = screen.getByRole("button", { name: "Delete session" });
  expect(remove).toBeEnabled();

  // the agent committed all but one file while the dialog was open
  api.setDeletePreview(session.id, { uncommitted: ["README.md"], uncommitted_total: 1 });
  await user.click(remove);
  expect(await screen.findByText("1 uncommitted change. Commit or discard it in Changes before you delete the worktree:")).toBeVisible();
  expect(screen.queryByText("f00.txt")).toBeNull();
  expect(screen.queryByText("and 6 more")).toBeNull();
  expect(screen.queryByRole("alert")).toBeNull();
  expect(onClose).not.toHaveBeenCalled();
  expect(api.sessions.some(s => s.id === session.id)).toBe(true);

  // and then the last one: Git now lets the worktree go
  api.setDeletePreview(session.id, {});
  await user.click(remove);
  await waitFor(() => expect(onClose).toHaveBeenCalled());
  expect(api.sessions.some(s => s.id === session.id)).toBe(false);
});

// S-SB-7: the refusal names the first files, so the bulk dialog's flash says which ones
test("a dirty worktree's refusal names its first five files", async () => {
  const api = new FakeApi();
  const session = api.sessions.find(s => s.id === "s-a3")!;
  api.setDeletePreview(session.id, { uncommitted: twenty, uncommitted_total: 26 });
  await expect(api.sessionDelete(session.id, false)).rejects.toThrow(
    "[worktree_dirty] git: Worktree has modified or untracked files: README.md, f00.txt, f01.txt, f02.txt, f03.txt (+21)",
  );
  expect(api.sessions.some(s => s.id === session.id)).toBe(true);
});
test.each(["Cancel", "Escape"])("m33_delete_cancel_names_loss_and_preserves_work %s", async action => {
  const api = new FakeApi();
  const session = api.sessions.find(s => s.id === "s-a3")!;
  session.state = "working";
  api.setDeletePreview(session.id, {
    uncommitted: ["notes.txt"], uncommitted_total: 1,
    local_files: { paths: ["cache.bin"], total: 1, complete: true },
  });
  const onClose = vi.fn();
  const { user } = renderWithApi(<DeleteSessionDialog session={session} onClose={onClose} />, api);
  expect(await screen.findByText("notes.txt")).toBeVisible();
  expect(screen.getByText("cache.bin")).toBeVisible();
  expect(screen.getByText(`Delete the session “${session.title}” and its worktree ${session.cwd}?`)).toBeVisible();
  await user.click(screen.getByRole("checkbox", { name: "Delete these files too" }));
  if (action === "Escape") await user.keyboard("{Escape}");
  else await user.click(screen.getByRole("button", { name: "Cancel" }));
  expect(onClose).toHaveBeenCalledOnce();
  const deleteCalls = api.calls.filter(c => c.name === "sessionDelete");
  expect(deleteCalls).toHaveLength(0);
  expect(api.calls.filter(c => ["sessionSleep", "sessionStop", "ptyKill", "tabsClose"].includes(c.name))).toHaveLength(0);
  expect(api.sessions).toContain(session);
});
