import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { expect, test } from "vitest";
import App from "../../app/App";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { shareWorkspace } from "../../test/factories";
import { renderWithApi } from "../../test/render";

async function ready(configure?: (api: FakeApi) => void) {
  const api = new FakeApi();
  shareWorkspace(api, api.sessions.map(session => session.id)); // one strip for every tab of these tests
  configure?.(api);
  const result = renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  return { ...result, api };
}
/** Opens the sessions as clicks do: each one answered by the core before the next. */
const open = async (...ids: string[]) => {
  for (const id of ids) await act(async () => { useUi.getState().openSession(id); await new Promise(resolve => setTimeout(resolve, 0)); });
};
const current = () => useUi.getState().currentSessionId;
const next = (target: Element | Window = window) => fireEvent.keyDown(target, { key: "}", code: "BracketRight", ctrlKey: true, shiftKey: true });
const previous = (target: Element | Window = window) => fireEvent.keyDown(target, { key: "{", code: "BracketLeft", ctrlKey: true, shiftKey: true });

// S-GL-4, S-SH-4: Ctrl Shift ] and [ go through the strip, in its order, and wrap
test("ctrl_shift_brackets_cycle_tabs_in_strip_order_and_wrap", async () => {
  await ready();
  await open("s-a1", "s-run", "s-perm");
  next();
  expect(current()).toBe("s-a1");
  next();
  expect(current()).toBe("s-run");
  previous();
  expect(current()).toBe("s-a1");
  previous();
  expect(current()).toBe("s-perm");
  // opened by a key, a tab is also the most recent one
  expect(useTabs.getState().recent[0]).toBe("s-perm");
});

// S-GL-4, S-SH-4: Ctrl Tab goes by use: the previous recent tab, and Ctrl Shift Tab to the other end of that list
test("ctrl_tab_goes_to_the_previous_recent_tab_outside_a_terminal", async () => {
  await ready();
  await open("s-a1", "s-run", "s-perm");
  fireEvent.keyDown(window, { key: "Tab", ctrlKey: true });
  expect(current()).toBe("s-run");
  fireEvent.keyDown(window, { key: "Tab", ctrlKey: true });
  expect(current()).toBe("s-perm");
  fireEvent.keyDown(window, { key: "Tab", ctrlKey: true, shiftKey: true });
  expect(current()).toBe("s-a1");
});

// S-GL-6: inside a terminal Ctrl Tab is still the way out; the bracket chords still switch tabs from there
test("ctrl_tab_still_leaves_a_terminal", async () => {
  const { api, container } = await ready();
  await open("s-a1");
  const session = api.sessions.find(item => item.id === "s-wait")!;
  Object.assign(session, { mode: "terminal", host_id: "wsl:Ubuntu", team: null });
  act(() => useSessions.getState().upsert({ ...session }));
  await open("s-wait");
  const terminal = await waitFor(() => {
    const element = container.querySelector(".term-host");
    expect(element).not.toBeNull();
    return element!;
  });
  fireEvent.keyDown(terminal, { key: "Tab", ctrlKey: true });
  fireEvent.keyDown(terminal, { key: "Tab", ctrlKey: true, shiftKey: true });
  expect(current()).toBe("s-wait");
  expect(useTabs.getState().tabs).toEqual(["s-a1", "s-wait"]);
  next(terminal);
  expect(current()).toBe("s-a1");
});

// S-GL-4: the numbered and the Ctrl Shift arrow keys are the sidebar's, and stay so
test("alt_digits_and_ctrl_shift_arrows_keep_sidebar_order", async () => {
  await ready();
  await open("s-perm", "s-run");
  const first = document.querySelector<HTMLElement>("nav.sidebar button[data-session-id]")!.dataset.sessionId!;
  expect(first).not.toBe("s-perm");
  fireEvent.keyDown(window, { key: "1", code: "Digit1", altKey: true });
  expect(current()).toBe(first);
  // the session it opened is a tab now, at the end, once the core has answered
  await waitFor(() => expect(useTabs.getState().tabs).toEqual(["s-perm", "s-run", first]));
});

// S-GL-4: Ctrl W is the shell's delete-word: the app never takes it
test("ctrl_w_is_never_taken", async () => {
  await ready();
  await open("s-a1", "s-run");
  const composer = await screen.findByRole("textbox", { name: /nhắn|message/i });
  const event = new KeyboardEvent("keydown", { key: "w", ctrlKey: true, bubbles: true, cancelable: true });
  composer.dispatchEvent(event);
  expect(event.defaultPrevented).toBe(false);
  expect(useTabs.getState().tabs).toEqual(["s-a1", "s-run"]);
  expect(current()).toBe("s-run");
});

// S-GL-4, S-UX-8: the tab keys are rows of Settings › Phím tắt, and a rebinding is followed at once
test("settings_lists_the_tab_rows_and_a_rebinding_is_followed", async () => {
  await ready(api => {
    api.seed.settings.shortcuts = { bindings: { "tab-cycle": ["Ctrl+Alt+J", "Ctrl+Alt+K"], "close-tab": ["Ctrl+Alt+W"] }, terminal_policy: "app_first" };
  });
  await open("s-a1", "s-sleep");
  // the default chord is gone, the new one runs
  next();
  expect(current()).toBe("s-sleep");
  fireEvent.keyDown(window, { key: "j", code: "KeyJ", ctrlKey: true, altKey: true });
  expect(current()).toBe("s-a1");
  fireEvent.keyDown(window, { key: "k", code: "KeyK", ctrlKey: true, altKey: true });
  expect(current()).toBe("s-sleep");
  // the close action of the same table: an asleep session has nothing to end, so its tab just goes
  fireEvent.keyDown(window, { key: "w", code: "KeyW", ctrlKey: true, altKey: true });
  await waitFor(() => expect(useTabs.getState().tabs).toEqual(["s-a1"]));
  // and the rows are in the table
  act(() => useUi.getState().openSettings("shortcuts"));
  for (const label of ["Chuyển tab", "Về tab vừa dùng", "Đóng tab"]) expect(await screen.findByText(label)).toBeInTheDocument();
});
