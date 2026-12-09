import { screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { Flash } from "../../ui/flash";
import { DeleteSessionDialog } from "./DeleteSessionDialog";

beforeEach(() => setLanguage("en"));

// S-SB-7: a worktree Git can no longer read is not touched; the session goes and the dialog says where the folder stays
test("a_broken_worktree_says_its_folder_stays_and_has_no_branch_box", async () => {
  const api = new FakeApi();
  const session = api.sessions.find(s => s.id === "s-a3")!;
  const path = session.worktree!.path;
  api.setDeletePreview(session.id, { broken: true });
  const onClose = vi.fn();
  const { user } = renderWithApi(<><DeleteSessionDialog session={session} onClose={onClose} /><Flash /></>, api);
  expect(await screen.findByText(
    `Git can no longer read this worktree: the repo was moved or renamed, or the worktree was removed from Git. Delete removes the session from Termplex and leaves the folder ${path} on disk.`,
  )).toBeVisible();
  expect(screen.queryByRole("checkbox")).toBeNull();
  expect(screen.queryByText("Checking for local-only files…")).toBeNull();
  const remove = screen.getByRole("button", { name: "Delete session" });
  expect(remove).toBeEnabled();
  await user.click(remove);
  await waitFor(() => expect(api.calls).toContainEqual({ name: "sessionDelete", args: [session.id, false] }));
  expect(await screen.findByRole("status")).toHaveTextContent(`Session deleted. The folder stays at ${path}.`);
  expect(api.sessions.some(s => s.id === session.id)).toBe(false);
  expect(onClose).toHaveBeenCalled();
});

// S-SB-7: a box ticked while the dialog was still asking does not send a branch delete for a broken worktree
test("a branch box ticked before the answer is not sent for a broken worktree", async () => {
  const api = new FakeApi();
  const session = api.sessions.find(s => s.id === "s-a3")!;
  api.setDeletePreview(session.id, { broken: true });
  let answer: () => void = () => {};
  const asked = api.sessionDeletePreview.bind(api);
  api.sessionDeletePreview = id => new Promise(resolve => { answer = () => resolve(asked(id)); });
  const { user } = renderWithApi(<DeleteSessionDialog session={session} onClose={vi.fn()} />, api);
  await user.click(screen.getByRole("checkbox", { name: `Also delete branch ${session.worktree!.branch} if merged` }));
  answer();
  await waitFor(() => expect(screen.queryByRole("checkbox")).toBeNull());
  await user.click(screen.getByRole("button", { name: "Delete session" }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "sessionDelete", args: [session.id, false] }));
});
