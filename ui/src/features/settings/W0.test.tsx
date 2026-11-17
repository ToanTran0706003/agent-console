import { act, fireEvent, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { SettingsPage } from "./SettingsPage";
import { createSettingsRegistry } from "./registry";
import { Disclosure } from "./primitives/Disclosure";
import { SearchableSetting } from "./primitives/SearchableSetting";
import { useSettingsBlock } from "./useSettingsBlock";
import { useSettings } from "../../state/settings";
import css from "./settings.css?raw";

beforeEach(() => setLanguage("en"));

// S-SE-2
it("S-SE-2 Back and X leave Settings", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  act(() => useUi.setState({ view: "settings" }));
  await user.click(screen.getByRole("button", { name: "Back to app" }));
  expect(useUi.getState().view).toBe("chat");
  act(() => useUi.setState({ view: "settings" }));
  await user.click(screen.getByRole("button", { name: "Close settings" }));
  expect(useUi.getState().view).toBe("chat");
});

// S-SE-2
it("S-SE-2 Escape leaves Settings unless a dialog or key recorder owns it", async () => {
  renderWithApi(<SettingsPage />);
  await screen.findByLabelText("Permission timeout (minutes)");
  act(() => useUi.setState({ view: "settings" }));
  const dialog = document.createElement("div");
  dialog.setAttribute("role", "dialog");
  document.body.append(dialog);
  fireEvent.keyDown(window, { key: "Escape" });
  expect(useUi.getState().view).toBe("settings");
  dialog.remove();
  const recorder = document.createElement("button");
  recorder.dataset.settingsKeyRecorder = "armed";
  document.body.append(recorder);
  fireEvent.keyDown(window, { key: "Escape" });
  expect(useUi.getState().view).toBe("settings");
  recorder.remove();
  fireEvent.keyDown(window, { key: "Escape" });
  expect(useUi.getState().view).toBe("chat");
});

// S-SE-2
it("S-SE-2 search is a combobox, Ctrl F selects it, and content never filters", async () => {
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />);
  await screen.findByLabelText("Default agent");
  const search = screen.getByRole("combobox", { name: "Search settings" });
  await user.type(search, "notification");
  expect(screen.getByLabelText("Default agent")).toBeInTheDocument();
  await user.keyboard("{Control>}f{/Control}");
  expect(search).toHaveFocus();
  expect((search as HTMLInputElement).selectionStart).toBe(0);
  expect((search as HTMLInputElement).selectionEnd).toBe("notification".length);
});

// S-SE-2
it("S-SE-2 fake seeds and replaces settings blocks without retaining old fields", async () => {
  const api = new FakeApi();
  expect(await api.settingsGet()).toMatchObject({ terminal: {}, network: {}, agents_launch: {}, chat: {}, appearance: {}, statusbar: {}, notifications: {}, general: {}, quick_commands: {}, source_control: {}, worktree: {}, cleanup: {}, usage: {}, shortcuts: {} });
  const changed = vi.fn();
  api.on("settings-changed", changed);
  await api.settingsSet({ terminal: { old: true, keep: true } } as never);
  const result = await api.settingsSet({ terminal: { keep: false } } as never);
  expect(result).toMatchObject({ terminal: { keep: false }, network: {} });
  expect((result as unknown as { terminal: object }).terminal).not.toHaveProperty("old");
  expect(changed).toHaveBeenLastCalledWith(result);
});

function injectedRegistry() {
  return createSettingsRegistry({
    "./panes/foo/index.tsx": { pane: {
      id: "foo", group: "interface", icon: "sun", titleKey: "settings.section.appearance", descKey: "settings.pane.appearance.description",
      entries: [{ id: "font", titleKey: "settings.uiScale", keywords: ["font", "phông chữ"] }],
      Component: () => <Disclosure title="Advanced"><SearchableSetting id="font" title="Interface scale"><p>Font setting</p></SearchableSetting></Disclosure>,
    } },
    "./panes/extra/contrib.tsx": { contributions: [{ pane: "foo", group: "settings.section.general", order: 1,
      entries: [{ id: "extra", titleKey: "settings.timeout", keywords: ["timeout"] }],
      Rows: () => <SearchableSetting id="extra" title="Permission timeout"><p>Contributed setting</p></SearchableSetting>,
    }] },
  });
}

// S-SE-2
it("S-SE-2 an injected pane and contribution appear without a central pane import, and empty nav groups disappear", async () => {
  const { user } = renderWithApi(<SettingsPage registry={injectedRegistry()} />);
  const nav = screen.getByRole("navigation", { name: "Settings" });
  expect(nav.querySelectorAll("[role=group]")).toHaveLength(1);
  expect(screen.queryByRole("group", { name: "Advanced" })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Appearance" }));
  expect(await screen.findByText("Contributed setting")).toBeInTheDocument();
  expect(screen.getByText("Font setting")).not.toBeVisible();
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "timeout");
  expect(await screen.findByRole("option", { name: /Permission timeout/ })).toBeInTheDocument();
});

// S-SE-2
it("S-SE-2 Enter jumps to the result, reveals its disclosure and removes the highlight after 3 seconds", async () => {
  const original = Element.prototype.scrollIntoView;
  const scroll = vi.fn();
  Element.prototype.scrollIntoView = scroll;
  try {
    const { user, container } = renderWithApi(<SettingsPage registry={injectedRegistry()} />);
    await screen.findByText("Contributed setting");
    const search = screen.getByRole("combobox", { name: "Search settings" });
    await user.type(search, "font");
    await screen.findByRole("option", { name: /Interface scale/ });
    vi.useFakeTimers();
    fireEvent.keyDown(search, { key: "ArrowUp" });
    expect(screen.getByRole("option", { name: /Interface scale/ })).toHaveAttribute("aria-selected", "true");
    fireEvent.keyDown(search, { key: "ArrowDown" });
    fireEvent.keyDown(search, { key: "Enter" });
    const row = container.querySelector('[data-settings-section="font"]')!;
    expect(row).toHaveClass("settings-target-highlight");
    expect(screen.getByText("Font setting")).toBeVisible();
    expect(scroll).toHaveBeenCalled();
    act(() => vi.advanceTimersByTime(2999));
    expect(row).toHaveClass("settings-target-highlight");
    act(() => vi.advanceTimersByTime(1));
    expect(row).not.toHaveClass("settings-target-highlight");
  } finally { vi.useRealTimers(); Element.prototype.scrollIntoView = original; }
});

// S-SE-2
it("S-SE-2 a deep link selects a pane, opens a collapsed disclosure and delivers its intent", async () => {
  const { container } = renderWithApi(<SettingsPage registry={injectedRegistry()} />);
  await screen.findByText("Contributed setting");
  const reveal = vi.fn();
  container.addEventListener("settings-target-reveal", reveal);
  act(() => useUi.getState().openSettingsTarget({ pane: "foo", sectionId: "font", intent: "edit" }));
  expect(screen.getByText("Font setting")).toBeVisible();
  expect(container.querySelector('[data-settings-section="font"]')).toHaveClass("settings-target-highlight");
  expect(reveal.mock.calls[0]![0].detail).toEqual({ pane: "foo", sectionId: "font", intent: "edit" });
  expect(useUi.getState().settingsTarget).toBeNull();
});

// S-SE-2
it("S-SE-2 openSettings remains an alias and closing restores the previous view", () => {
  renderWithApi(<SettingsPage />);
  act(() => {
    useUi.getState().setView("grid");
    useUi.getState().openSettings("agents");
  });
  expect(useUi.getState()).toMatchObject({ view: "settings", settingsSection: "agents" });
  fireEvent.click(screen.getByRole("button", { name: "Back to app" }));
  expect(useUi.getState().view).toBe("grid");
});

function BlockProbe() {
  const [value, patch] = useSettingsBlock("terminal");
  return <><output aria-label="block">{JSON.stringify(value)}</output><button onClick={() => void patch({ next: true })}>Replace</button></>;
}

// S-SE-2
it("S-SE-2 useSettingsBlock writes a complete block and updates from the response", async () => {
  const { api, user } = renderWithApi(<BlockProbe />);
  act(() => useSettings.getState().set({ ...api.seed.settings, terminal: { old: true } } as never));
  expect(screen.getByLabelText("block")).toHaveTextContent('{"old":true}');
  await user.click(screen.getByRole("button", { name: "Replace" }));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ terminal: { next: true } }] });
  expect(screen.getByLabelText("block")).toHaveTextContent('{"next":true}');
});

// S-SE-2
it("S-SE-2 C1 chrome and controls have fixed widths and the column is capped at 784px", () => {
  expect(css).toMatch(/\.settings-sidebar\s*\{[^}]*width:\s*280px/);
  expect(css).toMatch(/\.settings-column\s*\{[^}]*max-width:\s*784px/);
  expect(css).toMatch(/\.settings-control\s*\{[^}]*width:\s*280px/);
  expect(css).toContain("font-variant-numeric: tabular-nums");
  expect(css).toContain("scrollbar-gutter: stable");
  expect(css.startsWith("/* @scale-checked */")).toBe(true);
});
