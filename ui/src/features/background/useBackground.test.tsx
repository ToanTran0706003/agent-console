import { act, render, renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { BackgroundSettings } from "../../bindings/BackgroundSettings";
import { ApiProvider } from "../../ipc/context";
import { FakeApi } from "../../ipc/fake";
import { useSettings } from "../../state/settings";
import { BackgroundLayer } from "./BackgroundLayer";
import { fit } from "./fit";
import { useBackground } from "./useBackground";

const variables = ["image", "size", "position", "repeat", "dim", "panel-less"];
const html = document.documentElement;
let api: FakeApi;

function deferred() {
  let resolve!: () => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<void>((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

function update(patch: Partial<BackgroundSettings>) {
  const settings = useSettings.getState().settings!;
  act(() => useSettings.getState().set({ ...settings, background: { ...settings.background, ...patch } }));
}

function wrapper({ children }: { children: ReactNode }) {
  return <ApiProvider api={api}>{children}</ApiProvider>;
}

function expectOff() {
  expect(html).not.toHaveAttribute("data-bg");
  expect(html).not.toHaveAttribute("data-bg-blur");
  for (const name of variables) expect(html.style.getPropertyValue(`--bg-${name}`)).toBe("");
}

beforeEach(async () => {
  api = new FakeApi();
  useSettings.getState().set(await api.settingsGet());
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  useSettings.getState().reset();
});

// S-BG-4
test.each([
  ["cover", "cover", "center", "no-repeat"],
  ["contain", "contain", "center", "no-repeat"],
  ["tile", "auto", "top left", "repeat"],
  ["center", "auto", "center", "no-repeat"],
] as const)("maps %s to the specified CSS tuple", (value, size, position, repeat) => {
  expect(fit(value)).toEqual({ size, position, repeat });
});

// S-BG-4
test("applies every variable and attribute only after decode; preference changes reuse that decode", async () => {
  update({ file: "bg-one.png", fit: "tile", dim: 23, blur: true });
  const url = vi.spyOn(api, "backgroundUrl").mockReturnValue("https://image.test/one.png");
  const pending = deferred();
  const loader = vi.fn(() => pending.promise);
  const { result } = renderHook(() => useBackground(loader), { wrapper });
  expect(loader).toHaveBeenCalledExactlyOnceWith("https://image.test/one.png");
  expect(url).toHaveBeenCalledExactlyOnceWith("bg-one.png");
  expectOff();
  update({ dim: 64 });
  expectOff();
  await act(async () => pending.resolve());
  expect(result.current.error).toBeNull();
  expect(html).toHaveAttribute("data-bg", "on");
  expect(html).toHaveAttribute("data-bg-blur", "on");
  expect(html.style.getPropertyValue("--bg-image")).toBe('url("https://image.test/one.png")');
  expect(html.style.getPropertyValue("--bg-size")).toBe("auto");
  expect(html.style.getPropertyValue("--bg-position")).toBe("top left");
  expect(html.style.getPropertyValue("--bg-repeat")).toBe("repeat");
  expect(html.style.getPropertyValue("--bg-dim")).toBe("64%");
  update({ fit: "contain", dim: 0, blur: false });
  expect(html.style.getPropertyValue("--bg-size")).toBe("contain");
  expect(html.style.getPropertyValue("--bg-dim")).toBe("0%");
  expect(html).not.toHaveAttribute("data-bg-blur");
  expect(loader).toHaveBeenCalledTimes(1);
  expect(html.style.getPropertyValue("--bg-panel-less")).toBe("0%");
  update({ panel_transparency: 30 });
  expect(html.style.getPropertyValue("--bg-panel-less")).toBe("30%");
});

// S-BG-4
test("a rejected replacement leaves everything off and exposes its decode error", async () => {
  update({ file: "bg-one.png", blur: true });
  const pending = deferred();
  const loader = vi.fn().mockResolvedValueOnce(undefined).mockReturnValueOnce(pending.promise);
  const { result } = renderHook(() => useBackground(loader), { wrapper });
  await act(async () => {});
  expect(html).toHaveAttribute("data-bg", "on");
  update({ file: "bg-broken.png" });
  expectOff();
  const error = new Error("Cannot decode image");
  await act(async () => pending.reject(error));
  expectOff();
  expect(result.current.error).toBe(error);
  update({ file: "" });
  expect(result.current.error).toBeNull();
});

// S-BG-4
test.each([null, undefined, "decode failed"])("a loader rejecting %s still leaves the wallpaper off", async error => {
  update({ file: "bg-broken.png" });
  const loader = vi.fn().mockRejectedValue(error);
  const { result } = renderHook(() => useBackground(loader), { wrapper });
  await act(async () => {});
  expectOff();
  expect(result.current.error).toBe(error);
});

// S-BG-4
test("clearing and unmounting remove all owned properties while preserving unrelated ones", async () => {
  update({ file: "bg-one.png", blur: true });
  html.style.setProperty("--unrelated", "keep");
  const loader = vi.fn().mockResolvedValue(undefined);
  const { unmount } = renderHook(() => useBackground(loader), { wrapper });
  await act(async () => {});
  update({ file: "" });
  expectOff();
  expect(html.style.getPropertyValue("--unrelated")).toBe("keep");
  update({ file: "bg-two.png", blur: true });
  await act(async () => {});
  expect(html).toHaveAttribute("data-bg", "on");
  unmount();
  expectOff();
  html.style.removeProperty("--unrelated");
});

// S-BG-4
test.each(["resolve", "reject"] as const)("ignores a stale decode that later %ss", async outcome => {
  update({ file: "bg-old.png" });
  vi.spyOn(api, "backgroundUrl").mockImplementation(file => `https://image.test/${file}`);
  const old = deferred();
  const current = deferred();
  const loader = vi.fn().mockReturnValueOnce(old.promise).mockReturnValueOnce(current.promise);
  const { result } = renderHook(() => useBackground(loader), { wrapper });
  update({ file: "bg-new.png" });
  await act(async () => current.resolve());
  await act(async () => outcome === "resolve" ? old.resolve() : old.reject(new Error("stale")));
  expect(html.style.getPropertyValue("--bg-image")).toBe('url("https://image.test/bg-new.png")');
  expect(result.current.error).toBeNull();
});

// S-BG-4
test("a pending decode cannot restore a cleared or unmounted wallpaper", async () => {
  update({ file: "bg-old.png" });
  const pending = deferred();
  const loader = vi.fn(() => pending.promise);
  const { unmount } = renderHook(() => useBackground(loader), { wrapper });
  update({ file: "" });
  unmount();
  await act(async () => pending.resolve());
  expectOff();
});

// S-BG-4
test("quotes and escapes URL characters without allowing a second CSS value", async () => {
  update({ file: "bg-one.png" });
  vi.spyOn(api, "backgroundUrl").mockReturnValue('https://image.test/a"\\\n\r\f.png');
  const loader = vi.fn().mockResolvedValue(undefined);
  renderHook(() => useBackground(loader), { wrapper });
  await act(async () => {});
  expect(html.style.getPropertyValue("--bg-image")).toBe('url("https://image.test/a\\"\\\\\\a \\d \\c .png")');
});

// S-BG-4
test("a still adds no event subscriptions, media queries, frames, timers or canvas", async () => {
  update({ file: "bg-one.png" });
  const loader = vi.fn().mockResolvedValue(undefined);
  // Mount React before spying so its own delegated DOM listeners are excluded.
  render(<div />, { wrapper });
  const on = vi.spyOn(api, "on");
  const documentListener = vi.spyOn(document, "addEventListener");
  const windowListener = vi.spyOn(window, "addEventListener");
  const media = vi.spyOn(window, "matchMedia");
  const frame = vi.spyOn(window, "requestAnimationFrame");
  const interval = vi.spyOn(window, "setInterval");
  const timeout = vi.spyOn(window, "setTimeout");
  const canvas = vi.spyOn(HTMLCanvasElement.prototype, "getContext");
  renderHook(() => useBackground(loader), { wrapper });
  await act(async () => {});
  expect(html).toHaveAttribute("data-bg", "on");
  for (const spy of [on, documentListener, windowListener, media, frame, interval, timeout, canvas]) expect(spy).not.toHaveBeenCalled();
});

// S-BG-4
test("BackgroundLayer uses the default Image loader and waits for its single decode", async () => {
  update({ file: "bg-one.png" });
  const pending = deferred();
  const decode = vi.fn(() => pending.promise);
  const image = { src: "", decode };
  const ImageMock = vi.fn(function () { return image; });
  vi.stubGlobal("Image", ImageMock);
  const url = vi.spyOn(api, "backgroundUrl").mockReturnValue("https://image.test/one.png");
  render(<BackgroundLayer />, { wrapper });
  expectOff();
  expect(ImageMock).toHaveBeenCalledTimes(1);
  expect(image.src).toBe(url.mock.results[0]!.value);
  expect(decode).toHaveBeenCalledTimes(1);
  await act(async () => pending.resolve());
  expect(html).toHaveAttribute("data-bg", "on");
});
