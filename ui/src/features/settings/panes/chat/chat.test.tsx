import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { en, setLanguage, t, vi } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { SETTINGS_BLOCK_DEFAULTS } from "../../../../ipc/seed";
import { useSettings } from "../../../../state/settings";
import { renderWithApi } from "../../../../test/render";
import { buildSettingsIndex, searchSettings } from "../../filter";
import { settingsRegistry } from "../../registry";
import { SettingsPage } from "../../SettingsPage";

// S-SE-7
describe("S-SE-7 Chat settings", () => {
  it("registers after Appearance with bilingual keywords and a description on every row", async () => {
    setLanguage("en");
    const pane = settingsRegistry.panes.find(p => p.id === "chat");
    expect(pane).toBeDefined();
    expect(pane?.group).toBe("interface");
    const interfaces = settingsRegistry.panes.filter(p => p.group === "interface");
    expect(interfaces[interfaces.findIndex(p => p.id === "appearance") + 1]?.id).toBe("chat");
    const { container } = renderWithApi(<SettingsPage initialSection="chat" />);
    await screen.findByRole("spinbutton", { name: "Text size" });
    expect(container.querySelectorAll("[data-settings-group-card]")).toHaveLength(3);
    for (const entry of pane!.entries) {
      expect(entry.descKey, entry.id).toBeTruthy();
      expect(container.querySelector(`[data-settings-section="${entry.id}"] .settings-description`), entry.id).not.toBeNull();
      expect(entry.keywords?.some(word => /[à-ỹ]/i.test(word)), entry.id).toBe(true);
      expect(entry.keywords?.some(word => /^[a-z ]+$/i.test(word)), entry.id).toBe(true);
      expect(en[entry.titleKey]).toBeTruthy();
      expect(vi[entry.titleKey]).toBeTruthy();
    }
    const index = buildSettingsIndex(settingsRegistry.panes, settingsRegistry, t);
    expect(searchSettings("cỡ chữ", index).some(result => result.pane === "chat")).toBe(true);
  });

  it("writes the whole block and reset restores only the five appearance values", async () => {
    setLanguage("en");
    const api = new FakeApi();
    api.seed.settings.chat = { ...SETTINGS_BLOCK_DEFAULTS.chat, contrast: 125, font_family: "Consolas", font_size: 18, code_font_size: 16, width: "full", turn_diffs: false, enter_queues: false, scroll_on_send: false, mark_new: false };
    const { user } = renderWithApi(<SettingsPage initialSection="chat" />, api);
    const diffs = await screen.findByRole("switch", { name: "Per-turn change summary" });
    await user.click(diffs);
    await waitFor(() => expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ chat: { ...api.seed.settings.chat, turn_diffs: true } }] }));
    await user.click(screen.getByRole("switch", { name: "Mark new messages" }));
    await waitFor(() => expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ chat: { ...api.seed.settings.chat, turn_diffs: true, mark_new: true } }] }));
    const before = useSettings.getState().settings!.chat;
    const reset = screen.getByRole("button", { name: "Reset" });
    expect(reset).toHaveClass("btn", "btn-ghost");
    await user.click(reset);
    await waitFor(() => expect(useSettings.getState().settings?.chat).toEqual({ ...before, contrast: 100, font_family: "", font_size: 14, code_font_size: 12, width: "comfortable" }));
    expect(screen.queryByRole("button", { name: "Reset" })).toBeNull();
  });

  it("clamps number fields, commits contrast on release and keeps font blur before reset", async () => {
    setLanguage("en");
    const { api, user } = renderWithApi(<SettingsPage initialSection="chat" />);
    const size = await screen.findByRole("spinbutton", { name: "Text size" });
    fireEvent.change(size, { target: { value: "99" } });
    fireEvent.blur(size);
    await waitFor(() => expect(useSettings.getState().settings?.chat.font_size).toBe(20));
    const contrast = screen.getByRole("slider", { name: "Contrast" });
    fireEvent.change(contrast, { target: { value: "70" } });
    expect(useSettings.getState().settings?.chat.contrast).toBe(100);
    fireEvent.pointerUp(contrast);
    await waitFor(() => expect(useSettings.getState().settings?.chat.contrast).toBe(70));
    const font = screen.getByRole("textbox", { name: "Font family" });
    await user.type(font, "Segoe UI");
    await user.click(screen.getByRole("button", { name: "Reset" }));
    await waitFor(() => expect(useSettings.getState().settings?.chat).toEqual(SETTINGS_BLOCK_DEFAULTS.chat));
    expect(api.calls.filter(call => call.name === "settingsSet").at(-1)?.args).toEqual([{ chat: SETTINGS_BLOCK_DEFAULTS.chat }]);
  });

  it("reports a failed save and keeps the saved value", async () => {
    setLanguage("en");
    const { api, user } = renderWithApi(<SettingsPage initialSection="chat" />);
    const queue = await screen.findByRole("switch", { name: "Enter queues follow-ups" });
    api.failNext("settingsSet", "disk full");
    await user.click(queue);
    expect(await screen.findByRole("alert")).toHaveTextContent("disk full");
    expect(queue).toHaveAttribute("aria-checked", "true");
  });

  it("translates the pane and all switches into Vietnamese", async () => {
    const { container } = renderWithApi(<SettingsPage initialSection="chat" />);
    await screen.findByRole("heading", { name: "Trò chuyện", level: 2 });
    expect(screen.getByRole("switch", { name: "Enter xếp tin nhắn vào hàng chờ" })).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "Đánh dấu tin mới" })).toBeInTheDocument();
    expect(container).not.toHaveTextContent("Orca");
    for (const group of container.querySelectorAll("[data-settings-group-card]")) {
      expect(within(group as HTMLElement).queryByText(/^Default$/)).toBeNull();
    }
  });
});
