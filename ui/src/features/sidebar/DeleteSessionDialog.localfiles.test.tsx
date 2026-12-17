import { screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { LocalOnlyFiles } from "../../bindings/LocalOnlyFiles";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { Flash } from "../../ui/flash";
import { BulkDeleteSessionDialog, DeleteSessionDialog } from "./DeleteSessionDialog";

beforeEach(() => setLanguage("en"));

const two: LocalOnlyFiles = { paths: [".env", "local.db"], total: 2, complete: true };

/** A seeded session whose worktree goes with it, answering `localFiles` when the dialog asks. */
function withPreview(localFiles: LocalOnlyFiles) {
  const api = new FakeApi();
  const session = api.sessions.find(s => s.id === "s-a3")!;
  api.setDeletePreview(session.id, { local_files: localFiles });
  return { api, session };
}

// S-SB-7
test("lists_local_only_files_and_waits_for_the_tick", async () => {
  const { api, session } = withPreview(two);
  const { user } = renderWithApi(<><DeleteSessionDialog session={session} onClose={vi.fn()} /><Flash /></>, api);
  const remove = screen.getByRole("button", { name: "Delete session" });
  expect(screen.getByText("Checking for local-only files…")).toBeVisible();
  expect(remove).toBeDisabled();
  expect(await screen.findByText("local.db")).toBeVisible();
  expect(screen.getByText(".env")).toBeVisible();
  expect(screen.getByText("2 local-only files are not in Git. Deleting the worktree deletes them too:")).toBeVisible();
  expect(screen.queryByText("Checking for local-only files…")).toBeNull();
  expect(remove).toBeDisabled();
  await user.click(screen.getByRole("checkbox", { name: "Delete these files too" }));
  expect(remove).toBeEnabled();
  await user.click(remove);
  await waitFor(() => expect(api.calls).toContainEqual({ name: "sessionDelete", args: [session.id, false, two] }));
  expect(api.sessions.some(s => s.id === session.id)).toBe(false);
});

// S-SB-7
test("a list cut at 50 says how many more, and an incomplete look says there may be more", async () => {
  const paths = Array.from({ length: 50 }, (_, i) => `logs/run-${String(i).padStart(2, "0")}.log`);
  const { api, session } = withPreview({ paths, total: 60, complete: false });
  renderWithApi(<DeleteSessionDialog session={session} onClose={vi.fn()} />, api);
  expect(await screen.findByText("60 local-only files are not in Git. Deleting the worktree deletes them too:")).toBeVisible();
  expect(screen.getByText("and 10 more")).toBeVisible();
  expect(screen.getByText("and maybe more: only the first 5,000 were checked")).toBeVisible();
});

// S-SB-7
test("a worktree without local-only files deletes as before, without a list or a box", async () => {
  const api = new FakeApi();
  const session = api.sessions.find(s => s.id === "s-a3")!;
  const { user } = renderWithApi(<DeleteSessionDialog session={session} onClose={vi.fn()} />, api);
  const remove = screen.getByRole("button", { name: "Delete session" });
  await waitFor(() => expect(remove).toBeEnabled());
  expect(screen.queryByRole("checkbox", { name: "Delete these files too" })).toBeNull();
  await user.click(remove);
  await waitFor(() => expect(api.calls).toContainEqual({ name: "sessionDelete", args: [session.id, false] }));
});

// S-SB-7
test("a_changed_list_reloads_unticks_and_does_not_flash", async () => {
  const { api, session } = withPreview(two);
  const onClose = vi.fn();
  const { user } = renderWithApi(<><DeleteSessionDialog session={session} onClose={onClose} /><Flash /></>, api);
  await screen.findByText("local.db");
  const box = screen.getByRole("checkbox", { name: "Delete these files too" });
  await user.click(box);
  // an agent wrote another ignored file while the dialog was open
  const three: LocalOnlyFiles = { paths: [".env", "local.db", "other.db"], total: 3, complete: true };
  api.setDeletePreview(session.id, { local_files: three });
  const remove = screen.getByRole("button", { name: "Delete session" });
  await user.click(remove);
  expect(await screen.findByText("other.db")).toBeVisible();
  expect(screen.getByText("The local-only files changed. Check the list again.")).toBeVisible();
  expect(screen.getByRole("checkbox", { name: "Delete these files too" })).not.toBeChecked();
  expect(remove).toBeDisabled();
  expect(screen.queryByRole("alert")).toBeNull();
  expect(onClose).not.toHaveBeenCalled();
  expect(api.sessions.some(s => s.id === session.id)).toBe(true);
  await user.click(screen.getByRole("checkbox", { name: "Delete these files too" }));
  await user.click(remove);
  await waitFor(() => expect(api.calls).toContainEqual({ name: "sessionDelete", args: [session.id, false, three] }));
  expect(onClose).toHaveBeenCalled();
});

// S-SB-7
test("a failed look says why and leaves Delete to the core", async () => {
  const api = new FakeApi();
  const session = api.sessions.find(s => s.id === "s-a3")!;
  api.failNext("sessionDeletePreview", "[git] git: fatal: not a git repository");
  renderWithApi(<DeleteSessionDialog session={session} onClose={vi.fn()} />, api);
  expect(await screen.findByText(/^Couldn't check for local-only files: /)).toBeVisible();
  expect(screen.getByRole("button", { name: "Delete session" })).toBeEnabled();
});

test("the legacy dialog shows the archive failure with Delete disabled", async () => {
  const api = new FakeApi();
  const session = api.sessions.find(s => s.id === "s-a3")!;
  api.setDeletePreview(session.id, { archive_failure: {
    job_id: "job-1", attempt: 1, error: { kind: "exit_code", code: 9 }, delete_branch: false,
  } });
  renderWithApi(<DeleteSessionDialog session={session} onClose={vi.fn()} />, api);
  expect(await screen.findByRole("alert")).toHaveTextContent("Archive failed. Deletion is paused.");
  expect(screen.getByText("Archive script failed (exit code 9).")).toBeVisible();
  expect(screen.getByRole("button", { name: "Delete session" })).toBeDisabled();
  expect(screen.queryByRole("button", { name: "Delete without this archive?" })).toBeNull();
});

// S-SB-7
test("bulk_delete_keeps_a_session_with_local_files_and_says_why", async () => {
  const api = new FakeApi();
  const kept = api.sessions.find(s => s.id === "s-a3")!;
  const other = api.sessions.find(s => s.id !== kept.id && s.worktree !== null && s.worktree.id !== kept.worktree?.id)!;
  api.setDeletePreview(kept.id, { local_files: two });
  const onDone = vi.fn();
  const { user } = renderWithApi(<><BulkDeleteSessionDialog sessions={[kept, other]} onClose={vi.fn()} onDone={onDone} /><Flash /></>, api);
  await user.click(screen.getByRole("button", { name: "Delete 2 sessions" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("The worktree has local-only files. Delete this session on its own to review them");
  expect(onDone).toHaveBeenCalledWith([other.id]);
  expect(api.sessions.some(s => s.id === kept.id)).toBe(true);
  expect(api.calls.filter(c => c.name === "sessionDeletePreview")).toEqual([]);
});
test("dirty refusal invalidates the local-only acknowledgement", async () => {
  const { api, session } = withPreview(two);
  const { user } = renderWithApi(<DeleteSessionDialog session={session} onClose={vi.fn()} />, api);
  const tick = await screen.findByRole("checkbox", { name: "Delete these files too" });
  await user.click(tick);
  api.setDeletePreview(session.id, { local_files: two, uncommitted: ["notes.txt"], uncommitted_total: 1 });
  await user.click(screen.getByRole("button", { name: "Delete session" }));
  expect(await screen.findByText("notes.txt")).toBeVisible();
  expect(tick).not.toBeChecked();
  expect(screen.getByRole("button", { name: "Delete session" })).toBeDisabled();
});

test("an incomplete deletion keeps the session and offers a fresh retry", async () => {
  const { api, session } = withPreview(two);
  vi.spyOn(api, "sessionDelete").mockRejectedValueOnce(new Error("[deadline_exceeded] timeout"));
  const onClose = vi.fn();
  const { user } = renderWithApi(<DeleteSessionDialog session={session} onClose={onClose} />, api);
  const tick = await screen.findByRole("checkbox", { name: "Delete these files too" });
  const remove = screen.getByRole("button", { name: "Delete session" });
  await user.click(tick);
  await user.click(remove);
  expect(await screen.findByText("Deletion did not finish. Your session is kept. Retry deletion after checking the error.")).toBeVisible();
  expect(api.sessions).toContain(session);
  expect(onClose).not.toHaveBeenCalled();
  expect(tick).not.toBeChecked();
  await user.click(tick);
  await user.click(remove);
  await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
});
