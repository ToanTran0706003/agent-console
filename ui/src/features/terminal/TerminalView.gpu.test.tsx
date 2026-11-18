import { act, waitFor } from "@testing-library/react";
import { useState } from "react";
import { beforeEach, expect, test, vi, type Mock } from "vitest";
import type { Gpu } from "../../bindings/Gpu";
import type { TerminalSettings } from "../../bindings/TerminalSettings";
import { setLanguage } from "../../i18n";
import { defaultSeed } from "../../ipc/seed";
import { useSettings } from "../../state/settings";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { TerminalView } from "./TerminalView";

// terminal.4: jsdom has no WebGL, so the addon, xterm and the page's WebGL2 probe are all stand-ins here.
type FakeAddon = {
  dispose: Mock<() => void>;
  onContextLoss: Mock<(listener: () => void) => { dispose(): void }>;
  /** the renderer loses its context: runs the listener the component gave `onContextLoss` */
  lose(): void;
};
type FakeTerm = { loadAddon: Mock<(addon: unknown) => void>; dispose: Mock<() => void> };

const x = vi.hoisted(() => ({
  terms: [] as FakeTerm[],
  addons: [] as FakeAddon[],
  /** runs each time the mocked "@xterm/addon-webgl" is evaluated, which is each time the page imports it */
  imported: vi.fn(),
  fit: vi.fn(),
  /** `loadAddon` refuses the WebGL addon, as xterm does when `activate` cannot get a WebGL2 context */
  failLoad: false,
}));
vi.mock("@xterm/xterm", () => ({
  Terminal: Object.assign(
    vi.fn(function () {
      const term = {
        cols: 80, rows: 24, options: {}, parser: { registerOscHandler: () => ({ dispose() {} }) },
        loadAddon: vi.fn((addon: unknown) => {
          if (x.failLoad && x.addons.includes(addon as FakeAddon)) throw new Error("WebGL2 not supported");
        }),
        dispose: vi.fn(), open() {}, write() {}, focus() {}, reset() {}, paste() {}, clearSelection() {}, getSelection: () => "",
        attachCustomKeyEventHandler() {}, onData() {}, onSelectionChange() {}, onBell: () => ({ dispose() {} }),
      };
      x.terms.push(term);
      return term;
    }),
    { strings: {} },
  ),
}));
vi.mock("@xterm/addon-fit", () => ({ FitAddon: vi.fn(function () { return { fit: x.fit }; }) }));
// Registered afresh before every test (`vi.mock` would run its factory once per file): the factory runs when the page imports
// the addon, so `x.imported` counts imports, and a test that expects none can say so.
function mockWebglAddon() {
  vi.doUnmock("@xterm/addon-webgl");
  vi.doMock("@xterm/addon-webgl", () => {
    x.imported();
    return {
      WebglAddon: vi.fn(function () {
        let lost = () => {};
        const addon: FakeAddon = {
          dispose: vi.fn(),
          onContextLoss: vi.fn((listener: () => void) => { lost = listener; return { dispose() {} }; }),
          lose: () => lost(),
        };
        x.addons.push(addon);
        return addon;
      }),
    };
  });
}

const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
const probe = vi.spyOn(HTMLCanvasElement.prototype, "getContext");
/** What the page answers to `canvas.getContext("webgl2")`: a context, or null as on a machine without WebGL2. */
const webgl2 = (available: boolean) => probe.mockReturnValue(available ? ({} as WebGL2RenderingContext) : null);

beforeEach(() => {
  vi.clearAllMocks();
  mockWebglAddon();
  x.terms.length = 0;
  x.addons.length = 0;
  x.failLoad = false;
  // the size `fit()` gives the terminal that was made last (the stand-in has no layout to measure)
  x.fit.mockImplementation(() => Object.assign(x.terms.at(-1)!, { cols: 120, rows: 30 }));
  webgl2(false);
  setLanguage("en");
});

/** `App` loads the settings before it shows anything, so a terminal mounts with `gpu` already chosen. */
function Preset({ gpu }: { gpu: Gpu }) {
  useState(() => {
    const { settings } = defaultSeed();
    useSettings.getState().set({ ...settings, terminal: { ...settings.terminal, gpu } });
  });
  return null;
}
const terminals = (count: number) =>
  Array.from({ length: count }, (_, i) => <TerminalView key={i} session={mkSession({ id: `s${i + 1}`, mode: "terminal" })} />);
const mount = (gpu: Gpu, count = 1) => renderWithApi(<><Preset gpu={gpu} />{terminals(count)}</>);
/** The user picks another renderer (or changes another terminal setting) while the terminals are open. */
function choose(gpu: Gpu, other: Partial<TerminalSettings> = {}) {
  const settings = useSettings.getState().settings!;
  act(() => useSettings.getState().set({ ...settings, terminal: { ...settings.terminal, gpu, ...other } }));
}
/** Long enough for an import of the mocked module, and for whatever it would then do. */
const idle = () => act(async () => { await new Promise(resolve => setTimeout(resolve, 30)); });
const notices = () => useFlash.getState().messages.map(message => message.text);
const NOTICE = "GPU rendering is unavailable; using the standard renderer";

// S-SE-3 (terminal.4)
test("Off never imports the addon and never probes WebGL2; switching to On loads it into the open terminal", async () => {
  webgl2(true);
  mount("off");
  await idle();
  expect(x.imported).not.toHaveBeenCalled();
  expect(probe).not.toHaveBeenCalled();
  choose("on");
  await waitFor(() => expect(x.addons).toHaveLength(1));
  expect(x.terms[0]!.loadAddon).toHaveBeenCalledWith(x.addons[0]);
  expect(x.imported).toHaveBeenCalledTimes(1);
  // On tries without asking the page first: a refusal is reported, not predicted
  expect(probe).not.toHaveBeenCalled();
});

// S-SE-3 (terminal.4)
test("Auto without WebGL2 never imports the addon and says nothing; On still tries", async () => {
  webgl2(false);
  mount("auto");
  await idle();
  expect(probe).toHaveBeenCalledWith("webgl2");
  expect(x.imported).not.toHaveBeenCalled();
  expect(notices()).toEqual([]);
  choose("on");
  await waitFor(() => expect(x.addons).toHaveLength(1));
  expect(x.terms[0]!.loadAddon).toHaveBeenCalledWith(x.addons[0]);
});

// S-SE-3 (terminal.4)
test("Auto with WebGL2 loads the addon into every terminal after one probe and one import", async () => {
  webgl2(true);
  mount("auto", 2);
  await waitFor(() => expect(x.addons).toHaveLength(2));
  expect(x.imported).toHaveBeenCalledTimes(1);
  expect(probe.mock.calls.filter(([kind]) => kind === "webgl2")).toHaveLength(1);
  // each terminal got exactly one WebGL addon
  expect(x.terms.map(term => x.addons.filter(addon => term.loadAddon.mock.calls.some(([loaded]) => loaded === addon)).length)).toEqual([1, 1]);
  expect(notices()).toEqual([]);
  expect(warn).not.toHaveBeenCalled();
});

// S-SE-3 (terminal.4)
test("a load that throws drops the addon and keeps the terminals; On says so once per app run", async () => {
  webgl2(true);
  x.failLoad = true;
  const { rerender } = mount("on", 2);
  await waitFor(() => expect(x.addons).toHaveLength(2));
  // the half-loaded addon is taken off the terminal, so xterm keeps (and later disposes) nothing of it
  await waitFor(() => x.addons.forEach(addon => expect(addon.dispose).toHaveBeenCalledTimes(1)));
  expect(notices()).toEqual([NOTICE]);
  // the reason is kept for whoever asks why (the console), once per terminal that failed
  expect(warn).toHaveBeenCalledTimes(2);
  expect(warn).toHaveBeenCalledWith(expect.stringContaining("GPU renderer"), expect.objectContaining({ message: "WebGL2 not supported" }));
  expect(x.terms.some(term => term.dispose.mock.calls.length > 0)).toBe(false);
  // a terminal opened later in the same app run fails the same way, and the notice does not come again
  rerender(<><Preset gpu="on" />{terminals(3)}</>);
  await waitFor(() => expect(x.addons).toHaveLength(3));
  await waitFor(() => expect(x.addons[2]!.dispose).toHaveBeenCalledTimes(1));
  expect(notices()).toEqual([NOTICE]);
});

// S-SE-3 (terminal.4)
test("Auto that cannot load the addon falls back without a word", async () => {
  webgl2(true);
  x.failLoad = true;
  mount("auto");
  await waitFor(() => expect(x.addons).toHaveLength(1));
  await waitFor(() => expect(x.addons[0]!.dispose).toHaveBeenCalledTimes(1));
  await idle();
  expect(notices()).toEqual([]);
});

// S-SE-3 (terminal.4)
test("the notice speaks the interface language", async () => {
  setLanguage("vi");
  x.failLoad = true;
  mount("on");
  await waitFor(() => expect(notices()).toEqual(["Kết xuất bằng GPU không khả dụng; đang dùng bộ kết xuất chuẩn"]));
});

// S-SE-3 (terminal.4)
test.each([["on", 1], ["auto", 0]] as const)("context loss under %s disposes the addon and keeps the terminal and its pty (%i notices)", async (gpu, count) => {
  webgl2(true);
  const { api } = mount(gpu);
  await waitFor(() => expect(x.addons).toHaveLength(1));
  await waitFor(() => expect(api.calls.some(c => c.name === "ptyOpen")).toBe(true));
  const [addon] = x.addons;
  expect(addon!.onContextLoss).toHaveBeenCalledTimes(1);
  const fits = x.fit.mock.calls.length;
  act(() => addon!.lose());
  expect(addon!.dispose).toHaveBeenCalledTimes(1);
  // the DOM renderer measures a cell its own way: the grid is fitted again
  expect(x.fit.mock.calls.length).toBe(fits + 1);
  expect(notices()).toHaveLength(count);
  expect(x.terms).toHaveLength(1);
  expect(x.terms[0]!.dispose).not.toHaveBeenCalled();
  expect(api.calls.filter(c => c.name === "ptyOpen")).toHaveLength(1);
  // the terminal stays on the standard renderer: nothing builds the addon again
  await idle();
  expect(x.addons).toHaveLength(1);
});

// S-SE-3 (terminal.4)
test("changing the setting swaps the renderer of an open terminal, not the terminal or its pty; other settings leave it be", async () => {
  webgl2(true);
  const { api } = mount("auto");
  await waitFor(() => expect(x.addons).toHaveLength(1));
  const [first] = x.addons;
  choose("off");
  // the standard renderer is back at once, and the grid is fitted to its cells after that
  expect(first!.dispose).toHaveBeenCalledTimes(1);
  expect(x.fit.mock.invocationCallOrder.at(-1)).toBeGreaterThan(first!.dispose.mock.invocationCallOrder[0]!);
  choose("on");
  await waitFor(() => expect(x.addons).toHaveLength(2));
  expect(x.terms[0]!.loadAddon).toHaveBeenLastCalledWith(x.addons[1]);
  choose("on", { font_size: 15 });
  await idle();
  expect(x.addons).toHaveLength(2);
  expect(x.addons[1]!.dispose).not.toHaveBeenCalled();
  expect(x.terms).toHaveLength(1);
  expect(x.terms[0]!.dispose).not.toHaveBeenCalled();
  expect(api.calls.filter(c => c.name === "ptyOpen")).toHaveLength(1);
});

// S-SE-3 (terminal.4): a WebGL cell is a whole number of device pixels, so the grid that fits is not the DOM renderer's
test("a renderer swap fits the grid again and tells the pty its size", async () => {
  webgl2(true);
  const { api } = mount("off");
  await waitFor(() => expect(api.calls.some(c => c.name === "ptyOpen")).toBe(true));
  choose("on");
  // the settings effect has fitted once already, whatever the change
  const fits = x.fit.mock.calls.length;
  const resizes = () => api.calls.filter(c => c.name === "ptyResize");
  const told = resizes().length;
  await waitFor(() => expect(x.addons).toHaveLength(1));
  expect(x.fit.mock.calls.length).toBe(fits + 1);
  expect(resizes()).toHaveLength(told + 1);
  expect(resizes().at(-1)?.args).toEqual(["s1", 120, 30]);
});

// S-SE-3 (terminal.4)
test("a terminal closed before the import finished never builds an addon", async () => {
  webgl2(true);
  const { rerender } = mount("auto", 2);
  // the second terminal is gone before its import resolved
  rerender(<><Preset gpu="auto" />{terminals(1)}</>);
  await waitFor(() => expect(x.addons).toHaveLength(1));
  await idle();
  expect(x.addons).toHaveLength(1);
});

// S-SE-3 (terminal.4)
test("a setting changed while the addon is still arriving wins", async () => {
  webgl2(true);
  mount("auto");
  // the import for Auto is on its way when the user turns the GPU off
  choose("off");
  await idle();
  expect(x.addons).toHaveLength(0);
  choose("on");
  await waitFor(() => expect(x.addons).toHaveLength(1));
});
