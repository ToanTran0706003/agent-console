import type { Key } from "../../i18n";
import type { SettingsSection } from "../../state/ui";
import { SHORTCUTS } from "./shortcuts";

export type SectionId = SettingsSection;
export interface SettingRow { id: string; section: SectionId; labelKey: Key; keywords?: string[] }
export const SECTIONS: { id: SectionId; labelKey: Key }[] = [
  "general", "agents", "accounts", "notifications", "git", "projects", "hosts", "shortcuts", "about",
].map(id => ({ id: id as SectionId, labelKey: `settings.section.${id}` as Key }));

export const SETTING_ROWS: SettingRow[] = [
  { id: "general.scale", section: "general", labelKey: "settings.uiScale", keywords: ["zoom", "scale"] },
  { id: "general.language", section: "general", labelKey: "settings.language" },
  { id: "general.theme", section: "general", labelKey: "settings.theme", keywords: ["appearance"] },
  { id: "general.awake", section: "general", labelKey: "settings.awake" },
  { id: "general.timeout", section: "general", labelKey: "settings.timeout" },
  { id: "agents.default", section: "agents", labelKey: "settings.agent" },
  { id: "agents.mode", section: "agents", labelKey: "settings.mode" },
  { id: "agents.claude", section: "agents", labelKey: "settings.claude", keywords: ["path", "version", "detect"] },
  { id: "agents.codex", section: "agents", labelKey: "settings.codex", keywords: ["path", "version", "detect"] },
  { id: "agents.claude.mode", section: "agents", labelKey: "settings.startMode.claude", keywords: ["permission", "bypass", "plan", "default"] },
  { id: "agents.codex.mode", section: "agents", labelKey: "settings.startMode.codex", keywords: ["permission", "bypass", "default"] },
  { id: "notify.permission", section: "notifications", labelKey: "settings.notify.permission", keywords: ["notification"] },
  { id: "notify.done", section: "notifications", labelKey: "settings.notify.done", keywords: ["notification"] },
  { id: "notify.test", section: "notifications", labelKey: "settings.notify.test" },
  { id: "git.prefix", section: "git", labelKey: "settings.git.prefix", keywords: ["branch"] },
  { id: "git.root", section: "git", labelKey: "settings.git.root", keywords: ["path", "browse"] },
  ...SHORTCUTS.map((s, i): SettingRow => ({ id: `shortcut.${i}`, section: "shortcuts", labelKey: s.labelKey, keywords: [s.combo] })),
  { id: "about.version", section: "about", labelKey: "settings.about.version" },
  { id: "about.data", section: "about", labelKey: "settings.about.data", keywords: ["folder", "path"] },
  // M9-T02
  { id: "accounts.list", section: "accounts", labelKey: "settings.accounts.list", keywords: ["provider", "default", "remove"] },
  { id: "accounts.login", section: "accounts", labelKey: "settings.accounts.signInOther", keywords: ["login", "log in", "sign in", "separate", "isolated"] },
  { id: "accounts.add", section: "accounts", labelKey: "settings.accounts.add" },
  { id: "accounts.provider", section: "accounts", labelKey: "settings.accounts.provider" },
  { id: "accounts.label", section: "accounts", labelKey: "settings.accounts.label" },
  { id: "accounts.folder", section: "accounts", labelKey: "settings.accounts.folder", keywords: ["browse"] },
  { id: "accounts.save", section: "accounts", labelKey: "settings.accounts.save" },
  { id: "accounts.setup", section: "accounts", labelKey: "settings.accounts.setup", keywords: ["welcome", "first run", "onboarding", "install", "tools"] },
  { id: "projects.name", section: "projects", labelKey: "settings.projects.name" },
  { id: "projects.color", section: "projects", labelKey: "settings.projects.color" },
  { id: "projects.prefix", section: "projects", labelKey: "settings.projects.prefix", keywords: ["branch"] },
  { id: "projects.ticket", section: "projects", labelKey: "settings.projects.ticket" },
  { id: "projects.ledger", section: "projects", labelKey: "settings.projects.ledger", keywords: ["path", "template"] },
  { id: "projects.path", section: "projects", labelKey: "settings.projects.path", keywords: ["ledger"] },
  { id: "projects.template", section: "projects", labelKey: "settings.projects.template", keywords: ["ledger", "reset"] },
  { id: "hosts.list", section: "hosts", labelKey: "settings.hosts.list", keywords: ["WSL", "local"] },
  { id: "hosts.detect", section: "hosts", labelKey: "settings.detect" },
  { id: "about.git", section: "about", labelKey: "settings.about.git", keywords: ["health", "version"] },
  { id: "about.claude", section: "about", labelKey: "settings.about.claude", keywords: ["health", "version"] },
  { id: "about.codex", section: "about", labelKey: "settings.about.codex", keywords: ["health", "version"] },
  { id: "about.webview", section: "about", labelKey: "settings.about.webview", keywords: ["health", "version"] },
  { id: "about.logs", section: "about", labelKey: "settings.about.logs", keywords: ["logs", "folder", "path"] },
];
