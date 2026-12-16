import { ChangesView } from "./ChangesView";
import { FilesView } from "./FilesView";
import "./Changes.css";
import { ProviderMark } from "./ProviderMark";
import { Accounts, accountsAction } from "./accounts/Accounts";
import { useEffect, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useHosts } from "../state/hosts";
import { useNav } from "../state/nav";
import { useProjects } from "../state/projects";
import { useSessions } from "../state/sessions";
import { useUi } from "../state/ui";
import { flash } from "../ui/flash";
import { Icon } from "../ui/Icon";
import { Menu } from "../ui/Menu";
import type { Action } from "./shortcuts";
import { NewSession, ShellPicker } from "./NewSession";
import type { AgentKind } from "../bindings/AgentKind";
import type { Session } from "../bindings/Session";
import { AddProject } from "./AddProject";
import { Projects } from "./Projects";
import { Machines } from "./Machines";
import { Handoff } from "./Handoff";
import { composing, useHotkey } from "../ui/hotkeys";
import { Pane } from "./Pane";
import { SettingsPage } from "./Settings";
import { SessionDetails } from "./SessionDetails";

const overlay = () => window.matchMedia("(max-width: 44em)").matches;
const needsAttention = ({ state }: Session) => state === "needs_permission" || state === "waiting_input";
const listId = "workspace-list";
type RailEntry = {
  action: Action;
  expanded?: boolean;
  controls?: string;
  pressed?: boolean;
  anchor?: RefObject<HTMLButtonElement | null>;
};

function moveRailFocus(event: KeyboardEvent<HTMLDivElement>) {
  if (composing(event) || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  if (!["ArrowUp", "ArrowDown", "Home", "End"].includes(event.key)) return;
  const buttons = [...event.currentTarget.querySelectorAll("button")];
  const index = buttons.indexOf(event.target as HTMLButtonElement);
  if (index < 0) return;
  const next = event.key === "Home" ? 0 : event.key === "End" ? buttons.length - 1
    : (index + (event.key === "ArrowUp" ? -1 : 1) + buttons.length) % buttons.length;
  event.preventDefault();
  buttons[next]?.focus();
}

export function Frame() {
  const api = useApi();
  const t = useT();
  const [list, setList] = useState<"projects" | "activity" | null>(() => useUi.getState().sidebarCollapsed ? null : "projects");
  const [right, setRight] = useState(() => !overlay() && window.innerWidth >= 900);
  const [railTabStop, setRailTabStop] = useState("sidebar");
  const [railMenu, setRailMenu] = useState<"more" | "accounts">();
  const [railCapacity, setRailCapacity] = useState(Infinity);
  const toolbar = useRef<HTMLDivElement>(null);
  const moreButton = useRef<HTMLButtonElement>(null);
  const accountsButton = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const rail = toolbar.current!;
    const observer = new ResizeObserver(() => {
      // The toolbar has 12 px of padding, 28 px buttons, and an 8 px gap between buttons.
      setRailCapacity(Math.floor((rail.clientHeight - 4) / 36));
    });
    observer.observe(rail);
    return () => observer.disconnect();
  }, []);
  const nav = useNav();
  const current = useUi(s => s.currentSessionId);
  const sessions = useSessions(s => s.byId);
  const selected = current ? sessions[current] : undefined;
  const host = useHosts(s => s.hosts.find(h => h.id === selected?.host_id));
  const rows = Object.values(sessions);
  const viewer = useUi(s => s.viewer);
  const [section, select] = useState<"details" | "changes" | "files">("details");
  const panel = selected?.worktree ? section : "details";
  const [finding, find] = useState<string>();
  const [handoff, switchTo] = useState<string>();
  const [compacting, compact] = useState<string>();
  const chat = !viewer && selected?.mode === "chat" && selected.host_id === "local" && selected.agent !== "blank" ? selected : undefined;
  useEffect(() => { find(undefined); switchTo(undefined); }, [chat?.id, chat?.agent]);
  const chatActions: Action[] = [];
  const searchChat = () => {
    find(chat?.id);
    document.querySelector<HTMLInputElement>(".chat-find input")?.select();
  };
  useHotkey("mod+f", searchChat, { enabled: !!chat, allowInInput: true, outsideTerminal: true });
  if (chat) {
    chatActions.push({ id: "chat-find", icon: "search", label: t("next.chat.find"), run: searchChat });
    if (chat.state === "waiting_input") chatActions.push({
      id: "chat-compact", icon: "layers", label: t("titlebar.compactContext"), reason: compacting ? t("next.frame.loading") : undefined,
      run: () => {
        compact(chat.id);
        void api.sessionCompact(chat.id).catch(e => flash(describeError(e))).finally(() => compact(undefined));
      },
    });
    if (!chat.team) chatActions.push({ id: "chat-switch", icon: "bot", label: t("next.chat.switch"), run: () => switchTo(chat.id) });
  }
  const go = (id: string | null) => { if (id) useUi.getState().openSession(id); };
  const accounts = accountsAction();
  const view = useUi(s => s.view);
  const intent = useUi(s => s.settingsTarget?.intent);
  const settingsOpen = view === "settings" && intent !== "manage" && intent !== "add";
  const [manageAccounts, setManageAccounts] = useState(false);
  const settings: Action = { id: "settings", label: t("sidebar.settings"), icon: "gear", run: () => useUi.getState().openSettings() };
  function closeSettings() {
    useUi.getState().closeSettings();
    requestAnimationFrame(() => accountsButton.current?.focus());
  }
  const [projectDialog, showProjects] = useState<"add" | "manage">();
  const add: Action = { id: "add-project", label: t("sidebar.addProject"), icon: "folder", run: () => showProjects("add") };
  const manage: Action = { id: "projects", label: t("next.frame.projects"), icon: "folder", run: () => showProjects("manage") };
  const [showMachines, setMachines] = useState(false);
  const [creating, create] = useState<AgentKind>();
  const [shell, pickShell] = useState<string>();
  const start: Action = { id: "create", label: t("next.create.title"), icon: "plus", run: () => create("claude") };
  const extra: Action = { id: "new-terminal", label: t("settings.shortcut.new-terminal"), icon: "terminal",
    reason: host?.kind === "local" || host?.kind === "wsl" ? undefined : t("next.terminal.local"),
    run: () => selected && pickShell(selected.id) };
  const launch: Action[] = [start, extra, { id: "new-tab", label: t("settings.shortcut.new-tab"), run: start.run },
    { id: "new-claude-session", label: t("settings.shortcut.new-claude-session"), run: () => create("claude") },
    { id: "new-codex-session", label: t("settings.shortcut.new-codex-session"), run: () => create("codex") }];
  const machines: Action = { id: "machines", label: t("next.machine.title"), icon: "monitor", run: () => setMachines(true) };
  const search: Action = { id: "palette", label: t("next.actions.search"), icon: "search", run: () => useUi.getState().setPaletteOpen(true) };
  function toggleList(destination: NonNullable<typeof list>) {
    setList(currentList => currentList === destination ? null : destination);
    if (overlay()) setRight(false);
  }
  const sidebar: Action = { id: "sidebar", label: t("next.frame.left"), icon: "layers", run: () => toggleList("projects") };
  const activity: Action = { id: "activity", label: t("next.frame.activity"), icon: "bell", run: () => toggleList("activity") };
  function toggleRailMenu(menu: "more" | "accounts") {
    setRailMenu(open => open === menu ? undefined : menu);
  }
  const more: Action = { id: "more", label: t("next.frame.more"), icon: "dots", run: () => toggleRailMenu("more") };
  const accountMenu: Action = { ...accounts, run: () => toggleRailMenu("accounts") };
  const destinations = [
    { action: manage, pressed: projectDialog === "manage" },
    { action: machines, pressed: showMachines },
  ];
  const pinnedCount = 3; // Workspaces, Activity, and Accounts.
  const shownCount = railCapacity >= pinnedCount + destinations.length
    ? destinations.length
    : Math.max(0, railCapacity - pinnedCount - 1);
  const folded = destinations.slice(shownCount);
  const railEntries: RailEntry[] = [
    { action: sidebar, expanded: list === "projects", controls: list === "projects" ? listId : undefined },
    { action: activity, expanded: list === "activity", controls: list === "activity" ? listId : undefined },
    ...destinations.slice(0, shownCount),
    ...(folded.length ? [{ action: more, expanded: railMenu === "more", anchor: moreButton }] : []),
    { action: accountMenu, expanded: railMenu === "accounts", anchor: accountsButton },
  ];
  const tabStop = railEntries.some(({ action }) => action.id === railTabStop) ? railTabStop
    : folded.length ? more.id : manage.id;
  useEffect(() => {
    if (!folded.length) setRailMenu(open => open === "more" ? undefined : open);
  }, [folded.length]);
  const menu = railMenu === "accounts" ? accountMenu : railMenu === "more" && folded.length ? more : undefined;
  const anchor = menu === accountMenu ? accountsButton.current : moreButton.current;
  const menuActions = menu === accountMenu ? [accounts, settings] : folded.map(({ action }) => action);
  const details: Action = { id: "details", label: t("next.frame.right"), icon: "sidebarRight",
    run: () => { setRight(!right); if (overlay()) setList(null); } };
  const back: Action = { id: "nav-back", label: t("next.frame.back"), icon: "chevl",
    reason: !nav.canBack ? t("next.actions.disabled") : undefined, run: () => go(nav.back()) };
  const forward: Action = { id: "nav-forward", label: t("next.frame.forward"), icon: "chevr",
    reason: !nav.canForward ? t("next.actions.disabled") : undefined, run: () => go(nav.forward()) };
  const [pending, setPending] = useState<string | null>(null);
  async function invoke(action: "windowMinimize" | "windowToggleMaximize" | "windowClose") {
    if (pending) return;
    setPending(action);
    try { await api[action](); }
    catch (error) { flash(describeError(error), { kind: "error" }); }
    finally { setPending(null); }
  }

  return <><div className="desktop" inert={settingsOpen} aria-hidden={settingsOpen || undefined} data-left={list !== null} data-right={right} data-panel={panel}>
    <header className="tools left-tools" data-tauri-drag-region>
      <svg width="16" height="16" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
        <rect width="9" height="20" rx="3" /><rect x="11" width="9" height="9" rx="3" /><rect x="11" y="11" width="9" height="9" rx="3" />
      </svg>
      <button title={back.label} disabled={!!back.reason} onClick={back.run}><Icon name={back.icon!} /></button>
      <button title={forward.label} disabled={!!forward.reason} onClick={forward.run}><Icon name={forward.icon!} /></button>
    </header>
    <nav className="destination-rail" aria-label={t("next.frame.destinations")}>
      <div ref={toolbar} role="toolbar" aria-label={t("next.frame.destinations")} aria-orientation="vertical" onKeyDown={moveRailFocus}>
        {railEntries.map(({ action, expanded, controls, pressed, anchor }) => <button key={action.id} ref={anchor}
          title={action.label} aria-label={action.label} aria-expanded={expanded} aria-controls={controls} aria-pressed={pressed}
          aria-haspopup={anchor ? "menu" : undefined} tabIndex={tabStop === action.id ? 0 : -1}
          className={action === accountMenu ? "rail-account" : undefined}
          onFocus={() => setRailTabStop(action.id)} onClick={action.run}><Icon name={action.icon!} /></button>)}
      </div>
    </nav>
    {menu && anchor && <Menu key={menu.id} anchor={anchor} label={menu.label} className="destination-menu"
      returnFocusOnTab onClose={() => setRailMenu(undefined)}
      items={menuActions.map(action => ({ kind: "item", id: action.id, label: action.label,
        icon: action.icon, onSelect: action.run }))} />}
    {list && <ProjectList activity={list === "activity"} start={start} search={search} onSelect={id => { go(id); if (overlay()) setList(null); }} />}
    <main><Pane finding={finding} closeFind={() => find(undefined)} frame={[...chatActions, manage, add, machines, settings, search, back, forward, sidebar, details, ...launch]} /></main>
    <div className="tools right-tools" data-tauri-drag-region>
      <button title={details.label} aria-pressed={right} onClick={details.run}><Icon name={details.icon!} /></button>
      <button title={t("titlebar.minimize")} disabled={!!pending} aria-busy={pending === "windowMinimize"} onClick={() => void invoke("windowMinimize")}>
        <svg width="12" height="12" aria-hidden="true"><path d="M1 6h10" stroke="currentColor" /></svg>
      </button>
      <button title={t("titlebar.maximize")} disabled={!!pending} aria-busy={pending === "windowToggleMaximize"} onClick={() => void invoke("windowToggleMaximize")}>
        <svg width="12" height="12" aria-hidden="true"><rect x="1.5" y="1.5" width="9" height="9" stroke="currentColor" fill="none" /></svg>
      </button>
      <button title={t("titlebar.close")} disabled={!!pending} aria-busy={pending === "windowClose"} onClick={() => void invoke("windowClose")}><Icon name="x" size={14} /></button>
    </div>
    {right && <aside className="details" aria-label={t("details.title")}>
      {selected?.worktree ? <div className="worktree-sections" role="group" aria-label={t("details.tabs")}>
        {(["details", "changes", "files"] as const).map(id => <button key={id} aria-pressed={panel === id}
          onClick={() => select(id)}>{t("details.tab." + id)}</button>)}
      </div> : <h2>{t("details.title")}</h2>}
      {selected && panel === "changes" ? <ChangesView stagedFirst key={selected.id} sessionId={selected.id} />
        : selected && panel === "files" ? <FilesView key={selected.id} sessionId={selected.id} />
        : selected ? <SessionDetails key={selected.id} session={selected} actions={chatActions} /> : t(rows.length ? "next.frame.empty" : "sidebar.noSessions")}
    </aside>}
    {chat && handoff === chat.id && <Handoff key={chat.id} session={chat} close={() => switchTo(undefined)} />}
    <Accounts manage={manageAccounts} closeManage={() => setManageAccounts(false)} />
    {projectDialog === "add" && <AddProject onDone={() => showProjects(undefined)} onClose={() => showProjects(undefined)} />}
    {projectDialog === "manage" && <Projects initial={selected?.project_id} close={() => showProjects(undefined)} />}
    {creating && <NewSession initial={creating} selected={selected} close={() => create(undefined)} />}
    {shell && <ShellPicker id={shell} close={() => pickShell(undefined)} />}
    {showMachines && <Machines close={() => setMachines(false)} />}
    <footer>
      <span>{t("next.frame.status", { n: rows.length })}</span>
      <span>{t("status.counts", { working: rows.filter(s => s.state === "working").length,
        needYou: rows.filter(needsAttention).length })}</span>
      {selected && <span title={selected.title}>{selected.title}</span>}
    </footer>
  </div>
    {settingsOpen && <SettingsPage next onClose={closeSettings} openMachines={machines.run} openAccounts={() => setManageAccounts(true)} />}
  </>;
}

function ProjectList({ activity, start, search, onSelect }: { activity: boolean; start: Action; search: Action; onSelect: (id: string) => void }) {
  const api = useApi();
  const t = useT();
  const projects = useProjects();
  const sessions = useSessions();
  const hosts = useHosts();
  const current = useUi(s => s.currentSessionId);
  const [collapsed, setCollapsed] = useState<string[]>([]);
  const stores = [projects, sessions, hosts];
  const failed = stores.filter(s => s.error);
  const rows = Object.values(sessions.byId);
  const visibleProjects = projects.projects.filter(p => !p.hidden);
  const attentionRows = activity ? rows.filter(s => needsAttention(s) && visibleProjects.some(p => p.id === s.project_id)) : [];
  const label = t(activity ? "next.frame.activity" : "next.frame.projects");
  const sessionRow = (s: Session) => <button key={s.id} data-session={s.id} className="session-row"
    aria-label={s.title} aria-current={s.id === current} title={s.title + " · " + t("state." + s.state)}
    onClick={() => onSelect(s.id)}>
    <span className="indicator" data-state={s.state} role="img" aria-label={t("state." + s.state)} />
    <span>{s.title}</span><ProviderMark agent={s.agent} />
  </button>;
  return <nav id={listId} className="project-list" aria-label={label}>
    <h2>{label}{!activity && <button title={search.label} onClick={search.run}><Icon name={search.icon!} /></button>}</h2>
    {!activity && <button className="project-row" onClick={start.run}><Icon name={start.icon!} />{start.label}</button>}
    {stores.some(s => s.loading) ? <div role="status" aria-busy="true">{t("next.frame.loading")}</div>
      : failed.length ? <div className="workspace-error" role="alert">
        <span title={t("next.frame.failed")}>{t("next.frame.failed")}</span>
        <button className="btn btn-ghost" onClick={() => failed.forEach(s => void s.load(api).catch(() => undefined))}>{t("next.frame.retry")}</button>
      </div> : !(activity ? attentionRows : rows).length ? <div className="empty-list">{t(activity ? "next.frame.activityEmpty" : "sidebar.noSessions")}
        <button onClick={() => [projects, sessions].forEach(s => void s.load(api).catch(() => undefined))}>{t("changes.refresh")}</button>
      </div> : null}
    {activity ? attentionRows.map(sessionRow) : visibleProjects.map(project => {
      const items = rows.filter(s => s.project_id === project.id);
      const open = !collapsed.includes(project.id);
      return <section key={project.id}>
        <button className="project-row" aria-expanded={open} title={project.name}
          onClick={() => setCollapsed(open ? [...collapsed, project.id] : collapsed.filter(id => id !== project.id))}>
          <Icon name="chevd" size={14} /><span>{project.name}</span><small>{items.length}</small>
        </button>
        {open && items.map(sessionRow)}
      </section>;
    })}
  </nav>;
}
