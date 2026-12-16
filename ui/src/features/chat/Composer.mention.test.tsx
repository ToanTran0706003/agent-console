import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { defaultSeed } from "../../ipc/seed";
import { renderWithApi } from "../../test/render";
import { Composer } from "../../next/Composer";

afterEach(() => vi.useRealTimers());

async function renderComposer() {
  vi.useFakeTimers();
  const seed = defaultSeed();
  seed.filesBySession["s-wait"] = {
    "src/app.ts": "",
    "src/index.ts": "",
    "docs/release notes.md": "",
  };
  const api = new FakeApi(seed);
  await act(async () => renderWithApi(<Composer sessionId="s-wait" />, api));
  const box = screen.getByRole<HTMLTextAreaElement>("textbox");
  act(() => box.focus());
  return { api, box };
}

const list = () => screen.queryByRole("listbox", { name: "Tệp trong phiên" });
const options = () => within(list()!).getAllByRole("option");
const type = (box: HTMLTextAreaElement, value: string, caret = value.length) =>
  fireEvent.change(box, { target: { value, selectionStart: caret, selectionEnd: caret } });
const key = (box: HTMLTextAreaElement, value: string, init = {}) => fireEvent.keyDown(box, { key: value, ...init });
const waitForSearch = (ms = 100) => act(() => vi.advanceTimersByTimeAsync(ms));
const searches = (api: FakeApi) => api.calls.filter(c => c.name === "filesFind").map(c => c.args);
const sends = (api: FakeApi) => api.calls.filter(c => c.name === "sessionSend");

// S-CH-4
test("opens file suggestions at a word boundary but never inside an email", async () => {
  const { api, box } = await renderComposer();
  for (const value of ["@", "x @", "x\n@"]) {
    type(box, value);
    expect(list()).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Gõ để tìm tệp trong phiên này");
    expect(screen.queryByRole("option")).toBeNull();
  }
  type(box, "a@b");
  expect(list()).toBeNull();
  await waitForSearch();
  expect(searches(api)).toEqual([]);
});

// S-CH-4
test("debounces filtering and Enter inserts the selected path at the caret without sending", async () => {
  const { api, box } = await renderComposer();
  type(box, "see @s.");
  await waitForSearch(70);
  type(box, "see @app.", "see @app".length);
  await waitForSearch(99);
  expect(searches(api)).toEqual([]);
  await waitForSearch(1);
  expect(searches(api)).toEqual([["s-wait", "app"]]);
  expect(options()).toHaveLength(1);
  expect(options()[0]).toHaveTextContent("app.ts");
  expect(options()[0]).toHaveTextContent("src");
  expect(box).toHaveAttribute("aria-activedescendant", options()[0]!.id);
  key(box, "Enter");
  expect(box).toHaveValue("see @src/app.ts .");
  expect(box.selectionStart).toBe("see @src/app.ts ".length);
  expect(box.selectionEnd).toBe(box.selectionStart);
  expect(box).toHaveFocus();
  expect(list()).toBeNull();
  expect(sends(api)).toEqual([]);
});

// S-CH-4
test("discards an older answer that arrives after the current search", async () => {
  const { api, box } = await renderComposer();
  const find = api.filesFind.bind(api);
  let release!: () => void;
  const pending = new Promise<void>(resolve => { release = resolve; });
  vi.spyOn(api, "filesFind").mockImplementation(async (id, query) => {
    const result = await find(id, query);
    if (query === "app") await pending;
    return result;
  });
  type(box, "@app");
  await waitForSearch();
  type(box, "@index");
  await waitForSearch();
  expect(searches(api)).toEqual([["s-wait", "app"], ["s-wait", "index"]]);
  expect(options()[0]).toHaveTextContent("index.ts");
  await act(async () => release());
  expect(options()[0]).toHaveTextContent("index.ts");
});

// S-CH-4
test("Tab quotes a path with spaces and Esc preserves the draft, caret and focus", async () => {
  const { api, box } = await renderComposer();
  type(box, "@release");
  await waitForSearch();
  key(box, "Escape");
  expect(list()).toBeNull();
  expect(box).toHaveValue("@release");
  expect(box.selectionStart).toBe("@release".length);
  expect(box).toHaveFocus();
  type(box, "@releas");
  await waitForSearch();
  key(box, "Tab");
  expect(box).toHaveValue('@"docs/release notes.md" ');
  expect(box.selectionStart).toBe(box.value.length);
  expect(box).toHaveFocus();
  expect(sends(api)).toEqual([]);
});

// S-CH-4, S-GL-10
test("Enter during IME composition neither chooses a path nor sends", async () => {
  const { api, box } = await renderComposer();
  type(box, "@app");
  await waitForSearch();
  key(box, "Enter", { isComposing: true });
  key(box, "Enter", { keyCode: 229 });
  expect(list()).toBeInTheDocument();
  expect(box).toHaveValue("@app");
  expect(sends(api)).toEqual([]);
});

// S-CH-4
test("wraps the highlight, inserts on click and closes on caret movement, deletion or blur", async () => {
  const { box } = await renderComposer();
  type(box, "see @src");
  await waitForSearch();
  key(box, "ArrowUp");
  expect(options()[1]).toHaveAttribute("aria-selected", "true");
  key(box, "ArrowDown");
  expect(options()[0]).toHaveAttribute("aria-selected", "true");
  expect(fireEvent.mouseDown(options()[1]!)).toBe(false);
  fireEvent.mouseUp(options()[1]!);
  fireEvent.click(options()[1]!);
  expect(box).toHaveValue("see @src/index.ts ");
  expect(box).toHaveFocus();
  type(box, "see @src");
  act(() => box.setSelectionRange(2, 2));
  fireEvent.select(box);
  expect(list()).toBeNull();
  type(box, "see @sr");
  expect(list()).toBeInTheDocument();
  type(box, "see sr");
  expect(list()).toBeNull();
  type(box, "@app");
  act(() => box.blur());
  expect(list()).toBeNull();
});

// S-CH-4
test("shows no matches or the search error and blocks Enter while the list is open", async () => {
  const { api, box } = await renderComposer();
  type(box, "@missing");
  key(box, "Enter");
  await waitForSearch();
  expect(screen.getByRole("status")).toHaveTextContent("Không có tệp nào khớp");
  key(box, "Enter");
  vi.spyOn(api, "filesFind").mockRejectedValueOnce(new Error("Search failed"));
  type(box, "@app");
  await waitForSearch();
  expect(screen.getByRole("alert")).toHaveTextContent("Đã xảy ra lỗi");
  expect(screen.getByRole("alert")).toHaveTextContent("Search failed");
  key(box, "Enter", { ctrlKey: true });
  expect(box).toHaveValue("@app");
  expect(sends(api)).toEqual([]);
});

// S-CH-4, S-GL-1
test("localizes the popup name and empty messages in English", async () => {
  setLanguage("en");
  const { box } = await renderComposer();
  type(box, "@");
  expect(screen.getByRole("listbox", { name: "Files in this session" })).toBeInTheDocument();
  expect(screen.getByRole("status")).toHaveTextContent("Type to find a file in this session");
  type(box, "@missing");
  await waitForSearch();
  expect(screen.getByRole("status")).toHaveTextContent("No file matches");
});

// S-CH-4: plain arrows move the file popup's selection; Shift/Ctrl/Alt + arrows stay the textarea's (text selection)
test("modified arrows are left to the textarea while file suggestions are open", async () => {
  const { box } = await renderComposer();
  type(box, "see @s");
  await waitForSearch();
  const selected = () => options().findIndex(o => o.getAttribute("aria-selected") === "true");
  const before = selected();
  for (const mod of [{ shiftKey: true }, { ctrlKey: true }, { altKey: true }]) {
    expect(fireEvent.keyDown(box, { key: "ArrowDown", ...mod })).toBe(true); // not preventDefault-ed
    expect(selected()).toBe(before);
  }
  expect(fireEvent.keyDown(box, { key: "ArrowDown" })).toBe(false);
  expect(selected()).not.toBe(before);
});

// S-CH-4: at most eight 28 px rows show before scrolling; padding and border sit inside the scroll box (border-box)
test("the file popup's height fits eight rows and no part of a ninth", async () => {
  const css = (await import("./composer.css?raw")).default as string;
  const px = (re: RegExp) => Number(re.exec(css)?.[1]);
  const pad = px(/\.slash \{[^}]*?\n  padding: (\d+)px;/);
  const row = px(/\.slash-files \.slash-item \{[^}]*min-height: (\d+)px/);
  const max = px(/\.slash-files \{[^}]*max-height: min\((\d+)px/);
  expect(max).toBe(2 * 1 + pad + 8 * row); // border top + bottom, top padding, eight rows: the bottom padding scrolls
});
