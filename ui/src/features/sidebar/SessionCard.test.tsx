import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { useProjects } from "../../state/projects";
import { useUi } from "../../state/ui";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { SessionCard, cardTree } from "./SessionCard";

// S-SB-6
test("opening an errored card puts a matching branch on its own metadata line", () => {
  const session = mkSession({ title: "Báo cáo doanh thu", state: "error", worktree: mkWorktree({ branch: "bao-cao-doanh-thu" }) });
  renderWithApi(<SessionCard session={session} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  const row = screen.getByRole("button");
  expect(row).not.toHaveClass("has-meta");
  act(() => useUi.setState({ view: "chat", currentSessionId: session.id }));
  expect(row).toHaveAttribute("aria-current", "true");
  expect(row).toHaveClass("has-meta");
  expect(row).not.toHaveClass("branch-only");
  expect(row.querySelector(".w1")).toHaveTextContent("Báo cáo doanh thu");
  expect(row.querySelector(".w1")).not.toHaveTextContent("bao-cao-doanh-thu");
  expect(row.querySelector(".w2")).toHaveTextContent("bao-cao-doanh-thu");
  act(() => useUi.setState({ view: "grid" }));
  expect(row).not.toHaveClass("has-meta");
});

// S-SB-6
test("detailed card shows title, branch, chips, tooltip label", () => {
  renderWithApi(
    <SessionCard
      session={mkSession({ title: "UAT-95", note: "n", ticket: "UAT-95", worktree: mkWorktree({ branch: "fix/total" }) })}
      layout="detailed"
      onOpen={vi.fn()}
      onContextMenu={vi.fn()}
    />,
  );
  const b = screen.getByRole("button", { name: /UAT-95/ });
  expect(b).toHaveTextContent("total");
  expect(b).toHaveAttribute("aria-label", expect.stringMatching(/UAT-95 · /));
  expect(within(b).getByLabelText("n")).toBeInTheDocument();
});

test("unread card is bold and announces Unread", () => {
  renderWithApi(<SessionCard session={mkSession({ unread: true })} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  const b = screen.getByRole("button");
  expect(b.className).toMatch(/unread/);
  expect(b).toHaveTextContent(/Chưa đọc:|Unread:/);
});

test("compact hides line 2", () => {
  renderWithApi(<SessionCard session={mkSession({ worktree: mkWorktree({ branch: "fix/total" }) })} layout="compact" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  expect(screen.getByRole("button")).not.toHaveTextContent("total");
});

// S-GL-7
test("working status renders spinner class with a text label", () => {
  renderWithApi(<SessionCard session={mkSession({ state: "working", title: "T" })} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  expect(document.querySelector('svg[data-visual="work"]')).not.toBeNull();
  expect(screen.getByRole("button")).toHaveAttribute("aria-label", expect.stringMatching(/Đang chạy|Working/));
});

test("cardTree nests children after parents and keeps orphans", () => {
  const p = mkSession({ id: "p" }),
    c = mkSession({ id: "c", parent_id: "p" }),
    o = mkSession({ id: "o", parent_id: "gone" });
  expect(cardTree([c, p, o]).map(x => [x.session.id, x.child])).toEqual([
    ["p", false],
    ["c", true],
    ["o", false],
  ]);
});

// Extras beyond the plan.
test("cardTree follows grandchildren under their parent and never drops a session (even a cycle)", () => {
  const a = mkSession({ id: "a" }),
    b = mkSession({ id: "b", parent_id: "a" }),
    c = mkSession({ id: "c", parent_id: "b" }),
    x = mkSession({ id: "x", parent_id: "y" }),
    y = mkSession({ id: "y", parent_id: "x" });
  expect(cardTree([c, b, a]).map(i => [i.session.id, i.child])).toEqual([
    ["a", false],
    ["b", true],
    ["c", true],
  ]);
  expect(cardTree([x, y]).map(i => i.session.id).sort()).toEqual(["x", "y"]);
});

// S-GL-7
test("every state gets its status look and a state label in the tooltip", () => {
  const looks: [Parameters<typeof mkSession>[0], string, RegExp][] = [
    [{ state: "needs_permission" }, "attention", /Cần cho phép/],
    [{ state: "waiting_input", unread: true }, "attention", /Chờ bạn/],
    [{ state: "waiting_input" }, "idle", /Chờ bạn/],
    [{ state: "error" }, "fail", /Lỗi/],
    [{ state: "done" }, "done", /Xong/],
    [{ state: "starting" }, "idle", /Đang khởi chạy/],
    [{ state: "sleeping" }, "idle", /Đang ngủ/],
    [{ state: "exited" }, "idle", /Đã thoát/],
  ];
  for (const [partial, look, label] of looks) {
    const { unmount } = renderWithApi(<SessionCard session={mkSession(partial)} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
    expect(document.querySelector(`svg[data-visual="${look}"]`), JSON.stringify(partial)).not.toBeNull();
    expect(screen.getByRole("button")).toHaveAttribute("aria-label", expect.stringMatching(label));
    unmount();
  }
});

test("a pinned card shows the pin and a child is indented", () => {
  renderWithApi(<SessionCard session={mkSession({ pinned: true })} child layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  const b = screen.getByRole("button");
  expect(b.querySelector("svg")).not.toBeNull();
  expect(b.classList.contains("child")).toBe(true);
});

test("the open session's card is on, only in the chat view", () => {
  const { rerender } = renderWithApi(<SessionCard session={mkSession({ id: "s1" })} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  expect(screen.getByRole("button").classList.contains("on")).toBe(false);
  useUi.setState({ view: "chat", currentSessionId: "s1" });
  rerender(<SessionCard session={mkSession({ id: "s1" })} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  expect(screen.getByRole("button").classList.contains("on")).toBe(true);
  useUi.setState({ view: "grid" });
  rerender(<SessionCard session={mkSession({ id: "s1" })} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  expect(screen.getByRole("button").classList.contains("on")).toBe(false);
});

// S-LG-2
test("the children chip, the project chip and the ticket chip", async () => {
  const { api } = renderWithApi(
    <SessionCard session={mkSession({ project_id: "b", ticket: "UAT-9" })} showProject childCount={2} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />,
  );
  await useProjects.getState().load(api);
  expect(await screen.findByText("Project B")).toBeInTheDocument();
  const b = screen.getByRole("button");
  expect(b).toHaveTextContent("2 con");
  expect(b).toHaveTextContent("UAT-9");
});

// S-SB-7
test("click opens by id; right click and the Menu key and Shift+F10 ask for the context menu", async () => {
  const onOpen = vi.fn(),
    onContextMenu = vi.fn();
  const { user } = renderWithApi(<SessionCard session={mkSession({ id: "s9" })} layout="detailed" onOpen={onOpen} onContextMenu={onContextMenu} />);
  const b = screen.getByRole("button");
  await user.click(b);
  expect(onOpen).toHaveBeenCalledWith("s9");
  fireEvent.contextMenu(b, { clientX: 40, clientY: 60 });
  expect(onContextMenu).toHaveBeenLastCalledWith("s9", 40, 60);
  b.focus();
  await user.keyboard("{ContextMenu}");
  expect(onContextMenu).toHaveBeenCalledTimes(2);
  expect(onContextMenu.mock.calls[1]?.[0]).toBe("s9");
  await user.keyboard("{Shift>}{F10}{/Shift}");
  expect(onContextMenu).toHaveBeenCalledTimes(3);
  expect(onOpen).toHaveBeenCalledTimes(1);
});

test("in English the unread prefix and the state label are English", () => {
  setLanguage("en");
  renderWithApi(<SessionCard session={mkSession({ title: "T", unread: true, state: "needs_permission" })} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  const b = screen.getByRole("button");
  expect(b).toHaveTextContent("Unread:");
  expect(b).toHaveAttribute("aria-label", "Unread: T · Needs permission");
});
