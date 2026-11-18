import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../../../../i18n";
import { useSettings } from "../../../../state/settings";
import { useUi } from "../../../../state/ui";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../SettingsPage";
import { settingsRegistry } from "../../registry";
import css from "./shortcuts.css?raw";
import en from "../../../../i18n/settings/k.en";
import viCopy from "../../../../i18n/settings/k.vi";
import App from "../../../../app/App";
import { FakeApi } from "../../../../ipc/fake";
import { shortcutActions } from "./actions";

beforeEach(() => setLanguage("en"));

const PALETTE = "Jump to sessions, projects and settings";
const change = (name = PALETTE) => screen.getByRole("button", { name: `Change shortcut for ${name}` });

// S-SE-6
it("records Ctrl+Shift+K and writes the complete shortcuts block", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await user.click(await screen.findByRole("button", { name: `Change shortcut for ${PALETTE}` }));
  expect(change()).toHaveAttribute("data-settings-key-recorder", "armed");
  fireEvent.keyDown(change(), { key: "K", ctrlKey: true, shiftKey: true });
  await waitFor(() => expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ shortcuts: { bindings: { palette: ["Ctrl+Shift+K"] }, terminal_policy: "app_first" } }] }));
  expect(await screen.findByText("Ctrl+Shift+K")).toHaveClass("kbd");
});

// S-SE-6
it.each([{ key: "x" }, { key: "Delete", ctrlKey: true, altKey: true }])("rejects a reserved chord inline without saving: %j", async chord => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await user.click(await screen.findByRole("button", { name: `Change shortcut for ${PALETTE}` }));
  fireEvent.keyDown(change(), chord);
  expect(screen.getByRole("alert")).toHaveTextContent("Choose a shortcut with Ctrl, Alt or Meta; system shortcuts are reserved.");
  expect(change()).toHaveAttribute("data-settings-key-recorder", "armed");
  expect(api.calls.filter(c => c.name === "settingsSet")).toHaveLength(0);
  expect(screen.getByText("Ctrl+K")).toBeInTheDocument();
});

// S-SE-6
it("shows who owns a conflicting chord and blocks saving it", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await user.click(await screen.findByRole("button", { name: `Change shortcut for ${PALETTE}` }));
  fireEvent.keyDown(change(), { key: "n", ctrlKey: true });
  expect(screen.getByRole("alert")).toHaveTextContent("Used by Create worktree");
  expect(api.calls.filter(c => c.name === "settingsSet")).toHaveLength(0);
});

// S-SE-6
it.each([
  { key: "0", code: "Digit0", ctrlKey: true },
  { key: "=", code: "Equal", ctrlKey: true },
  { key: "-", code: "Minus", ctrlKey: true },
])("rejects Ctrl+$key for New Claude session because it is used by Interface zoom", async chord => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  const button = await screen.findByRole("button", { name: "Change shortcut for New Claude session" });
  await user.click(button);
  fireEvent.keyDown(button, chord);
  expect(screen.getByRole("alert")).toHaveTextContent("Used by Interface zoom");
  expect(api.calls.filter(call => call.name === "settingsSet")).toHaveLength(0);
});

// S-SE-6
it("Backspace disables and Reset restores the default while retaining unrelated settings", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await screen.findByText("Ctrl+K");
  act(() => useSettings.getState().set({ ...api.seed.settings, shortcuts: { bindings: { sidebar: ["Alt+B"] }, terminal_policy: "terminal_first" } }));
  await user.click(change());
  fireEvent.keyDown(change(), { key: "Backspace" });
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts.bindings.palette).toEqual([]));
  await user.click(screen.getByRole("button", { name: `Reset ${PALETTE} to default` }));
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts).toEqual({ bindings: { sidebar: ["Alt+B"] }, terminal_policy: "terminal_first" }));
  expect(screen.getByText("Ctrl+K")).toBeInTheDocument();
});

// S-SE-6
it("a failed save leaves the previous binding and shows the backend error", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await user.click(await screen.findByRole("button", { name: `Change shortcut for ${PALETTE}` }));
  api.failNext("settingsSet", "invalid shortcut combo: Ctrl+Shift+K");
  fireEvent.keyDown(change(), { key: "K", ctrlKey: true, shiftKey: true });
  expect(await screen.findByRole("alert")).toHaveTextContent("invalid shortcut combo: Ctrl+Shift+K");
  expect(screen.getByText("Ctrl+K")).toBeInTheDocument();
  expect(useSettings.getState().settings?.shortcuts.bindings.palette).toBeUndefined();
});

// S-SE-6
it("filters unassigned rows, searches in both languages and saves terminal policy", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await user.click(await screen.findByRole("radio", { name: "Unassigned" }));
  expect(screen.getByText(PALETTE)).not.toBeVisible();
  await user.click(screen.getByRole("radio", { name: "All" }));
  await user.type(screen.getByRole("searchbox", { name: "Find shortcuts" }), "bảng lệnh");
  expect(screen.getByText(PALETTE)).toBeInTheDocument();
  expect(screen.getByText("Create worktree")).not.toBeVisible();
  await user.click(screen.getByRole("radio", { name: "Terminal first" }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ shortcuts: { bindings: {}, terminal_policy: "terminal_first" } }] }));
});

// S-SE-6
it("Escape cancels recording, then a second Escape leaves Settings", async () => {
  const { user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  act(() => useUi.setState({ view: "settings" }));
  await user.click(await screen.findByRole("button", { name: `Change shortcut for ${PALETTE}` }));
  fireEvent.keyDown(change(), { key: "Escape" });
  expect(change()).not.toHaveAttribute("data-settings-key-recorder", "armed");
  expect(useUi.getState().view).toBe("settings");
  fireEvent.keyDown(change(), { key: "Escape" });
  expect(useUi.getState().view).toBe("chat");
});

// S-SE-6
it("modified/conflict filters reflect persisted bindings and all rows have bilingual search entries", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await screen.findByText("Ctrl+K");
  act(() => useSettings.getState().set({ ...api.seed.settings, shortcuts: { bindings: { palette: ["Ctrl+N"] }, terminal_policy: "app_first" } }));
  await user.click(screen.getByRole("radio", { name: "Modified" }));
  expect(screen.getByText(PALETTE)).toBeInTheDocument();
  expect(screen.getByText("Create worktree")).not.toBeVisible();
  await user.click(screen.getByRole("radio", { name: "Conflicts" }));
  expect(screen.getByText(PALETTE)).toBeInTheDocument();
  expect(screen.getByText("Create worktree")).toBeInTheDocument();
  expect(screen.getByText("Toggle sidebar")).not.toBeVisible();
  const entries = settingsRegistry.panes.find(p => p.id === "shortcuts")!.entries;
  expect(entries).toHaveLength(19);
  expect(entries).toContainEqual(expect.objectContaining({ titleKey: "settings.shortcut.open-database" }));
  expect(entries.every(entry => (entry.keywords?.length ?? 0) >= 3)).toBe(true);
  const filters = screen.getByRole("radiogroup", { name: "Shortcut status filters" });
  expect(within(filters).getByRole("radio", { name: "Conflicts" })).toHaveAttribute("aria-checked", "true");
});

// S-SE-6
it("combo and recorder boxes have fixed widths in every state (C1), with shared primitives and translated labels", async () => {
  const { user, container } = renderWithApi(<><style>{css}</style><SettingsPage initialSection="shortcuts" /></>);
  const button = await screen.findByRole("button", { name: `Change shortcut for ${PALETTE}` });
  const before = getComputedStyle(button).width;
  expect(before).toBe("96px");
  await user.click(button);
  expect(getComputedStyle(button).width).toBe(before);
  expect(button).toHaveClass("btn", "btn-outline", "btn-xs");
  expect(css).toMatch(/\.shortcuts-combos\s*\{[^}]*width:\s*160px/);
  expect(css).toContain("font-variant-numeric: tabular-nums");
  expect(css.startsWith("/* @scale-checked */")).toBe(true);
  expect(container.querySelector("[title]")).toBeNull();
  expect(Object.keys(en).sort()).toEqual(Object.keys(viCopy).sort());
  act(() => setLanguage("vi"));
  expect(screen.getByRole("radio", { name: "Đã đổi" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Đổi phím tắt cho Chuyển tới phiên, dự án và cài đặt" })).toHaveTextContent("Nhấn phím…");
  expect(container.textContent).not.toMatch(/Orca/);
});

// S-SE-6
it("changing an alternate paired binding keeps the other slot", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  const button = await screen.findByRole("button", { name: "Change D shortcut for Allow / deny permission" });
  await user.click(button);
  fireEvent.keyDown(button, { key: "Y", ctrlKey: true, shiftKey: true });
  await waitFor(() => expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ shortcuts: { bindings: { permission: ["A", "Ctrl+Shift+Y"] }, terminal_policy: "app_first" } }] }));
});

// S-SE-6
it("paired commands cannot give both handlers the same shortcut", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await user.click(await screen.findByRole("button", { name: "Change A shortcut for Allow / deny permission" }));
  fireEvent.keyDown(window, { key: "Y", ctrlKey: true });
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts.bindings.permission).toEqual(["Ctrl+Y", "D"]));
  const deny = screen.getByRole("button", { name: "Change D shortcut for Allow / deny permission" });
  await user.click(deny);
  const writes = api.calls.filter(call => call.name === "settingsSet").length;
  fireEvent.keyDown(deny, { key: "y", ctrlKey: true });
  expect(screen.getByRole("alert")).toHaveTextContent("Used by Allow / deny permission");
  expect(api.calls.filter(call => call.name === "settingsSet")).toHaveLength(writes);
});

// S-SE-6
it("a deep-link reveal clears local filters and reveals the target row", async () => {
  const { user, container } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await user.click(await screen.findByRole("radio", { name: "Unassigned" }));
  const row = container.querySelector('[data-settings-section="shortcut.0"]')!;
  expect(row).not.toBeVisible();
  act(() => useUi.getState().openSettingsTarget({ pane: "shortcuts", sectionId: "shortcut.0" }));
  expect(row).toBeVisible();
  expect(row).toHaveClass("settings-target-highlight");
});

// S-SE-6
it("the mounted app opens its actual palette with the rebound chord and stops using Ctrl+K", async () => {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  const { user } = renderWithApi(<App />, api);
  await screen.findByTestId("shell-empty");
  act(() => useUi.getState().openSettings("shortcuts"));
  await user.click(await screen.findByRole("button", { name: `Change shortcut for ${PALETTE}` }));
  fireEvent.keyDown(change(), { key: "K", ctrlKey: true, shiftKey: true });
  await waitFor(() => expect(useSettings.getState().settings?.shortcuts.bindings.palette).toEqual(["Ctrl+Shift+K"]));
  act(() => useUi.getState().closeSettings());
  fireEvent.keyDown(window, { key: "k", ctrlKey: true });
  expect(screen.queryByRole("dialog", { name: "Jump to…" })).toBeNull();
  fireEvent.keyDown(window, { key: "K", ctrlKey: true, shiftKey: true });
  expect(await screen.findByRole("dialog", { name: "Jump to…" })).toBeInTheDocument();
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog", { name: "Jump to…" })).toBeNull();
});

// S-SE-6: rows whose consumer does not read bindings yet are shown, not offered for rebinding
it("send and steer show their keys without a Change button", async () => {
  setLanguage("en");
  renderWithApi(<SettingsPage initialSection="shortcuts" />);
  await screen.findByRole("button", { name: `Change shortcut for ${PALETTE}` });
  for (const id of ["send", "steer"]) {
    const row = document.querySelector(`[data-settings-section="${shortcutActions.find(a => a.id === id)!.rowId}"]`)!;
    expect(row.querySelector(".shortcuts-change")).toBeNull();
    expect(row.querySelector("kbd")).not.toBeNull();
  }
});

// S-GL-4
it("shows session controls, displays arrow glyphs, and records and resets unassigned agent shortcuts", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="shortcuts" />);
  expect(await screen.findByText("Previous / next session")).toBeVisible();
  expect(screen.getByText("Ctrl+Shift+↑")).toHaveClass("kbd");
  expect(screen.getByText("Ctrl+Shift+↓")).toHaveClass("kbd");
  expect(screen.getByText("Open session 1–9")).toBeVisible();
  expect(screen.getByText("Focus the session list")).toBeVisible();
  expect(screen.getByText("Go to file")).toBeVisible();
  for (const name of ["New Claude session", "New Codex session"]) {
    expect(within(screen.getByText(name).closest("[data-row]") as HTMLElement).getByText("Unassigned")).toBeVisible();
  }

  const claude = "New Claude session";
  await user.click(change(claude));
  fireEvent.keyDown(change(claude), { key: "p", ctrlKey: true });
  expect(screen.getByRole("alert")).toHaveTextContent("Used by Go to file");
  fireEvent.keyDown(change(claude), { key: ")", code: "Digit0", ctrlKey: true, shiftKey: true });
  expect(screen.getByRole("alert")).toHaveTextContent("Used by Focus the session list");
  expect(api.calls.filter(call => call.name === "settingsSet")).toHaveLength(0);
  fireEvent.keyDown(change(claude), { key: "ArrowLeft", ctrlKey: true });
  expect(await screen.findByText("Ctrl+←")).toHaveClass("kbd");
  expect(useSettings.getState().settings?.shortcuts.bindings["new-claude-session"]).toEqual(["Ctrl+ArrowLeft"]);
  await user.click(screen.getByRole("button", { name: `Reset ${claude} to default` }));
  await waitFor(() => expect(within(screen.getByText(claude).closest("[data-row]") as HTMLElement).getByText("Unassigned")).toBeVisible());
  act(() => setLanguage("vi"));
  for (const label of ["Phiên trước / phiên sau", "Mở phiên số 1–9", "Chuyển tới danh sách phiên", "Đi tới tệp", "Phiên Claude mới", "Phiên Codex mới"]) {
    expect(screen.getByText(label)).toBeVisible();
  }
});
