import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import App from "../../app/App";
import { setLanguage, t } from "../../i18n";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { anyOpen } from "../../ui/overlay";
import { Palette } from "./Palette";

// S-RS-20
test("palette_offers_reload_window", async () => {
  setLanguage("en");
  const reload = vi.fn();
  vi.stubGlobal("location", { reload });
  try {
    const { user } = renderWithApi(<Palette />);
    act(() => useUi.getState().setPaletteOpen(true));
    await user.type(screen.getByRole("combobox"), "Reload window");
    expect(screen.getByRole("option", { name: /^Reload window ·/ })).toHaveTextContent("Your sessions keep running.");
    await user.keyboard("{Enter}");
    expect(reload).toHaveBeenCalledOnce();
    expect(useUi.getState().paletteOpen).toBe(false);
  } finally { vi.unstubAllGlobals(); }
});

// S-SE-14: no-match copy must describe conversation search in each language.
test.each([
  ["en", "No conversation matches."],
  ["vi", "Không có hội thoại nào khớp."],
] as const)("contents mode gives localized no-match copy in %s", async (language, noMatch) => {
  setLanguage(language);
  const { user } = renderWithApi(<Palette />);
  act(() => useUi.getState().setPaletteOpen(true, "contents"));
  await user.type(screen.getByRole("combobox"), "unmatched conversation");
  expect(screen.getByText(noMatch)).toHaveClass("palette-empty");
  setLanguage("vi");
});

// S-SE-14: contents is a store-owned mode with guidance for both empty states.
test.each([
  ["en", "Type to search the text of your agent conversations.", "No conversation matches."],
  ["vi", "Nhập để tìm trong nội dung hội thoại với agent.", "Không có hội thoại nào khớp."],
] as const)("contents mode gives localized guidance in %s and normal reopening restores groups", async (language, hint, noMatch) => {
  setLanguage(language);
  const { user } = renderWithApi(<Palette />);
  act(() => useUi.getState().setPaletteOpen(true, "contents"));
  expect(screen.getByRole("combobox")).toHaveAccessibleName(t("settings.s.contents"));
  expect(screen.getByText(hint)).toHaveClass("palette-empty");
  expect(screen.queryByRole("group", { name: t("palette.actions") })).not.toBeInTheDocument();
  await user.type(screen.getByRole("combobox"), "unmatched conversation");
  expect(screen.getByText(noMatch)).toHaveClass("palette-empty");
  await user.keyboard("{Escape}");
  act(() => useUi.getState().setPaletteOpen(true));
  expect(screen.getByRole("combobox")).toHaveAccessibleName(t("palette.title"));
  expect(screen.getByRole("group", { name: t("palette.actions") })).toBeInTheDocument();
  setLanguage("vi");
});

async function open() {
  const result = renderWithApi(<App />);
  await screen.findByRole("button", { name: new RegExp(t("titlebar.commands")) });
  await result.user.keyboard("{Control>}k{/Control}");
  return { ...result, input: screen.getByRole("combobox") };
}

// S-PA-1, S-PA-3
test("ctrl_k_opens_and_enter_runs_selected", async () => {
  const { user, input } = await open();
  expect(input).toHaveFocus();
  expect(input).toHaveAttribute("aria-controls", screen.getByRole("listbox").id);
  await user.type(input, "thong bao");
  await user.keyboard("{Enter}");
  expect(useUi.getState()).toMatchObject({ view: "settings", settingsSection: "notifications", paletteOpen: false });
  expect(anyOpen()).toBe(false);
});

// S-PA-3
test("arrow_keys_wrap", async () => {
  const { user, input } = await open();
  const rows = screen.getAllByRole("option");
  await user.keyboard("{ArrowUp}");
  expect(rows.at(-1)).toHaveAttribute("aria-selected", "true");
  await user.keyboard("{ArrowDown}");
  expect(rows[0]).toHaveAttribute("aria-selected", "true");
  await user.keyboard("{ArrowDown}");
  expect(rows[1]).toHaveAttribute("aria-selected", "true");
  await user.type(input, "thong bao");
  expect(screen.getAllByRole("option")[0]).toHaveAttribute("aria-selected", "true");
});

// S-PA-3
test("esc_closes_and_ctrl_n_blocked_while_open", async () => {
  const { user } = await open();
  expect(anyOpen()).toBe(true);
  await user.keyboard("{Control>}n{/Control}");
  expect(useUi.getState().createDialog.open).toBe(false);
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
  expect(anyOpen()).toBe(false);
});

// M22-T01m: the palette item of the commands menu opens it once the menu has closed; focus comes back to the "…"
test("commands_menu_palette_obeys_overlay_guard_and_ctrl_k_works_in_input", async () => {
  const { user } = renderWithApi(<App />);
  const more = await screen.findByRole("button", { name: t("titlebar.commands") });
  await user.keyboard("{Control>}n{/Control}");
  const box = within(screen.getByRole("dialog")).getByPlaceholderText(t("create.phSmart"));
  await user.click(box);
  await user.keyboard("{Control>}k{/Control}");
  expect(useUi.getState().paletteOpen).toBe(false);
  await user.keyboard("{Escape}");
  await user.click(more);
  await user.click(screen.getByRole("menuitem", { name: t("titlebar.palette") }));
  await waitFor(() => expect(screen.getByRole("combobox")).toHaveFocus());
  await user.keyboard("{Escape}");
  expect(more).toHaveFocus();
});

// S-PA-1, S-CW-1
test("hover_selects_click_runs_and_create_preserves_query", async () => {
  const { user, input } = await open();
  await user.type(input, "  new workspace ");
  const row = screen.getAllByRole("option").at(-1)!;
  await user.hover(row);
  expect(row).toHaveAttribute("aria-selected", "true");
  await user.click(row);
  expect(useUi.getState()).toMatchObject({ paletteOpen: false, createDialog: { open: true, name: "new workspace" } });
});

// S-PA-1
test("session_and_project_rows_navigate", async () => {
  const { user, input } = await open();
  await user.type(input, "day nhanh len remote");
  await user.keyboard("{Enter}");
  expect(useUi.getState().currentSessionId).toBe("s-perm");
  // Open from a focused text field outside overlays.
  const field = document.createElement("input");
  document.body.append(field);
  field.focus();
  await user.keyboard("{Control>}k{/Control}");
  field.remove();
  await user.type(screen.getByRole("combobox"), "Project C");
  await user.click(screen.getByRole("option", { name: /Project C.*C:\\/ }));
  expect(useUi.getState().openProjects.has("c")).toBe(true);
  expect(useUi.getState().sidebarCollapsed).toBe(false);
});

test("empty_palette_and_backdrop_close", async () => {
  renderWithApi(<Palette />);
  act(() => useUi.getState().setPaletteOpen(true));
  // The actions group is always present, so an empty query never shows palette.empty.
  expect(screen.queryByText(t("palette.empty"))).toBeNull();
  const dialog = screen.getByRole("dialog");
  const { default: userEvent } = await import("@testing-library/user-event");
  await userEvent.click(dialog.parentElement!);
  expect(useUi.getState().paletteOpen).toBe(false);
});

// S-PA-3: "footer shows the keys"
test("the footer says which keys move, open and close", async () => {
  const { user } = await open();
  const footer = document.querySelector(".palette-footer")!;
  // M28-T09: with no query, 1–9 pick a row
  expect([...footer.querySelectorAll("kbd")].map(k => k.textContent)).toEqual(["↑", "↓", "Enter", "1–9", "Esc"]);
  expect(footer).toHaveTextContent(`${t("palette.move")}`);
  expect(footer).toHaveTextContent(`${t("palette.open")}`);
  expect(footer).toHaveTextContent(`${t("palette.pick")}`);
  expect(footer).toHaveTextContent(`${t("palette.close")}`);
  await user.type(screen.getByRole("combobox"), "x");
  expect(footer.querySelectorAll(".kbd")).toHaveLength(4);
});

// S-PA-1: group labels already identify kinds until a search mixes results.
test("P7 kind badges are absent from grouped browsing", async () => {
  await open();
  expect(document.querySelectorAll(".palette-badge")).toHaveLength(0);
});

// Chromium, and so the WebView2 the app runs in, now answers scrollIntoView() with a Promise. An effect that hands that
// back is not a clean-up function: React threw "destroy is not a function" and the whole window went blank.
// S-PA-3: "↑↓ move (wraps)"
test("moving, typing and closing keep working where scrollIntoView answers with a Promise", async () => {
  const original = Element.prototype.scrollIntoView;
  Element.prototype.scrollIntoView = (() => Promise.resolve()) as unknown as Element["scrollIntoView"];
  const errors = vi.spyOn(console, "error").mockImplementation(() => {});
  try {
    const { user, input } = await open();
    await user.keyboard("{ArrowDown}{ArrowDown}");
    await user.type(input, "thong bao");
    await user.keyboard("{ArrowUp}{Escape}");
    expect(errors.mock.calls.map(c => String(c[0]).slice(0, 80))).toEqual([]);
    expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
    expect(screen.getByRole("banner")).toBeInTheDocument(); // the app is still on screen
  } finally {
    Element.prototype.scrollIntoView = original;
    errors.mockRestore();
  }
});

test.each(["", "1"])("limits the UI switch to internal builds (%s)", async internal => {
  vi.stubEnv("VITE_INTERNAL_BUILD", internal);
  const reload = vi.fn();
  try {
    setLanguage("vi");
    const { user } = renderWithApi(<Palette />);
    act(() => useUi.getState().setPaletteOpen(true));
    await user.type(screen.getByRole("combobox"), "Giao diện mới");
    const item = screen.queryByRole("option", { name: /^Giao diện mới/ });
    expect(Boolean(item)).toBe(Boolean(internal));
    if (internal) {
      vi.stubGlobal("location", { reload });
      await user.click(item!);
      expect(localStorage.getItem("termplex.internal.ui")).toBe("next");
      expect(reload).toHaveBeenCalledOnce();
    }
  } finally {
    vi.unstubAllGlobals();
    vi.unstubAllEnvs();
    localStorage.removeItem("termplex.internal.ui");
  }
});
