import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { FakeApi } from "../ipc/fake";
import { useSettings } from "../state/settings";
import { useSessions } from "../state/sessions";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";
import App from "./App";

const next = { key: "ArrowDown", ctrlKey: true, shiftKey: true };
const previous = { ...next, key: "ArrowUp" };
const focusSessions = { key: ")", code: "Digit0", ctrlKey: true, shiftKey: true };
const press = (chord: KeyboardEventInit, target = document.activeElement ?? document.body) => fireEvent.keyDown(target, chord);
const current = () => useUi.getState().currentSessionId;

async function ready(configure?: (api: FakeApi) => void) {
  const api = new FakeApi();
  api.seed.settings.appearance.show_pinned_in_groups = true;
  configure?.(api);
  const result = renderWithApi(<App />, api);
  const nav = await screen.findByRole("navigation");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  act(() => useUi.setState({ openProjects: new Set(api.seed.projects.map(project => project.id)) }));
  const cards = Array.from(nav.querySelectorAll<HTMLButtonElement>("[data-session-id]"));
  const ids = [...new Set(cards.map(card => card.dataset.sessionId!))];
  const card = (id: string) => cards.find(card => card.dataset.sessionId === id)!;
  return { ...result, nav, ids, cards, card };
}

// S-GL-4
test("cycles in sidebar order from the composer, wraps both ways, and falls back from an absent session", async () => {
  const { ids } = await ready();
  expect(current()).toBeNull();
  press(next);
  expect(current()).toBe(ids[0]);
  press(previous);
  expect(current()).toBe(ids.at(-1));
  press(next);
  expect(current()).toBe(ids[0]);

  act(() => useUi.getState().openSession("s-wait"));
  const composer = await screen.findByRole("textbox", { name: /nhắn/i });
  composer.focus();
  press(next);
  expect(current()).toBe("s-stalled");
  expect(screen.getByRole("textbox", { name: /nhắn/i })).toHaveFocus();
  press(previous);
  expect(current()).toBe("s-wait");

  act(() => useUi.setState({ currentSessionId: "absent" }));
  press(previous);
  expect(current()).toBe(ids.at(-1));
});

// S-GL-4
test("suppresses session shortcuts in Settings and while the palette is open", async () => {
  const { ids } = await ready();
  press(next);
  expect(current()).toBe(ids[0]);
  act(() => useUi.getState().openSettings("shortcuts"));
  press(next);
  expect(current()).toBe(ids[0]);

  act(() => useUi.getState().closeSettings());
  press({ key: "k", ctrlKey: true });
  const palette = await screen.findByRole("dialog");
  press(next, within(palette).getByRole("combobox"));
  expect(current()).toBe(ids[0]);
});

// S-GL-4 (M28-T09: Ctrl 1–9, the workspace of the n-th session; Alt 1–9 became the tabs')
test("opens the numbered distinct session with Ctrl on the top row or the keypad and ignores missing slots", async () => {
  // eight distinct sessions, so that slot 9 stays a missing one
  const { ids, cards } = await ready(api => void api.sessions.splice(api.sessions.findIndex(s => s.id === "s-stalled"), 1));
  expect(cards.length).toBeGreaterThan(ids.length);
  press({ key: "2", code: "Digit2", ctrlKey: true });
  expect(current()).toBe(ids[1]);
  press({ key: "3", code: "Numpad3", ctrlKey: true });
  expect(current()).toBe(ids[2]);
  act(() => useUi.setState({ currentSessionId: null }));
  press({ key: "é", code: "Digit2", ctrlKey: true });
  expect(current()).toBe(ids[1]);
  press({ key: "9", code: "Digit9", ctrlKey: true });
  expect(current()).toBe(ids[1]);
});

// S-GL-4
test("keeps focus in the composer when opening a numbered session", async () => {
  const { ids } = await ready();
  act(() => useUi.getState().openSession("s-start"));
  const composer = await screen.findByRole("textbox", { name: /nhắn/i });
  composer.focus();

  const slot = ids.indexOf("s-wait") + 1;
  press({ key: String(slot), code: `Digit${slot}`, ctrlKey: true });
  expect(current()).toBe("s-wait");
  expect(screen.getByRole("textbox", { name: /nhắn/i })).toHaveFocus();
});

// S-GL-4
test("keeps focus on the sidebar card when cycling sessions from it", async () => {
  const { card } = await ready();
  act(() => useUi.getState().openSession("s-wait"));
  const sidebarCard = card("s-wait");
  sidebarCard.focus();

  press(next);
  expect(current()).toBe("s-stalled");
  expect(sidebarCard).toHaveFocus();
});

// S-GL-4
test("focuses and scrolls the open card with physical Ctrl Shift 0 and keeps Ctrl 0 for zoom", async () => {
  const { api, card, nav, ids } = await ready(api => { api.seed.settings.ui_scale = 125; });
  press(focusSessions);
  expect(card(ids[0]!)).toHaveFocus();
  act(() => useUi.getState().openSession("s-wait"));
  const openCard = card("s-wait");
  const scroll = vi.fn();
  openCard.scrollIntoView = scroll;
  press(focusSessions);
  expect(openCard).toHaveFocus();
  expect(scroll).toHaveBeenCalledWith({ block: "nearest" });
  expect(useSettings.getState().settings?.ui_scale).toBe(125);

  openCard.blur();
  press({ key: "0", code: "Digit0", ctrlKey: true });
  await waitFor(() => expect(useSettings.getState().settings?.ui_scale).toBe(100));
  expect(openCard).not.toHaveFocus();
  expect(scroll).toHaveBeenCalledTimes(1);

  await act(async () => api.settingsSet({ ui_scale: 125 }));
  await waitFor(() => expect(useSettings.getState().settings?.ui_scale).toBe(125));
  press({ key: "0", code: "Numpad0", ctrlKey: true });
  await waitFor(() => expect(useSettings.getState().settings?.ui_scale).toBe(100));

  act(() => useUi.setState({ sidebarCollapsed: true }));
  press(focusSessions);
  expect(nav.querySelector("button.np")).toHaveFocus();
});

// S-GL-4
test("arrows and Home/End move card focus in unique sidebar order and ignore IME events", async () => {
  const { ids, card, cards, user } = await ready();
  const duplicate = cards.find(button => button !== card(button.dataset.sessionId!))!;
  const index = ids.indexOf(duplicate.dataset.sessionId!);
  duplicate.focus();
  press({ key: "ArrowDown", isComposing: true });
  press({ key: "End", keyCode: 229 });
  expect(duplicate).toHaveFocus();
  press({ key: "ArrowDown" });
  expect(card(ids[index + 1]!)).toHaveFocus();
  press({ key: "ArrowUp" });
  expect(card(ids[index]!)).toHaveFocus();
  press({ key: "End" });
  expect(card(ids.at(-1)!)).toHaveFocus();
  press({ key: "Home" });
  expect(card(ids[0]!)).toHaveFocus();
  expect(current()).toBeNull();
  await user.keyboard("{Enter}");
  expect(current()).toBe(ids[0]);
  card(ids[1]!).focus();
  await user.keyboard(" ");
  // S-SB-11: Space on a card selects it (several sessions), Enter opens it
  expect(current()).toBe(ids[0]);
  expect(useUi.getState().selectedSessions.has(ids[1]!)).toBe(true);
});

// S-GL-4
test("F2 edits the focused card and Cancel returns focus to that occurrence", async () => {
  const { api, cards, card, user } = await ready();
  const focused = cards.find(button => button !== card(button.dataset.sessionId!))!;
  focused.focus();
  press({ key: "F2" });
  const dialog = screen.getByRole("dialog", { name: "Sửa chi tiết" });
  const session = api.seed.sessions.find(session => session.id === focused.dataset.sessionId)!;
  expect(within(dialog).getByRole("textbox", { name: "Tên hiển thị" })).toHaveValue(session.title);
  await user.click(within(dialog).getByRole("button", { name: "Huỷ" }));
  expect(focused).toHaveFocus();
});

// S-GL-4
test("F2 dialog returns focus to a visible project tile if the sidebar collapses", async () => {
  const { card, nav, user } = await ready();
  card("s-a1").focus();
  press({ key: "F2" });
  const dialog = screen.getByRole("dialog", { name: "Sửa chi tiết" });

  act(() => useUi.setState({ sidebarNarrow: true }));
  expect(nav.closest(".sidebar-collapsed")).toBeInTheDocument();
  await user.keyboard("{Escape}");

  expect(dialog).not.toBeInTheDocument();
  const projectTile = nav.querySelector("button.np");
  expect(projectTile).toBeVisible();
  expect(projectTile).toHaveFocus();
});

// S-GL-4
test("Delete always confirms even with confirmation disabled, then focuses the next card", async () => {
  const { api, ids, card, user } = await ready(api => { api.seed.settings.general.confirm_delete_worktree = false; });
  const focused = card("s-a1");
  const next = card(ids[ids.indexOf("s-a1") + 1]!);
  expect(next).toBeDefined();
  focused.focus();
  press({ key: "Delete" });
  const dialog = screen.getByRole("dialog", { name: "Xoá phiên" });
  expect(api.calls.filter(call => call.name === "sessionDelete")).toEqual([]);
  await user.click(within(dialog).getByRole("button", { name: "Huỷ" }));
  expect(focused).toHaveFocus();
  press({ key: "Delete" });
  await user.click(within(screen.getByRole("dialog", { name: "Xoá phiên" })).getByRole("button", { name: "Xoá phiên" }));
  await waitFor(() => expect(next).toHaveFocus());
  expect(api.calls.filter(call => call.name === "sessionDelete").map(call => call.args)).toEqual([["s-a1", false]]);
});

// S-GL-4
test("keyboard Delete keeps the dialog open while deletion is pending, then focuses the next card", async () => {
  const { api, ids, card, user } = await ready();
  const focused = card("s-a1");
  const nextCard = card(ids[ids.indexOf("s-a1") + 1]!);
  expect(nextCard).toBeDefined();
  const remove = api.sessionDelete.bind(api);
  let finish!: () => void;
  const pending = new Promise<void>(resolve => { finish = resolve; });
  const deleteSession = vi.spyOn(api, "sessionDelete").mockImplementation(async (...args) => {
    await pending;
    return remove(...args);
  });

  focused.focus();
  press({ key: "Delete" });
  const dialog = screen.getByRole("dialog", { name: "Xoá phiên" });
  const confirm = within(dialog).getByRole("button", { name: "Xoá phiên" });
  const cancel = within(dialog).getByRole("button", { name: "Huỷ" });
  await user.click(confirm);
  expect(deleteSession).toHaveBeenCalledWith("s-a1", false);
  await user.keyboard("{Escape}");
  expect(dialog).toBeInTheDocument();
  expect(confirm).toBeDisabled();
  expect(cancel).toBeDisabled();
  await user.click(cancel);
  expect(dialog).toBeInTheDocument();

  await act(async () => finish());
  expect(dialog).not.toBeInTheDocument();
  expect(focused).not.toBeInTheDocument();
  expect(nextCard).toHaveFocus();
});

// S-GL-4 S-SB-11
test("Delete on a card confirms the multi-selection and Escape returns focus to the card", async () => {
  const { api, card, cards, user } = await ready();
  const ids = ["s-a1", "s-a2"];
  for (const id of ids) {
    card(id).focus();
    await user.keyboard(" ");
  }
  press({ key: "Delete" });
  const dialog = screen.getByRole("dialog", { name: "Xoá 2 phiên" });
  expect(within(dialog).getAllByRole("listitem")).toHaveLength(2);
  expect(api.calls.filter(call => call.name === "sessionDelete")).toEqual([]);
  await user.keyboard("{Escape}");
  expect(dialog).not.toBeInTheDocument();
  const focused = card("s-a2");
  expect(focused).toHaveFocus();

  const next = cards.slice(cards.indexOf(focused) + 1).find(button => !ids.includes(button.dataset.sessionId!));
  expect(next).toBeDefined();
  // The command can finish before the removal events reach the sidebar.
  const remove = api.sessionDelete.bind(api);
  const deleteSession = vi.spyOn(api, "sessionDelete").mockResolvedValue(false);
  press({ key: "Delete" });
  await user.click(within(screen.getByRole("dialog", { name: "Xoá 2 phiên" })).getByRole("button", { name: "Xoá 2 phiên" }));
  await waitFor(() => expect(next).toHaveFocus());
  expect(deleteSession.mock.calls).toEqual([["s-a1", false], ["s-a2", false]]);
  await act(async () => { await Promise.all(ids.map(id => remove(id, false))); });
  expect(next).toHaveFocus();
});

// S-GL-4
test("deleting the last card with the keyboard focuses the filter", async () => {
  const { cards, user } = await ready();
  const focused = cards.at(-1)!;
  focused.focus();
  press({ key: "Delete" });
  const dialog = screen.getByRole("dialog");
  await user.click(within(dialog).getByRole("button", { name: "Xoá phiên" }));
  await waitFor(() => expect(screen.getByRole("searchbox")).toHaveFocus());
});

// S-GL-4
test("card actions ignore inputs, IME, modifiers and open overlays", async () => {
  const { card } = await ready();
  const filter = screen.getByRole("searchbox");
  const focused = card("s-a1");
  for (const key of ["F2", "Delete"]) {
    filter.focus();
    press({ key });
    focused.focus();
    press({ key, isComposing: true });
    press({ key, keyCode: 229 });
    press({ key, shiftKey: true });
    expect(screen.queryByRole("dialog")).toBeNull();
  }
  press({ key: "k", ctrlKey: true });
  const palette = screen.getByRole("dialog");
  focused.focus();
  press({ key: "F2" });
  press({ key: "Delete" });
  expect(screen.getAllByRole("dialog")).toEqual([palette]);
});

// S-GL-4
test("keeps cycle and number slots distinct after rebinding", async () => {
  const { ids } = await ready(api => {
    api.seed.settings.shortcuts.bindings = { "session-cycle": ["Ctrl+F7", "Ctrl+F8"], "session-number": ["Alt+F7", "Alt+F8"] };
  });
  press(next);
  expect(current()).toBeNull();
  press({ key: "F7", ctrlKey: true });
  expect(current()).toBe(ids.at(-1));
  press({ key: "F8", ctrlKey: true });
  expect(current()).toBe(ids[0]);
  press({ key: "F8", altKey: true });
  expect(current()).toBe(ids[1]);
});

// S-GL-4
test("a bound new Claude session opens Create for the current project with an editable agent choice", async () => {
  const { user } = await ready(api => {
    api.seed.settings.default_agent = "codex";
    api.seed.settings.shortcuts.bindings = { "new-claude-session": ["Ctrl+Shift+F8"] };
  });
  act(() => useUi.getState().openSession("s-wait"));
  press({ key: "F8", ctrlKey: true, shiftKey: true });
  const dialog = within(await screen.findByRole("dialog"));
  expect(dialog.getByRole("combobox", { name: "Dự án" })).toHaveValue("b");
  const agent = dialog.getByRole("combobox", { name: "Agent" });
  expect(agent).toHaveValue("claude");
  await user.selectOptions(agent, "codex");
  expect(agent).toHaveValue("codex");
});

// S-GL-4
test("a bound new Claude session keeps Claude after adding a project from Create", async () => {
  const { user } = await ready(api => {
    api.seed.settings.default_agent = "codex";
    api.seed.settings.shortcuts.bindings = { "new-claude-session": ["Ctrl+Shift+F8"] };
    const path = "C:\\code\\fresh";
    api.nextFolder = path;
    api.seed.scans[path] = { kind: "repo", path, name: "fresh", repos: [{ name: "fresh", path, default_branch: "main" }] };
  });
  press({ key: "F8", ctrlKey: true, shiftKey: true });
  const create = within(await screen.findByRole("dialog", { name: "Phiên mới" }));
  expect(create.getByRole("combobox", { name: "Agent" })).toHaveValue("claude");

  await user.click(create.getByRole("button", { name: "Thêm dự án" }));
  const add = within(await screen.findByRole("dialog", { name: "Thêm dự án" }));
  await user.click(add.getByRole("button", { name: /Duyệt thư mục/ }));

  const reopened = within(await screen.findByRole("dialog", { name: "Phiên mới" }));
  const project = within(reopened.getByRole("combobox", { name: "Dự án" }));
  expect(await project.findByRole("option", { name: "fresh", selected: true })).toBeInTheDocument();
  expect(reopened.getByRole("combobox", { name: "Agent" })).toHaveValue("claude");
});
