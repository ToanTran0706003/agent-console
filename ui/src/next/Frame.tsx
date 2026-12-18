import { ChangesView } from "./ChangesView";
import { FilesView } from "./FilesView";
import "./Changes.css";
import { Accounts, accountsAction } from "./accounts/Accounts";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type RefObject } from "react";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useHosts } from "../state/hosts";
import { useNav } from "../state/nav";
import { useSessions } from "../state/sessions";
import { useTabs } from "../state/tabs";
import { useUi } from "../state/ui";
import { flash } from "../ui/flash";
import { Icon } from "../ui/Icon";
import { Menu } from "../ui/Menu";
import { binding, type Action } from "./shortcuts";
import { Board } from "./Board";
import { displayCombo } from "./settings/panes/shortcuts/actions";
import { useSettings } from "../state/settings";
import { BUSY, SleepConfirm } from "../features/sidebar/SleepConfirm";
import { CAN_SLEEP } from "../features/sidebar/SessionMenu";
import { NewSession, ShellPicker } from "./NewSession";
import type { AgentKind } from "../bindings/AgentKind";
import type { CreateSessionInput } from "../bindings/CreateSessionInput";
import type { Session } from "../bindings/Session";
import { AddProject } from "./AddProject";
import { Machines } from "./Machines";
import { Handoff } from "./Handoff";
import { composing, useHotkey } from "../ui/hotkeys";
import { anyOpen } from "../ui/overlay";
import { Pane, type CreationTarget } from "./Pane";
import { SettingsPage } from "./Settings";
import { SessionDetails } from "./SessionDetails";
import { DeleteSession } from "./DeleteSession";
import { Tooltip } from "../ui/Tooltip";
import { listId, WorkspaceList, type PendingCreation, type SessionListActions } from "./WorkspaceList";
import { ActivityInbox } from "./ActivityInbox";
import { StatusBar } from "./StatusBar";

const overlay = () => window.matchMedia("(max-width: 44em)").matches;
const rightOverlay = () => overlay() || window.innerWidth < 1440;
const detailsId = "workspace-details";
const rightOpenKey = "ac.next.rightOpen";
const rightActivities = [
  { id: "files", icon: "folders", label: "next.frame.explorer" },
  { id: "changes", icon: "branch", label: "next.frame.sourceControl" },
] as const;
const outerWidthsKey = "ac.next.outerWidths";
type CreationDraft = { agent: AgentKind; session?: Session; initialProjectId?: string; target: CreationTarget; pending?: PendingCreation };
const defaultOuterWidths = { left: 264, right: 256 };
const minOuterWidth = 220;
const maxLeftWidth = 500;
const railWidth = 36;
const paneGap = 6;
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
  const budget = Math.max(minLeft + minRight, width - railWidth - paneGap - minCenterWidth);
  const left = leftOpen ? Math.min(preferred.left, budget - minRight) : 0;
  const right = rightOpen ? Math.min(preferred.right, budget - left) : 0;
  return { budget, widths: { left, right } };
}

function useOuterPanelResize(leftOpen: boolean, rightOpen: boolean, inactive: boolean) {
  const desktop = useRef<HTMLDivElement>(null);
  const [layout, setLayout] = useState(() => {
    const preferred = readOuterWidths();
    const drawer = rightOverlay();
    return { preferred, narrow: overlay(), drawer, ...fitOuterWidths(preferred, window.innerWidth, leftOpen, rightOpen && !drawer) };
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
      const drawer = rightOverlay();
      const width = window.innerWidth;
      const active = drag.current;
      if (active && (narrow || inactive || (active.side === "left" ? !leftOpen : !rightOpen || drawer))) cancel();
      setLayout(({ preferred }) => ({ preferred, narrow, drawer, ...fitOuterWidths(preferred, width, leftOpen, rightOpen && !drawer) }));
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
  const rightWidth = layout.drawer ? layout.preferred.right : width("right", maxRight);
  useLayoutEffect(() => {
    const frame = desktop.current!;
    frame.style.setProperty("--left-width", `${leftWidth}px`);
    frame.style.setProperty("--right-width", `${rightWidth}px`);
  }, [leftWidth, rightWidth]);

  function seam(side: OuterSide, label: string) {
    if (layout.narrow || inactive || (side === "left" ? !leftOpen : !rightOpen || layout.drawer)) return null;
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
  return { desktop, seam, drawer: layout.drawer };
}

type SidebarView = "projects" | "activity" | null;
type RailEntry = {
  action: Action;
  expanded?: boolean;
  controls?: string;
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
  const [boardOpen, setBoardOpen] = useState(false);
  const [rightPreference, setRight] = useState(() => {
    const defaultOpen = !rightOverlay();
    try {
      const saved = localStorage.getItem(rightOpenKey);
      return saved === "true" || (saved !== "false" && defaultOpen);
    } catch { return defaultOpen; }
  });
  const [listPreference, setList] = useState<SidebarView>(() =>
    useUi.getState().sidebarCollapsed || (rightPreference && overlay()) ? null : "projects");
  const right = !boardOpen && rightPreference;
  const list = boardOpen ? null : listPreference;
  const lastList = useRef<NonNullable<SidebarView>>("projects");
  useEffect(() => {
    if (list) lastList.current = list;
  }, [list]);
  const [railTabStop, setRailTabStop] = useState("workspaces");
  const [railMenu, setRailMenu] = useState(false);
  const accountsButton = useRef<HTMLButtonElement>(null);
  const settingsButton = useRef<HTMLButtonElement>(null);
  const detailsButton = useRef<HTMLButtonElement>(null);
  const detailsPanel = useRef<HTMLElement>(null);
  const openedFromProjects = useRef(false);
  const projectSettingsOpener = useRef<HTMLButtonElement>(null);
  const nav = useNav();
  const current = useUi(s => s.currentSessionId);
  useEffect(() => { setBoardOpen(false); }, [current]);
  const tabSessionId = useTabs(s => {
    const workspace = s.workspaces.find(w => w.key === s.current);
    return workspace?.tabs.find(tab => tab.id === workspace.active)?.session_id;
  });
  // A rejected close can restore the active tab after the navigation selection has cleared.
  const sidebarSessionId = tabSessionId ?? current;
  const sessions = useSessions(s => s.byId);
  const selected = current ? sessions[current] : undefined;
  const sidebarSession = sidebarSessionId ? sessions[sidebarSessionId] : undefined;
  const hosts = useHosts(s => s.hosts);
  const rows = Object.values(sessions);
  const [deleting, setDeleting] = useState<string>();
  const [inspecting, setInspecting] = useState<string>();
  const [sleeping, setSleeping] = useState<string>();
  const [sleepPending, setSleepPending] = useState<string>();
  const confirmRunning = useSettings(s => s.settings?.general.confirm_close_running) ?? true;
  async function sleep(id: string) {
    if (sleepPending) return;
    setSleepPending(id);
    try { useSessions.getState().upsert(await api.sessionSleep(id)); }
    catch (error) { flash(describeError(error)); }
    finally { setSleepPending(undefined); }
  }
  function sleepActions(session: Session): Action[] {
    return CAN_SLEEP.includes(session.state) ? [{ id: "sleep-session", icon: "moon", label: t("menu.sleep"),
      reason: sleepPending ? t("next.frame.loading") : undefined,
      run: () => {
        if (confirmRunning && BUSY.includes(session.state)) setSleeping(session.id);
        else void sleep(session.id);
      } }] : [];
  }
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
  useHotkey("mod+f", searchChat, { enabled: !!chat && !boardOpen, allowInInput: true, outsideTerminal: true });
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
  const go = (id: string | null) => { if (id) { setBoardOpen(false); useUi.getState().openSession(id); } };
  const accounts = accountsAction();
  const view = useUi(s => s.view);
  const intent = useUi(s => s.settingsTarget?.intent);
  const settingsOpen = view === "settings" && intent !== "manage" && intent !== "add";
  const outerPanels = useOuterPanelResize(list !== null, right, settingsOpen);
  const [manageAccounts, setManageAccounts] = useState(false);
  const settings: Action = { id: "settings", label: t("sidebar.settings"), icon: "gear", run: () => {
    projectSettingsOpener.current = railMenu ? accountsButton.current : settingsButton.current;
    useUi.getState().openSettings();
  } };
  function closeSettings() {
    useUi.getState().closeSettings();
    const returnToProjects = openedFromProjects.current;
    openedFromProjects.current = false;
    const projectOpener = projectSettingsOpener.current;
    projectSettingsOpener.current = null;
    requestAnimationFrame(() => {
      const opener = projectOpener?.isConnected ? projectOpener : returnToProjects ? accountsButton.current : null;
      (opener ?? settingsButton.current)?.focus();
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
    setCreation({ ...draft, pending: { projectId: input.project_id, hostId: input.host_id, title, target: draft.target } });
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
    if (boardOpen) { setBoardOpen(false); return; }
    setList(currentList => currentList === destination ? null : destination);
    if (overlay()) setRight(false);
  }
  const sidebar: Action = { id: "sidebar", label: t("next.frame.left"), icon: "sidebar",
    run: () => toggleList(list ?? lastList.current) };
  const workspaces: Action = { id: "workspaces", label: t("next.frame.workspaces"), icon: "layers",
    run: () => toggleList("projects") };
  const board: Action = { id: "board", label: t("next.board.title"), icon: "grid", run: () => setBoardOpen(open => !open) };
  const shortcuts = useSettings(s => s.settings?.shortcuts.bindings);
  const boardShortcut = binding(board.id, shortcuts ?? {}).keys.map(displayCombo).join(" / ");
  const activity: Action = { id: "activity", label: t("next.frame.activity"), icon: "bell", run: () => toggleList("activity") };
  const accountMenu: Action = { ...accounts, run: () => setRailMenu(open => !open) };
  const awaiting = rows.filter(({ state }) => state === "needs_permission" || state === "waiting_input").length;
  const railEntries: RailEntry[] = [
    { action: workspaces, expanded: list === "projects", controls: list === "projects" ? listId : undefined },
    { action: board, expanded: boardOpen },
    { action: activity, expanded: list === "activity", controls: list === "activity" ? listId : undefined },
    { action: settings },
    { action: accountMenu, expanded: railMenu, anchor: accountsButton },
  ];
  const showRight = useCallback((open: boolean) => {
    setRight(open);
    try { localStorage.setItem(rightOpenKey, String(open)); } catch { /* Storage can be unavailable. */ }
  }, []);
  useEffect(() => {
    if (right && outerPanels.drawer) detailsPanel.current?.querySelector("button")?.focus();
  }, [right, outerPanels.drawer]);
  useEffect(() => {
    if (!right || !outerPanels.drawer || settingsOpen) return;
    function closeDrawer(event: globalThis.KeyboardEvent) {
      // Let a filter, menu or terminal consume Escape before the drawer does.
      if (event.key !== "Escape" || event.defaultPrevented || composing(event) || anyOpen() ||
          event.target instanceof Element && event.target.closest(".term-host, .xterm")) return;
      event.preventDefault();
      showRight(false);
      detailsButton.current?.focus();
    }
    window.addEventListener("keydown", closeDrawer);
    return () => window.removeEventListener("keydown", closeDrawer);
  }, [right, outerPanels.drawer, settingsOpen, showRight]);
  const details: Action = { id: "details", label: t("next.frame.right"), icon: "sidebarRight", reason: boardOpen ? t("next.actions.disabled") : undefined,
    run: () => {
      if (boardOpen) return;
      showRight(!right);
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

  const sessionListActions: SessionListActions = {
    sessionActions: session => [deleteAction(session),
      { id: "session-details", icon: "info", label: t("next.frame.sessionDetails"), run: () => setInspecting(session.id) },
      ...sleepActions(session),
      ...(session.id === chat?.id ? chatActions : []),
    ],
    onSelect: id => { go(id); if (overlay()) setList(null); },
  };

  return <><div className="desktop" ref={outerPanels.desktop} inert={settingsOpen} aria-hidden={settingsOpen || undefined} data-left={list !== null} data-right={right} data-right-overlay={outerPanels.drawer} data-panel={panel}>
    <header className="tools left-tools" data-tauri-drag-region>
      <svg width="16" height="16" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
        <rect width="9" height="20" rx="3" /><rect x="11" width="9" height="9" rx="3" /><rect x="11" y="11" width="9" height="9" rx="3" />
      </svg>
      <button type="button" title={sidebar.label} aria-expanded={!!list} aria-controls={list ? listId : undefined}
        onClick={sidebar.run}><Icon name="sidebar" /></button>
      <button title={back.label} disabled={!!back.reason} onClick={back.run}><Icon name={back.icon!} /></button>
      <button title={forward.label} disabled={!!forward.reason} onClick={forward.run}><Icon name={forward.icon!} /></button>
    </header>
    <nav className="destination-rail" aria-label={t("next.frame.destinations")}>
      <div role="toolbar" aria-label={t("next.frame.destinations")} aria-orientation="vertical" onKeyDown={moveRailFocus}>
        {railEntries.map(({ action, expanded, controls, anchor }) => <button key={action.id} ref={action === settings ? settingsButton : anchor}
          title={action === board && boardShortcut ? `${action.label}  ${boardShortcut}` : action.label} aria-label={action.label} aria-expanded={expanded} aria-controls={controls}
          aria-haspopup={anchor ? "menu" : undefined} tabIndex={railTabStop === action.id ? 0 : -1}
          className={action === settings ? "rail-settings" : undefined}
          aria-description={action === activity ? t("sidebar.needsYou", { n: awaiting }) : undefined}
          onFocus={() => setRailTabStop(action.id)} onClick={action.run}><Icon name={action.icon!} size={15} />
          {action === activity && awaiting > 0 && <span className="rail-badge" aria-hidden="true">{awaiting}</span>}</button>)}
      </div>
    </nav>
    {railMenu && accountsButton.current && <Menu anchor={accountsButton.current} label={accountMenu.label} className="destination-menu"
      returnFocusOnTab onClose={() => setRailMenu(false)}
      items={[accounts, manage, settings].map(action => ({ kind: "item", id: action.id, label: action.label,
        icon: action.icon, onSelect: action.run }))} />}
    <WorkspaceList active={list === "projects"} currentId={sidebarSessionId} start={start} add={add}
      startProject={initialProjectId => setCreation(current => current ?? { agent: "claude", initialProjectId, target: focusedTarget.current })} pendingCreation={pendingCreation}
      pendingCurrent={!!pendingCreation && pendingCreation.target.workspace === workspace} revealPending={revealPending}
      openProjectSettings={(projectId, anchor) => {
        openedFromProjects.current = true;
        projectSettingsOpener.current = anchor;
        useUi.getState().openSettingsTarget({ pane: `repo-${projectId}` });
      }} actions={sessionListActions} />
    <ActivityInbox active={list === "activity"} currentId={sidebarSessionId} actions={sessionListActions} />
    {outerPanels.seam("left", t("next.frame.resizeWorkspaceSidebar"))}
    <main hidden={boardOpen} inert={boardOpen}><Pane finding={finding} closeFind={() => find(undefined)} tabActions={tabActions} start={start}
      focusedTarget={focusedTarget} pendingCreation={pendingCreation} created={created} onCreatedFocus={() => setCreated(undefined)}
      frame={[...chatActions, manage, add, machines, settings, search, back, forward, sidebar, details, ...launch, ...remove, board]} /></main>
    {boardOpen && <Board open={go} start={start.run} />}
    <div className="tools right-tools" data-tauri-drag-region>
      <button ref={detailsButton} title={details.label} aria-pressed={right} aria-controls={right ? detailsId : undefined} disabled={boardOpen}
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
    {right && <aside ref={detailsPanel} id={detailsId} className="details" aria-label={t("next.frame.rightPanel")}>
      <div className="right-activities" role="toolbar" aria-label={t("next.frame.rightActivities")} onKeyDown={moveRailFocus}>
        {rightActivities.map(({ id, icon, label }) => <Tooltip key={id} content={t(label)} side="bottom" dismissOnEscape={!outerPanels.drawer}>
          <button type="button" className="btn btn-ghost" aria-label={t(label)} aria-pressed={panel === id}
            onClick={() => selectPanel(id)}><Icon name={icon} /></button>
        </Tooltip>)}
      </div>
      {!sidebarSession ? <p className="right-panel-empty">{t(rows.length ? "next.frame.empty" : "sidebar.noSessions")}</p>
        : panel === "files" ? <FilesView key={sidebarSession.id} sessionId={sidebarSession.id} />
        : sidebarSession.worktree ? <ChangesView stagedFirst key={sidebarSession.id} sessionId={sidebarSession.id} />
        : <p className="right-panel-empty">{t("next.frame.noWorktree")}</p>}
    </aside>}
    {inspectTarget && <SessionDetails key={inspectTarget.id} session={inspectTarget} close={() => setInspecting(undefined)} />}
    {sleeping && <SleepConfirm onClose={() => setSleeping(undefined)} onConfirm={() => { void sleep(sleeping); }} />}
    {chat && handoff === chat.id && <Handoff key={chat.id} session={chat} close={() => switchTo(undefined)} />}
    <Accounts manage={manageAccounts} closeManage={() => setManageAccounts(false)} />
    {addingProject && <AddProject onDone={() => showAddProject(false)} onClose={() => showAddProject(false)} />}
    {creation && <NewSession initial={creation.agent} selected={creation.session} initialProjectId={creation.initialProjectId} creating={!!pendingCreation}
      create={input => submitDraft(creation, input)} close={() => { if (!inFlight.current) setCreation(undefined); }} />}
    {shell && <ShellPicker id={shell} close={() => pickShell(undefined)} />}
    {showMachines && <Machines close={() => setMachines(false)} />}
    {deleteTarget && <DeleteSession
      key={JSON.stringify([deleteTarget.id, deleteTree?.id, deleteTree?.branch, deleteTree?.path, shared])}
      session={deleteTarget} shared={shared} close={() => setDeleting(id => id === deleteTarget.id ? undefined : id)} />}
    <StatusBar onAccounts={accounts.run} selected={sidebarSession} />
  </div>
    {settingsOpen && <SettingsPage next onClose={closeSettings} openMachines={machines.run} openAccounts={() => setManageAccounts(true)} />}
  </>;
}
