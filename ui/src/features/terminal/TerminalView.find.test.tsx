import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import type { ISearchResultChangeEvent } from "@xterm/addon-search";
import { beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { defaultSeed } from "../../ipc/seed";
import { useSettings } from "../../state/settings";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { TerminalView } from "./TerminalView";

const mocks = vi.hoisted(() => ({
  keyHandler: vi.fn<(handler: (event: KeyboardEvent) => boolean) => void>(),
  focus: vi.fn(),
  findNext: vi.fn(),
  findPrevious: vi.fn(),
  clearDecorations: vi.fn(),
  results: vi.fn<(listener: (result: ISearchResultChangeEvent) => void) => { dispose(): void }>(() => ({ dispose() {} })),
  links: vi.fn<(handler: (event: MouseEvent, url: string) => void) => void>(),
}));

vi.mock("@xterm/xterm", () => ({
  Terminal: Object.assign(vi.fn(function () {
    return {
      cols: 80, rows: 24, options: {}, loadAddon() {}, open() {}, write() {}, dispose() {}, clearSelection() {},
      focus: mocks.focus, attachCustomKeyEventHandler: mocks.keyHandler, onData() {}, onSelectionChange() {},
      onBell: () => ({ dispose() {} }), parser: { registerOscHandler: () => ({ dispose() {} }) },
    };
  }), { strings: {} }),
}));
vi.mock("@xterm/addon-fit", () => ({ FitAddon: vi.fn(function () { return { fit() {} }; }) }));
vi.mock("@xterm/addon-search", () => ({
  SearchAddon: vi.fn(function () {
    return {
      findNext: mocks.findNext, findPrevious: mocks.findPrevious,
      clearDecorations: mocks.clearDecorations, onDidChangeResults: mocks.results,
    };
  }),
}));
vi.mock("@xterm/addon-web-links", () => ({
  WebLinksAddon: vi.fn(function (handler: (event: MouseEvent, url: string) => void) { mocks.links(handler); }),
}));

beforeEach(() => {
  vi.clearAllMocks();
  setLanguage("en");
});

const renderTerminal = () => renderWithApi(<TerminalView session={mkSession({ id: "s1", mode: "terminal" })} />);

function terminalFind(init?: KeyboardEventInit) {
  const event = new KeyboardEvent("keydown", { key: "f", ctrlKey: true, cancelable: true, ...init });
  return mocks.keyHandler.mock.calls[0]![0](event);
}

// S-TM-4
test("find focuses the field, searches as you type, navigates and returns focus on Escape", async () => {
  renderTerminal();
  act(() => { expect(terminalFind()).toBe(false); });
  const input = screen.getByRole("textbox", { name: "Find in the terminal" }) as HTMLInputElement;
  expect(input).toHaveFocus();
  fireEvent.change(input, { target: { value: "Error" } });
  expect(mocks.findNext).toHaveBeenLastCalledWith("Error", expect.objectContaining({ incremental: true, caseSensitive: false, decorations: expect.any(Object) }));
  const results = mocks.results.mock.calls[0]![0];
  act(() => results({ resultIndex: 0, resultCount: 3 }));
  expect(screen.getByText("1/3")).toHaveAttribute("aria-live", "polite");
  fireEvent.keyDown(input, { key: "Enter" });
  expect(mocks.findNext).toHaveBeenLastCalledWith("Error", expect.objectContaining({ incremental: false }));
  fireEvent.keyDown(input, { key: "Enter", shiftKey: true });
  expect(mocks.findPrevious).toHaveBeenCalledWith("Error", expect.objectContaining({ incremental: false }));
  mocks.findNext.mockClear();
  fireEvent.click(screen.getByRole("button", { name: "Next match" }));
  expect(mocks.findNext).toHaveBeenLastCalledWith("Error", expect.objectContaining({ incremental: false }));
  fireEvent.keyDown(input, { key: "f", ctrlKey: true });
  expect([input.selectionStart, input.selectionEnd]).toEqual([0, 5]);
  const root = document.documentElement;
  const linkColor = root.style.getPropertyValue("--link");
  try {
    root.style.setProperty("--link", "#6cb6ff");
    await waitFor(() => expect(mocks.findNext).toHaveBeenLastCalledWith("Error", expect.objectContaining({
      incremental: true, decorations: expect.objectContaining({ activeMatchBorder: "#6cb6ff" }),
    })));
  } finally {
    if (linkColor) root.style.setProperty("--link", linkColor);
    else root.style.removeProperty("--link");
  }
  act(() => results({ resultIndex: -1, resultCount: 0 }));
  expect(screen.getByText("No results")).toBeVisible();
  mocks.focus.mockClear();
  fireEvent.keyDown(input, { key: "Escape" });
  expect(input).not.toBeInTheDocument();
  expect(mocks.clearDecorations).toHaveBeenCalled();
  expect(mocks.focus).toHaveBeenCalledOnce();
});

// S-TM-4
test("terminal-first and composing keys leave Ctrl+F with the terminal", () => {
  renderTerminal();
  act(() => { expect(terminalFind({ isComposing: true })).toBe(true); });
  act(() => useSettings.getState().set({ ...defaultSeed().settings, shortcuts: { bindings: {}, terminal_policy: "terminal_first" } }));
  act(() => { expect(terminalFind()).toBe(true); });
  expect(screen.queryByRole("textbox", { name: "Find in the terminal" })).not.toBeInTheDocument();
});

// S-TM-4
test("find uses Vietnamese labels and counts, and IME keys do not navigate or close it", () => {
  setLanguage("vi");
  renderTerminal();
  act(() => { terminalFind(); });
  const input = screen.getByRole("textbox", { name: "Tìm trong terminal" });
  expect(input).toHaveAttribute("placeholder", "Tìm");
  expect(screen.getByRole("button", { name: "Kết quả trước" })).toBeVisible();
  expect(screen.getByRole("button", { name: "Kết quả sau" })).toBeVisible();
  const close = screen.getByRole("button", { name: "Đóng tìm kiếm" });
  fireEvent.change(input, { target: { value: "lỗi" } });
  const results = mocks.results.mock.calls[0]![0];
  act(() => results({ resultIndex: 0, resultCount: 1000 }));
  expect(screen.getByText("1/1.000")).toBeVisible();
  act(() => results({ resultIndex: -1, resultCount: 0 }));
  expect(screen.getByText("Không có kết quả")).toBeVisible();
  mocks.findNext.mockClear();
  fireEvent.keyDown(input, { key: "Enter", isComposing: true });
  fireEvent.keyDown(input, { key: "Escape", keyCode: 229 });
  expect(mocks.findNext).not.toHaveBeenCalled();
  expect(input).toBeInTheDocument();
  act(() => close.focus());
  fireEvent.keyDown(close, { key: "Escape" });
  expect(input).not.toBeInTheDocument();
});

// S-TM-4
test("only Ctrl-click opens a terminal link and a rejected open shows feedback", async () => {
  const { api } = renderTerminal();
  expect(mocks.links).toHaveBeenCalledOnce();
  const activate = mocks.links.mock.calls[0]![0];
  const url = "https://example.com/docs";
  activate(new MouseEvent("click"), url);
  expect(api.calls.filter(call => call.name === "openUrl")).toEqual([]);
  activate(new MouseEvent("click", { ctrlKey: true }), url);
  expect(api.calls.filter(call => call.name === "openUrl")).toEqual([{ name: "openUrl", args: [url] }]);
  api.failNext("openUrl", "Browser unavailable");
  activate(new MouseEvent("click", { ctrlKey: true }), url);
  await waitFor(() => expect(useFlash.getState().text).toBe("Browser unavailable"));
});
