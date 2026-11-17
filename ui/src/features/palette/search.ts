import type { Project } from "../../bindings/Project";
import type { Session } from "../../bindings/Session";
import type { t as translate } from "../../i18n";
import { useUi } from "../../state/ui";
import type { IconName } from "../../ui/Icon";
import { stateKey, statusVisual } from "../sidebar/status";
import { buildSettingsIndex, searchSettings } from "../settings/filter";
import { settingsRegistry, settingsPanes } from "../settings/registry";

type TFn = typeof translate;
export type PaletteItem = { id: string; title: string; sub?: string; badge: string; kbd?: string; icon?: IconName; status?: Session["state"]; run: () => void };
export type Group = { id: string; label: string; items: PaletteItem[] };
export type PaletteData = { sessions: Session[]; projects: Project[]; actions: PaletteItem[]; onCreate: (name: string) => void };

export type PaletteSource = (query: string, data: PaletteData, t: TFn) => Group[];
const sources = new Set<PaletteSource>();
export function registerPaletteSource(source: PaletteSource): () => void {
  sources.add(source);
  return () => { sources.delete(source); };
}

registerPaletteSource((query, data, t) => [{
  id: "settings", label: t("sidebar.settings"),
  items: searchSettings(query, buildSettingsIndex(settingsPanes(settingsRegistry, data.projects), settingsRegistry, t)).map(result => ({
    id: `settings-${result.id}`, title: t("palette.settingsSection", { section: result.title }),
    sub: result.description || undefined, badge: t("sidebar.settings"), icon: result.icon,
    run: () => useUi.getState().openSettingsTarget({ pane: result.pane, sectionId: result.sectionId }),
  })),
}]);

export function fold(text: string): string {
  return text.normalize("NFD").replace(/\p{M}/gu, "").replace(/đ/gi, "d").toLowerCase();
}

export function buildResults(query: string, data: PaletteData, t: TFn): Group[] {
  const name = query.trim();
  const q = fold(name);
  const hit = (...values: (string | null | undefined)[]) => values.some(value => fold(value ?? "").includes(q));
  const projectName = (s: Session) => data.projects.find(p => p.id === s.project_id)?.name;
  const sessions = data.sessions.filter(s => hit(s.title, s.worktree?.branch, s.ticket, projectName(s)));
  if (!q) {
    const need = (s: Session) => ["attention", "fail"].includes(statusVisual(s));
    sessions.sort((a, b) => Number(need(b)) - Number(need(a)) || b.updated_at.localeCompare(a.updated_at));
  }
  const groups: Group[] = [
    {
      id: q ? "sessions" : "recent",
      label: t(q ? "palette.sessions" : "palette.recent"),
      items: sessions.slice(0, q ? 8 : 6).map(s => ({
        id: s.id,
        title: s.title,
        sub: [projectName(s), s.worktree?.branch, s.ticket].filter(Boolean).join(" · "),
        badge: t(stateKey(s.state)),
        status: s.state,
        run: () => useUi.getState().openSession(s.id),
      })),
    },
    {
      id: "projects",
      label: t("palette.projects"),
      items: data.projects.filter(p => !p.hidden && hit(p.name)).slice(0, q ? undefined : 6).map(p => ({
        id: p.id,
        title: p.name,
        sub: p.root_path,
        icon: "folder",
        badge: t("palette.project"),
        run: () => {
          useUi.setState(s => ({ openProjects: new Set(s.openProjects).add(p.id) }));
          useUi.getState().setSidebarCollapsed(false);
        },
      })),
    },
    { id: "actions", label: t("palette.actions"), items: data.actions.filter(a => hit(a.title)).slice(0, q ? 8 : 6) },
  ];
  groups.push(...[...sources].flatMap(source => source(query, data, t)));
  if (name) {
    groups.push({
      id: "create",
      label: t("palette.createGroup"),
      items: [{ id: "create", title: t("palette.create", { name }), icon: "plus", badge: t("palette.action"), run: () => data.onCreate(name) }],
    });
  }
  return groups.filter(g => g.items.length > 0);
}
