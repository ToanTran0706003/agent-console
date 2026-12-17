import { ChangesView } from "./ChangesView";
import { FilesView } from "./FilesView";
import "./Changes.css";
import { ProviderMark } from "./ProviderMark";
import { Accounts, accountsAction } from "./accounts/Accounts";
import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type RefObject } from "react";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useHosts } from "../state/hosts";
import { useNav } from "../state/nav";
import { useProjects } from "../state/projects";
import { useSessions } from "../state/sessions";
import { useTabs } from "../state/tabs";
import { useUi } from "../state/ui";
import { flash } from "../ui/flash";
import { Icon } from "../ui/Icon";
import { StateGlyph } from "../ui/StateGlyph";
import { Menu } from "../ui/Menu";
import type { Action } from "./shortcuts";
import { NewSession, ShellPicker } from "./NewSession";
import type { AgentKind } from "../bindings/AgentKind";
import type { CreateSessionInput } from "../bindings/CreateSessionInput";
import type { Session } from "../bindings/Session";
import { AddProject } from "./AddProject";
import { Machines } from "./Machines";
import { Handoff } from "./Handoff";
import { composing, useHotkey } from "../ui/hotkeys";
import { Pane, type CreationTarget } from "./Pane";
import { SettingsPage } from "./Settings";
import { SessionDetails } from "./SessionDetails";
import { DeleteSession } from "./DeleteSession";
import { Tooltip } from "../ui/Tooltip";
import { workspaceKey } from "../features/sidebar/worktreeGroups";
import type { Project } from "../bindings/Project";

const overlay = () => window.matchMedia("(max-width: 44em)").matches;
const needsAttention = ({ state }: Session) => state === "needs_permission" || state === "waiting_input";
const listId = "workspace-list";
const detailsId = "workspace-details";
const rightOpenKey = "ac.next.rightOpen";
const rightActivities = [
  { id: "files", icon: "folders", label: "next.frame.explorer" },
  { id: "changes", icon: "branch", label: "next.frame.sourceControl" },
] as const;
const workspaceGroups = ["none", "project"] as const;
const outerWidthsKey = "ac.next.outerWidths";
type PendingCreation = { projectId: string; title: string; target: CreationTarget };
type CreationDraft = { agent: AgentKind; session?: Session; target: CreationTarget; pending?: PendingCreation };
const defaultOuterWidths = { left: 264, right: 256 };
const minOuterWidth = 220;
const maxLeftWidth = 500;
const railWidth = 36;
const minCenterWidth = 320;
type OuterSide = keyof typeof defaultOuterWidths;
type OuterWidths = Record<OuterSide, number>;
type OuterDrag = { side: OuterSide; pointerId: number; handle: HTMLDivElement; x: number; width: number };

function clampOuterWidth(width: number, max: number) {
  return Math.min(max, Math.max(minOuterWidth, Math.round(width)));
}

function readOuterWidths(): OuterWidths {
  try {
    const saved = JSON.parse(localStorage.getItem(outerWidthsKey) ?? "null") as Partial<OuterWidths> | null;
    const { left = defaultOuterWidths.left, right = defaultOuterWidths.right } = saved ?? {};
    return {
      left: Number.isFinite(left) ? clampOuterWidth(left, maxLeftWidth) : defaultOuterWidths.left,
      right: Number.isFinite(right) ? clampOuterWidth(right, Infinity) : defaultOuterWidths.right,
    };
  } catch { return defaultOuterWidths; }
}

function fitOuterWidths(preferred: OuterWidths, width: number, leftOpen: boolean, rightOpen: boolean) {
  const minLeft = leftOpen ? minOuterWidth : 0;
  const minRight = rightOpen ? minOuterWidth : 0;
  // Near the overlay breakpoint, keep visible panels usable and give the center the space left over.
  const budget = Math.max(minLeft + minRight, width - railWidth - minCenterWidth);
  const left = leftOpen ? Math.min(preferred.left, budget - minRight) : 0;
  const right = rightOpen ? Math.min(preferred.right, budget - left) : 0;
  return { budget, widths: { left, right } };
}

function useOuterPanelResize(leftOpen: boolean, rightOpen: boolean, inactive: boolean) {
  const desktop = useRef<HTMLDivElement>(null);
  const [layout, setLayout] = useState(() => {
    const preferred = readOuterWidths();
    return { preferred, narrow: overlay(), ...fitOuterWidths(preferred, window.innerWidth, leftOpen, rightOpen) };
  });
  const [draft, setDraft] = useState<{ side: OuterSide; width: number } | null>(null);
  const drag = useRef<OuterDrag | null>(null);
  const release = useCallback(() => {
    const active = drag.current;
    if (!active) return;
    drag.current = null;
    if (active.handle.hasPointerCapture?.(active.pointerId)) active.handle.releasePointerCapture(active.pointerId);
  }, []);
  const cancel = useCallback(() => {
    release();
    setDraft(null);
  }, [release]);

  useLayoutEffect(() => release, [release]);
  useLayoutEffect(() => {
    function sync() {
      const narrow = overlay();
      const width = window.innerWidth;
      const active = drag.current;
      if (active && (narrow || inactive || (active.side === "left" ? !leftOpen : !rightOpen))) cancel();
      setLayout(({ preferred }) => ({ preferred, narrow, ...fitOuterWidths(preferred, width, leftOpen, rightOpen) }));
    }
    sync();
    window.addEventListener("resize", sync);
    window.addEventListener("blur", cancel);
    return () => {
      window.removeEventListener("resize", sync);
      window.removeEventListener("blur", cancel);
    };
  }, [leftOpen, rightOpen, inactive, cancel]);

  const maxLeft = Math.min(maxLeftWidth, layout.budget - layout.widths.right);
  const maxRight = layout.budget - layout.widths.left;
  const width = (side: OuterSide, max: number) =>
    draft?.side === side ? clampOuterWidth(draft.width, max) : layout.widths[side];
  const leftWidth = layout.narrow ? defaultOuterWidths.left : width("left", maxLeft);
  const rightWidth = layout.narrow ? defaultOuterWidths.right : width("right", maxRight);
  useLayoutEffect(() => {
    const frame = desktop.current!;
    frame.style.setProperty("--left-width", `${leftWidth}px`);
    frame.style.setProperty("--right-width", `${rightWidth}px`);
  }, [leftWidth, rightWidth]);

  function seam(side: OuterSide, label: string) {
    if (layout.narrow || inactive || (side === "left" ? !leftOpen : !rightOpen)) return null;
    const max = side === "left" ? maxLeft : maxRight;
    const direction = side === "left" ? 1 : -1;
    function commit(next: number) {
      const value = clampOuterWidth(next, max);
      if (value === layout.widths[side]) return;
      const preferred = { ...layout.preferred, [side]: value };
      setLayout(current => ({ ...current, preferred, widths: { ...current.widths, [side]: value } }));
      try { localStorage.setItem(outerWidthsKey, JSON.stringify(preferred)); } catch { /* Storage can be unavailable. */ }
    }
    function matchingDrag(event: PointerEvent<HTMLDivElement>) {
      const active = drag.current;
      if (active?.handle === event.currentTarget && active.pointerId === event.pointerId) return active;
    }
    function cancelPointer(event: PointerEvent<HTMLDivElement>) {
      if (matchingDrag(event)) cancel();
    }
    return <div className="seam outer-seam" data-side={side} data-dragging={draft?.side === side}
      role="separator" tabIndex={0} aria-label={label} aria-controls={side === "left" ? listId : detailsId}
      aria-orientation="vertical" aria-valuemin={minOuterWidth} aria-valuemax={max} aria-valuenow={width(side, max)}
      onKeyDown={event => {
        if (composing(event)) return;
        if (event.key === "Escape" && drag.current?.handle === event.currentTarget) {
          event.preventDefault();
          event.stopPropagation();
          cancel();
          return;
        }
        if (drag.current || event.altKey || event.ctrlKey || event.metaKey) return;
        const step = direction * (event.shiftKey ? 64 : 16);
        const current = layout.widths[side];
        let next: number;
        switch (event.key) {
          case "ArrowLeft": next = current - step; break;
          case "ArrowRight": next = current + step; break;
          case "Home": next = minOuterWidth; break;
          case "End": next = max; break;
          default: return;
        }
        event.preventDefault();
        event.stopPropagation();
        commit(next);
      }}
      onPointerDown={event => {
        if (event.button !== 0 || drag.current) return;
        event.preventDefault();
        const handle = event.currentTarget;
        handle.focus({ preventScroll: true });
        handle.setPointerCapture?.(event.pointerId);
        drag.current = { side, handle, pointerId: event.pointerId, x: event.clientX, width: layout.widths[side] };
      }}
      onPointerMove={event => {
        const active = matchingDrag(event);
        if (active) setDraft({ side, width: active.width + (event.clientX - active.x) * direction });
      }}
      onPointerUp={event => {
        const active = matchingDrag(event);
        if (!active) return;
        if (event.clientX !== active.x) commit(active.width + (event.clientX - active.x) * direction);
        cancel();
      }}
      onPointerCancel={cancelPointer} onLostPointerCapture={cancelPointer} />;
  }
  return { desktop, seam };
}

type SidebarView = "projects" | "activity" | null;
type RailEntry = {
  action: Action;
  expanded?: boolean;
  controls?: string;
  pressed?: boolean;
  anchor?: RefObject<HTMLButtonElement | null>;
};

function moveRailFocus(event: KeyboardEvent<HTMLDivElement>) {
  if (composing(event) || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  const [previous, nextKey] = event.currentTarget.getAttribute("aria-orientation") === "vertical"
    ? ["ArrowUp", "ArrowDown"] : ["ArrowLeft", "ArrowRight"];
  if (![previous, nextKey, "Home", "End"].includes(event.key)) return;
  const buttons = [...event.currentTarget.querySelectorAll("button")];
  const index = buttons.indexOf(event.target as HTMLButtonElement);
  if (index < 0) return;
  const next = event.key === "Home" ? 0 : event.key === "End" ? buttons.length - 1
    : (index + (event.key === previous ? -1 : 1) + buttons.length) % buttons.length;
  event.preventDefault();
  buttons[next]?.focus();
}

export function Frame() {
  const api = useApi();
  const t = useT();
  const [right, setRight] = useState(() => {
    const defaultOpen = !overlay() && window.innerWidth >= 900;
    try {
      const saved = localStorage.getItem(rightOpenKey);
      return saved === "true" || (saved !== "false" && defaultOpen);
    } catch { return defaultOpen; }
  });
  const [list, setList] = useState<SidebarView>(() =>
    useUi.getState().sidebarCollapsed || (right && overlay()) ? null : "projects");
  const [railTabStop, setRailTabStop] = useState("sidebar");
  const [railMenu, setRailMenu] = useState<"more" | "accounts">();
  const [railCapacity, setRailCapacity] = useState(Infinity);
  const toolbar = useRef<HTMLDivElement>(null);
  const moreButton = useRef<HTMLButtonElement>(null);
  const accountsButton = useRef<HTMLButtonElement>(null);
  const projectsButton = useRef<HTMLButtonElement>(null);
  const openedFromProjects = useRef(false);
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
  const hosts = useHosts(s => s.hosts);
  const rows = Object.values(sessions);
  const [deleting, setDeleting] = useState<string>();
  const [inspecting, setInspecting] = useState<string>();
  const inspectTarget = inspecting ? sessions[inspecting] : undefined;
  const deleteTarget = deleting ? sessions[deleting] : undefined;
  const deleteTree = deleteTarget?.worktree;
  const shared = !!deleteTree && rows.some(row => row.id !== deleting && row.worktree?.id === deleteTree.id);
  function deleteAction(session: Session): Action {
    return { id: "delete-session", icon: "trash", label: t(session.worktree ? "look13.deleteSession" : "look13.removeSession"),
      run: () => setDeleting(session.id) };
  }
  const remove = selected ? [deleteAction(selected)] : [];
  const viewer = useUi(s => s.viewer);
  const [panel, selectPanel] = useState<typeof rightActivities[number]["id"]>("files");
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
  const outerPanels = useOuterPanelResize(list !== null, right, settingsOpen);
  const [manageAccounts, setManageAccounts] = useState(false);
  const settings: Action = { id: "settings", label: t("sidebar.settings"), icon: "gear", run: () => useUi.getState().openSettings() };
  function closeSettings() {
    useUi.getState().closeSettings();
    const returnToProjects = openedFromProjects.current;
    openedFromProjects.current = false;
    requestAnimationFrame(() => {
      const opener = returnToProjects ? projectsButton.current ?? moreButton.current : null;
      (opener ?? accountsButton.current)?.focus();
    });
  }
  const [addingProject, showAddProject] = useState(false);
  const add: Action = { id: "add-project", label: t("sidebar.addProject"), icon: "folder", run: () => showAddProject(true) };
  const manage: Action = { id: "projects", label: t("next.frame.projects"), icon: "folder", run: () => {
    openedFromProjects.current = true;
    useUi.getState().openSettings("projects");
  } };
  const [showMachines, setMachines] = useState(false);
  const [creation, setCreation] = useState<CreationDraft>();
  const [created, setCreated] = useState<{ id: string; target: CreationTarget }>();
  const workspace = useTabs(s => s.current);
  const focusedTarget = useRef<CreationTarget>({ workspace: null, leaf: "root" });
  const inFlight = useRef<CreateSessionInput | undefined>(undefined);
  useEffect(() => () => { inFlight.current = undefined; }, []);
  const pendingCreation = creation?.pending;
  function startDraft(agent: AgentKind, session?: Session, target = focusedTarget.current) {
    setCreation(current => current ?? { agent, session, target });
  }
  async function submitDraft(draft: CreationDraft, input: CreateSessionInput) {
    if (inFlight.current) return;
    inFlight.current = input;
    const title = input.name ?? input.branch ?? t("next.create.title");
    setCreation({ ...draft, pending: { projectId: input.project_id, title, target: draft.target } });
    setList(overlay() ? null : "projects");
    try {
      const session = await api.sessionCreate(input);
      if (inFlight.current !== input) return;
      useSessions.getState().upsert(session);
      setCreation(undefined);
      setCreated({ id: session.id, target: draft.target });
      go(session.id);
    } catch (e) {
      if (inFlight.current === input) setCreation(draft);
      throw e;
    } finally {
      if (inFlight.current === input) inFlight.current = undefined;
    }
  }
  function revealPending() {
    const target = pendingCreation?.target;
    if (target && target.workspace !== workspace) {
      if (target.sessionId && sessions[target.sessionId]) go(target.sessionId);
      else setCreation(draft => draft?.pending ? { ...draft, pending: { ...draft.pending, target: focusedTarget.current } } : draft);
    }
    if (overlay()) setList(null);
  }
  const createReason = creation ? t(pendingCreation ? "next.create.creating" : "next.actions.disabled") : undefined;
  const [shell, pickShell] = useState<string>();
  const start: Action = { id: "create", label: t("next.create.title"), icon: "plus",
    reason: createReason, run: () => startDraft("claude", selected) };
  function terminalAction(session?: Session): Action {
    const host = hosts.find(h => h.id === session?.host_id);
    const allowed = host?.kind === "local" || host?.kind === "wsl";
    return { id: "new-terminal", label: t("settings.shortcut.new-terminal"), icon: "terminal",
      reason: allowed ? undefined : t(session ? "next.terminal.local" : "next.frame.empty"),
      run: () => { if (allowed && session) pickShell(session.id); } };
  }
  function agentAction(agent: "claude" | "codex", session?: Session, target?: CreationTarget): Action {
    return { id: `new-${agent}-session`, icon: agent,
      label: t(agent === "claude" ? "settings.shortcut.new-claude-session" : "settings.shortcut.new-codex-session"),
      reason: createReason, run: () => startDraft(agent, session, target) };
  }
  function tabActions(session?: Session, target?: CreationTarget): [Action, Action, Action] {
    return [terminalAction(session), agentAction("claude", session, target), agentAction("codex", session, target)];
  }
  const [extra, claude, codex] = tabActions(selected);
  const launch: Action[] = [start, extra, { id: "new-tab", label: t("settings.shortcut.new-tab"), reason: createReason, run: start.run }, claude, codex];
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
    { action: manage },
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
    run: () => {
      setRight(!right);
      try { localStorage.setItem(rightOpenKey, String(!right)); } catch { /* Storage can be unavailable. */ }
      if (overlay()) setList(null);
    } };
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

  return <><div className="desktop" ref={outerPanels.desktop} inert={settingsOpen} aria-hidden={settingsOpen || undefined} data-left={list !== null} data-right={right} data-panel={panel}>
    <header className="tools left-tools" data-tauri-drag-region>
      <svg width="16" height="16" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
        <rect width="9" height="20" rx="3" /><rect x="11" width="9" height="9" rx="3" /><rect x="11" y="11" width="9" height="9" rx="3" />
      </svg>
      <button title={back.label} disabled={!!back.reason} onClick={back.run}><Icon name={back.icon!} /></button>
      <button title={forward.label} disabled={!!forward.reason} onClick={forward.run}><Icon name={forward.icon!} /></button>
    </header>
    <nav className="destination-rail" aria-label={t("next.frame.destinations")}>
      <div ref={toolbar} role="toolbar" aria-label={t("next.frame.destinations")} aria-orientation="vertical" onKeyDown={moveRailFocus}>
        {railEntries.map(({ action, expanded, controls, pressed, anchor }) => <button key={action.id} ref={action === manage ? projectsButton : anchor}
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
    <ProjectList view={list} start={start} search={search} pendingCreation={pendingCreation}
      sessionActions={session => [deleteAction(session),
        { id: "session-details", icon: "info", label: t("next.frame.sessionDetails"), run: () => setInspecting(session.id) },
        ...(session.id === chat?.id ? chatActions : []),
      ]}
      pendingCurrent={!!pendingCreation && pendingCreation.target.workspace === workspace} revealPending={revealPending}
      onSelect={id => { go(id); if (overlay()) setList(null); }} />
    {outerPanels.seam("left", t("next.frame.resizeWorkspaceSidebar"))}
    <main><Pane finding={finding} closeFind={() => find(undefined)} tabActions={tabActions} start={start}
      focusedTarget={focusedTarget} pendingCreation={pendingCreation} created={created} onCreatedFocus={() => setCreated(undefined)}
      frame={[...chatActions, manage, add, machines, settings, search, back, forward, sidebar, details, ...launch, ...remove]} /></main>
    <div className="tools right-tools" data-tauri-drag-region>
      <button title={details.label} aria-pressed={right} aria-controls={right ? detailsId : undefined}
        onClick={details.run}><Icon name={details.icon!} /></button>
      <button title={t("titlebar.minimize")} disabled={!!pending} aria-busy={pending === "windowMinimize"} onClick={() => void invoke("windowMinimize")}>
        <svg width="12" height="12" aria-hidden="true"><path d="M1 6h10" stroke="currentColor" /></svg>
      </button>
      <button title={t("titlebar.maximize")} disabled={!!pending} aria-busy={pending === "windowToggleMaximize"} onClick={() => void invoke("windowToggleMaximize")}>
        <svg width="12" height="12" aria-hidden="true"><rect x="1.5" y="1.5" width="9" height="9" stroke="currentColor" fill="none" /></svg>
      </button>
      <button title={t("titlebar.close")} disabled={!!pending} aria-busy={pending === "windowClose"} onClick={() => void invoke("windowClose")}><Icon name="x" size={14} /></button>
    </div>
    {outerPanels.seam("right", t("next.frame.resizeRightPanel"))}
    {right && <aside id={detailsId} className="details" aria-label={t("next.frame.rightPanel")}>
      <div className="right-activities" role="toolbar" aria-label={t("next.frame.rightActivities")} onKeyDown={moveRailFocus}>
        {rightActivities.map(({ id, icon, label }) => <Tooltip key={id} content={t(label)} side="bottom">
          <button type="button" className="btn btn-ghost" aria-label={t(label)} aria-pressed={panel === id}
            onClick={() => selectPanel(id)}><Icon name={icon} /></button>
        </Tooltip>)}
      </div>
      {!selected ? <p className="right-panel-empty">{t(rows.length ? "next.frame.empty" : "sidebar.noSessions")}</p>
        : panel === "files" ? <FilesView key={selected.id} sessionId={selected.id} />
        : selected.worktree ? <ChangesView stagedFirst key={selected.id} sessionId={selected.id} />
        : <p className="right-panel-empty">{t("next.frame.noWorktree")}</p>}
    </aside>}
    {inspectTarget && <SessionDetails key={inspectTarget.id} session={inspectTarget} close={() => setInspecting(undefined)} />}
    {chat && handoff === chat.id && <Handoff key={chat.id} session={chat} close={() => switchTo(undefined)} />}
    <Accounts manage={manageAccounts} closeManage={() => setManageAccounts(false)} />
    {addingProject && <AddProject onDone={() => showAddProject(false)} onClose={() => showAddProject(false)} />}
    {creation && <NewSession initial={creation.agent} selected={creation.session} creating={!!pendingCreation}
      create={input => submitDraft(creation, input)} close={() => { if (!inFlight.current) setCreation(undefined); }} />}
    {shell && <ShellPicker id={shell} close={() => pickShell(undefined)} />}
    {showMachines && <Machines close={() => setMachines(false)} />}
    {deleteTarget && <DeleteSession
      key={JSON.stringify([deleteTarget.id, deleteTree?.id, deleteTree?.branch, deleteTree?.path, shared])}
      session={deleteTarget} shared={shared} close={() => setDeleting(id => id === deleteTarget.id ? undefined : id)} />}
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

function ProjectList({ view, start, search, sessionActions, onSelect, pendingCreation, pendingCurrent, revealPending }: {
  view: SidebarView; start: Action; search: Action; sessionActions: (session: Session) => Action[]; onSelect: (id: string) => void;
  pendingCreation?: PendingCreation; pendingCurrent: boolean; revealPending: () => void;
}) {
  const api = useApi();
  const t = useT();
  const projects = useProjects();
  const sessions = useSessions();
  const hosts = useHosts();
  const current = useUi(s => s.currentSessionId);
  const [collapsed, setCollapsed] = useState<string[]>([]);
  const [groupBy, setGroupBy] = useState<typeof workspaceGroups[number]>("project");
  const [showHidden, setShowHidden] = useState(false);
  const [optionsOpen, setOptionsOpen] = useState(false);
  const [rowMenu, setRowMenu] = useState<{ id: string; anchor: HTMLButtonElement }>();
  const optionsButton = useRef<HTMLButtonElement>(null);
  const hiddenListId = useId();
  const pendingStatusId = useId();
  const pendingProjectId = pendingCreation?.projectId;
  useEffect(() => {
    if (pendingProjectId) setCollapsed(ids => ids.includes(pendingProjectId) ? ids.filter(id => id !== pendingProjectId) : ids);
  }, [pendingProjectId]);
  if (!view) return null;

  const activity = view === "activity";
  const stores = [projects, sessions, hosts];
  const failed = stores.filter(store => store.error);
  const retryable = failed.filter(store => !store.loading);
  const loading = stores.some(store => store.loading);
  const rows = Object.values(sessions.byId);
  const visibleProjects = projects.projects.filter(p => !p.hidden);
  const hiddenProjects = projects.projects.filter(p => p.hidden);
  const visibleIds = new Set(visibleProjects.map(p => p.id));
  const attentionRows = activity ? rows.filter(s => visibleIds.has(s.project_id) && needsAttention(s)) : [];
  const grouped = groupBy === "project";
  const label = t(activity ? "next.frame.activity" : grouped ? "next.frame.projects" : "next.frame.workspaces");
  const folderIds = new Set(projects.projects.filter(p => p.kind === "folder").map(p => p.id));
  const cardsByProject = new Map(projects.projects.map(project => [project.id, new Map<string, Session[]>()]));
  if (!activity) for (const session of rows) {
    const cards = cardsByProject.get(session.project_id);
    if (!cards) continue;
    const key = workspaceKey(session, folderIds);
    const members = cards.get(key);
    if (members) members.push(session);
    else cards.set(key, [session]);
  }
  const empty = activity ? !attentionRows.length : !pendingCreation && !visibleProjects.some(p => cardsByProject.get(p.id)!.size);

  const menuSession = rowMenu ? sessions.byId[rowMenu.id] : undefined;
  const sessionRow = (s: Session) => <button type="button" key={s.id} data-session={s.id} className="session-row" aria-haspopup="menu"
    aria-expanded={rowMenu?.id === s.id}
    aria-label={s.title} aria-current={s.id === current && (activity || !pendingCurrent)} title={s.title + " · " + t("state." + s.state)}
    onClick={() => { setRowMenu(undefined); onSelect(s.id); }}
    onContextMenu={event => { event.preventDefault(); setRowMenu({ id: s.id, anchor: event.currentTarget }); }}
    onKeyDown={event => {
      if (!composing(event) && (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10"))) {
        event.preventDefault();
        setRowMenu({ id: s.id, anchor: event.currentTarget });
      }
    }}>
    <span className="indicator" data-state={s.state} role="img" aria-label={t("state." + s.state)} />
    <span>{s.title}</span><ProviderMark agent={s.agent} />
  </button>;

  const workspaceCards = (project: Project) => [pendingCreation?.projectId === project.id &&
    <button type="button" key="creating" className="session-row pending-session-row" aria-current={pendingCurrent}
      aria-label={pendingCreation.title} aria-describedby={pendingStatusId} title={pendingCreation.title} onClick={revealPending}>
      <StateGlyph visual="work" size={12} />
      <span><strong>{pendingCreation.title}</strong><small id={pendingStatusId}>{t("next.create.creating")}</small></span>
    </button>, ...Array.from(cardsByProject.get(project.id)!, ([key, members]) => {
    const first = members[0]!;
    const worktree = first.worktree;
    const title = worktree?.branch ?? (project.kind === "folder" ? project.name : undefined);
    const showHost = !worktree || first.host_id !== "local";
    const hostName = showHost ? hosts.hosts.find(host => host.id === first.host_id)?.name ?? first.host_id : undefined;
    return <div key={key} className="workspace-card" role="group" aria-label={title ?? first.title}
      data-current={members.some(session => session.id === current)}>
      {title && <div className="workspace-card-heading">
        <Icon name={worktree ? "branch" : "folder"} size={14} />
        <span title={title}>{title}</span>
        {hostName && <small title={hostName}>{hostName}</small>}
      </div>}
      {members.map(sessionRow)}
    </div>;
  })];
  const projectSection = (project: Project) => {
    const hasCards = cardsByProject.get(project.id)!.size > 0 || pendingProjectId === project.id;
    const open = !collapsed.includes(project.id);
    return <section key={project.id} aria-label={project.name}>
      {hasCards ? <button type="button" className="project-row" aria-expanded={open} title={project.name}
        onClick={() => setCollapsed(ids => ids.includes(project.id) ? ids.filter(id => id !== project.id) : [...ids, project.id])}>
        <span>{project.name}</span><Icon name="chevd" size={14} />
      </button> : <h2 className="project-row" title={project.name}><span>{project.name}</span></h2>}
      {open && workspaceCards(project)}
    </section>;
  };

  return <nav id={listId} className="project-list" aria-label={label}>
    {rowMenu && menuSession && <Menu key={rowMenu.id} anchor={rowMenu.anchor} label={menuSession.title}
      className="workspace-session-menu" returnFocusOnTab onClose={() => setRowMenu(undefined)}
      items={sessionActions(menuSession).map(action => ({
        kind: "item", id: action.id, icon: action.icon, label: action.label, danger: action.id === "delete-session",
        disabled: !!action.reason, onSelect: action.run,
      }))} />}
    <div className="workspace-controls">
      {!activity && <button type="button" className="workspace-search" onClick={search.run}>
        <Icon name={search.icon!} size={14} />{search.label}
      </button>}
      <div className="workspace-header">
        <h2>{label}</h2>
        {!activity && <>
          <button type="button" className="workspace-options-trigger" ref={optionsButton} title={t("sidebar.options")}
            aria-label={t("sidebar.options")} aria-haspopup="menu" aria-expanded={optionsOpen}
            onClick={() => setOptionsOpen(!optionsOpen)}><Icon name="sliders" size={14} /></button>
          <button type="button" title={start.reason ?? start.label} aria-label={start.label} disabled={!!start.reason}
            onClick={start.run}><Icon name={start.icon!} /></button>
          {optionsOpen && optionsButton.current && <Menu anchor={optionsButton.current} align="end"
            label={t("sidebar.options")} className="workspace-options" returnFocusOnTab onClose={() => setOptionsOpen(false)}
            items={[
              { kind: "head", label: t("sidebar.groupBy") },
              ...workspaceGroups.map(value => ({
                kind: "item" as const, id: value, label: t(value === "project" ? "sidebar.groupProject" : "sidebar.groupNone"),
                checked: value === groupBy, onSelect: () => setGroupBy(value),
              })),
            ]} />}
        </>}
      </div>
    </div>
    {failed.length ? <div className="workspace-error" role="alert">
        <span title={t("next.frame.failed")}>{t("next.frame.failed")}</span>
        <button type="button" className="btn btn-ghost" disabled={!retryable.length} aria-busy={!retryable.length}
          onClick={() => retryable.forEach(store => void store.load(api).catch(() => undefined))}>{t("next.frame.retry")}</button>
      </div> : loading ? <div className="workspace-status" role="status" aria-busy="true">{t("next.frame.loading")}</div> : null}
    <div className="sidebar-scroll">
      {!loading && !failed.length && empty && <div className="empty-list">{t(activity ? "next.frame.activityEmpty" : "sidebar.noSessions")}
        <button type="button" onClick={() => [projects, sessions].forEach(store => void store.load(api).catch(() => undefined))}>{t("changes.refresh")}</button>
      </div>}
      {activity ? attentionRows.map(sessionRow) : grouped ? visibleProjects.map(projectSection) : visibleProjects.flatMap(workspaceCards)}
    </div>
    {!activity && hiddenProjects.length > 0 && <div className="hidden-workspaces">
      <button type="button" className="project-row" aria-expanded={showHidden} aria-controls={hiddenListId}
        onClick={() => setShowHidden(!showHidden)}>
        <span>{t("next.frame.hiddenProjects", { n: hiddenProjects.length })}</span><Icon name="chevd" size={14} />
      </button>
      <div id={hiddenListId} hidden={!showHidden}>
        {showHidden && hiddenProjects.map(project => <section key={project.id} aria-label={project.name}>
          <h2 className="project-row" title={project.name}><span>{project.name}</span></h2>
          {workspaceCards(project)}
        </section>)}
      </div>
    </div>}
  </nav>;
}
