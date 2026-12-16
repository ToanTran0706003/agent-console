import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { useState } from "react";
import { setLanguage, t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { SettingsRow } from "../../next/settings/primitives/SettingsRow";
import { FontPicker } from "./FontPicker";
import fontsCss from "./fonts.css?raw";

beforeEach(() => setLanguage("en"));
const props = { id: "test-font", label: "Terminal font", kind: "terminal" as const, value: "JetBrains Mono", size: 13, lineHeight: 1.2, onCommit: vi.fn() };
// S-VI-17: a cold fallback measurement must be replaced when the chosen font arrives.
test("preview_remeasures_after_font_loads", async () => {
  let loaded = false;
  let finish!: () => void;
  const originalFonts = Object.getOwnPropertyDescriptor(document, "fonts");
  vi.stubGlobal("OffscreenCanvas", class {
    getContext() {
      return { font: "", measureText: () => ({ fontBoundingBoxAscent: loaded ? 13 : 12, fontBoundingBoxDescent: loaded ? 4 : 3 }) };
    }
  });
  Object.defineProperty(document, "fonts", { configurable: true, value: {
    load: () => new Promise<void>(resolve => { finish = () => { loaded = true; resolve(); }; }),
  } });
  try {
    renderWithApi(<FontPicker {...props} />);
    const preview = screen.getByRole("region", { name: "Preview" });
    expect(preview).toHaveStyle({ lineHeight: "18px" });
    // Let the simulated platform finish loading even when the broken picker never requested it.
    await act(async () => { loaded = true; finish?.(); });
    await waitFor(() => expect(preview).toHaveStyle({ lineHeight: "20px" }));
  } finally {
    vi.unstubAllGlobals();
    if (originalFonts) Object.defineProperty(document, "fonts", originalFonts);
    else Reflect.deleteProperty(document, "fonts");
  }
});
async function open() {
  const input = screen.getByRole("combobox", { name: props.label });
  fireEvent.focus(input);
  fireEvent.keyDown(input, { key: "ArrowDown" });
  await screen.findByRole("option", { name: /Consolas/ });
  return input;
}
// S-VI-17: browsing the popup must not save an unfinished custom font name.
test("clicking_inside_the_list_keeps_it_open", async () => {
  const commit = vi.fn();
  renderWithApi(<FontPicker {...props} onCommit={commit} />);
  const input = await open();
  fireEvent.change(input, { target: { value: "o" } });
  const list = screen.getByRole("listbox");
  const heading = list.querySelector(".font-picker-heading")!;
  const prevented = !fireEvent.mouseDown(heading);
  fireEvent.blur(input, { relatedTarget: list });
  expect(commit).not.toHaveBeenCalled();
  expect(input).toHaveAttribute("aria-expanded", "true");
  expect(screen.getByRole("listbox")).toBe(list);
  expect(prevented).toBe(true);
});
// S-VI-17
 test("vietnamese_complete_fonts_come_first", async () => {
  renderWithApi(<FontPicker {...props} />);
  await open();
  const groups = within(screen.getByRole("listbox")).getAllByRole("group");
  expect(groups.map(group => group.getAttribute("aria-label"))).toEqual(["Full Vietnamese", "Missing Vietnamese marks"]);
  expect(within(groups[0]!).getByRole("option", { name: "Consolas" })).toBeInTheDocument();
  expect(within(groups[1]!).getByRole("option", { name: "Lucida Console" })).toBeInTheDocument();
 });
// S-VI-17
 test("terminal_list_is_monospace_unless_show_all", async () => {
  const { api, user } = renderWithApi(<FontPicker {...props} />);
  await open();
  expect(screen.queryByRole("option", { name: "Arial" })).not.toBeInTheDocument();
  await user.click(screen.getByRole("switch", { name: "Show all fonts" }));
  expect(await screen.findByRole("option", { name: "Arial" })).toBeInTheDocument();
  expect(api.calls.some(call => call.name === "settingsSet")).toBe(false);
 });
// S-VI-17
 test("ui_list_shows_every_font", async () => {
  const commit = vi.fn();
  const { user } = renderWithApi(<FontPicker {...props} kind="ui" value="" onCommit={commit} />);
  const input = await open();
  expect(input).toHaveValue("Inter");
  expect(screen.getByRole("option", { name: "Arial" })).toBeInTheDocument();
  expect(screen.queryByRole("switch")).not.toBeInTheDocument();
  await user.click(screen.getByRole("option", { name: /Inter.*Bundled/ }));
  expect(commit).toHaveBeenCalledWith("");
 });
// S-VI-17
 test("bundled_font_first_with_tag", async () => {
  renderWithApi(<FontPicker {...props} />);
  await open();
  expect(screen.getAllByRole("option")[0]).toHaveTextContent("JetBrains Mono");
  expect(screen.getAllByRole("option")[0]).toHaveTextContent("Bundled");
 });
// S-VI-17
 test("typed_name_still_saves", async () => {
  const commit = vi.fn().mockResolvedValue(true);
  const { user } = renderWithApi(<FontPicker {...props} onCommit={commit} />);
  const input = screen.getByRole("combobox");
  fireEvent.change(input, { target: { value: "  My Custom Font  " } });
  fireEvent.keyDown(input, { key: "Enter" });
  await waitFor(() => expect(commit).toHaveBeenCalledWith("My Custom Font"));
  await user.tab();
  expect(commit).toHaveBeenCalledTimes(1);
 });
// S-VI-17
 test("escape_restores_saved_value", async () => {
  const commit = vi.fn();
  renderWithApi(<FontPicker {...props} onCommit={commit} />);
  const input = await open();
  fireEvent.change(input, { target: { value: "Unsaved" } });
  fireEvent.keyDown(input, { key: "Escape" });
  expect(input).toHaveValue("JetBrains Mono");
  expect(input).toHaveAttribute("aria-expanded", "false");
  fireEvent.blur(input);
  expect(commit).not.toHaveBeenCalled();
 });
// S-VI-17
 test("preview_uses_font_size_and_row_height", async () => {
  renderWithApi(<FontPicker {...props} value="Consolas" />);
  const preview = screen.getByRole("region", { name: "Preview" });
  expect(preview).toHaveStyle({ fontFamily: '"Consolas", "JetBrains Mono", monospace', fontSize: "13px", lineHeight: "21px" });
  expect(preview).toHaveTextContent(t("settings.look23.sampleMarks"));
  expect(preview).toHaveTextContent(t("settings.look23.sampleCode"));
  const input = await open();
  fireEvent.keyDown(input, { key: "ArrowDown" });
  expect(input).toHaveAttribute("aria-activedescendant");
 });
// S-VI-17
 test("hint_names_fallback_for_missing_marks", async () => {
  renderWithApi(<FontPicker {...props} value="Lucida Console" />);
  await open();
  expect(screen.getByText(t("settings.look23.lacksMarks", { fallback: "JetBrains Mono" }))).toBeInTheDocument();
  expect(screen.queryByText(/isn't installed/)).not.toBeInTheDocument();
 });
// S-VI-17
 test("hint_for_font_not_installed", async () => {
  renderWithApi(<FontPicker {...props} value="Absent Font" />);
  await open();
  expect(screen.getByText(t("settings.look23.notInstalled", { name: "Absent Font", fallback: "JetBrains Mono" }))).toBeInTheDocument();
 });
// S-VI-17
 test("list_error_keeps_typing", async () => {
  const api = new FakeApi();
  api.failNext("fontsInstalled", "unavailable");
  const commit = vi.fn().mockResolvedValue(true);
  renderWithApi(<FontPicker {...props} onCommit={commit} />, api);
  const input = screen.getByRole("combobox");
  fireEvent.keyDown(input, { key: "ArrowDown" });
  expect(await screen.findByRole("alert")).toHaveTextContent(t("settings.look23.listError"));
  fireEvent.change(input, { target: { value: "Still Usable" } });
  fireEvent.keyDown(input, { key: "Enter" });
  await waitFor(() => expect(commit).toHaveBeenCalledWith("Still Usable"));
  fireEvent.keyDown(input, { key: "ArrowDown" });
  await waitFor(() => expect(api.calls.filter(call => call.name === "fontsInstalled")).toHaveLength(2));
  fireEvent.change(input, { target: { value: "" } });
  expect(await screen.findByRole("option", { name: "Consolas" })).toBeInTheDocument();
 });
// S-VI-17
 test("font_list_requested_once", async () => {
  const { api } = renderWithApi(<><FontPicker {...props} /><FontPicker {...props} id="ui-font" label="App font" kind="ui" value="" /></>);
  fireEvent.keyDown(screen.getByRole("combobox", { name: props.label }), { key: "ArrowDown" });
  fireEvent.keyDown(screen.getByRole("combobox", { name: "App font" }), { key: "ArrowDown" });
  await waitFor(() => expect(screen.getAllByRole("option", { name: "Consolas" })).toHaveLength(2));
  expect(api.calls.filter(call => call.name === "fontsInstalled")).toHaveLength(1);
 });
// S-VI-17
 test.each(["vi", "en"] as const)("combobox_name_contains_label %s", language => {
  setLanguage(language);
  renderWithApi(<FontPicker {...props} label={t("settings.t.font_family")} />);
  expect(screen.getByRole("combobox", { name: t("settings.t.font_family") })).toHaveAttribute("id", props.id);
 });
// S-VI-17: a refused write retains focus and the draft, pending input stays readable, and Enter retries without refocusing.
 test("refused_font_save_keeps_draft_and_retries_without_refocus", async () => {
  const write = vi.fn().mockResolvedValueOnce(false).mockResolvedValueOnce(true);
  function Row() {
    const [error, setError] = useState("");
    const [saved, setSaved] = useState(props.value);
    return <SettingsRow id={props.id} label={props.label} error={error}><FontPicker {...props} value={saved} onCommit={async value => {
      const ok = await write(value);
      setError(ok ? "" : "Write refused");
      if (ok) setSaved(value);
      return ok;
    }} /></SettingsRow>;
  }
  const { user } = renderWithApi(<Row />);
  const input = screen.getByRole("combobox");
  await user.click(input);
  fireEvent.change(input, { target: { value: "Custom Font" } });
  await user.keyboard("{Enter}");
  expect(await screen.findByRole("alert")).toHaveTextContent("Write refused");
  expect(input).toHaveValue("Custom Font");
  expect(input).toHaveFocus();
  await user.keyboard("{Enter}");
  await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
  expect(write).toHaveBeenCalledTimes(2);
  let finish!: (ok: boolean) => void;
  write.mockImplementationOnce(() => new Promise<boolean>(resolve => { finish = resolve; }));
  fireEvent.change(input, { target: { value: "Held Font" } });
  await user.keyboard("{Enter}");
  expect(input).not.toBeDisabled();
  expect(input).toHaveAttribute("readonly");
  expect(input).toHaveAttribute("aria-busy", "true");
  await user.keyboard("{Enter}");
  expect(write).toHaveBeenCalledTimes(3);
  await act(async () => finish(true));
 });
// S-VI-17
 test("keyboard_active_option_stays_visible", async () => {
  const scroll = vi.fn();
  const original = HTMLElement.prototype.scrollIntoView;
  HTMLElement.prototype.scrollIntoView = scroll;
  try {
    renderWithApi(<FontPicker {...props} />);
    const input = await open();
    fireEvent.keyDown(input, { key: "ArrowDown" });
    const active = document.getElementById(input.getAttribute("aria-activedescendant")!);
    expect(active).toHaveAttribute("role", "option");
    expect(scroll).toHaveBeenLastCalledWith({ block: "nearest" });
    expect(scroll.mock.instances.at(-1)).toBe(active);
  } finally { HTMLElement.prototype.scrollIntoView = original; }
 });
// S-VI-17
 test("leaving_picker_after_show_all_keeps_typed_commit", async () => {
  const commit = vi.fn().mockResolvedValue(true);
  const { user } = renderWithApi(<><FontPicker {...props} onCommit={commit} /><button>Outside</button></>);
  const input = screen.getByRole("combobox");
  await user.click(input);
  fireEvent.change(input, { target: { value: "  Custom Family  " } });
  await user.click(screen.getByRole("switch", { name: "Show all fonts" }));
  expect(commit).not.toHaveBeenCalled();
  await user.click(screen.getByRole("button", { name: "Outside" }));
  await waitFor(() => expect(commit).toHaveBeenCalledWith("Custom Family"));
 });
// S-VI-17
 test("click_reopens_list_while_input_keeps_focus", async () => {
  const { user } = renderWithApi(<FontPicker {...props} />);
  const input = screen.getByRole("combobox");
  await user.click(input);
  await screen.findByRole("option", { name: "Consolas" });
  await user.keyboard("{Escape}");
  expect(input).toHaveFocus();
  expect(input).toHaveAttribute("aria-expanded", "false");
  await user.click(input);
  expect(input).toHaveAttribute("aria-expanded", "true");
  expect(screen.getByRole("option", { name: "Consolas" })).toBeInTheDocument();
 });
// S-VI-17
 test("first_arrow_up_selects_last_option", async () => {
  const { user } = renderWithApi(<FontPicker {...props} />);
  const input = screen.getByRole("combobox");
  await user.click(input); await screen.findByRole("option", { name: "Consolas" });
  await user.keyboard("{ArrowUp}");
  const options = screen.getAllByRole("option");
  expect(input).toHaveAttribute("aria-activedescendant", options.at(-1)!.id);
 });

// S-VI-9 (M20-T20): the "show all fonts" switch sits under the field at every width. Beside it, the Vietnamese label ("Hiện mọi phông") left
// the field 127 px at 1440x900, and "JetBrains Mono" (needs about 130 px with its padding) read "JetBrains Monc"; English fitted by 2 px.
test("font_picker_switch_never_shares_the_line_with_the_field", () => {
  const outsideMedia = fontsCss.replace(/@media[^{]*\{(?:[^{}]*\{[^{}]*\})*[^{}]*\}/g, "");
  expect(/\.font-picker-field\s*\{([^}]*)\}/.exec(outsideMedia)?.[1]).toMatch(/flex-wrap:\s*wrap/);
  expect(/\.font-picker-all\s*\{([^}]*)\}/.exec(outsideMedia)?.[1]).toMatch(/width:\s*100%/);
});
