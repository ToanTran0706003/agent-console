import type { Project } from "../../bindings/Project";
import type { Session } from "../../bindings/Session";
import { t as translate } from "../../i18n";
import { useUi } from "../../state/ui";
import type { IconName } from "../../ui/Icon";
import { stateKey, statusVisual, type StatusVisual } from "../sidebar/status";
import { buildSettingsIndex, searchSettings, settingsIndexFor, settingsPanesFor } from "../settings/filter";
import { settingsRegistry } from "../settings/registry";

type TFn = typeof translate;
export type PaletteItem = { id: string; title: string; sub?: string; badge: string; kbd?: string; icon?: IconName; status?: Session["state"]; run: () => void };
export type Group = { id: string; label: string; items: PaletteItem[] };
export type PaletteSession = Pick<Session, "id" | "title" | "ticket" | "project_id" | "state" | "updated_at" | "mode"> & {
  branch: string | undefined;
  visual: StatusVisual;
};
type SearchSession = Session | PaletteSession;
export type PaletteData<TSession extends SearchSession = Session> = { sessions: TSession[]; projects: Project[]; actions: PaletteItem[]; onCreate: (name: string) => void };

export type PaletteSource = (query: string, data: PaletteData<SearchSession>, t: TFn) => Group[];
const sources = new Set<PaletteSource>();
export function registerPaletteSource(source: PaletteSource): () => void {
  sources.add(source);
  return () => { sources.delete(source); };
}

registerPaletteSource((query, data, t) => {
  const { language } = useUi.getState();
  const panes = settingsPanesFor(language, data.projects, settingsRegistry);
  const index = t === translate ? settingsIndexFor(language, panes, settingsRegistry) : buildSettingsIndex(panes, settingsRegistry, t);
  return [{
    id: "settings", label: t("sidebar.settings"),
    items: searchSettings(query, index).map(result => ({
      id: `settings-${result.id}`, title: result.title,
      sub: result.description || undefined, badge: t("sidebar.settings"), icon: result.icon,
      run: () => useUi.getState().openSettingsTarget({ pane: result.pane, sectionId: result.sectionId }),
    })),
  }];
});

export function fold(text: string): string {
  return text.normalize("NFD").replace(/\p{M}/gu, "").replace(/đ/gi, "d").toLowerCase();
}

const TAB_SEARCH_LIMIT = 8;
const branch = (s: SearchSession) => "branch" in s ? s.branch : s.worktree?.branch;

/** S-SH-6: search titles locally and show open tabs in strip order, ahead of unopened sessions. */
export function buildTabResults(query: string, sessions: readonly SearchSession[], tabs: readonly string[], t: TFn): Group[] {
  const q = fold(query.trim());
  const openIds = new Set(tabs);
  const row = (s: SearchSession): PaletteItem => ({
    id: s.id, title: s.title, sub: branch(s), badge: t(stateKey(s.state)), status: s.state,
    run: () => useUi.getState().openSession(s.id),
  });
  if (!q) {
    const recent = sessions.filter(s => !openIds.has(s.id)).sort((a, b) => b.updated_at.localeCompare(a.updated_at));
    return recent.length ? [{ id: "recent", label: t("omnibox.recent"), items: recent.slice(0, 3).map(row) }] : [];
  }
  const openMatches = new Map<string, SearchSession>();
  const closedMatches: SearchSession[] = [];
  for (const session of sessions) {
    const open = openIds.has(session.id);
    if ((!open && closedMatches.length === TAB_SEARCH_LIMIT) || !fold(session.title).includes(q)) continue;
    if (open) openMatches.set(session.id, session);
    else closedMatches.push(session);
  }
  const openItems = tabs.filter(id => openMatches.has(id)).slice(0, TAB_SEARCH_LIMIT).map(id => row(openMatches.get(id)!));
  return [
    { id: "open-tabs", label: t("tabs.label"), items: openItems },
    { id: "sessions", label: t("palette.sessions"), items: closedMatches.map(row) },
  ].filter(group => group.items.length > 0);
}

export function buildResults(query: string, data: PaletteData<SearchSession>, t: TFn): Group[] {
  const name = query.trim();
  const q = fold(name);
  const hit = (...values: (string | null | undefined)[]) => values.some(value => fold(value ?? "").includes(q));
  const projectName = (s: SearchSession) => data.projects.find(p => p.id === s.project_id)?.name;
  const sessions = data.sessions.filter(s => hit(s.title, branch(s), s.ticket, projectName(s)));
  if (!q) {
    const need = (s: SearchSession) => ["attention", "fail"].includes("visual" in s ? s.visual : statusVisual(s));
    sessions.sort((a, b) => Number(need(b)) - Number(need(a)) || b.updated_at.localeCompare(a.updated_at));
  }
  const groups: Group[] = [
    {
      id: q ? "sessions" : "recent",
      label: t(q ? "palette.sessions" : "palette.recent"),
      items: sessions.slice(0, q ? 8 : 6).map(s => ({
        id: s.id,
        title: s.title,
        sub: [projectName(s), branch(s), s.ticket].filter(Boolean).join(" · "),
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
    { id: "actions", label: t("palette.actions"), items: data.actions.filter(a => hit(a.title)).slice(0, 8) },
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
