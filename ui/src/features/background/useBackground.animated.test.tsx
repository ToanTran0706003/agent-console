import { act, renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { BackgroundSettings } from "../../bindings/BackgroundSettings";
import { ApiProvider } from "../../ipc/context";
import { FakeApi } from "../../ipc/fake";
import { useSettings } from "../../state/settings";
import { dropFirstFrame, firstFrame } from "./firstFrame";
import { useBackground } from "./useBackground";

vi.mock("./firstFrame", () => ({ firstFrame: vi.fn(), dropFirstFrame: vi.fn() }));
let api: FakeApi;
let reduced: boolean;
let hidden: boolean;
let active: boolean;
let media: EventTarget;
const html = document.documentElement;
const loader = vi.fn(async () => {});
function update(patch: Partial<BackgroundSettings>) {
  const settings = useSettings.getState().settings!;
  act(() => useSettings.getState().set({ ...settings, background: { ...settings.background, ...patch } }));
}
function wrapper({ children }: { children: ReactNode }) { return <ApiProvider api={api}>{children}</ApiProvider>; }
function playing() {
  expect(html).toHaveAttribute("data-bg-animated", "on");
  expect(html.style.getPropertyValue("--bg-image")).toBe('url("https://image.test/animation.gif")');
}
function still() {
  expect(html).not.toHaveAttribute("data-bg-animated");
  expect(html.style.getPropertyValue("--bg-image")).toBe('url("blob:still")');
}
beforeEach(async () => {
  api = new FakeApi();
  useSettings.getState().set(await api.settingsGet());
  vi.spyOn(api, "backgroundUrl").mockReturnValue("https://image.test/animation.gif");
  reduced = false; hidden = false; active = true;
  media = new EventTarget();
  vi.stubGlobal("matchMedia", vi.fn(() => media));
  Object.defineProperty(media, "matches", { configurable: true, get: () => reduced });
  vi.spyOn(document, "hidden", "get").mockImplementation(() => hidden);
  vi.spyOn(document, "hasFocus").mockImplementation(() => active);
  vi.mocked(firstFrame).mockReset().mockResolvedValue("blob:still");
  vi.mocked(dropFirstFrame).mockClear();
  loader.mockClear();
  update({ file: "animation.gif", animated: true, blur: true });
});
afterEach(() => { vi.restoreAllMocks(); vi.unstubAllGlobals(); useSettings.getState().reset(); });

// S-BG-6
test("plays, pauses for every live signal and resumes without decoding again", async () => {
  renderHook(() => useBackground(loader), { wrapper });
  await act(async () => {});
  playing();
  expect(html).not.toHaveAttribute("data-bg-blur");
  act(() => api.emit("window-visible", false)); still();
  act(() => api.emit("window-visible", true)); playing();
  act(() => { hidden = true; document.dispatchEvent(new Event("visibilitychange")); }); still();
  act(() => { hidden = false; document.dispatchEvent(new Event("visibilitychange")); }); playing();
  act(() => { reduced = true; media.dispatchEvent(new Event("change")); }); still();
  act(() => { reduced = false; media.dispatchEvent(new Event("change")); }); playing();
  act(() => window.dispatchEvent(new Event("blur"))); still();
  update({ pause_inactive: false }); playing();
  update({ pause_inactive: true }); still();
  act(() => window.dispatchEvent(new Event("focus"))); playing();
  update({ paused: true }); still();
  update({ paused: false }); playing();
  expect(firstFrame).toHaveBeenCalledTimes(1);
  expect(loader).toHaveBeenCalledTimes(1);
});

// S-BG-6
test.each(["reduced", "hidden", "inactive", "paused"])("starts with %s and never writes the moving URL while the still is pending", async reason => {
  reduced = reason === "reduced"; hidden = reason === "hidden"; active = reason !== "inactive";
  update({ paused: reason === "paused" });
  let resolve!: (url: string | null) => void;
  vi.mocked(firstFrame).mockReturnValue(new Promise(done => { resolve = done; }));
  const write = vi.spyOn(html.style, "setProperty");
  renderHook(() => useBackground(loader), { wrapper });
  await act(async () => {});
  expect(html).not.toHaveAttribute("data-bg");
  expect(write.mock.calls.some(([name, value]) => name === "--bg-image" && value?.includes("https:"))).toBe(false);
  await act(async () => resolve("blob:still")); still();
});

// S-BG-6
test("a failed still stays hidden when paused and can resume", async () => {
  vi.mocked(firstFrame).mockResolvedValue(null);
  update({ paused: true });
  renderHook(() => useBackground(loader), { wrapper });
  await act(async () => {});
  expect(html).not.toHaveAttribute("data-bg");
  update({ paused: false }); playing();
});

// S-BG-6
test.each(["static", "clear", "unmount"])("removes every listener and cached still on %s", async change => {
  const off = vi.fn();
  vi.spyOn(api, "on").mockReturnValue(off);
  const removeMedia = vi.spyOn(media, "removeEventListener");
  const removeDocument = vi.spyOn(document, "removeEventListener");
  const removeWindow = vi.spyOn(window, "removeEventListener");
  const { unmount } = renderHook(() => useBackground(loader), { wrapper });
  await act(async () => {});
  if (change === "unmount") unmount();
  else update(change === "static" ? { animated: false } : { file: "" });
  expect(off).toHaveBeenCalledTimes(1);
  expect(removeMedia).toHaveBeenCalledWith("change", expect.any(Function));
  expect(removeDocument).toHaveBeenCalledWith("visibilitychange", expect.any(Function));
  for (const event of ["focus", "blur"]) expect(removeWindow).toHaveBeenCalledWith(event, expect.any(Function));
  expect(dropFirstFrame).toHaveBeenCalled();
  expect(html).not.toHaveAttribute("data-bg-animated");
});

// S-BG-6
test("ignores an old still after replacement or removal", async () => {
  let finish!: (url: string | null) => void;
  vi.mocked(firstFrame).mockReturnValueOnce(new Promise(done => { finish = done; }));
  update({ paused: true });
  renderHook(() => useBackground(loader), { wrapper });
  update({ file: "new.gif" });
  await act(async () => {}); still();
  await act(async () => finish("blob:old")); still();
  update({ file: "" });
  expect(html).not.toHaveAttribute("data-bg");
});
