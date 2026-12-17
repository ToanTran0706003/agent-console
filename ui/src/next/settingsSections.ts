import type { ComponentType } from "react";
import { t, type Key } from "../i18n";
import type { Project } from "../bindings/Project";
import type { IconName } from "../ui/Icon";
import { projectDisplayColor, projectSwatchName } from "../features/sidebar/colors";
import type { PreferenceProps } from "./SettingsFields";

export const SETTINGS_GROUPS = ["start", "app", "agents", "git", "machines", "about", "repositories"] as const;
export type SettingsGroupId = typeof SETTINGS_GROUPS[number];
export type SettingsEntry = { id: string; titleKey: Key; descKey?: Key; descParams?: (translate: typeof t) => Record<string, string | number>; keywords?: string[] };
export type SettingsPane = {
  id: string; group: SettingsGroupId; icon: IconName; titleKey: Key; descKey: Key;
  entries: SettingsEntry[]; Component: ComponentType<PreferenceProps>; order?: number; keywords?: string[];
  /** Project panes are expanded by the registry, one per project. */
  projectId?: string; title?: string;
  /** Project panes only: the tile that stands for the project in the nav, in the colour its sidebar tile is drawn with. */
  monogram?: { letter: string; color: ReturnType<typeof projectSwatchName> };
};
export type SettingsContribution = {
  pane: string; group: Key; order: number; entries: SettingsEntry[]; Rows: ComponentType<PreferenceProps>;
};
export type SettingsRegistry = { panes: SettingsPane[]; contributions: SettingsContribution[]; projectOverview?: boolean };
type RegistryModule = { pane?: SettingsPane; contributions?: SettingsContribution[] };

/** Accepting a module map also makes the zero-edit package extension contract testable. */
export function createSettingsRegistry(modules: Record<string, RegistryModule>): SettingsRegistry {
  return {
    panes: Object.values(modules).flatMap(m => m.pane ? [m.pane] : []).sort((a, b) => SETTINGS_GROUPS.indexOf(a.group) - SETTINGS_GROUPS.indexOf(b.group) || (a.order ?? 0) - (b.order ?? 0) || a.id.localeCompare(b.id)),
    contributions: Object.values(modules).flatMap(m => m.contributions ?? []).sort((a, b) => a.order - b.order),
  };
}

export const settingsRegistry = createSettingsRegistry(import.meta.glob<RegistryModule>(["./settings/panes/*/index.tsx", "./settings/panes/*/contrib.tsx"], { eager: true }));
export const nextSettingsRegistry = { ...settingsRegistry, projectOverview: true };

/** The first initial of the project's sidebar tile (`monogram` in ProjectRow): its first letter or digit, upper case; `P` when the name has none. */
const initial = (name: string) => (name.match(/[\p{L}\p{N}]/u)?.[0] ?? "P").toLocaleUpperCase("vi");

export function settingsPanes(registry: SettingsRegistry, projects: Project[]): SettingsPane[] {
  return registry.panes.flatMap(pane => {
    if (pane.id !== "projects") return [pane];
    const repositories = projects.map(project => ({
      ...pane, id: `repo-${project.id}`, projectId: project.id,
      title: project.name + (project.hidden ? ` ${t("settings.projects.hidden")}` : ""),
      monogram: { letter: initial(project.name), color: projectSwatchName(projectDisplayColor(project.color)) },
      keywords: registry.projectOverview && project.root_path ? [...(pane.keywords ?? []), project.root_path] : pane.keywords,
    }));
    return registry.projectOverview ? [pane, ...repositories] : repositories;
  });
}

export function paneEntries(pane: SettingsPane, registry: SettingsRegistry): SettingsEntry[] {
  if (pane.id === "projects" && registry.projectOverview) return [];
  return [...pane.entries, ...registry.contributions.filter(c => c.pane === (pane.projectId ? "projects" : pane.id)).flatMap(c => c.entries)];
}
