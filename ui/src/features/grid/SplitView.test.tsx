import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import type { Session } from "../../bindings/Session";
import type { SessionState } from "../../bindings/SessionState";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { useOverlayStore } from "../../ui/overlay";
import { Sidebar } from "../sidebar/Sidebar";
import gridCss from "./grid.css?raw";
import { SplitView } from "./SplitView";

beforeEach(() => setLanguage("vi"));

// S-VI-11: key hints explain their actions in both UI languages.
test.each([
  ["vi", ["chọn", "cho phép", "từ chối", "trả lời", "mở phiên"]],
  ["en", ["select", "allow", "deny", "reply", "open session"]],
] as const)("split_key_hints_name_every_action_in_%s", async (language, words) => {
  const { container } = await renderGrid();
  act(() => setLanguage(language));
  const hints = container.querySelector(".gkey-hints");
  expect(hints).not.toBeNull();
  for (const word of words) expect(hints).toHaveTextContent(word);
  expect(hints?.querySelectorAll("kbd")).toHaveLength(5);
  expect(hints).toHaveTextContent("O");
});

// S-SV-1
test("grid pages panes and peeks while preserving full counts and focusing the new pane", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  const base = api.sessions.find(s => s.id === "s-run")!;
  api.sessions.splice(0, api.sessions.length, ...Array.from({ length: 30 }, (_, i) => ({ ...base, id: `page-${i}`, title: `Page ${i}` })));
  const { user } = await renderGrid(api);
  expect(await panes()).toHaveLength(24);
  expect(api.calls.filter(c => c.name === "sessionPeek")).toHaveLength(24);
  expect(screen.getByLabelText("30 phiên đang hoạt động cùng lúc")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^Tất cả/ })).toHaveTextContent("30");
  await user.click(screen.getByRole("button", { name: "Hiện thêm 6 phiên" }));
  const list = await panes();
  expect(list).toHaveLength(30);
  expect(list[24]!.querySelector(".gp-title")).toHaveFocus();
  expect(list[24]).toHaveAttribute("data-selected", "true");
  expect(api.calls.filter(c => c.name === "sessionPeek")).toHaveLength(30);
  expect(screen.queryByRole("button", { name: /Hiện thêm/ })).toBeNull();
  expect(screen.getByLabelText("30 phiên đang hoạt động cùng lúc")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: /^Đang chạy/ }));
  await user.click(screen.getByRole("button", { name: /^Tất cả/ }));
  expect(await panes()).toHaveLength(24);
  await user.click(screen.getByRole("button", { name: "Hiện thêm 6 phiên" }));
  act(() => useUi.getState().setHostFilter(base.host_id));
  expect(await panes()).toHaveLength(24);
});

// S-SV-1
test("the nine-pane seed has no more button", async () => {
  setLanguage("vi");
  await renderGrid();
  expect(await panes()).toHaveLength(9);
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
  const { user } = await renderGrid(); // 9 panes in 3 columns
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
  expect(selected(list)).toBe(8); // clamped to the last pane
  await user.keyboard("{ArrowRight}j");
  expect(selected(list)).toBe(8);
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
  expect(list.map(p => p.dataset.sessionId)).toEqual(["s-perm", "s-wait", "s-a2", "s-run", "s-stalled", "s-a1", "s-start", "s-sleep", "s-exit"]);
});

// S-SV-2
test("the top bar counts the live sessions, the pills count their kinds and say which one is on", async () => {
  const { user } = await renderGrid();
  await panes();
  expect(screen.getByLabelText("9 phiên đang hoạt động cùng lúc")).toBeInTheDocument();
  const pill = (name: RegExp) => screen.getByRole("button", { name });
  expect(pill(/^Tất cả/)).toHaveTextContent("9");
  expect(pill(/^Tất cả/)).toHaveAttribute("aria-pressed", "true");
  expect(pill(/^Cần bạn/)).toHaveTextContent("3"); // a permission, an unread turn, an error
  expect(pill(/^Đang chạy/)).toHaveTextContent("2");
  expect(pill(/^Đang ngủ/)).toHaveTextContent("1");
  await user.click(pill(/^Đang chạy/));
  expect(pill(/^Đang chạy/)).toHaveAttribute("aria-pressed", "true");
  expect(pill(/^Tất cả/)).toHaveAttribute("aria-pressed", "false");
  expect((await panes()).map(p => p.dataset.sessionId)).toEqual(["s-run", "s-stalled"]);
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
  await user.keyboard("jjjjj"); // s-a1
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
  await user.keyboard("{ArrowDown}{ArrowDown}{ArrowRight}{ArrowRight}"); // 8: the last pane
  expect(selected(list)).toBe(8);
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-exit"]!, state: "done" }));
  const after = await panes();
  expect(after).toHaveLength(8);
  expect(selected(after)).toBe(7);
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
  expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Đã xảy ra lỗi", detail: "agent exited" });
});

test("an Enter that confirms an IME composition is not a send", async () => {
  const { api, user } = await renderGrid();
  const box = within(paneOf(await panes(), "s-a1")).getByRole("textbox");
  await user.type(box, "xin chào");
  fireEvent.keyDown(box, { key: "Enter", isComposing: true });
  expect(api.calls.some(c => c.name === "sessionSend")).toBe(false);
});

test("an unhosted terminal pane keeps the typed draft and disables submission", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-sleep")!.state = "waiting_input";
  const { user } = await renderGrid(api);
  const pane = within(paneOf(await panes(), "s-sleep"));
  const box = pane.getByRole("textbox");
  await user.type(box, "ls -la{Enter}");
  expect(pane.getByText("Không thể trả lời tại đây vì terminal này chưa được tiến trình máy chủ quản lý. Hãy nhập trực tiếp trong terminal.")).toBeVisible();
  expect(box).toHaveAttribute("aria-disabled", "true");
  expect(api.calls.filter(c => ["ptyWrite", "terminalSendText", "sessionSend"].includes(c.name))).toEqual([]);
  expect(box).toHaveValue("ls -la");
});

test("a hosted terminal card sends through the guarded route and keeps refused input", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-sleep")!.state = "waiting_input";
  vi.spyOn(api, "ptyList").mockResolvedValue([{ id: "s-sleep", title: null, pid: 42, started_at: "", hosted: true, unjobbed: false, history_error: false }]);
  const send = vi.spyOn(api, "terminalSendText").mockRejectedValue(new Error("[input_refused_prompt] refused"));
  const { user } = await renderGrid(api);
  const pane = within(paneOf(await panes(), "s-sleep"));
  const box = pane.getByRole("textbox");
  await waitFor(() => expect(box).not.toHaveAttribute("aria-disabled", "true"));
  await user.type(box, "yes{Enter}");
  await waitFor(() => expect(send).toHaveBeenCalledExactlyOnceWith("s-sleep", "yes"));
  expect(box).toHaveValue("yes");
  expect(api.calls.some(c => c.name === "ptyWrite")).toBe(false);
});

// User 21/11/2026: a terminal pane and a chat pane side by side must have the same shape: the reply box's row holds an
// "Open terminal" button of the same size, and a pane with nothing to show has no empty block above it.
test("a terminal session has an Open terminal button in the reply row and no empty preview block", async () => {
  const { api, user } = await renderGrid();
  const list = await panes();
  for (const id of ["s-sleep", "s-exit"]) {
    const pane = paneOf(list, id);
    expect(within(pane).queryByRole("textbox")).toBeNull();
    expect(pane.querySelector(".gp-act > .gp-open")).toBeVisible();
    if (!pane.querySelector(".gp-need")?.textContent) expect(pane.querySelector(".gp-need")).toBeNull();
  }
  expect(api.calls.some(c => c.name === "sessionSend")).toBe(false);
  // and the reply keys have nothing to focus there
  await user.keyboard("jjjjjjj"); // the last pane
  await user.keyboard("r");
  expect(document.body).toHaveFocus();
  // its one action opens the session
  await user.click(within(paneOf(list, "s-exit")).getByRole("button", { name: "Mở terminal" }));
  expect(useUi.getState().currentSessionId).toBe("s-exit");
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

/** A grid of one running shell terminal ("term") and one running chat session ("chat"), on fake timers, with the first reads done. */
async function renderTailGrid() {
  vi.useFakeTimers();
  const api = new FakeApi();
  const base = api.sessions.find(s => s.id === "s-run")!;
  api.sessions.splice(0, api.sessions.length,
    { ...base, id: "term", title: "Term", mode: "terminal", state: "working" },
    { ...base, id: "chat", title: "Chat", mode: "chat", state: "working" },
  );
  renderWithApi(<SplitView />, api);
  await act(async () => {
    await useSessions.getState().load(api);
  });
  await act(() => vi.advanceTimersByTimeAsync(0));
  const reads = (id: string) => api.calls.filter(c => c.name === "sessionPeek" && c.args[0] === id).length;
  return { api, reads };
}

// S-RS-11
test("a_visible_terminal_pane_rereads_its_tail_without_events", async () => {
  const { reads } = await renderTailGrid();
  expect(reads("term")).toBe(1);
  await act(() => vi.advanceTimersByTimeAsync(3000));
  expect(reads("term")).toBeGreaterThanOrEqual(4); // one a second, no event
  expect(reads("chat")).toBe(1); // a chat session reads on events only
});

// S-RS-11
test("a_terminal_pane_stops_rereading_when_its_session_stops", async () => {
  const { reads } = await renderTailGrid();
  await act(() => vi.advanceTimersByTimeAsync(2000));
  expect(reads("term")).toBeGreaterThan(1); // it was reading while it ran
  const term = useSessions.getState().byId["term"]!;
  act(() => useSessions.getState().upsert({ ...term, state: "exited", updated_at: "2099-01-01T00:00:00Z" })); // the store only: no event, no read of its own
  const before = reads("term");
  await act(() => vi.advanceTimersByTimeAsync(3000));
  expect(reads("term")).toBe(before);
});

// S-RS-11
test("a_terminal_pane_stops_rereading_when_it_leaves_view", async () => {
  const { reads } = await renderTailGrid();
  await act(() => vi.advanceTimersByTimeAsync(2000));
  const before = reads("term");
  expect(before).toBeGreaterThan(1);
  act(() => useUi.getState().setHostFilter("wsl:Ubuntu")); // neither session is on this host
  await act(() => vi.advanceTimersByTimeAsync(3000));
  expect(reads("term")).toBe(before);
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
  expect(list).toHaveLength(9);
  list.forEach(p => expect(p.querySelector(".gp-reply, .gp-open")).toBeInTheDocument());
  await waitFor(() => expect(api.calls.filter(c => c.name === "sessionPeek").length).toBeGreaterThanOrEqual(9));
});

// S-SV-1
test("the host that is picked in the sidebar narrows the panes", async () => {
  const api = new FakeApi();
  for (const session of api.sessions) session.host_id = "local";
  api.sessions.find(s => s.id === "s-run")!.host_id = "wsl:Ubuntu";
  await renderGrid(api);
  act(() => useUi.getState().setHostFilter("wsl:Ubuntu"));
  expect((await panes()).map(p => p.dataset.sessionId)).toEqual(["s-run"]);
  expect(screen.getByLabelText("1 phiên đang hoạt động cùng lúc")).toBeInTheDocument();
});

test("with no session at all the grid says so", async () => {
  const api = new FakeApi();
  api.sessions.length = 0;
  await renderGrid(api);
  expect(screen.queryByRole("group")).toBeNull();
  expect(screen.getByLabelText("0 phiên đang hoạt động cùng lúc")).toBeInTheDocument();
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
  await screen.findByLabelText("9 phiên đang hoạt động cùng lúc");
  expect(document.querySelectorAll(".gridv [role=group]")).toHaveLength(9); // the sidebar has groups of its own
  expect(screen.queryByText(/Chọn một phiên bên trái/)).toBeNull();
  await user.keyboard("o");
  expect(useUi.getState().view).toBe("chat");
  expect(screen.queryByLabelText(/phiên đang hoạt động cùng lúc/)).toBeNull();
  expect(await screen.findByRole("region", { name: "Đẩy nhánh lên remote" })).toBeInTheDocument();
});

// ---- M10-T19 (red tests, written before the code): the Split view side of S-TEAM-14 ----
// `teamCounts` and the `.gp-team` line inside `.gp-head` are what T19 builds; the panes read `useSessions` like everything here.

/** Worker `n` of `lead`: a clone of it, titled "Việc n". */
const crewOf = (lead: Session, n: number, state: SessionState, unread = false, id = `w${n}`): Session =>
  ({ ...lead, id, title: `Việc ${n}`, state, unread, team: { role: "worker", lead_id: lead.id }, created_at: `2026-11-16T09:0${n}:00Z`, updated_at: `2026-11-16T09:0${n}:00Z` });

/** The seed with `s-run` as a team lead: `w1` works, `w2` needs a permission, `w3` ended its turn unread, `w4` is done (no pane). */
function leadApi() {
  const api = new FakeApi();
  const lead = api.sessions.find(s => s.id === "s-run")!;
  lead.team = { role: "lead" };
  api.sessions.push(crewOf(lead, 1, "working"), crewOf(lead, 2, "needs_permission"), crewOf(lead, 3, "waiting_input", true), crewOf(lead, 4, "done"));
  return api;
}
const teamLine = (pane: Element | null | undefined) => pane?.querySelector(".gp-head .gp-team")?.textContent ?? null;

/** The declarations of every rule that styles `.cls` itself (last compound of a selector, no pseudo-class), whatever its ancestors. */
function declarations(css: string, cls: string): string {
  const out: string[] = [];
  for (const [, selectors, body] of css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const own = selectors!.split(",").some(selector => {
      const last = selector.trim().split(/[\s>+~]+/).at(-1)!;
      return !last.includes(":") && new RegExp(`\\.${cls}(?![\\w-])`).test(last);
    });
    if (own) out.push(body!);
  }
  return out.join(";");
}

// S-TEAM-14
test("split_pane_counts", async () => {
  await renderGrid(leadApi());
  const list = await panes();
  // the done worker has no pane and is not counted; the two that wait for the user are
  expect(teamLine(paneOf(list, "s-run"))).toBe("3 worker · 2 cần bạn");
  // only a lead has the line: not a worker, not an ordinary session (S-TEAM-13)
  expect(teamLine(paneOf(list, "w1"))).toBeNull();
  expect(teamLine(paneOf(list, "s-wait"))).toBeNull();
  // a worker starts to wait for the user: the line follows
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["w1"]!, state: "needs_permission" }));
  expect(teamLine(paneOf(await panes(), "s-run"))).toBe("3 worker · 3 cần bạn");
});

// S-TEAM-14. One helper behind both (lead's ruling): n = the lead's workers that are not done, whatever is pinned or shown, so the
// sidebar and the pane say the same thing when a worker is pinned (the sidebar draws it in Pinned) and when show_done is on.
test.each([
  ["by default", () => {}],
  ["with a pinned worker", (api: FakeApi) => { api.sessions.find(s => s.id === "w2")!.pinned = true; }],
  ["with show_done on", (api: FakeApi) => { api.seed.settings.sidebar.show_done = true; }],
] as [string, (api: FakeApi) => void][])("split_pane_counts_only_on_leads_and_match_the_sidebar: %s", async (_name, configure) => {
  const api = leadApi();
  // a sleeping lead with nothing unread has a quiet pane (title, state, reply box): its count still costs one 16 px line
  const sleeper: Session = { ...api.sessions.find(s => s.id === "s-run")!, id: "lead-q", title: "Nhóm đang ngủ", project_id: "c", state: "sleeping", unread: false };
  api.sessions.push(sleeper, crewOf(sleeper, 5, "sleeping", false, "q1"), crewOf(sleeper, 6, "sleeping", false, "q2"));
  configure(api);
  renderWithApi(<><Sidebar /><SplitView /></>, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    useUi.setState({ openProjects: new Set(api.seed.projects.map(p => p.id)) });
  });
  const side = (id: string) => document.querySelector(`nav button[data-session-id="${id}"] .w2 .wteam`)?.textContent ?? null;
  const pane = (id: string) => document.querySelector(`.gridv [role="group"][data-session-id="${id}"]`);
  // one helper behind both: for every lead the sidebar's line and the pane's line are the same string
  for (const [id, line] of [["s-run", "3 worker · 2 cần bạn"], ["lead-q", "2 worker"]] as const) {
    expect(side(id), `sidebar ${id}`).toBe(line);
    expect(teamLine(pane(id)), `pane ${id}`).toBe(line);
  }
  expect(pane("lead-q")).toHaveClass("quiet");
  // worker panes and ordinary panes have none
  for (const id of ["w1", "q1", "s-wait", "s-a1"]) {
    expect(pane(id), id).not.toBeNull();
    expect(teamLine(pane(id)), id).toBeNull();
  }
});

// S-SV-1, S-TEAM-14
test("split_pane_layout_guard", () => {
  const css = gridCss.replace(/\/\*[\s\S]*?\*\//g, "");
  // the new line: one 16 px line under the state that ellipsizes instead of wrapping, so the head stays a column of three lines
  const line = declarations(css, "gp-team");
  expect(line).toMatch(/line-height:\s*16px/);
  for (const declaration of [/min-width:\s*0\b/, /overflow-x:\s*clip/, /text-overflow:\s*ellipsis/, /white-space:\s*nowrap/]) expect(line).toMatch(declaration);
  expect(line).not.toMatch(/(?:^|[;\s])overflow:\s*hidden/);
  expect(css).toMatch(/\.gp-head\s*\{[^}]*display:\s*grid/);
  expect(line).toMatch(/grid-column:\s*1\s*\/\s*-1/);
  // what spec.test.tsx measures on the same sheet (S-SV-1) must not move: every row is as tall as the tallest pane of the
  // grid, a pane is 88 px high at least, its chip one 16 px line, its text clamps at three lines and a command at two, its
  // reply box sits at the foot
  expect(css).toMatch(/\.gridv\s*\{[^}]*grid-auto-rows:\s*1fr;/);
  expect(css).toMatch(/\.gp\s*\{[^}]*min-height:\s*88px;/);
  expect(css).toMatch(/\.gp-chip\s*\{[^}]*line-height:\s*16px;\s*white-space:\s*nowrap;/);
  expect(css).toMatch(/\.gp-text\s*\{[^}]*-webkit-line-clamp:\s*3\b/);
  expect(css).toMatch(/\.gp-cmd > span\s*\{[^}]*-webkit-line-clamp:\s*2\b/);
  expect(css.match(/\.gp-need\s*\{([^}]*)\}/)?.[1]).not.toMatch(/flex:\s*1|max-height/);
  expect(css).toMatch(/\.gp-act\s*\{[^}]*margin-top:\s*auto;/);
});
