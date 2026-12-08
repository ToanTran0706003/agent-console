import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { Profiler } from "react";
import { expect, it, vi } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { shareWorkspace } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { SessionTabs } from "./SessionTabs";

const ids = ["s-a1", "s-a2", "s-a3", "s-run"];
const order = () => screen.getAllByRole("tab").map(tab => tab.dataset.tabSession);

async function strip(pinned: string[] = [], width = 480) {
  const onRender = vi.fn();
  const api = new FakeApi();
  shareWorkspace(api, ids);
  renderWithApi(<Profiler id="tabs" onRender={onRender}><SessionTabs /></Profiler>, api);
  const settle = () => new Promise(resolve => setTimeout(resolve, 0));
  await act(async () => {
    await useSessions.getState().load(api);
    for (const id of ids) {
      useUi.getState().openSession(id);
      await settle();
    }
    for (const id of pinned) useTabs.getState().pin(id, true);
    await settle();
  });
  const list = screen.getByRole("tablist");
  list.getBoundingClientRect = () => new DOMRect(0, 0, width, 36);
  Object.defineProperties(list, { clientWidth: { value: width }, scrollWidth: { value: 480 } });
  const tabs = screen.getAllByRole("tab");
  tabs.forEach((tab, i) => {
    tab.parentElement!.getBoundingClientRect = () => new DOMRect(i * 120 - list.scrollLeft, 5, 118, 26);
  });
  // the moves sent to the core from here on (M28-T07: each action is one call)
  api.calls.length = 0;
  const saves = () => api.calls.filter(call => call.name === "tabsMove").map(call => call.args);
  return { list, tabs, onRender, saves };
}

const down = (tab: HTMLElement, clientX: number) =>
  fireEvent.pointerDown(tab, { pointerId: 1, isPrimary: true, pointerType: "mouse", button: 0, buttons: 1, clientX });
const move = (tab: HTMLElement, clientX: number) =>
  fireEvent.pointerMove(tab, { pointerId: 1, isPrimary: true, pointerType: "mouse", buttons: 1, clientX });
const up = (tab: HTMLElement, clientX: number) =>
  fireEvent.pointerUp(tab, { pointerId: 1, isPrimary: true, pointerType: "mouse", button: 0, clientX });

// S-SH-7
it("dragging_a_tab_moves_it_and_saves_once", async () => {
  const { tabs: [source, next], saves } = await strip();
  const capture = vi.fn();
  Object.defineProperty(source!, "setPointerCapture", { value: capture });
  down(source!, 20);
  move(source!, 330);
  expect(source!.parentElement!.style.transform).not.toBe("");
  expect(next!.parentElement!.style.transform).not.toBe("");
  expect(order()).toEqual(ids);
  expect(saves()).toHaveLength(0);
  up(source!, 330);
  fireEvent.click(source!, { detail: 1 });
  expect(capture).toHaveBeenCalledExactlyOnceWith(1);
  expect(order()).toEqual(["s-a2", "s-a3", "s-a1", "s-run"]);
  expect(useUi.getState().currentSessionId).toBe("s-run");
  expect(source!.parentElement!.style.transform).toBe("");
  await waitFor(() => expect(saves()).toHaveLength(1));
  expect(saves()[0]![1]).toBe(2);
  expect(useTabs.getState().tabs).toEqual(order());
});

// S-SH-7
it("a_drag_stays_inside_its_group", async () => {
  const { tabs: [pinned, , normal], saves } = await strip(ids.slice(0, 2));
  down(pinned!, 20);
  move(pinned!, 340);
  expect(normal!.parentElement!.style.transform).toBe("");
  up(pinned!, 340);
  expect(order()).toEqual(["s-a2", "s-a1", "s-a3", "s-run"]);
  await waitFor(() => expect(saves()).toHaveLength(1));
});

// S-SH-7
it("esc_cancels_a_drag", async () => {
  const { list, tabs: [source, next], saves } = await strip();
  down(source!, 20);
  move(source!, 340);
  expect(next!.parentElement!.style.transform).not.toBe("");
  expect(fireEvent.keyDown(list, { key: "Escape" })).toBe(false);
  expect(source!.parentElement!.style.transform).toBe("");
  expect(next!.parentElement!.style.transform).toBe("");
  up(source!, 340);
  fireEvent.click(source!, { detail: 1 });
  await act(async () => {});
  expect(order()).toEqual(ids);
  expect(useUi.getState().currentSessionId).toBe("s-run");
  expect(saves()).toHaveLength(0);
});

// S-SH-7
it("a_click_below_the_threshold_is_a_click", async () => {
  const { tabs: [first, second] } = await strip();
  down(first!, 20);
  move(first!, 23);
  expect(first!.parentElement!.style.transform).toBe("");
  up(first!, 23);
  fireEvent.click(first!, { detail: 1 });
  expect(useUi.getState().currentSessionId).toBe("s-a1");
  down(second!, 130);
  move(second!, 134);
  expect(second!.parentElement!.style.transform).not.toBe("");
  up(second!, 134);
  fireEvent.click(second!, { detail: 1 });
  expect(useUi.getState().currentSessionId).toBe("s-a1");
});

// S-SH-7
it("a_drag_renders_no_tab_per_pointer_move", async () => {
  const { tabs: [source], onRender } = await strip();
  down(source!, 20);
  onRender.mockClear();
  for (const x of [30, 130, 200, 240, 260, 330]) move(source!, x);
  expect(source!.parentElement!.style.transform).not.toBe("");
  expect(onRender).not.toHaveBeenCalled();
  up(source!, 330);
});

// S-SH-7
it("a_drag_scrolls_at_the_strip_edge_without_more_pointer_events", async () => {
  const { list, tabs: [source] } = await strip([], 240);
  down(source!, 20);
  move(source!, 237);
  await waitFor(() => expect(list.scrollLeft).toBeGreaterThan(12));
  fireEvent.pointerCancel(source!, { pointerId: 1, isPrimary: true });
  expect(order()).toEqual(ids);
});

// S-SH-7: a session elsewhere can disappear while this pointer is captured.
it("a_drag_cleans_up_when_its_tab_disappears", async () => {
  const { list, tabs: [source, next], saves } = await strip();
  down(source!, 20);
  move(source!, 330);
  expect(next!.parentElement!.style.transform).not.toBe("");
  act(() => useTabs.getState().remove(ids[0]!));
  expect(list).not.toHaveAttribute("data-reordering");
  expect(next!.parentElement!.style.transform).toBe("");
  expect(order()).toEqual(ids.slice(1));
  expect(saves()).toHaveLength(0);
});

// S-SH-7 (M28-T08): a file tab is dragged like a session tab, inside its workspace, and the core gets its tab id
it("a_file_tab_is_dragged_like_a_session_tab", async () => {
  const { list, saves } = await strip();
  await act(async () => {
    useUi.getState().openViewer({ kind: "file", sessionId: "s-run", path: "README.md" });
    await new Promise(resolve => setTimeout(resolve, 0));
  });
  const tabs = screen.getAllByRole("tab");
  tabs.forEach((tab, i) => {
    tab.parentElement!.getBoundingClientRect = () => new DOMRect(i * 120 - list.scrollLeft, 5, 118, 26);
  });
  const file = tabs[4]!;
  expect(file).toHaveAttribute("data-tab-kind", "file");
  down(file, 500);
  move(file, 10);
  up(file, 10);
  expect(screen.getAllByRole("tab")[0]).toBe(file);
  await waitFor(() => expect(saves()).toHaveLength(1));
  expect(saves()[0]).toEqual([file.dataset.tabId, 0]);
});
