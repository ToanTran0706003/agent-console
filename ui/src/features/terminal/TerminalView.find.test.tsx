import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import type { ISearchResultChangeEvent } from "@xterm/addon-search";
import { Terminal, type ILink, type ILinkProvider, type ITerminalOptions } from "@xterm/xterm";
import { beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { defaultSeed } from "../../ipc/seed";
import { useSettings } from "../../state/settings";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { TerminalView } from "./TerminalView";

const mocks = vi.hoisted(() => ({
  keyHandler: vi.fn<(handler: (event: KeyboardEvent) => boolean) => void>(),
  focus: vi.fn(),
  selectionChange: vi.fn<(listener: () => void) => void>(),
  getSelection: vi.fn<() => string>(),
  disposeSearch: vi.fn(),
  findNext: vi.fn(),
  findPrevious: vi.fn(),
  clearDecorations: vi.fn(),
  results: vi.fn<(listener: (result: ISearchResultChangeEvent) => void) => { dispose(): void }>(() => ({ dispose() {} })),
  links: vi.fn<(handler: (event: MouseEvent, url: string) => void) => void>(),
  fileProvider: vi.fn<(provider: ILinkProvider) => { dispose(): void }>(() => ({ dispose() {} })),
  line: "src/a.ts:3",
  wrappedLines: [] as string[],
}));

vi.mock("@xterm/xterm", () => ({
  Terminal: Object.assign(vi.fn(function (_options: ITerminalOptions) {
    return {
      cols: 80, rows: 24, options: {}, loadAddon() {}, open() {}, write() {}, dispose() {}, clearTextureAtlas() {}, clearSelection() {},
      focus: mocks.focus, attachCustomKeyEventHandler: mocks.keyHandler, onData() {},
      onSelectionChange: mocks.selectionChange, getSelection: mocks.getSelection,
      registerLinkProvider: mocks.fileProvider,
      buffer: { active: {
        get length() { return mocks.wrappedLines.length || 1; },
        getLine: (index: number) => {
          const text = mocks.wrappedLines.length ? mocks.wrappedLines[index] : index === 0 ? mocks.line : undefined;
          if (text === undefined) return undefined;
          const cells = Array.from(text).flatMap(char => char === "🙂" ? [
            { getChars: () => char, getWidth: () => 2 }, { getChars: () => "", getWidth: () => 0 },
          ] : [{ getChars: () => char, getWidth: () => 1 }]);
          return { isWrapped: index > 0, length: cells.length, translateToString: () => text, getCell: (x: number) => cells[x] };
        },
      } },
      onBell: () => ({ dispose() {} }), parser: { registerOscHandler: () => ({ dispose() {} }), registerCsiHandler: () => ({ dispose() {} }) },
    };
  }), { strings: {} }),
}));
vi.mock("@xterm/addon-fit", () => ({ FitAddon: vi.fn(function () { return { fit() {} }; }) }));
vi.mock("@xterm/addon-search", () => ({
  SearchAddon: vi.fn(function () {
    return {
      findNext: mocks.findNext, findPrevious: mocks.findPrevious,
      clearDecorations: mocks.clearDecorations, onDidChangeResults: mocks.results, dispose: mocks.disposeSearch,
    };
  }),
}));
vi.mock("@xterm/addon-web-links", () => ({
  WebLinksAddon: vi.fn(function (handler: (event: MouseEvent, url: string) => void) { mocks.links(handler); }),
}));

beforeEach(() => {
  vi.clearAllMocks();
  setLanguage("en");
  mocks.line = "src/a.ts:3";
  mocks.wrappedLines = [];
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
  expect(mocks.disposeSearch).toHaveBeenCalledOnce();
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
  const { container } = renderTerminal();
  act(() => { terminalFind(); });
  const input = screen.getByRole("textbox", { name: "Tìm trong terminal" });
  expect(input).toHaveAttribute("placeholder", "Tìm");
  expect(screen.getByRole("button", { name: "Kết quả trước" })).toBeVisible();
  expect(screen.getByRole("button", { name: "Kết quả sau" })).toBeVisible();
  const close = screen.getByRole("button", { name: "Đóng tìm kiếm" });
  fireEvent.change(input, { target: { value: "lỗi" } });
  const results = mocks.results.mock.calls[0]![0];
  act(() => results({ resultIndex: 0, resultCount: 1000 }));
  expect(container.querySelector(".term-find-count")?.textContent).toBe("1/1.000+");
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
test.each([["vi", "Tìm trong terminal", "Hơn 1.000 kết quả"], ["en", "Find in the terminal", "1,000+ results"]] as const)(
  "find reports the result limit in %s when the selected index is unknown", (language, label, count) => {
    setLanguage(language);
    const { container } = renderTerminal();
    act(() => { terminalFind(); });
    fireEvent.change(screen.getByRole("textbox", { name: label }), { target: { value: "Error" } });
    act(() => mocks.results.mock.calls[0]![0]({ resultIndex: -1, resultCount: 1000 }));
    expect(container.querySelector(".term-find-count")?.textContent).toBe(count);
  },
);

// S-TM-4
test("search leaves the clipboard alone and a mouse selection still copies", () => {
  const { container } = renderTerminal();
  const writeText = vi.spyOn(navigator.clipboard, "writeText");
  try {
    const host = container.querySelector(".term-host")!;
    const selectionChange = mocks.selectionChange.mock.calls[0]![0];
    act(() => { terminalFind(); });
    mocks.getSelection.mockReturnValue("Error");
    mocks.findNext.mockImplementationOnce(selectionChange);
    fireEvent.change(screen.getByRole("textbox", { name: "Find in the terminal" }), { target: { value: "Error" } });
    expect(writeText).not.toHaveBeenCalled();

    fireEvent.mouseDown(host);
    selectionChange();
    expect(writeText).not.toHaveBeenCalled();
    mocks.getSelection.mockReturnValueOnce("selected by mouse");
    document.addEventListener("mouseup", selectionChange, { once: true });
    fireEvent.mouseUp(document);
    expect(writeText).toHaveBeenCalledExactlyOnceWith("selected by mouse");

    fireEvent.mouseDown(host);
    fireEvent.mouseUp(document);
    selectionChange();
    expect(writeText).toHaveBeenCalledTimes(1);
  } finally {
    writeText.mockRestore();
    mocks.getSelection.mockReset();
  }
});

// S-TM-4
test("Escape disposes the pending search refresh and reopening listens to fresh results", () => {
  vi.useFakeTimers();
  try {
    renderTerminal();
    act(() => { terminalFind(); });
    const input = screen.getByRole("textbox", { name: "Find in the terminal" });
    fireEvent.change(input, { target: { value: "Error" } });
    const timer = window.setTimeout(() => mocks.findPrevious(), 200);
    mocks.disposeSearch.mockImplementationOnce(() => window.clearTimeout(timer));
    fireEvent.keyDown(input, { key: "Escape" });
    act(() => vi.advanceTimersByTime(300));
    expect(mocks.findPrevious).not.toHaveBeenCalled();

    act(() => { terminalFind(); });
    fireEvent.change(screen.getByRole("textbox", { name: "Find in the terminal" }), { target: { value: "Warning" } });
    const freshResults = mocks.results.mock.calls[1]![0];
    act(() => freshResults({ resultIndex: 0, resultCount: 2 }));
    expect(screen.getByText("1/2")).toBeVisible();
  } finally {
    mocks.disposeSearch.mockReset();
    vi.useRealTimers();
  }
});

// S-TM-4
test("OSC 8 links use the Ctrl-click handler and only allow HTTP(S)", () => {
  const { api } = renderTerminal();
  const linkHandler = vi.mocked(Terminal).mock.calls[0]?.[0]?.linkHandler;
  expect(linkHandler?.allowNonHttpProtocols).toBe(false);
  expect(linkHandler?.activate).toBe(mocks.links.mock.calls[0]![0]);
  const url = "https://example.com/docs";
  const range = { start: { x: 1, y: 1 }, end: { x: url.length, y: 1 } };
  linkHandler!.activate(new MouseEvent("click"), url, range);
  expect(api.calls.filter(call => call.name === "openUrl")).toEqual([]);
  linkHandler!.activate(new MouseEvent("click", { ctrlKey: true }), url, range);
  expect(api.calls.filter(call => call.name === "openUrl")).toEqual([{ name: "openUrl", args: [url] }]);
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
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Something went wrong", detail: "Browser unavailable" }));
});

function providedFileLinks() {
  let links: ILink[] | undefined;
  expect(mocks.fileProvider).toHaveBeenCalledOnce();
  mocks.fileProvider.mock.calls[0]![0].provideLinks(1, value => { links = value; });
  return links!;
}

// S-VI-7, S-TM-4
test("relative_path_resolves_in_worktree", () => {
  const { api } = renderWithApi(<TerminalView session={mkSession({ id: "s1", mode: "terminal", cwd: "C:\\other", worktree: mkWorktree({ path: "C:\\work" }) })} />);
  const [link] = providedFileLinks();
  expect(link).toMatchObject({ text: "src/a.ts:3", range: { start: { x: 1, y: 1 }, end: { x: 10, y: 1 } } });
  link!.activate(new MouseEvent("click"), link!.text);
  expect(api.calls.filter(call => call.name === "openInEditorAt")).toEqual([]);
  link!.activate(new MouseEvent("click", { ctrlKey: true }), link!.text);
  expect(api.calls.filter(call => call.name === "openInEditorAt")).toEqual([{ name: "openInEditorAt", args: ["local", "C:\\work\\src\\a.ts", 3, undefined] }]);
});

// S-VI-7, S-TM-4, S-VM-13
test("remote_relative_path_joins_worktree_with_slash", () => {
  const { api } = renderWithApi(<TerminalView session={mkSession({ id: "s1", mode: "terminal", host_id: "wsl:Ubuntu", worktree: mkWorktree({ path: "/home/u/w" }) })} />);
  const [link] = providedFileLinks();
  link!.activate(new MouseEvent("click", { ctrlKey: true }), link!.text);
  expect(api.calls.filter(call => call.name === "openInEditorAt")).toEqual([{ name: "openInEditorAt", args: ["wsl:Ubuntu", "/home/u/w/src/a.ts", 3, undefined] }]);
});

// S-VI-7, S-TM-4, S-VM-13
test("refused_file_link_uses_existing_error_feedback", async () => {
  const { api } = renderTerminal();
  api.failNext("openInEditorAt", "[vs_code_remote_open_failed] not opened in VS Code Remote");
  const [link] = providedFileLinks();
  link!.activate(new MouseEvent("click", { ctrlKey: true }), link!.text);
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ detail: "not opened in VS Code Remote" }));
});

// S-VI-7, S-TM-4
test("file_link_range_uses_terminal_cells_after_a_wide_character", () => {
  mocks.line = "🙂 src/a.ts:3";
  renderTerminal();
  expect(providedFileLinks()[0]?.range).toEqual({ start: { x: 4, y: 1 }, end: { x: 13, y: 1 } });
});

// S-VI-7, S-TM-4
test("file_link_can_cross_a_wrapped_terminal_line", () => {
  mocks.wrappedLines = [" ".repeat(74) + "src/a.", "ts:3"];
  renderTerminal();
  expect(providedFileLinks()[0]).toMatchObject({ text: "src/a.ts:3", range: { start: { x: 75, y: 1 }, end: { x: 4, y: 2 } } });
});
// S-VI-7, S-TM-4, S-VM-13
test.each([
  ["local", "C:\\cwd", "C:\\cwd\\src\\a.ts"],
  ["wsl:Ubuntu", "/home/u/cwd", "/home/u/cwd/src/a.ts"],
])("relative_file_links_use_cwd_without_worktree_on_%s", (hostId, cwd, path) => {
  const { api } = renderWithApi(<TerminalView session={mkSession({ id: "s1", mode: "terminal", host_id: hostId, cwd, worktree: null })} />);
  const [link] = providedFileLinks();
  link!.activate(new MouseEvent("click", { ctrlKey: true }), link!.text);
  expect(api.calls.filter(call => call.name === "openInEditorAt")).toEqual([{ name: "openInEditorAt", args: [hostId, path, 3, undefined] }]);
});

// S-VI-7, S-TM-4
test("relative_file_links_cannot_leave_the_worktree", async () => {
  mocks.line = "../a.ts:3";
  const { api } = renderTerminal();
  const [link] = providedFileLinks();
  link!.activate(new MouseEvent("click", { ctrlKey: true }), link!.text);
  expect(api.calls.filter(call => call.name === "openInEditorAt")).toEqual([]);
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ detail: "Path must stay inside the worktree" }));
});

// S-VI-7, S-TM-4
test("relative_file_links_normalize_dots_inside_the_worktree", () => {
  mocks.line = "src/../a.ts:3";
  const { api } = renderWithApi(<TerminalView session={mkSession({ id: "s1", mode: "terminal", worktree: mkWorktree({ path: "C:\\work" }) })} />);
  const [link] = providedFileLinks();
  link!.activate(new MouseEvent("click", { ctrlKey: true }), link!.text);
  expect(api.calls.filter(call => call.name === "openInEditorAt")).toEqual([{ name: "openInEditorAt", args: ["local", "C:\\work\\a.ts", 3, undefined] }]);
});
