import { useT } from "../../../../i18n";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import type { SettingsPane } from "../../registry";
import { TextRow, useBlockEditor } from "../terminal/fields";
import "../terminal/terminal-settings.css";

export function AdvancedPane() {
  const t = useT();
  const { value, errors, save } = useBlockEditor("network");
  return <div className="terminal-network"><SettingsGroup title={t("settings.t.network")} description={t("settings.t.proxyHint")}>
    {(["proxy_url", "proxy_bypass"] as const).map(key => {
      const error = errors[`network.${key}`];
      const detail = typeof error === "string" ? error : error?.detail;
      const title = detail === "network proxy values must be <= 4096 characters" ? t("settings.t.proxyTooLong")
        : key === "proxy_url" && detail?.startsWith("network.proxy_url must use ") ? t("settings.t.proxyInvalid") : undefined;
      return <TextRow key={key} id={`network.${key}`} label={t(`settings.t.${key}`)} description={t(`settings.t.${key}Description`)} value={value[key] ?? ""} error={title && typeof error === "object" ? { ...error, title } : title ?? error} multiline={key === "proxy_bypass"}
      onCommit={text => save(`network.${key}`, { [key]: text.trim() || null })} />;
    })}
  </SettingsGroup></div>;
}

export const pane = { id: "advanced", group: "advanced", icon: "sliders", titleKey: "settings.t.advanced", descKey: "settings.t.advancedDescription",
  entries: (["proxy_url", "proxy_bypass"] as const).map(key => ({ id: `network.${key}`, titleKey: `settings.t.${key}`, descKey: `settings.t.${key}Description`, keywords: ["proxy", "network", "mạng", "đại diện", "bỏ qua", "HTTP", "SOCKS5"] })), Component: AdvancedPane } satisfies SettingsPane;
