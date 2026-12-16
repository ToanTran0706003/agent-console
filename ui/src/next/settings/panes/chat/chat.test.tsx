import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi as mocks } from "vitest";
import { en, setLanguage, t, vi } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { SETTINGS_BLOCK_DEFAULTS } from "../../../../ipc/seed";
import { useSettings } from "../../../../state/settings";
import { useUi } from "../../../../state/ui";
import { renderWithApi } from "../../../../test/render";
import { buildSettingsIndex, searchSettings } from "../../../../features/settings/filter";
import { settingsRegistry } from "../../../../features/settings/registry";
import { SettingsPage } from "../../../Settings";
import settingsCss from "../../../../features/settings/settings.css?raw";

// S-SE-7
describe("S-SE-7 Chat settings", () => {
  it("aligns settings sliders with the container edge through shared CSS", () => {
    expect(settingsCss.match(/\.settings-control input\[type="range"\]\s*\{[^}]*\}/g)).toEqual([
      expect.stringMatching(/\bmargin:\s*0\s*;/),
    ]);
  });
  it.each(["vi", "en"] as const)("uses the live nav labels in Chat and search (%s)", async language => {
    setLanguage(language);
    const dictionary = language === "vi" ? vi : en;
    const originalAgents = dictionary["settings.section.agents"]!;
    const originalSettings = dictionary["sidebar.settings"]!;
    const { container, unmount, rerender } = renderWithApi(<SettingsPage initialSection="chat" />);
    await screen.findByRole("heading", { name: t("settings.c.title"), level: 2 });
    const check = () => {
      const agents = t("settings.section.agents"), settings = t("sidebar.settings");
      const row = container.querySelector('[data-settings-section="chat.startModes"]') as HTMLElement;
      expect(within(row).getByRole("button", { name: `${language === "vi" ? "Đổi trong" : "Change in"} ${agents}` })).toBeInTheDocument();
      const description = row.querySelector(".settings-description")!.textContent!;
      expect(description.endsWith(`${settings} > ${agents}.`)).toBe(true);
      const index = buildSettingsIndex(settingsRegistry.panes, settingsRegistry, t);
      expect(index.find(item => item.id === "chat:chat.startModes")?.description).toBe(description);
      expect(searchSettings(`${settings} > ${agents}`, index).some(item => item.id === "chat:chat.startModes")).toBe(true);
      expect(searchSettings("{agents}", index)).toEqual([]);
      expect(searchSettings("{settings}", index)).toEqual([]);
    };
    try {
      check();
      dictionary["settings.section.agents"] = "Test nav agent label";
      dictionary["sidebar.settings"] = "Test settings label";
      rerender(<SettingsPage initialSection="chat" />);
      check();
    } finally {
      dictionary["settings.section.agents"] = originalAgents;
      dictionary["sidebar.settings"] = originalSettings;
      unmount();
    }
  });
  it("shows both start modes as read-only text with bypass danger and links to Agents", async () => {
    setLanguage("en");
    const api = new FakeApi();
    api.seed.settings.claude_defaults.permission_mode = "plan";
    api.seed.settings.codex_defaults.permission_mode = "bypass";
    const { container, user } = renderWithApi(<SettingsPage initialSection="chat" />, api);
    await screen.findByRole("spinbutton", { name: "Text size" });
    const row = container.querySelector('[data-settings-section="chat.startModes"]') as HTMLElement;
    expect(row).not.toBeNull();
    expect(within(row).getByText(`${t("agent.claude")}: ${t("mode.plan")}`)).toBeInTheDocument();
    const bypass = within(row).getByText(`${t("agent.codex")}: ${t("mode.bypass")}`);
    expect(bypass).toHaveClass("mode-bypass");
    expect(bypass).not.toHaveClass("cchip");
    expect(bypass.querySelector("svg")).not.toBeNull();
    expect(row.querySelector("select, input")).toBeNull();
    const button = within(row).getByRole("button", { name: "Change in Agents" });
    expect(button).toHaveClass("btn", "btn-outline", "btn-sm");
    const openTarget = mocks.spyOn(useUi.getState(), "openSettingsTarget");
    button.focus();
    await user.keyboard("{Enter}");
    expect(openTarget).toHaveBeenCalledWith({ pane: "agents", sectionId: "agents.claude.mode" });
    expect(await screen.findByLabelText("Claude Code permission mode")).toHaveValue("plan");
    await waitFor(() => expect(document.activeElement).toBe(screen.getByLabelText("Claude Code permission mode")));
    openTarget.mockRestore();
    expect(api.calls.filter(call => call.name === "settingsSet")).toHaveLength(0);
  });

  it("keeps failed mark-new saves inside their row until that row saves successfully", async () => {
    setLanguage("en");
    const { api, container, user } = renderWithApi(<SettingsPage initialSection="chat" />);
    const mark = await screen.findByRole("switch", { name: "Mark new messages" });
    api.failNext("settingsSet", "disk full");
    await user.click(mark);
    const alert = await screen.findByRole("alert");
    expect(alert.closest("[data-settings-section]")).toHaveAttribute("data-settings-section", "chat.mark_new");
    expect(within(container.querySelector('[data-settings-section="chat.contrast"]') as HTMLElement).queryByRole("alert")).toBeNull();
    await user.click(screen.getByRole("switch", { name: "Enter queues follow-ups" }));
    await waitFor(() => expect(useSettings.getState().settings?.chat.enter_queues).toBe(false));
    expect(alert).toBeInTheDocument();
    await user.click(mark);
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  });

  it("registers after Accounts with bilingual keywords and a description on every row", async () => {
    setLanguage("en");
    const pane = settingsRegistry.panes.find(p => p.id === "chat");
    expect(pane).toBeDefined();
    expect(pane?.group).toBe("agents");
    const agents = settingsRegistry.panes.filter(p => p.group === "agents");
    expect(agents[agents.findIndex(p => p.id === "accounts") + 1]?.id).toBe("chat");
    const { container } = renderWithApi(<SettingsPage initialSection="chat" />);
    await screen.findByRole("spinbutton", { name: "Text size" });
    expect(container.querySelectorAll("[data-settings-group-card]")).toHaveLength(4);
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
    await screen.findByRole("heading", { name: "Chat", level: 2 });
    expect(screen.getByRole("switch", { name: "Enter xếp tin nhắn vào hàng chờ" })).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "Đánh dấu tin mới" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Đổi trong Agent" })).toBeInTheDocument();
    expect(container).not.toHaveTextContent("Orca");
    for (const group of container.querySelectorAll("[data-settings-group-card]")) {
      expect(within(group as HTMLElement).queryByText(/^Default$/)).toBeNull();
    }
  });
});
