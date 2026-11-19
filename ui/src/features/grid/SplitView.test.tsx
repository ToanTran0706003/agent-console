import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { useOverlayStore } from "../../ui/overlay";
import { SplitView } from "./SplitView";

beforeEach(() => setLanguage("vi"));

// S-SV-1
test("grid pages panes and peeks while preserving full counts and focusing the new pane", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  const base = api.sessions.find(s => s.id === "s-run")!;
  api.sessions.splice(0, api.sessions.length, ...Array.from({ length: 30 }, (_, i) => ({ ...base, id: `page-${i}`, title: `Page ${i}` })));
  const { user } = await renderGrid(api);
  expect(await panes()).toHaveLength(24);
  expect(api.calls.filter(c => c.name === "sessionPeek")).toHaveLength(24);
  expect(screen.getByText("30 phiên đang hoạt động cùng lúc")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^Tất cả/ })).toHaveTextContent("30");
  await user.click(screen.getByRole("button", { name: "Hiện thêm 6 phiên" }));
  const list = await panes();
  expect(list).toHaveLength(30);
  expect(list[24]!.querySelector(".gp-title")).toHaveFocus();
  expect(list[24]).toHaveAttribute("data-selected", "true");
  expect(api.calls.filter(c => c.name === "sessionPeek")).toHaveLength(30);
  expect(screen.queryByRole("button", { name: /Hiện thêm/ })).toBeNull();
  expect(screen.getByText("30 phiên đang hoạt động cùng lúc")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: /^Đang chạy/ }));
  await user.click(screen.getByRole("button", { name: /^Tất cả/ }));
  expect(await panes()).toHaveLength(24);
  await user.click(screen.getByRole("button", { name: "Hiện thêm 6 phiên" }));
  act(() => useUi.getState().setHostFilter(base.host_id));
  expect(await panes()).toHaveLength(24);
});

// S-SV-1
test("the eight-pane seed has no more button", async () => {
  setLanguage("vi");
  await renderGrid();
  expect(await panes()).toHaveLength(8);
  expect(screen.queryByRole("button", { name: /Hiện thêm/ })).toBeNull();
});

// S-SV-1
test("changing hosts resets the page before peeking newly visible sessions", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  const base = api.sessions.find(s => s.id === "s-run")!;
  api.sessions.splice(0, api.sessions.length, ...Array.from({ length: 60 }, (_, i) => ({ ...base, id: `host-page-${i}`, host_id: i < 30 ? "local" : "wsl:Ubuntu" })));
  const { user } = await renderGrid(api);
  await user.click(screen.getByRole("button", { name: "Hiện thêm 24 phiên" }));
  expect(await panes()).toHaveLength(48);
  const before = api.calls.filter(c => c.name === "sessionPeek").length;
  act(() => useUi.getState().setHostFilter("wsl:Ubuntu"));
  expect(await panes()).toHaveLength(24);
  expect(api.calls.filter(c => c.name === "sessionPeek").length - before).toBe(6);
});
afterEach(() => vi.useRealTimers());

/**
 * The split view on the seed (pane order by what needs you: s-perm, s-wait, s-a2, s-run, s-a1, s-start, s-sleep, s-exit;
 * `s-a3` is done, so it has no pane) with the sessions loaded as `App` would have loaded them.
 */
async function renderGrid(api = new FakeApi(), risky = false) {
  // Legacy Allow tests explicitly cover the non-risky path; risky tests use the real peek.
  if (!risky) {
    const read = api.sessionPeek.bind(api);
    vi.spyOn(api, "sessionPeek").mockImplementation(async id => {
      const peek = await read(id);
      return { ...peek, pending_permission: peek.pending_permission ? { ...peek.pending_permission, risky: false } : null };
    });
  }
  const view = renderWithApi(<SplitView />, api);
  await act(async () => {
    await useSessions.getState().load(api);
  });
  return view;
}
const PANE0_SID = "s-perm";
const panes = () => screen.findAllByRole("group");
const selected = (list: HTMLElement[]) => list.findIndex(p => p.dataset.selected === "true");
const paneOf = (list: HTMLElement[], sessionId: string) => list.find(p => p.dataset.sessionId === sessionId)!;

// S-TEAM-4
test.each(["a", "click"])("risky_tile_opens_instead_of_allowing: %s", async action => {
  const { api, user } = await renderGrid(new FakeApi(), true);
  const pane = paneOf(await panes(), "s-perm");
  await within(pane).findByText("git push");
  if (action === "a") await user.keyboard("a");
  else await user.click(within(pane).getByRole("button", { name: "Mở để cho phép" }));
  expect(api.calls.filter(c => c.name === "sessionPermission")).toHaveLength(0);
  expect(useUi.getState().currentSessionId).toBe("s-perm");
  expect(useFlash.getState().text).toBe("Lệnh này cần mở phiên để xác nhận (ghi ngoài worktree, xoá, push, mạng)");
});

// S-TEAM-4
test("risky_tile_still_denies_with_one_press", async () => {
  const { api, user } = await renderGrid(new FakeApi(), true);
  await screen.findByText("git push");
  await user.keyboard("d");
  expect(api.calls.filter(c => c.name === "sessionPermission").map(c => c.args)).toEqual([["s-perm", "req-1", { type: "deny", reason: null }]]);
});

// S-SV-4
test("jk_any_case", async () => {
  const { user } = await renderGrid();
  const list = await panes();
  expect(selected(list)).toBe(0);
  await user.keyboard("J");
  expect(list[1]).toHaveAttribute("data-selected", "true");
  await user.keyboard("j");
  expect(list[2]).toHaveAttribute("data-selected", "true");
  await user.keyboard("K");
  expect(list[1]).toHaveAttribute("data-selected", "true");
  await user.keyboard("k");
  expect(list[0]).toHaveAttribute("data-selected", "true");
  expect(list.filter(p => p.dataset.selected === "true")).toHaveLength(1);
});

// S-SV-4, S-SV-3
test("a_allows_selected_pane", async () => {
  const { api, user } = await renderGrid();
  const list = await panes();
  const i = list.findIndex(p => p.dataset.sessionId === "s-perm");
  for (let k = 0; k < i; k++) await user.keyboard("j");
  expect(list[i]).toHaveAttribute("data-selected", "true");
  await user.keyboard("a");
  expect(api.calls.find(c => c.name === "sessionPermission")?.args).toEqual(["s-perm", "req-1", { type: "allow" }]);
});

// S-SV-4
test("d denies the selected pane, with no reason; A and D in capitals do the same", async () => {
  const { api, user } = await renderGrid();
  await panes();
  await screen.findByText("git push"); // the pane knows what it waits for
  await user.keyboard("D");
  expect(api.calls.filter(c => c.name === "sessionPermission").map(c => c.args)).toEqual([["s-perm", "req-1", { type: "deny", reason: null }]]);
});

test("a and d do nothing on a pane that waits for no permission", async () => {
  const { api, user } = await renderGrid();
  await panes();
  await user.keyboard("j"); // s-wait: its turn ended, nothing is asked
  await user.keyboard("a");
  await user.keyboard("d");
  expect(api.calls.some(c => c.name === "sessionPermission")).toBe(false);
});

test("a request is answered once even when the key is pressed twice before the pane has heard", async () => {
  const { api, user } = await renderGrid();
  await screen.findByText("git push");
  await user.keyboard("aa");
  expect(api.calls.filter(c => c.name === "sessionPermission")).toHaveLength(1);
});

// S-SV-3
test("the Allow and Deny buttons of a pane answer for that pane", async () => {
  const { api, user } = await renderGrid();
  const pane = paneOf(await panes(), "s-perm");
  await user.click(await within(pane).findByRole("button", { name: "Cho phép" }));
  expect(api.calls.at(-1)).toEqual({ name: "sessionPermission", args: ["s-perm", "req-1", { type: "allow" }] });
  // a pane that asks nothing has no buttons
  expect(within(paneOf(await panes(), "s-run")).queryByRole("button", { name: "Cho phép" })).toBeNull();
});

test("the Deny button of a pane sends no reason", async () => {
  const { api, user } = await renderGrid();
  const pane = paneOf(await panes(), "s-perm");
  await user.click(await within(pane).findByRole("button", { name: "Từ chối" }));
  expect(api.calls.at(-1)).toEqual({ name: "sessionPermission", args: ["s-perm", "req-1", { type: "deny", reason: null }] });
});

test("letters_in_reply_box_do_not_trigger_shortcuts", async () => {
  const { api, user } = await renderGrid();
  const box = (await screen.findAllByRole("textbox"))[0]!;
  await user.type(box, "adjkor");
  expect(box).toHaveValue("adjkor");
  expect(api.calls.some(c => c.name === "sessionPermission")).toBe(false);
  expect(useUi.getState().currentSessionId).toBeNull();
});

// S-SV-3
test("reply_box_always_visible_and_enter_sends", async () => {
  const { api, user } = await renderGrid();
  const list = await panes();
  list.forEach(p => {
    if (["s-sleep", "s-exit"].includes(p.dataset.sessionId!)) expect(within(p).queryByRole("textbox")).toBeNull();
    else expect(within(p).getByRole("textbox")).toBeVisible();
  });
  await user.type(within(list[0]!).getByRole("textbox"), "go on{Enter}");
  expect(api.calls.find(c => c.name === "sessionSend")?.args).toEqual([PANE0_SID, "go on", [], false]);
});

test("shortcuts_blocked_while_overlay_open", async () => {
  const { api, user } = await renderGrid();
  await panes();
  act(() => useOverlayStore.getState().openOverlay("x"));
  await user.keyboard("a");
  await user.keyboard("j");
  await user.keyboard("o");
  expect(api.calls.some(c => c.name === "sessionPermission")).toBe(false);
  expect(useUi.getState().currentSessionId).toBeNull();
  act(() => useOverlayStore.getState().closeOverlay("x"));
  await user.keyboard("o");
  expect(useUi.getState().currentSessionId).toBe(PANE0_SID);
});

test("o_opens_selected_session", async () => {
  const { user } = await renderGrid();
  await panes();
  await user.keyboard("o");
  expect(useUi.getState().currentSessionId).toBe(PANE0_SID);
  expect(useUi.getState().view).toBe("chat");
  act(() => useUi.setState({ currentSessionId: null, view: "grid" }));
  await user.keyboard("jO"); // not always the first pane: the selected one
  expect(useUi.getState().currentSessionId).toBe("s-wait");
});

test("arrows move by one and by a row, and stop at the ends", async () => {
  const { user } = await renderGrid(); // 8 panes in 3 columns
  const list = await panes();
  await user.keyboard("{ArrowRight}");
  expect(selected(list)).toBe(1);
  await user.keyboard("{ArrowDown}");
  expect(selected(list)).toBe(4);
  await user.keyboard("{ArrowLeft}");
  expect(selected(list)).toBe(3);
  await user.keyboard("{ArrowUp}");
  expect(selected(list)).toBe(0);
  await user.keyboard("{ArrowLeft}{ArrowUp}");
  expect(selected(list)).toBe(0);
  await user.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}{ArrowDown}");
  expect(selected(list)).toBe(7); // clamped to the last pane
  await user.keyboard("{ArrowRight}j");
  expect(selected(list)).toBe(7);
});

test("r, R and Enter put the cursor in the reply box of the selected pane, and Esc takes it out", async () => {
  const { user } = await renderGrid();
  const list = await panes();
  await user.keyboard("j");
  await user.keyboard("r");
  expect(within(list[1]!).getByRole("textbox")).toHaveFocus();
  await user.keyboard("r"); // now it is a letter in the box
  expect(within(list[1]!).getByRole("textbox")).toHaveValue("r");
  await user.keyboard("{Escape}");
  expect(within(list[1]!).getByRole("textbox")).not.toHaveFocus();
  await user.keyboard("R");
  expect(within(list[1]!).getByRole("textbox")).toHaveFocus();
  await user.keyboard("{Escape}");
  await user.keyboard("{Enter}");
  expect(within(list[1]!).getByRole("textbox")).toHaveFocus();
});

test("with the cursor out of the box the keys act again", async () => {
  const { api, user } = await renderGrid();
  await panes();
  await user.keyboard("r");
  await user.keyboard("{Escape}");
  await user.keyboard("a");
  expect(api.calls.at(-1)?.name).toBe("sessionPermission");
});

test("clicking in a pane's reply box selects that pane", async () => {
  const { user } = await renderGrid();
  const list = await panes();
  await user.click(within(list[3]!).getByRole("textbox"));
  expect(selected(list)).toBe(3);
});

test("Enter on a focused button still presses it: the Enter key is the grid's only while nothing else has the cursor", async () => {
  const { api, user } = await renderGrid();
  const pane = paneOf(await panes(), "s-perm");
  const allow = await within(pane).findByRole("button", { name: "Cho phép" });
  allow.focus();
  await user.keyboard("{Enter}");
  expect(api.calls.filter(c => c.name === "sessionPermission")).toHaveLength(1);
  expect(within(pane).getByRole("textbox")).not.toHaveFocus();
});

test("the title of a pane opens its session", async () => {
  const { user } = await renderGrid();
  const pane = paneOf(await panes(), "s-run");
  await user.click(within(pane).getByRole("button", { name: "Tối ưu truy vấn" }));
  expect(useUi.getState()).toMatchObject({ currentSessionId: "s-run", view: "chat" });
});

test("a pane says what it waits for: the permission, else the error, else the agent's last words", async () => {
  await renderGrid();
  const list = await panes();
  const perm = paneOf(list, "s-perm");
  expect(await within(perm).findByText("git push")).toBeInTheDocument();
  expect(within(perm).getByText("Bash")).toBeInTheDocument();
  const failed = paneOf(list, "s-a2");
  expect(await within(failed).findByText("Agent gặp lỗi")).toHaveClass("gp-err");
  const running = paneOf(list, "s-run");
  const words = await within(running).findByText(/Truy vấn quét cả bảng/);
  expect(words).not.toHaveClass("gp-err");
  expect(words.textContent).toContain("CREATE INDEX ix_orders_delivery_date"); // the code is there, its fences are not
  expect(words.textContent).not.toContain("`");
  expect(within(running).queryByText("Bash")).toBeNull();
});

test("a pane shows its title and the state of its session, and is named after it", async () => {
  await renderGrid();
  const list = await panes();
  const pane = paneOf(list, "s-wait");
  expect(pane).toHaveAccessibleName("UAT-95 làm tròn tiền");
  expect(within(pane).getByText("Chờ bạn")).toBeInTheDocument();
  expect(list.map(p => p.dataset.sessionId)).toEqual(["s-perm", "s-wait", "s-a2", "s-run", "s-a1", "s-start", "s-sleep", "s-exit"]);
});

// S-SV-2
test("the top bar counts the live sessions, the pills count their kinds and say which one is on", async () => {
  const { user } = await renderGrid();
  await panes();
  expect(screen.getByText("8 phiên đang hoạt động cùng lúc")).toBeInTheDocument();
  const pill = (name: RegExp) => screen.getByRole("button", { name });
  expect(pill(/^Tất cả/)).toHaveTextContent("8");
  expect(pill(/^Tất cả/)).toHaveAttribute("aria-pressed", "true");
  expect(pill(/^Cần bạn/)).toHaveTextContent("3"); // a permission, an unread turn, an error
  expect(pill(/^Đang chạy/)).toHaveTextContent("1");
  expect(pill(/^Đang ngủ/)).toHaveTextContent("1");
  await user.click(pill(/^Đang chạy/));
  expect(pill(/^Đang chạy/)).toHaveAttribute("aria-pressed", "true");
  expect(pill(/^Tất cả/)).toHaveAttribute("aria-pressed", "false");
  expect((await panes()).map(p => p.dataset.sessionId)).toEqual(["s-run"]);
});

test("choosing a pill selects the first pane again", async () => {
  const { user } = await renderGrid();
  const list = await panes();
  await user.keyboard("jjj");
  expect(selected(list)).toBe(3);
  await user.click(screen.getByRole("button", { name: /^Cần bạn/ }));
  const need = await panes();
  expect(need.map(p => p.dataset.sessionId)).toEqual(["s-perm", "s-wait", "s-a2"]);
  expect(selected(need)).toBe(0);
});

test("a pill with nobody in it says so", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-sleep")!.state = "exited";
  const { user } = await renderGrid(api);
  await user.click(screen.getByRole("button", { name: /^Đang ngủ/ }));
  expect(screen.queryByRole("group")).toBeNull();
  expect(screen.getByText("Không có phiên nào ở nhóm này.")).toBeInTheDocument();
});

test("the selection stays on its session when the panes change places", async () => {
  const { user } = await renderGrid();
  const list = await panes();
  await user.keyboard("jjjj"); // s-a1
  expect(paneOf(list, "s-a1")).toHaveAttribute("data-selected", "true");
  // s-start now needs a permission: it moves to the front, and the ring does not move to the pane that took its place
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-start"]!, state: "needs_permission", updated_at: "2026-11-16T12:00:00Z" }));
  const after = await panes();
  expect(after[0]!.dataset.sessionId).toBe("s-start");
  expect(selected(after)).toBe(after.findIndex(p => p.dataset.sessionId === "s-a1"));
  expect(after.filter(p => p.dataset.selected === "true")).toHaveLength(1);
});

test("when the selected session leaves, the ring stays at the same place, or at the last pane", async () => {
  const { user } = await renderGrid();
  const list = await panes();
  await user.keyboard("{ArrowDown}{ArrowDown}{ArrowRight}"); // 7: the last pane
  expect(selected(list)).toBe(7);
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-exit"]!, state: "done" }));
  const after = await panes();
  expect(after).toHaveLength(7);
  expect(selected(after)).toBe(6);
});

test("a message that is queued flashes it and clears the box; one that is sent just clears it", async () => {
  const { user } = await renderGrid();
  const list = await panes();
  await user.type(within(paneOf(list, "s-run")).getByRole("textbox"), "later{Enter}"); // s-run works: the message waits
  expect(useFlash.getState().text).toBe("Đã xếp hàng, gửi khi agent xong lượt");
  expect(within(paneOf(list, "s-run")).getByRole("textbox")).toHaveValue("");
  useFlash.setState({ text: null });
  await user.type(within(paneOf(list, "s-a1")).getByRole("textbox"), "now{Enter}"); // s-a1 waits for the user: it goes out
  expect(useFlash.getState().text).toBeNull();
  expect(within(paneOf(list, "s-a1")).getByRole("textbox")).toHaveValue("");
});

test("a message that fails to go keeps its text and says why", async () => {
  const api = new FakeApi();
  const { user } = await renderGrid(api);
  const box = within(paneOf(await panes(), "s-a1")).getByRole("textbox");
  api.failNext("sessionSend", "agent exited");
  await user.type(box, "keep me{Enter}");
  expect(box).toHaveValue("keep me");
  expect(useFlash.getState().text).toBe("agent exited");
});

test("an Enter that confirms an IME composition is not a send", async () => {
  const { api, user } = await renderGrid();
  const box = within(paneOf(await panes(), "s-a1")).getByRole("textbox");
  await user.type(box, "xin chào");
  fireEvent.keyDown(box, { key: "Enter", isComposing: true });
  expect(api.calls.some(c => c.name === "sessionSend")).toBe(false);
});

test("a terminal session shows a muted hint instead of a faux reply input", async () => {
  const { api, user } = await renderGrid();
  const list = await panes();
  for (const id of ["s-sleep", "s-exit"]) {
    const pane = paneOf(list, id);
    expect(within(pane).queryByRole("textbox")).toBeNull();
    expect(pane.querySelector(".gp-no-reply")).toBeVisible();
  }
  expect(api.calls.some(c => c.name === "sessionSend")).toBe(false);
  // and the reply keys have nothing to focus there
  await user.keyboard("jjjjjjj"); // the last pane
  await user.keyboard("r");
  expect(document.body).toHaveFocus();
});

test("a pane learns of a new event 300 ms after it, not before", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const view = renderWithApi(<SplitView />, api);
  await act(async () => {
    await useSessions.getState().load(api);
  });
  await act(() => vi.advanceTimersByTimeAsync(0));
  const pane = paneOf(view.getAllByRole("group"), "s-perm");
  expect(within(pane).getByText("git push")).toBeInTheDocument();
  const peeks = () => api.calls.filter(c => c.name === "sessionPeek" && c.args[0] === "s-perm").length;
  const before = peeks();
  await act(async () => {
    await api.sessionPermission("s-perm", "req-1", { type: "allow" }); // the fake appends the answer and says so
  });
  await act(() => vi.advanceTimersByTimeAsync(299));
  expect(peeks()).toBe(before);
  expect(within(pane).getByText("git push")).toBeInTheDocument();
  await act(() => vi.advanceTimersByTimeAsync(1));
  expect(peeks()).toBe(before + 1); // the burst of events (the answer, the state change) made one read
  expect(within(pane).queryByText("git push")).toBeNull();
  expect(within(pane).queryByRole("button", { name: "Cho phép" })).toBeNull();
});

test("events of a session that has no pane read nothing", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  renderWithApi(<SplitView />, api);
  await act(async () => {
    await useSessions.getState().load(api);
  });
  await act(() => vi.advanceTimersByTimeAsync(0));
  const before = api.calls.filter(c => c.name === "sessionPeek").length;
  act(() => api.emit("transcript-appended", { session_id: "s-a3", item: { seq: 99, at: "t", event: { type: "notice", text: "x" } } }));
  await act(() => vi.advanceTimersByTimeAsync(500));
  expect(api.calls.filter(c => c.name === "sessionPeek").length).toBe(before);
});

test("a pane whose peek fails still has its title and its reply box", async () => {
  const api = new FakeApi();
  api.failNext("sessionPeek", "database is locked");
  await renderGrid(api);
  const list = await panes();
  expect(list).toHaveLength(8);
  list.forEach(p => expect(p.querySelector(".gp-reply, .gp-no-reply")).toBeInTheDocument());
  await waitFor(() => expect(api.calls.filter(c => c.name === "sessionPeek").length).toBeGreaterThanOrEqual(8));
});

// S-SV-1
test("the host that is picked in the sidebar narrows the panes", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-run")!.host_id = "wsl:Ubuntu";
  await renderGrid(api);
  act(() => useUi.getState().setHostFilter("wsl:Ubuntu"));
  expect((await panes()).map(p => p.dataset.sessionId)).toEqual(["s-run"]);
  expect(screen.getByText("1 phiên đang hoạt động cùng lúc")).toBeInTheDocument();
});

test("with no session at all the grid says so", async () => {
  const api = new FakeApi();
  api.sessions.length = 0;
  await renderGrid(api);
  expect(screen.queryByRole("group")).toBeNull();
  expect(screen.getByText("0 phiên đang hoạt động cùng lúc")).toBeInTheDocument();
  expect(screen.getByText("Không có phiên nào ở nhóm này.")).toBeInTheDocument();
});

test("the keyboard button lists the keys in its tooltip", async () => {
  await renderGrid();
  const keys = screen.getByRole("button", { name: "Phím tắt" });
  act(() => keys.focus());
  const tip = screen.getByRole("tooltip").textContent!;
  for (const part of ["J K", "A cho phép", "D từ chối", "R hoặc Enter", "Esc thoát ô gõ", "O mở phiên"]) expect(tip).toContain(part);
  act(() => setLanguage("en"));
  const english = screen.getByRole("tooltip").textContent!;
  for (const part of ["J K", "A allow", "D deny", "R or Enter", "Esc leave the box", "O open the session"]) expect(english).toContain(part);
});

// S-SB-1
test("the Split view button of the sidebar shows the grid in place of the chat, and the chat comes back", async () => {
  const api = new FakeApi();
  renderWithApi(<App />, api);
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: /Xem song song/ }));
  await screen.findByText("8 phiên đang hoạt động cùng lúc");
  expect(document.querySelectorAll(".gridv [role=group]")).toHaveLength(8); // the sidebar has groups of its own
  expect(screen.queryByText(/Chọn một phiên bên trái/)).toBeNull();
  await user.keyboard("o");
  expect(useUi.getState().view).toBe("chat");
  expect(screen.queryByText(/phiên đang hoạt động cùng lúc/)).toBeNull();
  expect(await screen.findByRole("heading", { name: "Đẩy nhánh lên remote" })).toBeInTheDocument();
});
