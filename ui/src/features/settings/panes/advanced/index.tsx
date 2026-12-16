import { useT } from "../../../../i18n";
import { SettingsGroup } from "../../primitives/SettingsGroup";
import type { SettingsPane } from "../../registry";
import { TextRow, useBlockEditor } from "../../../../next/settings/panes/terminal/fields";
import "../../../../next/settings/panes/terminal/terminal-settings.css";
import { AppData } from "./AppData";

export function AdvancedPane() {
  const t = useT();
  const { value, errors, save } = useBlockEditor("network");
  return <><AppData /><div className="terminal-network"><SettingsGroup title={t("settings.t.network")} description={t("settings.t.proxyHint")}>
    {(["proxy_url", "proxy_bypass"] as const).map(key => {
      const error = errors[`network.${key}`];
      const detail = typeof error === "string" ? error : error?.detail;
      const title = detail === "network proxy values must be <= 4096 characters" ? t("settings.t.proxyTooLong")
        : key === "proxy_url" && detail?.startsWith("network.proxy_url must use ") ? t("settings.t.proxyInvalid") : undefined;
      return <TextRow key={key} id={`network.${key}`} label={t(`settings.t.${key}`)} description={t(`settings.t.${key}Description`)} value={value[key] ?? ""} error={title && typeof error === "object" ? { ...error, title } : title ?? error} multiline={key === "proxy_bypass"}
      onCommit={text => save(`network.${key}`, { [key]: text.trim() || null })} />;
    })}
  </SettingsGroup></div></>;
}

export const pane = { id: "advanced", group: "machines", icon: "layers", order: 3, titleKey: "settings.look14.dataNetwork", descKey: "settings.t.advancedDescription",
  entries: [
    { id: "app-data.db", titleKey: "hd05.db", descKey: "hd05.dbDescription", keywords: ["storage", "disk", "size", "dung lượng", "folder"] },
    { id: "app-data.backups", titleKey: "hd05.backups", descKey: "hd05.backupsDescription", keywords: ["backup", "sao lưu"] },
    { id: "app-data.free", titleKey: "hd05.free", descKey: "hd05.freeDescription", keywords: ["disk", "ổ đĩa", "free"] },
    { id: "app-data.compact", titleKey: "hd05.compact", descKey: "hd05.compactDescription", keywords: ["vacuum", "compact", "thu gọn", "shrink"] },
    ...(["proxy_url", "proxy_bypass"] as const).map(key => ({ id: `network.${key}`, titleKey: `settings.t.${key}`, descKey: `settings.t.${key}Description`, keywords: ["proxy", "network", "mạng", "đại diện", "bỏ qua", "HTTP", "SOCKS5"] })),
  ], Component: AdvancedPane } satisfies SettingsPane;
