import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { GitFileStatus } from "../../bindings/GitFileStatus";
import { FakeApi } from "../../ipc/fake";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { ChatView } from "../chat/ChatView";
import { ChangesView } from "./ChangesView";
import { DIFF_RENDER_LIMIT } from "./diff";

const SID = "s-run";

const file = (path: string, index: string, worktree: string, renamed_from: string | null = null): GitFileStatus => ({ path, index, worktree, renamed_from });

/** The plan's fixture: a partially staged `a.txt`, a modified `b.txt` and an untracked `n.txt`. */
function fakeWithStatus(files: GitFileStatus[] = [file("a.txt", "M", "M"), file("b.txt", ".", "M"), file("n.txt", "?", "?")]): FakeApi {
  const api = new FakeApi();
  api.seed.gitStatusBySession[SID] = { branch: "demo/toi-uu", upstream: "origin/demo/toi-uu", ahead: 2, behind: 1, files };
  return api;
}

const calls = (api: FakeApi, name: string) => api.calls.filter(c => c.name === name);
const rows = (container: HTMLElement) => container.querySelectorAll(".dl");

afterEach(() => {
  vi.useRealTimers();
});

// S-CG-1
test("partially_staged_file_listed_in_both_groups_with_matching_diff", async () => {
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  const staged = await screen.findByRole("group", { name: /staged|đã stage/i });
  await user.click(within(staged).getByText("a.txt"));
  expect(api.calls.at(-1)).toEqual({ name: "gitDiff", args: [SID, "a.txt", true] });
  const changes = screen.getByRole("group", { name: /^(changes|thay đổi)/i });
  await user.click(within(changes).getByText("a.txt"));
  expect(api.calls.at(-1)).toEqual({ name: "gitDiff", args: [SID, "a.txt", false] });
});

// S-CG-1
test("groups come in the order Staged, Changes, Untracked, each with its count, and an empty group is hidden", async () => {
  renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  await screen.findByRole("group", { name: /staged|đã stage/i });
  const groups = screen.getAllByRole("group");
  expect(groups.map(g => g.getAttribute("aria-label"))).toEqual(["Đã stage", "Thay đổi", "Chưa theo dõi"]);
  expect(groups.map(g => within(g).getByTestId("group-count").textContent)).toEqual(["1", "2", "1"]);
  expect(within(groups[1]!).getAllByText(/\.txt$/).map(e => e.textContent)).toEqual(["a.txt", "b.txt"]);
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
  expect(within(screen.getByRole("group", { name: /chưa theo dõi/i })).getByText("?")).toBeInTheDocument();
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
});

// S-CG-4
test("the refresh button asks for the status again", async () => {
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  await screen.findByRole("group", { name: /staged|đã stage/i });
  const before = calls(api, "gitStatus").length;
  await user.click(screen.getByRole("button", { name: "Làm mới" }));
  expect(calls(api, "gitStatus")).toHaveLength(before + 1);
});

test("stage, unstage and discard take the path of their row and show the status the command answered with", async () => {
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  await screen.findByRole("group", { name: /staged|đã stage/i });
  await user.click(screen.getByRole("button", { name: "Stage b.txt" }));
  expect(api.calls.at(-1)).toEqual({ name: "gitStage", args: [SID, ["b.txt"]] });
  await waitFor(() => expect(within(screen.getByRole("group", { name: /staged|đã stage/i })).getByText("b.txt")).toBeInTheDocument());
  await user.click(screen.getByRole("button", { name: "Stage n.txt" }));
  expect(api.calls.at(-1)).toEqual({ name: "gitStage", args: [SID, ["n.txt"]] });
  await waitFor(() => expect(screen.queryByRole("group", { name: /chưa theo dõi/i })).toBeNull());
  await user.click(within(screen.getByRole("group", { name: /staged|đã stage/i })).getByRole("button", { name: "Unstage n.txt" }));
  expect(api.calls.at(-1)).toEqual({ name: "gitUnstage", args: [SID, ["n.txt"]] });
  expect(await screen.findByRole("group", { name: /chưa theo dõi/i })).toBeInTheDocument();
});

test("a row in Staged has no Discard; Changes and Untracked rows do", async () => {
  renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  const staged = await screen.findByRole("group", { name: /staged|đã stage/i });
  expect(within(staged).queryByRole("button", { name: /^bỏ/i })).toBeNull();
  expect(within(staged).getByRole("button", { name: "Unstage a.txt" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Bỏ b.txt" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Bỏ n.txt" })).toBeInTheDocument();
});

// S-GL-5
test("discard_needs_two_clicks", async () => {
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  const btn = await screen.findByRole("button", { name: /discard b\.txt|bỏ b\.txt/i });
  await user.click(btn);
  expect(api.calls.some(c => c.name === "gitDiscard")).toBe(false);
  expect(btn).toHaveTextContent("Bấm lần nữa để bỏ");
  await user.click(btn);
  expect(api.calls.find(c => c.name === "gitDiscard")?.args).toEqual([SID, ["b.txt"]]);
  await waitFor(() => expect(screen.queryByText("b.txt")).toBeNull());
});

test("the discard confirmation goes back after 3 seconds, and only one row asks at a time", async () => {
  vi.useFakeTimers();
  const { api } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
  });
  const b = screen.getByRole("button", { name: "Bỏ b.txt" });
  const n = screen.getByRole("button", { name: "Bỏ n.txt" });
  fireEvent.click(b);
  expect(b).toHaveTextContent("Bấm lần nữa để bỏ");
  fireEvent.click(n);
  expect(b).not.toHaveTextContent("Bấm lần nữa để bỏ");
  expect(n).toHaveTextContent("Bấm lần nữa để bỏ");
  act(() => {
    vi.advanceTimersByTime(3000);
  });
  expect(n).not.toHaveTextContent("Bấm lần nữa để bỏ");
  fireEvent.click(n); // asks again instead of discarding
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
  expect(api.calls.at(-1)).toEqual({ name: "gitCommit", args: [SID, "msg"] });
  await waitFor(() => expect(box).toHaveValue(""));
  expect(useFlash.getState().text).toBe("Đã commit");
  expect(screen.queryByRole("group", { name: /staged|đã stage/i })).toBeNull(); // the commit took what was staged
});

// S-CG-3
test("Ctrl+Enter in the message box commits", async () => {
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  const box = await screen.findByRole("textbox", { name: "Nội dung commit" });
  await user.type(box, "feat: x{Control>}{Enter}{/Control}");
  expect(api.calls.at(-1)).toEqual({ name: "gitCommit", args: [SID, "feat: x"] });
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
  expect(await screen.findByRole("alert")).toHaveTextContent("This session has no worktree");
  expect(screen.queryAllByRole("group")).toHaveLength(0);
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

// S-CG-2
test("clicking a file shows its diff with line numbers and colours by kind", async () => {
  const { container, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  expect(await screen.findByText("Chọn một file để xem diff")).toBeInTheDocument();
  await user.click(within(screen.getByRole("group", { name: /^thay đổi/i })).getByText("b.txt"));
  await waitFor(() => expect(rows(container).length).toBeGreaterThan(5));
  const added = container.querySelector(".dl.add")!;
  expect(added).toHaveTextContent("second line (edited)");
  expect(container.querySelector(".dl.del")).toHaveTextContent("second line");
  expect(container.querySelector(".dl.hunk")).toHaveTextContent("@@ -1,3 +1,4 @@");
  expect(container.querySelector(".dl.ctx .no")).toHaveTextContent("1");
});

test("the selected row is marked, and its diff follows a stage: the file moves to Staged and the staged side is shown", async () => {
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus([file("b.txt", ".", "M")]));
  const row = (await screen.findByText("b.txt")).closest("button")!;
  expect(row).not.toHaveAttribute("aria-current");
  await user.click(row);
  expect(row).toHaveAttribute("aria-current", "true");
  await user.click(screen.getByRole("button", { name: "Stage b.txt" }));
  await waitFor(() => expect(api.calls.filter(c => c.name === "gitDiff").at(-1)?.args).toEqual([SID, "b.txt", true]));
  const moved = within(await screen.findByRole("group", { name: /staged|đã stage/i })).getByText("b.txt").closest("button")!;
  expect(moved).toHaveAttribute("aria-current", "true");
});

test("a selected file that is gone after a refresh clears the diff", async () => {
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  await user.click(within(await screen.findByRole("group", { name: /chưa theo dõi/i })).getByText("n.txt"));
  await screen.findByText(/new file mode/);
  await user.click(screen.getByRole("button", { name: "Bỏ n.txt" }));
  await user.click(screen.getByRole("button", { name: /bấm lần nữa để bỏ n\.txt/i }));
  await waitFor(() => expect(screen.queryByText(/new file mode/)).toBeNull());
  expect(calls(api, "gitDiscard")).toHaveLength(1);
  expect(await screen.findByText("Chọn một file để xem diff")).toBeInTheDocument();
});

test("a diff that fails to load says so in the diff pane", async () => {
  const { api, user } = renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  await screen.findByRole("group", { name: /staged|đã stage/i });
  api.failNext("gitDiff", "fatal: bad revision");
  await user.click(within(screen.getByRole("group", { name: /^thay đổi/i })).getByText("b.txt"));
  expect(await screen.findByRole("alert")).toHaveTextContent("fatal: bad revision");
});

test("a file with nothing to show (a mode change, a binary) says so", async () => {
  const api = fakeWithStatus();
  vi.spyOn(api, "gitDiff").mockResolvedValue("");
  const { user } = renderWithApi(<ChangesView sessionId={SID} />, api);
  await user.click(within(await screen.findByRole("group", { name: /^thay đổi/i })).getByText("b.txt"));
  expect(await screen.findByText("Không có nội dung diff để hiện")).toBeInTheDocument();
});

// S-CG-2
test("diff_view_truncates_after_3000_lines", async () => {
  const api = fakeWithStatus();
  const big = "@@ -1,4000 +1,4000 @@\n" + Array.from({ length: 4000 }, () => "+x").join("\n");
  vi.spyOn(api, "gitDiff").mockResolvedValue(big);
  const { container, user } = renderWithApi(<ChangesView sessionId={SID} />, api);
  await user.click(within(await screen.findByRole("group", { name: /^thay đổi/i })).getByText("b.txt"));
  await waitFor(() => expect(rows(container)).toHaveLength(DIFF_RENDER_LIMIT));
  expect(DIFF_RENDER_LIMIT).toBe(3000);
  expect(screen.getByText("Còn 1001 dòng chưa hiện")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Hiện tất cả" }));
  expect(rows(container)).toHaveLength(4001);
  expect(screen.queryByRole("button", { name: "Hiện tất cả" })).toBeNull();
}, 20000);

test("Show all is for the file it was pressed on: the next file starts truncated again", async () => {
  const api = fakeWithStatus();
  const big = "@@ -1,3500 +1,3500 @@\n" + Array.from({ length: 3500 }, () => "+x").join("\n");
  vi.spyOn(api, "gitDiff").mockResolvedValue(big);
  const { container, user } = renderWithApi(<ChangesView sessionId={SID} />, api);
  const changes = await screen.findByRole("group", { name: /^thay đổi/i });
  await user.click(within(changes).getByText("b.txt"));
  await user.click(await screen.findByRole("button", { name: "Hiện tất cả" }));
  expect(rows(container)).toHaveLength(3501);
  await user.click(within(changes).getByText("a.txt"));
  await waitFor(() => expect(rows(container)).toHaveLength(DIFF_RENDER_LIMIT));
  expect(screen.getByRole("button", { name: "Hiện tất cả" })).toBeInTheDocument();
}, 20000);

test("English labels", async () => {
  const { setLanguage } = await import("../../i18n");
  setLanguage("en");
  renderWithApi(<ChangesView sessionId={SID} />, fakeWithStatus());
  expect(await screen.findByRole("group", { name: "Staged" })).toBeInTheDocument();
  expect(screen.getByRole("group", { name: "Changes" })).toBeInTheDocument();
  expect(screen.getByRole("group", { name: "Untracked" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Refresh" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Discard b.txt" })).toBeInTheDocument();
  expect(screen.getByRole("textbox", { name: "Commit message" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Copy git command" })).toBeInTheDocument();
  expect(screen.getByText("Select a file to see its diff")).toBeInTheDocument();
});

test("the chat view's Changes tab shows the open session's changes", async () => {
  const api = fakeWithStatus();
  renderWithApi(<ChatView />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useSessions.getState().load(api)]);
  });
  act(() => {
    useUi.getState().openSession(SID);
    useUi.getState().setChatTab("changes");
  });
  expect(await screen.findByRole("group", { name: /staged|đã stage/i })).toBeInTheDocument();
  expect(screen.getByTestId("changes-slot")).toContainElement(screen.getByRole("group", { name: /staged|đã stage/i }));
  expect(api.calls.some(c => c.name === "gitStatus" && c.args[0] === SID)).toBe(true);
});
