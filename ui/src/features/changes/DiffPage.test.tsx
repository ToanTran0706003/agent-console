// The diff of a file picked in the Details pane's Changes tab: it opens in the MAIN area, in place of the chat or the
// terminal (user decision 17/11/2026); the session's own tab is the way back (M28-T08). The tests of the old Changes tab's
// diff half live here now.
import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { GitFileStatus } from "../../bindings/GitFileStatus";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { ChatView } from "../chat/ChatView";
import { DetailsPane } from "../details/DetailsPane";
import { DIFF_RENDER_LIMIT } from "./diff";

const SID = "s-run";

const file = (path: string, index: string, worktree: string, renamed_from: string | null = null): GitFileStatus => ({ path, index, worktree, renamed_from });

/** The plan's fixture: a partially staged `a.txt`, a modified `b.txt` and an untracked `n.txt`. */
function fakeWithStatus(files: GitFileStatus[] = [file("a.txt", "M", "M"), file("b.txt", ".", "M"), file("n.txt", "?", "?")]): FakeApi {
  const api = new FakeApi();
  api.seed.gitStatusBySession[SID] = { branch: "demo/toi-uu", upstream: "origin/demo/toi-uu", ahead: 2, behind: 1, files };
  return api;
}

/** The main area and the Details pane side by side, as `App` lays them out, on the Changes tab of `s-run`. */
async function renderPair(api = fakeWithStatus()) {
  const r = renderWithApi(
    <>
      <ChatView />
      <DetailsPane sessionId={SID} />
    </>,
    api,
  );
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
  });
  act(() => {
    useUi.getState().openSession(SID);
    useUi.getState().openDetails("changes");
  });
  return r;
}

const calls = (api: FakeApi, name: string) => api.calls.filter(c => c.name === name);
const rows = (root: ParentNode) => root.querySelectorAll(".dl");
const pick = async (user: ReturnType<typeof renderWithApi>["user"], group: RegExp, name: string) =>
  user.click(within(await screen.findByRole("group", { name: group })).getByText(name));

afterEach(() => {
  vi.useRealTimers();
});

// S-CG-1, S-CG-2, S-DT-3
test("a file's row opens its diff in the main area in place of the chat, and the pane holds no diff", async () => {
  const { container, user } = await renderPair();
  expect(await screen.findByTestId("chat-body")).toBeInTheDocument();
  await pick(user, /^thay đổi/i, "b.txt");
  const diff = await screen.findByRole("region", { name: "Diff của b.txt" });
  expect(useUi.getState().viewer).toEqual({ kind: "diff", sessionId: SID, group: "changes", path: "b.txt" });
  expect(screen.queryByTestId("chat-body")).toBeNull();
  expect(screen.queryByRole("textbox", { name: /nhắn/i })).toBeNull(); // no message box under a diff
  expect(container.querySelector("aside .dl")).toBeNull();
  expect(container.querySelector("aside .chg-diff")).toBeNull();
  await waitFor(() => expect(rows(diff).length).toBeGreaterThan(5));
});

// S-CG-2
test("the diff has line numbers and colours by kind", async () => {
  const { user } = await renderPair();
  await pick(user, /^thay đổi/i, "b.txt");
  const diff = await screen.findByRole("region", { name: "Diff của b.txt" });
  await waitFor(() => expect(rows(diff).length).toBeGreaterThan(5));
  expect(diff.querySelector(".dl.add")).toHaveTextContent("second line (edited)");
  expect(diff.querySelector(".dl.del")).toHaveTextContent("second line");
  expect(diff.querySelector(".dl.hunk")).toHaveTextContent("@@ -1,3 +1,4 @@");
  expect(diff.querySelector(".dl.ctx .no")).toHaveTextContent("1");
});

// S-DT-3
// M28-T08: the bar has no Back button; the session's own tab (here: opening the session) is the way back to the chat
test("the bar says which file it is and how it stands, and the session's tab goes back to the chat", async () => {
  const { user } = await renderPair();
  await pick(user, /^thay đổi/i, "b.txt");
  const bar = (await screen.findByRole("region", { name: "Diff của b.txt" })).closest(".vw")!.querySelector("header")!;
  expect(within(bar).getByText("b.txt")).toBeInTheDocument();
  expect(within(bar).getByText("M")).toBeInTheDocument();
  expect(within(bar).queryByRole("button", { name: /quay lại/i })).toBeNull();
  act(() => useUi.getState().openSession(SID));
  expect(useUi.getState().viewer).toBeNull();
  expect(await screen.findByTestId("chat-body")).toBeInTheDocument();
  expect(screen.queryByRole("region", { name: "Diff của b.txt" })).toBeNull();
  // the pane did not lose its place: the list is still there and nothing is marked
  expect(within(screen.getByRole("group", { name: /^thay đổi/i })).getByText("b.txt").closest("button")).not.toHaveAttribute("aria-current");
});

// S-CG-1, S-CG-2
test("partially_staged_file_listed_in_both_groups_with_matching_diff", async () => {
  const { api, user } = await renderPair();
  await pick(user, /staged|đã stage/i, "a.txt");
  await waitFor(() => expect(api.calls.filter(c => c.name === "gitDiff").at(-1)).toEqual({ name: "gitDiff", args: [SID, "a.txt", true] }));
  expect(useUi.getState().viewer).toMatchObject({ group: "staged", path: "a.txt" });
  await pick(user, /^thay đổi/i, "a.txt");
  await waitFor(() => expect(api.calls.filter(c => c.name === "gitDiff").at(-1)).toEqual({ name: "gitDiff", args: [SID, "a.txt", false] }));
  expect(useUi.getState().viewer).toMatchObject({ group: "changes", path: "a.txt" });
});

// S-DT-3
test("the selected row is marked, and its diff follows a stage: the file moves to Staged and the staged side is shown", async () => {
  const { api, user } = await renderPair(fakeWithStatus([file("b.txt", ".", "M")]));
  const row = (await screen.findByText("b.txt")).closest("button")!;
  expect(row).not.toHaveAttribute("aria-current");
  await user.click(row);
  expect(row).toHaveAttribute("aria-current", "true");
  await user.click(screen.getByRole("button", { name: "Stage b.txt" }));
  await waitFor(() => expect(api.calls.filter(c => c.name === "gitDiff").at(-1)?.args).toEqual([SID, "b.txt", true]));
  const moved = within(await screen.findByRole("group", { name: /staged|đã stage/i })).getByText("b.txt").closest("button")!;
  expect(moved).toHaveAttribute("aria-current", "true");
  expect(screen.getByRole("region", { name: "Diff của b.txt" })).toBeInTheDocument(); // still open, on the other side
});

// S-DT-3
test("a file that is no longer changed closes the diff: the chat is back", async () => {
  const { api, user } = await renderPair();
  await pick(user, /chưa theo dõi/i, "n.txt");
  const diff = await screen.findByRole("region", { name: "Diff của n.txt" });
  await waitFor(() => expect(diff.querySelector(".dl.add")).toBeInTheDocument());
  await user.click(screen.getByRole("button", { name: "Bỏ thay đổi ở n.txt" }));
  await user.click(screen.getByRole("button", { name: /bấm lần nữa để bỏ n\.txt/i }));
  await waitFor(() => expect(diff).not.toBeInTheDocument());
  expect(calls(api, "gitDiscard")).toHaveLength(1);
  expect(useUi.getState().viewer).toBeNull();
  expect(await screen.findByTestId("chat-body")).toBeInTheDocument();
});

// S-DT-3
test("a commit that takes the open file closes its diff", async () => {
  const { user } = await renderPair(fakeWithStatus([file("a.txt", "M", ".")]));
  await pick(user, /staged|đã stage/i, "a.txt");
  await screen.findByRole("region", { name: "Diff của a.txt" });
  await user.type(screen.getByRole("textbox", { name: "Nội dung commit" }), "msg");
  await user.click(screen.getByRole("button", { name: /^commit$/i }));
  await waitFor(() => expect(useUi.getState().viewer).toBeNull());
  expect(await screen.findByTestId("chat-body")).toBeInTheDocument();
});

// S-DT-3
test("opening a session from the sidebar shows its chat even when this one has a diff open", async () => {
  const { user } = await renderPair();
  await pick(user, /^thay đổi/i, "b.txt");
  await screen.findByRole("region", { name: "Diff của b.txt" });
  act(() => useUi.getState().openSession(SID));
  expect(screen.queryByRole("region", { name: "Diff của b.txt" })).toBeNull();
  expect(await screen.findByTestId("chat-body")).toBeInTheDocument();
});

test("S-GL-12 a failed diff load shows diagnostics and retries the same diff", async () => {
  const { api, user } = await renderPair();
  await screen.findByRole("group", { name: /staged|đã stage/i });
  api.failNext("gitDiff", "[git] fatal: bad revision");
  await pick(user, /^thay đổi/i, "b.txt");
  const alert = within(await screen.findByRole("alert"));
  expect(alert.getByRole("heading", { name: "Không tải được bản so sánh" })).toBeInTheDocument();
  await user.click(alert.getByText("Chi tiết", { selector: "summary" }));
  expect(alert.getByText("fatal: bad revision")).toHaveClass("raw-detail");
  await user.click(alert.getByRole("button", { name: "Thử lại" }));
  expect(await screen.findByText("second line (edited)")).toBeInTheDocument();
  expect(screen.queryByRole("alert")).toBeNull();
});

test("a file with an empty diff says so", async () => {
  const api = fakeWithStatus();
  vi.spyOn(api, "gitDiff").mockResolvedValue("");
  const { user } = await renderPair(api);
  await pick(user, /^thay đổi/i, "b.txt");
  expect(await screen.findByText("Không có nội dung diff để hiện")).toBeInTheDocument();
});

// S-CG-2
test("the staged rename has a note even when the per-path patch reports an addition", async () => {
  const api = fakeWithStatus([file("new.sql", "R", ".", "old.sql")]);
  vi.spyOn(api, "gitDiff").mockResolvedValue("diff --git a/new.sql b/new.sql\nnew file mode 100644\n--- /dev/null\n+++ b/new.sql\n@@ -0,0 +1 @@\n+SELECT 1;\n");
  const { user } = await renderPair(api);
  await pick(user, /đã stage/i, "new.sql");
  expect(await screen.findByText("Đổi tên: old.sql → new.sql")).toBeInTheDocument();
  expect(await screen.findByText("SELECT 1;")).toBeInTheDocument();
});

// S-CG-2
test("diff_view_truncates_after_3000_lines", async () => {
  const api = fakeWithStatus();
  const big = "@@ -1,4000 +1,4000 @@\n" + Array.from({ length: 4000 }, () => "+x").join("\n");
  vi.spyOn(api, "gitDiff").mockResolvedValue(big);
  const { user } = await renderPair(api);
  await pick(user, /^thay đổi/i, "b.txt");
  const diff = await screen.findByRole("region", { name: "Diff của b.txt" });
  await waitFor(() => expect(rows(diff)).toHaveLength(DIFF_RENDER_LIMIT));
  expect(DIFF_RENDER_LIMIT).toBe(3000);
  expect(screen.getByText("Còn 1.001 dòng chưa hiện")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Hiện tất cả" }));
  expect(rows(diff)).toHaveLength(4001);
  expect(screen.queryByRole("button", { name: "Hiện tất cả" })).toBeNull();
}, 20000);

test("Show all is for the file it was pressed on: the next file starts truncated again", async () => {
  const api = fakeWithStatus();
  const big = "@@ -1,3500 +1,3500 @@\n" + Array.from({ length: 3500 }, () => "+x").join("\n");
  vi.spyOn(api, "gitDiff").mockResolvedValue(big);
  const { user } = await renderPair(api);
  await pick(user, /^thay đổi/i, "b.txt");
  await user.click(await screen.findByRole("button", { name: "Hiện tất cả" }));
  const diff = screen.getByRole("region", { name: "Diff của b.txt" });
  expect(rows(diff)).toHaveLength(3501);
  await pick(user, /^thay đổi/i, "a.txt");
  const next = await screen.findByRole("region", { name: "Diff của a.txt" });
  await waitFor(() => expect(rows(next)).toHaveLength(DIFF_RENDER_LIMIT));
  expect(screen.getByRole("button", { name: "Hiện tất cả" })).toBeInTheDocument();
}, 20000);

// S-CG-4, S-DT-3
test("with the Details pane shut the open diff still follows the agent: status and diff again, one second after the last file it changed", async () => {
  vi.useFakeTimers();
  const api = fakeWithStatus();
  renderWithApi(<ChatView />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useSessions.getState().load(api)]);
  });
  act(() => {
    useUi.getState().openSession(SID);
    useUi.getState().openViewer({ kind: "diff", sessionId: SID, group: "changes", path: "b.txt" });
  });
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
  });
  const before = { status: calls(api, "gitStatus").length, diff: calls(api, "gitDiff").length };
  expect(before.diff).toBeGreaterThan(0);
  act(() =>
    api.emit("transcript-appended", { session_id: SID, item: { seq: 9, at: "", event: { type: "file_changed", id: "x", path: "b.txt", kind: "modify", diff: null } } }),
  );
  await act(async () => {
    await vi.advanceTimersByTimeAsync(999);
  });
  expect(calls(api, "gitStatus")).toHaveLength(before.status);
  await act(async () => {
    await vi.advanceTimersByTimeAsync(1);
  });
  expect(calls(api, "gitStatus")).toHaveLength(before.status + 1);
  expect(calls(api, "gitDiff").length).toBeGreaterThan(before.diff); // read again with the new status
});

// S-DT-3
test("a terminal session's diff goes back to its terminal", async () => {
  const api = new FakeApi();
  api.seed.gitStatusBySession["s-sleep"] = { branch: "x", upstream: null, ahead: 0, behind: 0, files: [file("t.txt", ".", "M")] };
  renderWithApi(<ChatView />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useSessions.getState().load(api)]);
  });
  act(() => {
    useUi.getState().openSession("s-sleep");
    useUi.getState().openViewer({ kind: "diff", sessionId: "s-sleep", group: "changes", path: "t.txt" });
  });
  expect(await screen.findByRole("region", { name: "Diff của t.txt" })).toBeInTheDocument();
  expect(screen.queryByTestId("terminal-slot")).toBeNull();
  act(() => useUi.getState().openSession("s-sleep"));
  expect(await screen.findByTestId("terminal-slot")).toBeInTheDocument();
});

test("English labels", async () => {
  setLanguage("en");
  const { user } = await renderPair();
  await pick(user, /^changes/i, "b.txt");
  expect(await screen.findByRole("region", { name: "Diff of b.txt" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Back to chat" })).toBeNull();
});
