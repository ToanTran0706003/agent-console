import { t as translate, translateFor, type UiLanguage } from "../../i18n";
import type { Project } from "../../bindings/Project";
import type { IconName } from "../../ui/Icon";
import { paneEntries, settingsPanes, type SettingsPane, type SettingsRegistry } from "../settingsSections";

export function fold(text: string): string {
  return text.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "").replace(/đ/g, "d");
}

/** Cap by UTF-8 bytes, without splitting a code point (including a surrogate pair). */
export function capSettingsQuery(text: string): string {
  let out = "", bytes = 0;
  for (const char of text) {
    const point = char.codePointAt(0)!;
    bytes += point <= 0x7f ? 1 : point <= 0x7ff ? 2 : point <= 0xffff ? 3 : 4;
    if (bytes > 2048) break;
    out += char;
  }
  return out;
}

export type SettingsSearchItem = {
  id: string; pane: string; sectionId?: string; title: string; description: string; icon: IconName;
  kind: "pane" | "entry"; keywords: string[];
};
export type SettingsSearchResult = SettingsSearchItem & { score: number };

export function buildSettingsIndex(panes: SettingsPane[], registry: SettingsRegistry, t: typeof translate, alternate?: typeof translate): SettingsSearchItem[] {
  return panes.flatMap(pane => {
    const title = pane.title ?? t(pane.titleKey);
    return [
      { id: pane.id, pane: pane.id, title, description: t(pane.descKey), icon: pane.icon, kind: "pane" as const,
        keywords: [...(pane.keywords ?? []), ...(alternate ? [pane.title ?? alternate(pane.titleKey), alternate(pane.descKey)] : [])] },
      ...paneEntries(pane, registry).filter(entry => t(entry.titleKey) !== title).map(entry => ({
        id: `${pane.id}:${entry.id}`, pane: pane.id, sectionId: entry.id, title: t(entry.titleKey),
        description: entry.descKey ? t(entry.descKey, entry.descParams?.(t)) : "", icon: pane.icon, kind: "entry" as const,
        keywords: [...(entry.keywords ?? []), ...(alternate ? [
          alternate(entry.titleKey), entry.descKey ? alternate(entry.descKey, entry.descParams?.(alternate)) : "",
        ] : [])],
      })),
    ];
  });
}

const panesByRegistry = new WeakMap<SettingsRegistry, WeakMap<Project[], Partial<Record<UiLanguage, SettingsPane[]>>>>();
const indexesByPanes = new WeakMap<SettingsPane[], WeakMap<SettingsRegistry, Partial<Record<UiLanguage, SettingsSearchItem[]>>>>();

export function settingsPanesFor(language: UiLanguage, projects: Project[], registry: SettingsRegistry): SettingsPane[] {
  const byProjects = panesByRegistry.get(registry) ?? new WeakMap();
  panesByRegistry.set(registry, byProjects);
  const byLanguage = byProjects.get(projects) ?? {};
  byProjects.set(projects, byLanguage);
  // Hidden projects have a translated suffix in their pane title.
  return byLanguage[language] ??= settingsPanes(registry, projects);
}

export function settingsIndexFor(language: UiLanguage, panes: SettingsPane[], registry: SettingsRegistry): SettingsSearchItem[] {
  const byRegistry = indexesByPanes.get(panes) ?? new WeakMap();
  indexesByPanes.set(panes, byRegistry);
  const byLanguage = byRegistry.get(registry) ?? {};
  byRegistry.set(registry, byLanguage);
  if (!byLanguage[language]) {
    const other = language === "vi" ? "en" : "vi";
    byLanguage[language] = buildSettingsIndex(panes, registry, (key, vars) => translateFor(language, key, vars),
      (key, vars) => translateFor(other, key, vars));
  }
  return byLanguage[language];
}

function score(value: string, query: string, base: number): number {
  const text = fold(value);
  return text === query ? base : text.startsWith(query) ? base - 50 : text.includes(query) ? base - 100 : 0;
}

function rankSettings(query: string, index: SettingsSearchItem[]): SettingsSearchResult[] {
  const q = fold(capSettingsQuery(query).trim());
  if (!q) return index.filter(item => item.kind === "pane").map(item => ({ ...item, score: 0 }));
  return index.map(item => ({ ...item, score: Math.max(
    score(item.title, q, item.kind === "pane" ? 900 : 700),
    score(item.description, q, 500),
    ...item.keywords.map(keyword => score(keyword, q, 300)),
  ) })).filter(item => item.score > 0).sort((a, b) => b.score - a.score || a.title.localeCompare(b.title) || a.id.localeCompare(b.id));
}
export function searchSettingsWithRemaining(query: string, index: SettingsSearchItem[]) {
  const ranked = rankSettings(query, index);
  const results = ranked.slice(0, 50);
  return { results, remaining: ranked.length - results.length };
}
export function searchSettings(query: string, index: SettingsSearchItem[]): SettingsSearchResult[] {
  return searchSettingsWithRemaining(query, index).results;
}
