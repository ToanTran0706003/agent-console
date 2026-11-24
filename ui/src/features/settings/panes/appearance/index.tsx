import { useRef, useState, type ReactNode } from "react";
import type { AppearanceSettings } from "../../../../bindings/AppearanceSettings";
import type { StatusbarSettings } from "../../../../bindings/StatusbarSettings";
import type { Language } from "../../../../bindings/Language";
import { useT } from "../../../../i18n";
import { useApi } from "../../../../ipc/context";
import { describeError, type DescribedError } from "../../../../ipc/errorText";
import { saveSidebarPrefs, UI_SCALES, useSettings } from "../../../../state/settings";
import { Switch } from "../../../../ui/Switch";
import { TextControl, type PreferenceProps } from "../../controls";
import type { SettingsPane } from "../../registry";
import { Segmented } from "../../primitives/Segmented";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import { SettingsRow } from "../../primitives/SettingsRow";
import { useSettingsBlock } from "../../useSettingsBlock";
import { BackgroundSettings } from "../../../background/BackgroundSettings";

function AppearanceSection({ settings: s, save, errors, visible }: PreferenceProps) {
  const t = useT();
  const api = useApi();
  const [appearance, setAppearance] = useSettingsBlock("appearance");
  const [statusbar, setStatusbar] = useSettingsBlock("statusbar");
  const [blockErrors, setBlockErrors] = useState<Record<string, string | DescribedError>>({});
  const pending = useRef(Promise.resolve(true));
  async function saveBlock(id: string, write: () => Promise<void>) {
    const result = pending.current.then(async () => {
      try {
        await write();
        setBlockErrors(previous => ({ ...previous, [id]: "" }));
        return true;
      } catch (error) {
        setBlockErrors(previous => ({ ...previous, [id]: describeError(error) }));
        return false;
      }
    });
    pending.current = result;
    return result;
  }
  const saveAppearance = (id: string, patch: Partial<AppearanceSettings>) => saveBlock(id, () => setAppearance({ ...(useSettings.getState().settings?.appearance ?? appearance), ...patch }));
  const saveStatusbar = (id: string, patch: Partial<StatusbarSettings>) => saveBlock(id, () => setStatusbar({ ...(useSettings.getState().settings?.statusbar ?? statusbar), ...patch }));
  const row = (id: string, key: string, children: ReactNode) => visible(id) && <SettingsRow key={id} id={id} label={t(key)} description={t(`${key}Description`)} error={blockErrors[id] ?? errors[id]}>{children}</SettingsRow>;
  return <>
    <SettingsGroup>
      {row("general.theme", "settings.theme", <Segmented label={t("settings.theme")} value={s.theme} options={(["system", "light", "dark"] as const).map(value => ({ value, label: t(`theme.${value}`) }))} onChange={theme => void save("general.theme", { theme })} />)}
      {row("general.language", "settings.language", <select id="general.language" className="select" value={s.language} onChange={e => void save("general.language", { language: e.target.value as Language })}>
        <option value="system">{t("settings.language.system")}</option>
        <option value="en">{t("settings.language.en")}</option><option value="vi">{t("settings.language.vi")}</option>
      </select>)}
      {visible("general.scale") && <SettingsRow id="general.scale" label={t("settings.uiScale")} description={t("settings.uiScaleDescription")} error={errors["general.scale"]} hint={<>
        <kbd className="kbd">Ctrl =</kbd> {t("settings.uiScaleLarger")} / <kbd className="kbd">Ctrl -</kbd> {t("settings.uiScaleSmaller")} / <kbd className="kbd">Ctrl 0</kbd> {t("settings.uiScaleResetHint")}
      </>}>
        <select id="general.scale" value={s.ui_scale} onChange={e => void save("general.scale", { ui_scale: Number(e.target.value) })}>
          {UI_SCALES.map(value => <option key={value} value={value}>{value}%</option>)}
        </select>
        <button type="button" className="btn btn-ghost btn-sm settings-scale-reset" disabled={s.ui_scale === 100} onClick={() => void save("general.scale", { ui_scale: 100 })}>{t("settings.uiScaleReset")}</button>
      </SettingsRow>}
      {row("appearance.font", "settings.u.font", <TextControl id="appearance.font" value={appearance.app_font_family} placeholder={t("settings.u.defaultFont")} save={app_font_family => saveAppearance("appearance.font", { app_font_family: app_font_family.trim() })} />)}
    </SettingsGroup>
    <SettingsGroup title={t("settings.bg.title")}>
      <BackgroundSettings settings={s} save={save} errors={errors} visible={visible} />
    </SettingsGroup>
    <SettingsGroup title={t("settings.u.sidebar")}>
      {row("appearance.cardLayout", "settings.u.cardLayout", <Segmented label={t("settings.u.cardLayout")} value={s.sidebar.layout} options={(["detailed", "compact"] as const).map(value => ({ value, label: t(value === "detailed" ? "sidebar.layoutDetailed" : "sidebar.layoutCompact") }))} onChange={layout => void saveBlock("appearance.cardLayout", () => saveSidebarPrefs(api, { layout }))} />)}
      {row("appearance.pinned", "settings.u.pinned", <Switch id="appearance.pinned" aria-label={t("settings.u.pinned")} checked={appearance.show_pinned_in_groups} onCheckedChange={show_pinned_in_groups => void saveAppearance("appearance.pinned", { show_pinned_in_groups })} />)}
    </SettingsGroup>
    <SettingsGroup title={t("settings.u.fileExplorer")}>
      {row("appearance.gitIgnored", "settings.u.gitIgnored", <Switch id="appearance.gitIgnored" aria-label={t("settings.u.gitIgnored")} checked={appearance.show_git_ignored} onCheckedChange={show_git_ignored => void saveAppearance("appearance.gitIgnored", { show_git_ignored })} />)}
    </SettingsGroup>
    <SettingsGroup title={t("settings.u.statusbar")}>
      {row("statusbar.usage", "settings.u.usage", <Segmented label={t("settings.u.usage")} value={statusbar.usage_display} options={(["used", "remaining"] as const).map(value => ({ value, label: t(`settings.u.${value}`) }))} onChange={usage_display => void saveStatusbar("statusbar.usage", { usage_display })} />)}
      {row("statusbar.claude", "settings.u.claude", <Switch id="statusbar.claude" aria-label={t("settings.u.claude")} checked={statusbar.show_claude} onCheckedChange={show_claude => void saveStatusbar("statusbar.claude", { show_claude })} />)}
      {row("statusbar.codex", "settings.u.codex", <Switch id="statusbar.codex" aria-label={t("settings.u.codex")} checked={statusbar.show_codex} onCheckedChange={show_codex => void saveStatusbar("statusbar.codex", { show_codex })} />)}
      {row("statusbar.monitor", "settings.vm08.monitor", <Switch id="statusbar.monitor" aria-label={t("settings.vm08.monitor")} checked={statusbar.show_monitor} onCheckedChange={show_monitor => void saveStatusbar("statusbar.monitor", { show_monitor })} />)}
    </SettingsGroup>
    <SettingsGroup title={t("settings.u.cards")}>
      {row("appearance.cache", "settings.u.cache", <Switch id="appearance.cache" aria-label={t("settings.u.cache")} checked={appearance.cache_timer} onCheckedChange={cache_timer => void saveAppearance("appearance.cache", { cache_timer })} />)}
      {appearance.cache_timer && row("appearance.ttl", "settings.u.ttl", <Segmented label={t("settings.u.ttl")} value={String(appearance.cache_timer_ttl_secs)} options={[{ value: "300", label: t("settings.u.fiveMinutes") }, { value: "3600", label: t("settings.u.oneHour") }]} onChange={value => void saveAppearance("appearance.ttl", { cache_timer_ttl_secs: Number(value) })} />)}
    </SettingsGroup>
    <SettingsGroup title={t("settings.u.window")}>
      {row("appearance.tray", "settings.u.tray", <Switch id="appearance.tray" aria-label={t("settings.u.tray")} checked={appearance.minimize_to_tray_on_close} onCheckedChange={minimize_to_tray_on_close => void saveAppearance("appearance.tray", { minimize_to_tray_on_close })} />)}
    </SettingsGroup>
  </>;
}

export const pane = {
  id: "appearance", group: "interface", icon: "sun", order: 0,
  titleKey: "settings.section.appearance", descKey: "settings.pane.appearance.description",
  entries: [
    { id: "general.theme", titleKey: "settings.theme", descKey: "settings.themeDescription", keywords: ["theme", "appearance", "chủ đề", "sáng", "tối"] },
    { id: "general.language", titleKey: "settings.language", descKey: "settings.languageDescription", keywords: ["language", "ngôn ngữ", "English", "Tiếng Việt", "system", "hệ thống"] },
    { id: "general.scale", titleKey: "settings.uiScale", descKey: "settings.uiScaleDescription", keywords: ["zoom", "scale", "tỉ lệ", "thu phóng"] },
    { id: "appearance.font", titleKey: "settings.u.font", descKey: "settings.u.fontDescription", keywords: ["font", "phông chữ", "Geist"] },
    { id: "appearance.cardLayout", titleKey: "settings.u.cardLayout", descKey: "settings.u.cardLayoutDescription", keywords: ["sidebar", "compact", "detailed", "card"] },
    { id: "appearance.pinned", titleKey: "settings.u.pinned", descKey: "settings.u.pinnedDescription", keywords: ["pinned", "ghim", "groups", "nhóm"] },
    { id: "appearance.gitIgnored", titleKey: "settings.u.gitIgnored", descKey: "settings.u.gitIgnoredDescription", keywords: ["gitignore", "ignored", "bỏ qua", "tệp"] },
    { id: "statusbar.usage", titleKey: "settings.u.usage", descKey: "settings.u.usageDescription", keywords: ["usage", "remaining", "used", "mức dùng", "còn lại", "đã dùng"] },
    { id: "statusbar.claude", titleKey: "settings.u.claude", descKey: "settings.u.claudeDescription", keywords: ["Claude", "status bar", "thanh trạng thái"] },
    { id: "statusbar.codex", titleKey: "settings.u.codex", descKey: "settings.u.codexDescription", keywords: ["Codex", "status bar", "thanh trạng thái"] },
    { id: "statusbar.monitor", titleKey: "settings.vm08.monitor", descKey: "settings.vm08.monitorDescription", keywords: ["resources", "CPU", "RAM", "disk", "tài nguyên", "đĩa"] },
    { id: "appearance.cache", titleKey: "settings.u.cache", descKey: "settings.u.cacheDescription", keywords: ["cache", "timer", "bộ nhớ", "đếm ngược"] },
    { id: "appearance.ttl", titleKey: "settings.u.ttl", descKey: "settings.u.ttlDescription", keywords: ["TTL", "duration", "thời hạn", "5 phút", "1 giờ"] },
    { id: "appearance.tray", titleKey: "settings.u.tray", descKey: "settings.u.trayDescription", keywords: ["tray", "khay", "close", "đóng", "minimize", "thu nhỏ", "background", "chạy nền"] },
    // Background group (S-BG-3); its rows live in features/background/BackgroundSettings.tsx
    { id: "background.image", titleKey: "settings.bg.image", descKey: "settings.bg.imageDescription", keywords: ["wallpaper", "background", "picture", "gif", "ảnh nền", "hình nền", "ảnh động", "animation"] },
    { id: "background.fit", titleKey: "settings.bg.fit", descKey: "settings.bg.fitDescription", keywords: ["fit", "fill", "tile", "center", "wallpaper", "vị trí", "ảnh nền", "lấp đầy"] },
    { id: "background.dim", titleKey: "settings.bg.dim", descKey: "settings.bg.dimDescription", keywords: ["dim", "fade", "opacity", "wallpaper", "độ phủ", "ảnh nền", "độ mờ"] },
    { id: "background.panel", titleKey: "settings.bg.panel", descKey: "settings.bg.panelDescription", keywords: ["panel", "transparency", "see-through", "khung", "trong suốt", "ảnh nền"] },
    { id: "background.blur", titleKey: "settings.bg.blur", descKey: "settings.bg.blurDescription", keywords: ["blur", "soften", "wallpaper", "làm nhoè", "ảnh nền"] },
    { id: "background.paused", titleKey: "settings.bg.paused", descKey: "settings.bg.pausedDescription", keywords: ["pause", "stop", "animation", "gif", "tạm dừng", "ảnh động"] },
    { id: "background.pauseInactive", titleKey: "settings.bg.pauseInactive", descKey: "settings.bg.pauseInactiveDescription", keywords: ["pause", "inactive", "cpu", "animation", "tạm dừng", "không hoạt động", "ảnh động"] },
  ],
  Component: AppearanceSection,
} satisfies SettingsPane;
