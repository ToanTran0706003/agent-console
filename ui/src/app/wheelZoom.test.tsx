import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import type { ReactNode } from "react";
import { expect, test } from "vitest";
import { ImageView } from "../features/files/ImageView";
import { FakeApi } from "../ipc/fake";
import { useSessions } from "../state/sessions";
import { useSettings } from "../state/settings";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";
import { useFlash } from "../ui/flash";
import App from "./App";

async function ready(configure?: (api: FakeApi) => void, extra: ReactNode = null) {
  const api = new FakeApi();
  configure?.(api);
  const result = renderWithApi(<><App />{extra}</>, api);
  await screen.findByRole("navigation");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  act(() => useUi.getState().openSession("s-wait"));
  const target = await screen.findByRole("textbox", { name: /nhắn|message/i });
  api.calls.length = 0;
  return { ...result, api, target };
}
const saves = (api: FakeApi) => api.calls.filter(call => call.name === "settingsSet");
const wheel = (target: Element, deltaY: number, init: WheelEventInit = {}) => {
  const event = new WheelEvent("wheel", { bubbles: true, cancelable: true, ctrlKey: true, deltaY, ...init });
  fireEvent(target, event);
  return event;
};
const scale = () => useSettings.getState().settings?.ui_scale;

// S-SE-1: wheel and keys share the serialized interface-scale saves.
test("ctrl_wheel_steps_the_interface_scale", async () => {
  const { api, target } = await ready();
  expect(wheel(target, -100).defaultPrevented).toBe(true);
  await waitFor(() => expect(scale()).toBe(110));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "setZoom", args: [1.1] }));
  wheel(target, 100);
  wheel(target, 100);
  await waitFor(() => expect(scale()).toBe(90));
  expect(saves(api).map(call => call.args)).toEqual([[{ ui_scale: 110 }], [{ ui_scale: 100 }], [{ ui_scale: 90 }]]);
  expect(wheel(target, -100, { ctrlKey: false }).defaultPrevented).toBe(false);
  await act(async () => {});
  expect(saves(api)).toHaveLength(3);
});

// S-SE-1: touchpad deltas accumulate, expire after idle, and line-mode wheels use one line per step.
test("small_deltas_add_up_to_one_step", async () => {
  const { api, target } = await ready();
  for (let i = 0; i < 3; i++) expect(wheel(target, -25).defaultPrevented).toBe(true);
  expect(saves(api)).toHaveLength(0);
  wheel(target, -25);
  await waitFor(() => expect(scale()).toBe(110));
  expect(saves(api)).toHaveLength(1);
  wheel(target, -75);
  await act(async () => { await new Promise(resolve => setTimeout(resolve, 320)); });
  wheel(target, -25);
  await act(async () => {});
  expect(saves(api)).toHaveLength(1);
  wheel(target, -75);
  await waitFor(() => expect(scale()).toBe(125));
});

// S-SE-1
test("line_mode_and_large_pixel_deltas_keep_each_scale_step", async () => {
  const { api, target } = await ready();
  wheel(target, -1, { deltaMode: 1 });
  await waitFor(() => expect(scale()).toBe(110));
  wheel(target, 200);
  await waitFor(() => expect(scale()).toBe(90));
  expect(saves(api)).toHaveLength(3);
});

// S-SE-1, S-UB-12: prove the ordinary tmux wheel works before checking Ctrl interception.
test("ctrl_wheel_over_the_terminal_scales_and_does_not_scroll", async () => {
  const { api, container } = await ready();
  const session = api.sessions.find(session => session.id === "s-wait")!;
  Object.assign(session, { mode: "terminal", host_id: "wsl:Ubuntu", team: null });
  act(() => useSessions.getState().upsert({ ...session }));
  const terminal = await waitFor(() => {
    const element = container.querySelector(".term-host");
    expect(element).not.toBeNull();
    return element!;
  });
  wheel(terminal, 100, { ctrlKey: false });
  await waitFor(() => expect(api.calls.some(call => call.name === "sessionScroll")).toBe(true));
  api.calls.length = 0;
  expect(wheel(terminal, -100).defaultPrevented).toBe(true);
  await waitFor(() => expect(scale()).toBe(110));
  await act(async () => { await new Promise(resolve => requestAnimationFrame(resolve)); });
  expect(api.calls.filter(call => call.name === "sessionScroll")).toHaveLength(0);
});

// S-SE-1, S-DT-9: exercise the real image stage and its existing zoom handler.
test("image_viewer_keeps_its_own_ctrl_wheel_zoom", async () => {
  const image = <ImageView name="probe.png" label="Zoom probe" mime="image/png" data="" size={1} language="vi" failed={<p>broken</p>} url="blob:probe" />;
  const { api } = await ready(undefined, image);
  const stage = screen.getByRole("region", { name: "Zoom probe" });
  expect(stage).toHaveAttribute("data-wheel-zoom");
  expect(wheel(stage.querySelector("img")!, -100).defaultPrevented).toBe(true);
  expect(within(screen.getByRole("group", { name: "Điều khiển ảnh" })).getByRole("status")).toHaveTextContent("110%");
  await act(async () => {});
  expect(saves(api)).toHaveLength(0);
  expect(scale()).toBe(100);
});

// S-SE-1: one translated toast across wheel, keys and Reset, with no Reset at 100.
test.each(["vi", "en"] as const)("scale_change_shows_level_and_reset_%s", async language => {
  const { api, target } = await ready(api => { api.seed.settings.language = language; });
  wheel(target, -100);
  await screen.findByText(language === "vi" ? "Tỉ lệ giao diện 110%" : "Interface scale 110%");
  const reset = screen.getByRole("button", { name: language === "vi" ? "Đặt lại" : "Reset" });
  fireEvent.click(reset);
  await waitFor(() => expect(scale()).toBe(100));
  await waitFor(() => expect(useFlash.getState().messages.find(message => message.key === "ui-scale")?.action).toBeUndefined());
  expect(screen.queryByRole("button", { name: language === "vi" ? "Đặt lại" : "Reset" })).not.toBeInTheDocument();
  for (let i = 0; i < 3; i++) fireEvent.keyDown(target, { key: "=", ctrlKey: true });
  await waitFor(() => expect(scale()).toBe(150));
  const messages = useFlash.getState().messages.filter(message => message.key === "ui-scale");
  expect(messages).toHaveLength(1);
  expect(messages[0]?.text).toBe(language === "vi" ? "Tỉ lệ giao diện 150%" : "Interface scale 150%");
  expect(saves(api)).toHaveLength(5);
});

// S-SE-1: boundaries show the actual level without writing the same setting again.
test.each([{ initial: 150, delta: -100 }, { initial: 80, delta: 100 }])("scale_bounds_$initial", async ({ initial, delta }) => {
  const { api, target } = await ready(api => { api.seed.settings.ui_scale = initial; });
  wheel(target, delta);
  await screen.findByText(`Tỉ lệ giao diện ${initial}%`);
  expect(saves(api)).toHaveLength(0);
  expect(scale()).toBe(initial);
});

// S-SE-1: the existing Appearance hint advertises the new gesture in both languages, as a key chip like the three above it (CEO R1).
test.each(["vi", "en"] as const)("appearance_has_wheel_hint_%s", async language => {
  await ready(api => { api.seed.settings.language = language; });
  act(() => useUi.getState().openSettings("appearance"));
  const item = await screen.findByText(language === "vi" ? /lăn chuột/ : /mouse wheel/);
  expect(item).toHaveClass("settings-hint-item");
  expect(item.textContent).toBe(language === "vi" ? "Ctrl + lăn chuột" : "Ctrl + mouse wheel");
  expect(item.querySelector("kbd.kbd")?.textContent).toBe("Ctrl");
});