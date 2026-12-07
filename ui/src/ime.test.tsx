import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, test, vi } from "vitest";
import App from "./app/App";
import type { GitFileStatus } from "./bindings/GitFileStatus";
import { ChangesView } from "./features/changes/ChangesView";
import { ChatView } from "./features/chat/ChatView";
import { CreateWorktreeDialog } from "./features/create/CreateWorktreeDialog";
import { SplitView } from "./features/grid/SplitView";
import { ColorField } from "./features/settings/primitives/ColorField";
import { SettingsPage } from "./features/settings/SettingsPage";
import { EditDetails } from "./features/sidebar/EditDetails";
import { setLanguage, t } from "./i18n";
import { FakeApi } from "./ipc/fake";
import { useHosts } from "./state/hosts";
import { useProjects } from "./state/projects";
import { useSessions } from "./state/sessions";
import { useSettings } from "./state/settings";
import { useUi } from "./state/ui";
import { mkSession } from "./test/factories";
import { renderWithApi } from "./test/render";
import { useHotkey } from "./ui/hotkeys";
import { Modal } from "./ui/Modal";

// S-GL-10: a key that belongs to an IME (Microsoft Vietnamese Telex, Japanese, Chinese) is the IME's. Enter confirms the
// composition and Esc cancels it: neither sends, submits, closes nor runs a shortcut.

beforeEach(() => setLanguage("vi"));

type Press = (el: Element, init: Record<string, unknown>) => void;
/**
 * The two ways a key of the IME reaches the page. Chromium (WebView2) sends it while the composition is open, with
 * `isComposing` and keyCode 229. Safari, and some Windows IMEs, end the composition first, and only keyCode 229 says whose
 * key it was.
 */
const ORDERS: [string, Press][] = [
  ["inside the composition (isComposing, keyCode 229)", (el, init) => {
    fireEvent.compositionStart(el, { data: "" });
    fireEvent.keyDown(el, { ...init, keyCode: 229, isComposing: true });
    fireEvent.compositionEnd(el, { data: "ặ" });
  }],
  ["right after it ends (keyCode 229 only)", (el, init) => {
    fireEvent.compositionStart(el, { data: "" });
    fireEvent.compositionEnd(el, { data: "ặ" });
    fireEvent.keyDown(el, { ...init, keyCode: 229, isComposing: false });
  }],
];
const ENTER = { key: "Enter", code: "Enter" };
const ESCAPE = { key: "Escape", code: "Escape" };
const called = (api: FakeApi, name: string) => api.calls.some(c => c.name === name);

async function loaded(api: FakeApi) {
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
  });
}

describe.each(ORDERS)("a key of the IME %s", (_, press) => {
  test("does not send from the composer, and the user's own Enter afterwards does", async () => {
    const api = new FakeApi();
    renderWithApi(<ChatView sessionId="s-wait" />, api);
    await loaded(api);
    const box = screen.getByRole("textbox", { name: /nhắn/i });
    fireEvent.change(box, { target: { value: "Đặt lịch họp" } });
    press(box, ENTER);
    expect(called(api, "sessionSend")).toBe(false);
    expect(box).toHaveValue("Đặt lịch họp");
    fireEvent.keyDown(box, { ...ENTER, keyCode: 13 });
    expect(called(api, "sessionSend")).toBe(true);
  });

  test("does not send a Split view reply, and Esc leaves the focus in the box", async () => {
    const api = new FakeApi();
    renderWithApi(<SplitView />, api);
    await loaded(api);
    const pane = (await screen.findAllByRole("group")).find(p => p.dataset.sessionId === "s-a1")!;
    const box = within(pane).getByRole("textbox");
    box.focus();
    fireEvent.change(box, { target: { value: "Ổn rồi" } });
    press(box, ENTER);
    expect(called(api, "sessionSend")).toBe(false);
    press(box, ESCAPE);
    expect(box).toHaveFocus();
  });

  test("does not create from the create dialog, and Enter stays in the field it was typed in", async () => {
    const api = new FakeApi();
    renderWithApi(<CreateWorktreeDialog />, api);
    await loaded(api);
    act(() => useUi.getState().openCreate({ projectId: "a" }));
    await screen.findByText(/Nhánh mới tách từ develop/);
    const name = screen.getByLabelText(/Tạo từ/);
    name.focus();
    fireEvent.change(name, { target: { value: "sửa lỗi đồng bộ" } });
    press(name, { ...ENTER, ctrlKey: true });
    expect(called(api, "sessionCreate")).toBe(false);
    press(name, ENTER);
    expect(name).toHaveFocus();
    press(name, ESCAPE);
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  test("does not save a rename", () => {
    const { api } = renderWithApi(<EditDetails session={mkSession({ id: "s1", title: "T" })} onClose={vi.fn()} />);
    const name = screen.getByLabelText(/Tên hiển thị/);
    fireEvent.change(name, { target: { value: "Ổn định" } });
    press(name, ENTER);
    expect(called(api, "sessionUpdate")).toBe(false);
  });

  test("does not open a settings search result, and Esc keeps the query", async () => {
    renderWithApi(<SettingsPage />);
    const search = screen.getByRole("combobox", { name: "Tìm cài đặt" });
    fireEvent.change(search, { target: { value: "thông báo" } });
    await screen.findByRole("listbox");
    press(search, ENTER);
    press(search, ESCAPE);
    expect(search).toHaveValue("thông báo");
    expect(screen.getByRole("listbox")).toBeInTheDocument();
  });

  test("does not run the palette's selected command, and Esc does not close it", async () => {
    const { user } = renderWithApi(<App />);
    await screen.findByRole("button", { name: new RegExp(t("titlebar.commands")) });
    await user.keyboard("{Control>}k{/Control}");
    const input = screen.getByRole("combobox");
    const view = useUi.getState().view;
    fireEvent.change(input, { target: { value: "thông báo" } });
    press(input, ENTER);
    press(input, ESCAPE);
    expect(useUi.getState()).toMatchObject({ paletteOpen: true, view });
    cleanup();
    act(() => useUi.getState().setPaletteOpen(false));
  });

  test("does not commit from the commit box", async () => {
    const api = new FakeApi();
    const file = (path: string, index: string, worktree: string): GitFileStatus => ({ path, index, worktree, renamed_from: null });
    api.seed.gitStatusBySession["s-run"] = { branch: "demo/x", upstream: null, ahead: 0, behind: 0, files: [file("a.txt", "M", ".")] };
    renderWithApi(<ChangesView sessionId="s-run" />, api);
    const box = await screen.findByRole("textbox", { name: "Nội dung commit" });
    fireEvent.change(box, { target: { value: "sửa lỗi" } });
    press(box, { ...ENTER, ctrlKey: true });
    expect(called(api, "gitCommit")).toBe(false);
  });

  test("does not commit a colour typed in a colour field", () => {
    const change = vi.fn();
    renderWithApi(<ColorField id="ime-colour" label="Màu" value="#aabbcc" fallback="#ffffff" onChange={change} />);
    const hex = document.getElementById("ime-colour")!;
    fireEvent.change(hex, { target: { value: "#123" } });
    press(hex, ENTER);
    expect(change).not.toHaveBeenCalled();
  });

  test("does not close a dialog", () => {
    const close = vi.fn();
    render(<Modal title="Đổi tên" onClose={close}><input aria-label="Tên" /></Modal>);
    press(screen.getByLabelText("Tên"), ESCAPE);
    expect(close).not.toHaveBeenCalled();
  });

  test("does not run a shortcut", () => {
    const fn = vi.fn();
    function Probe() {
      useHotkey("mod+n", fn, { allowInInput: true });
      return <input aria-label="Ô" />;
    }
    render(<Probe />);
    press(screen.getByLabelText("Ô"), { key: "n", code: "KeyN", ctrlKey: true });
    expect(fn).not.toHaveBeenCalled();
  });
});

const sources = import.meta.glob<string>(["./**/*.ts", "./**/*.tsx", "!./**/*.test.ts", "!./**/*.test.tsx", "!./bindings/**"], { query: "?raw", import: "default", eager: true });

// S-GL-10: one rule for every key handler, so that a new field cannot forget keyCode 229
test("no handler reads isComposing itself: every one asks composing()", () => {
  expect(Object.keys(sources).length).toBeGreaterThan(100);
  expect(Object.entries(sources).filter(([path, text]) => path !== "./ui/hotkeys.ts" && /isComposing/.test(text)).map(([path]) => path)).toEqual([]);
  // a keydown handler that acts on Enter or Esc asks it too; a tree row, a tab and the shortcut validator take no text
  const notText = new Set(["./features/files/FileTree.tsx", "./features/settings/panes/shortcuts/actions.ts"]);
  const handlers = Object.entries(sources).filter(([path, text]) => !notText.has(path) && /(key\s*[!=]==\s*"(Enter|Escape)"|case "(Enter|Escape)")/.test(text) && /onKeyDown|"keydown"/.test(text));
  expect(handlers.length).toBeGreaterThan(15);
  expect(handlers.filter(([, text]) => !/\bcomposing\(/.test(text)).map(([path]) => path)).toEqual([]);
});
