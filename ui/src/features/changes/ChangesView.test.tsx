import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import type { GitFileStatus } from "../../bindings/GitFileStatus";
import { FakeApi } from "../../ipc/fake";
import { useUi } from "../../state/ui";
import { useSessions } from "../../state/sessions";
import { useChanges } from "../../state/changes";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { ChangesView } from "../../next/ChangesView";

const SID = "s-run";

const file = (path: string, index: string, worktree: string, renamed_from: string | null = null): GitFileStatus => ({ path, index, worktree, renamed_from });

/** The plan's fixture: a partially staged `a.txt`, a modified `b.txt` and an untracked `n.txt`. */
function fakeWithStatus(files: GitFileStatus[] = [file("a.txt", "M", "M"), file("b.txt", ".", "M"), file("n.txt", "?", "?")]): FakeApi {
  const api = new FakeApi();
  api.seed.gitStatusBySession[SID] = { branch: "demo/toi-uu", upstream: "origin/demo/toi-uu", ahead: 2, behind: 1, files };
  return api;
}

const calls = (api: FakeApi, name: string) => api.calls.filter(c => c.name === name);
async function refreshChanges(user: ReturnType<typeof renderWithApi>["user"]) {
  await user.click(screen.getByRole("button", { name: "Thao tác Git khác" }));
  await user.click(screen.getByRole("menuitem", { name: "Làm mới" }));
}

test("changes_header_follows_orca_order", async () => {
  setLanguage("en");
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  const branch = await screen.findByLabelText("demo/toi-uu");
  const header = within(branch.closest("header")!);
  expect(header.getAllByRole("button")).toEqual([
    header.getByRole("button", { name: "Filter paths" }),
    header.getByRole("button", { name: "View as tree" }),
    header.getByRole("button", { name: "More source control actions" }),
  ]);
  expect(branch.compareDocumentPosition(header.getByRole("button", { name: "Filter paths" })))
    .toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  expect(header.queryByRole("button", { name: "Refresh" })).toBeNull();
  const before = calls(api, "gitStatus").length;
  await user.click(header.getByRole("button", { name: "More source control actions" }));
  await user.click(screen.getByRole("menuitem", { name: "Refresh" }));
  expect(calls(api, "gitStatus")).toHaveLength(before + 1);
});

test("the Changes tree uses the existing paths, scope and reviewed discard", async () => {
  setLanguage("en");
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus([
    file("src/b.txt", ".", "M"), file("n.txt", "?", "?"),
  ]));
  await screen.findByRole("group", { name: "Changes" });
  await user.click(screen.getByRole("button", { name: "View as tree" }));
  const tree = within(screen.getByRole("tree", { name: "Changes" }));
  const folder = tree.getByRole("treeitem", { name: "src" });
  expect(folder).toHaveAttribute("aria-expanded", "true");
  await user.click(folder);
  expect(tree.queryByRole("treeitem", { name: /^b.txt/ })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Filter paths" }));
  await user.type(screen.getByRole("searchbox", { name: "Filter paths" }), "B.TXT");
  expect(screen.getByText("Uncommitted")).toBeVisible();
  expect(screen.queryByRole("button", { name: "Stage all changes" })).toBeNull();
  const match = tree.getByRole("treeitem", { name: /^b.txt/ });
  fireEvent.contextMenu(match);
  await user.click(screen.getByRole("menuitem", { name: "Discard changes in src/b.txt" }));
  expect(await screen.findByRole("alertdialog", { name: "Discard changes?" })).toHaveTextContent("src/b.txt");
  expect(calls(api, "gitDiscard")).toHaveLength(0);
});

function fakeRemoteWorktree() {
  const api = fakeWithStatus();
  const session = api.sessions.find(s => s.id === SID)!;
  const host = { id: "ssh:fixture", name: "Fixture", kind: "ssh" as const, target: "fixture", distro: null, work_root: "/srv/work", enabled: true };
  api.seed.hosts.push(host);
  session.host_id = host.id;
  session.worktree!.path = "/srv/work/ac-wt-" + session.worktree!.id;
  session.cwd = session.worktree!.path;
  return { api, session };
}

test("remote discard is disabled with an explanation and the fake refuses it", async () => {
  const { api, session } = fakeRemoteWorktree();
  const { user } = renderWithApi(<ChangesView sessionId={SID} />, api);
  act(() => useSessions.getState().upsert(session));
  const discard = await screen.findByRole("button", { name: "Bỏ thay đổi ở b.txt" });
  expect(discard).toBeDisabled();
  await user.hover(discard.parentElement!);
  expect(await screen.findByRole("tooltip")).toHaveTextContent("Chỉ có thể bỏ thay đổi trong worktree trên máy này.");
  await user.click(discard);
  expect(calls(api, "gitDiscard")).toHaveLength(0);
  await expect(api.gitDiscard(SID, ["b.txt"])).rejects.toThrow("[local_worktree_required]");
  expect((await api.gitStage(SID, ["removed", "b.txt"])).files.find(f => f.path === "b.txt")?.index).toBe("M");
});

test("an unknown remote commit keeps the draft and blocks another write until refresh succeeds", async () => {
  const { api, session } = fakeRemoteWorktree();
  const { user } = renderWithApi(<ChangesView sessionId={SID} />, api);
  act(() => useSessions.getState().upsert(session));
  const box = await screen.findByRole("textbox", { name: "Nội dung commit" });
  const commit = screen.getByRole("button", { name: /^commit$/i });
  await user.type(box, "keep this draft");
  const initialReads = calls(api, "gitStatus").length;
  api.failNext("gitCommit", "[remote_commit_uncertain] git: Remote commit outcome is uncertain");
  await user.click(commit);
  expect(await screen.findByRole("alert")).toHaveTextContent("Chưa rõ kết quả commit");
  expect(screen.getByRole("alert")).toHaveTextContent("Làm mới danh sách thay đổi trước khi thử lại.");
  expect(box).toHaveValue("keep this draft");
  expect(commit).toBeDisabled();
  await act(async () => useChanges.getState().load(api, SID));
  expect(calls(api, "gitStatus")).toHaveLength(initialReads);

  api.failNext("gitStatus", "[remote_git_operation_refused] git: unavailable");
  await refreshChanges(user);
  expect(commit).toBeDisabled();
  await refreshChanges(user);
  await waitFor(() => expect(commit).toBeEnabled());
  expect(box).toHaveValue("keep this draft");
  expect(calls(api, "gitCommit")).toHaveLength(1);
});

test("a completed remote commit clears the draft even when refreshing fails", async () => {
  const { api, session } = fakeRemoteWorktree();
  const commitImpl = api.gitCommit.bind(api);
  vi.spyOn(api, "gitCommit").mockImplementationOnce(async (...args) => {
    await commitImpl(...args);
    throw new Error("[git_changes_refresh_failed] git: Git change succeeded, but status refresh failed");
  });
  const { user } = renderWithApi(<ChangesView sessionId={SID} />, api);
  act(() => useSessions.getState().upsert(session));
  const box = await screen.findByRole("textbox", { name: "Nội dung commit" });
  const commit = screen.getByRole("button", { name: /^commit$/i });
  await user.type(box, "committed message");
  await user.click(commit);
  expect(await screen.findByRole("alert")).toHaveTextContent("Đã thực hiện thao tác Git. Không làm mới được danh sách thay đổi.");
  expect(box).toHaveValue("");
  expect(commit).toBeDisabled();
  expect(useFlash.getState().text).toBe("Đã commit");
  expect(calls(api, "gitCommit")).toHaveLength(1);
});


afterEach(() => {
  vi.useRealTimers();
});

// S-CG-1, S-CG-2
test("a row of the list opens the diff of its own side: a partly staged file is in both groups", async () => {
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  const staged = await screen.findByRole("group", { name: /staged|đã stage/i });
  await user.click(within(staged).getByText("a.txt"));
  expect(useUi.getState().viewer).toEqual({ kind: "diff", sessionId: SID, group: "staged", path: "a.txt" });
  const changes = screen.getByRole("group", { name: /^(changes|thay đổi)/i });
  await user.click(within(changes).getByText("a.txt"));
  expect(useUi.getState().viewer).toEqual({ kind: "diff", sessionId: SID, group: "changes", path: "a.txt" });
  // the diff itself is the main area's (DiffPage.test.tsx): this view only lists
  expect(calls(api, "gitDiff")).toHaveLength(0);
});

// S-CG-1
// S-SE-12: the default is now Changes first; both explicit orders are tested in ChangesG1.
test("groups come in the default order Changes, Staged, Untracked, each with its count, and an empty group is hidden", async () => {
  renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  await screen.findByRole("group", { name: /staged|đã stage/i });
  const groups = screen.getAllByRole("group");
  expect(groups.map(g => g.getAttribute("aria-label"))).toEqual(["Thay đổi", "Đã stage", "Chưa theo dõi"]);
  expect(groups.map(g => within(g).getByTestId("group-count").textContent)).toEqual(["2", "1", "1"]);
  expect(within(groups[0]!).getAllByText(/\.txt$/).map(e => e.textContent)).toEqual(["a.txt", "b.txt"]);
});

test("an empty group is not drawn", async () => {
  renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus([file("b.txt", ".", "M")]));
  await screen.findByRole("group", { name: /^thay đổi/i });
  expect(screen.getAllByRole("group")).toHaveLength(1);
});

// S-CG-1
test("the row shows the index letter in Staged and the worktree letter elsewhere; a rename shows old → new", async () => {
  renderWithApi(
    <ChangesView sessionId={SID} />,
    fakeWithStatus([file("new name.md", "R", ".", "old name.md"), file("b.txt", "A", "M"), file("n.txt", "?", "?")]),
  );
  const staged = await screen.findByRole("group", { name: /staged|đã stage/i });
  expect(within(staged).getByText("R")).toBeInTheDocument();
  expect(within(staged).getByText("A")).toBeInTheDocument();
  expect(within(staged).getByText("old name.md")).toBeInTheDocument();
  expect(within(staged).getByText("new name.md")).toBeInTheDocument();
  expect(within(screen.getByRole("group", { name: /^thay đổi/i })).getByText("M")).toBeInTheDocument();
  expect(within(screen.getByRole("group", { name: /chưa theo dõi/i })).getByText("U")).toBeInTheDocument();
});

// S-CG-4
test("the header shows the branch and ahead/behind, hidden when both are 0", async () => {
  const { unmount } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  expect(await screen.findByText("demo/toi-uu")).toBeInTheDocument();
  expect(screen.getByText("↑2")).toBeInTheDocument();
  expect(screen.getByText("↓1")).toBeInTheDocument();
  unmount();
  const api = fakeWithStatus();
  api.seed.gitStatusBySession[SID]!.ahead = 0;
  api.seed.gitStatusBySession[SID]!.behind = 0;
  renderWithApi(<ChangesView sessionId={SID} />, api);
  expect(await screen.findByText("demo/toi-uu")).toBeInTheDocument();
  expect(screen.queryByText(/↑/)).toBeNull();
  expect(screen.queryByText(/↓/)).toBeNull();
});

test("shows_clean_state", async () => {
  renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus([]));
  expect(await screen.findByText("Không có thay đổi")).toBeInTheDocument();
  expect(screen.queryAllByRole("group")).toHaveLength(0);
  expect(screen.getByText("Các tệp trong worktree đều đã được lưu vào git.")).toBeInTheDocument();
  expect(screen.queryByRole("textbox", { name: "Nội dung commit" })).toBeNull();
  expect(screen.getByRole("button", { name: "Commit" })).toBeDisabled();
});

// S-CG-1, S-CG-3: use shared primitives and retain accessible state/action names.
test("P5 changes uses primitives and screen-reader status text", async () => {
  const { container } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  await screen.findByRole("group", { name: /^thay đổi/i });
  expect(screen.getByRole("button", { name: "Thao tác Git khác" })).toHaveClass("btn", "btn-ghost", "btn-icon-xs");
  expect(screen.getByRole("button", { name: "Stage b.txt" })).toHaveClass("btn", "btn-ghost", "btn-icon-xs");
  expect(screen.getByRole("button", { name: "Commit" })).toHaveClass("btn", "btn-default", "btn-sm");
  expect(screen.getByRole("textbox", { name: "Nội dung commit" })).toHaveClass("textarea");
  expect(container.querySelector(".chg-st .sr-only")).toHaveTextContent("Đã sửa");
  expect(container.querySelector("[title]")).toBeNull();
  for (const count of screen.getAllByTestId("group-count")) expect(count).toHaveClass("chip-count");
});

// S-CG-4
test("the refresh button asks for the status again", async () => {
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  await screen.findByRole("group", { name: /staged|đã stage/i });
  const before = calls(api, "gitStatus").length;
  await refreshChanges(user);
  expect(calls(api, "gitStatus")).toHaveLength(before + 1);
});

// S-GL-12
// S-GL-13
test.each(["", "[git] "])("a failed changes load shows context and diagnostics with prefix %j", async prefix => {
  const api = fakeWithStatus();
  api.failNext("gitStatus", `${prefix}fatal: not a git repository`);
  const { user } = renderWithApi(<ChangesView sessionId={SID} />, api);
  const alert = within(await screen.findByRole("alert"));
  expect(alert.getByRole("heading", { name: "Không tải được danh sách thay đổi" })).toBeInTheDocument();
  await user.click(alert.getByText("Chi tiết", { selector: "summary" }));
  expect(alert.getByText("fatal: not a git repository")).toHaveClass("raw-detail");
  await user.click(alert.getByRole("button", { name: "Thử lại" }));
  expect(await screen.findByText("b.txt")).toBeInTheDocument();
  expect(screen.queryByRole("alert")).toBeNull();
  expect(calls(api, "gitStatus")).toHaveLength(2);
});

test("stage, unstage and discard take the path of their row and show the status the command answered with", async () => {
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  await screen.findByRole("group", { name: /staged|đã stage/i });
  await user.click(screen.getByRole("button", { name: "Stage b.txt" }));
  expect(calls(api, "gitStage").at(-1)).toEqual({ name: "gitStage", args: [SID, ["b.txt"]] });
  await waitFor(() => expect(within(screen.getByRole("group", { name: /staged|đã stage/i })).getByText("b.txt")).toBeInTheDocument());
  await user.click(screen.getByRole("button", { name: "Stage n.txt" }));
  expect(calls(api, "gitStage").at(-1)).toEqual({ name: "gitStage", args: [SID, ["n.txt"]] });
  await waitFor(() => expect(screen.queryByRole("group", { name: /chưa theo dõi/i })).toBeNull());
  await user.click(within(screen.getByRole("group", { name: /staged|đã stage/i })).getByRole("button", { name: "Unstage n.txt" }));
  expect(calls(api, "gitUnstage").at(-1)).toEqual({ name: "gitUnstage", args: [SID, ["n.txt"]] });
  expect(await screen.findByRole("group", { name: /chưa theo dõi/i })).toBeInTheDocument();
});

test("a row in Staged has no Discard; Changes and Untracked rows do", async () => {
  renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  const staged = await screen.findByRole("group", { name: /staged|đã stage/i });
  expect(within(staged).queryByRole("button", { name: /^bỏ/i })).toBeNull();
  expect(within(staged).getByRole("button", { name: "Unstage a.txt" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Bỏ thay đổi ở b.txt" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Xoá tệp chưa theo dõi n.txt" })).toBeInTheDocument();
});

// S-GL-5
test("discard_needs_two_clicks", async () => {
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} legacy />, fakeWithStatus());
  const btn = await screen.findByRole("button", { name: /discard changes in b\.txt|bỏ thay đổi ở b\.txt/i });
  await user.click(btn);
  expect(api.calls.some(c => c.name === "gitDiscard")).toBe(false);
  expect(btn).toHaveTextContent("Bấm lần nữa để bỏ");
  expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Bỏ thay đổi trong nhóm" })).not.toBeInTheDocument();
  await user.click(btn);
  expect(api.calls.find(c => c.name === "gitDiscard")?.args).toEqual([SID, ["b.txt"]]);
  await waitFor(() => expect(screen.queryByText("b.txt")).toBeNull());
});

test("the discard confirmation goes back after 3 seconds, and only one row asks at a time", async () => {
  vi.useFakeTimers();
  const { api } = renderWithApi(<ChangesView sessionId={SID} legacy />, fakeWithStatus());
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
  });
  const b = screen.getByRole("button", { name: "Bỏ thay đổi ở b.txt" });
  const n = screen.getByRole("button", { name: "Xoá tệp chưa theo dõi n.txt" });
  await act(async () => { fireEvent.click(b); });
  expect(b).toHaveTextContent("Bấm lần nữa để bỏ");
  await act(async () => { fireEvent.click(n); });
  expect(b).not.toHaveTextContent("Bấm lần nữa để bỏ");
  expect(n).toHaveTextContent("Bấm lần nữa để xoá tệp");
  act(() => {
    vi.advanceTimersByTime(3000);
  });
  expect(n).not.toHaveTextContent("Bấm lần nữa để xoá tệp");
  await act(async () => { fireEvent.click(n); }); // asks again instead of discarding
  expect(api.calls.some(c => c.name === "gitDiscard")).toBe(false);
});

// S-CG-3
test("commit_disabled_until_staged_and_message", async () => {
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus([file("b.txt", ".", "M")]));
  const commit = await screen.findByRole("button", { name: /^commit$/i });
  const box = screen.getByRole("textbox", { name: "Nội dung commit" });
  await user.type(box, "msg");
  expect(commit).toBeDisabled(); // a message, but nothing staged
  await user.click(screen.getByRole("button", { name: "Stage b.txt" }));
  await waitFor(() => expect(commit).toBeEnabled());
  await user.clear(box);
  expect(commit).toBeDisabled(); // staged, but no message
  await user.type(box, "   ");
  expect(commit).toBeDisabled(); // blanks are not a message
  await user.clear(box);
  await user.type(box, "msg");
  expect(commit).toBeEnabled();
  await user.click(commit);
  expect(calls(api, "gitCommit").at(-1)).toEqual({ name: "gitCommit", args: [SID, "msg", expect.any(Object)] });
  await waitFor(() => expect(screen.queryByRole("textbox", { name: "Nội dung commit" })).toBeNull()); // clean worktree hides the box
  expect(useFlash.getState().text).toBe("Đã commit");
  expect(screen.queryByRole("group", { name: /staged|đã stage/i })).toBeNull(); // the commit took what was staged
});

// S-CG-3
test("Ctrl+Enter in the message box commits", async () => {
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  const box = await screen.findByRole("textbox", { name: "Nội dung commit" });
  await user.type(box, "feat: x{Control>}{Enter}{/Control}");
  expect(calls(api, "gitCommit").at(-1)).toEqual({ name: "gitCommit", args: [SID, "feat: x", expect.any(Object)] });
});

// S-CG-3, S-GL-5
test("a failed commit is shown under the box, keeps the message, and never uses a browser dialog", async () => {
  const alertSpy = vi.spyOn(window, "alert").mockImplementation(() => {});
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  const box = await screen.findByRole("textbox", { name: "Nội dung commit" });
  await user.type(box, "keep me");
  api.failNext("gitCommit", "Author identity unknown");
  await user.click(screen.getByRole("button", { name: /^commit$/i }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Author identity unknown");
  expect(box).toHaveValue("keep me");
  expect(screen.getByRole("button", { name: /^commit$/i })).toBeEnabled();
  expect(alertSpy).not.toHaveBeenCalled();
  alertSpy.mockRestore();
});

test("a failing git command shows its message in the view and leaves the list as it was", async () => {
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  await screen.findByRole("group", { name: /staged|đã stage/i });
  api.failNext("gitStage", "fatal: Unable to create index.lock");
  await user.click(screen.getByRole("button", { name: "Stage b.txt" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("fatal: Unable to create index.lock");
  expect(within(screen.getByRole("group", { name: /^thay đổi/i })).getByText("b.txt")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Stage b.txt" })); // the next one works and clears the message
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
});

test("a session without a worktree says why instead of listing anything", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-exit")!.worktree = null;
  renderWithApi(<ChangesView sessionId="s-exit" />, api);
  expect(await screen.findByRole("alert")).toHaveTextContent("Không tìm thấy worktree của phiên");
  expect(screen.queryAllByRole("group").filter(group => !group.matches(".error-state-diagnostics"))).toHaveLength(0);
});

test("copy_command_uses_powershell_quoting", async () => {
  const { user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  const writeText = vi.spyOn(navigator.clipboard, "writeText");
  const box = await screen.findByRole("textbox", { name: "Nội dung commit" });
  const copy = screen.getByRole("button", { name: "Sao chép lệnh git" });
  expect(copy).toBeDisabled(); // nothing to copy yet
  await user.type(box, "it's");
  await user.click(copy);
  expect(writeText).toHaveBeenCalledWith("git commit -m 'it''s'");
  await waitFor(() => expect(useFlash.getState().text).toBe("Đã sao chép lệnh"));
  expect(box).toHaveValue("it's");
});

// S-CG-4
test("refreshes_one_second_after_file_changed_event", async () => {
  vi.useFakeTimers();
  const { api } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
  });
  const count = () => calls(api, "gitStatus").length;
  const before = count();
  const fileChanged = (session_id: string) =>
    api.emit("transcript-appended", { session_id, item: { seq: 9, at: "", event: { type: "file_changed", id: "x", path: "a.txt", kind: "modify", diff: null } } });
  act(() => {
    fileChanged(SID);
    fileChanged("other");
    api.emit("transcript-appended", { session_id: SID, item: { seq: 10, at: "", event: { type: "notice", text: "not a file change" } } });
  });
  act(() => {
    vi.advanceTimersByTime(999);
  });
  expect(count()).toBe(before);
  act(() => {
    vi.advanceTimersByTime(1);
  });
  expect(count()).toBe(before + 1);
});

test("a burst of file changes is one refresh, one second after the last", async () => {
  vi.useFakeTimers();
  const { api } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
  });
  const before = calls(api, "gitStatus").length;
  const changed = () => api.emit("transcript-appended", { session_id: SID, item: { seq: 9, at: "", event: { type: "file_changed", id: "x", path: "a", kind: "add", diff: null } } });
  act(() => changed());
  act(() => {
    vi.advanceTimersByTime(600);
  });
  act(() => changed());
  act(() => {
    vi.advanceTimersByTime(999);
  });
  expect(calls(api, "gitStatus")).toHaveLength(before);
  act(() => {
    vi.advanceTimersByTime(1);
  });
  expect(calls(api, "gitStatus")).toHaveLength(before + 1);
});

test("unmounting cancels the pending refresh and the subscription", async () => {
  vi.useFakeTimers();
  const { api, unmount } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
  });
  const before = calls(api, "gitStatus").length;
  act(() =>
    api.emit("transcript-appended", { session_id: SID, item: { seq: 9, at: "", event: { type: "file_changed", id: "x", path: "a", kind: "add", diff: null } } }),
  );
  unmount();
  act(() => {
    vi.advanceTimersByTime(5000);
  });
  expect(calls(api, "gitStatus")).toHaveLength(before);
});

test("English labels", async () => {
  setLanguage("en");
  const { user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  expect(await screen.findByRole("group", { name: "Staged" })).toBeInTheDocument();
  expect(screen.getByRole("group", { name: "Changes" })).toBeInTheDocument();
  expect(screen.getByRole("group", { name: "Untracked" })).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "More source control actions" }));
  expect(screen.getByRole("menuitem", { name: "Refresh" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Discard changes in b.txt" })).toBeInTheDocument();
  expect(screen.getByRole("textbox", { name: "Commit message" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Copy git command" })).toBeInTheDocument();
});
