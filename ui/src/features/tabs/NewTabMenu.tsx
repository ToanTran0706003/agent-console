import { Fragment, useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal, flushSync } from "react-dom";
import { openCreateForOpenSession, useNewTabMenu } from "../../app/newSession";
import type { AgentModel } from "../../bindings/AgentModel";
import type { CreateSessionInput } from "../../bindings/CreateSessionInput";
import type { SessionMode } from "../../bindings/SessionMode";
import type { TabRef } from "../../bindings/TabRef";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useAccounts } from "../../state/accounts";
import { useProjects } from "../../state/projects";
import { resetters } from "../../state/registry";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTabs } from "../../state/tabs";
import { tabPath, useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { composing, resolveCombo } from "../../ui/hotkeys";
import { Icon, type IconName } from "../../ui/Icon";
import { Menu } from "../../ui/Menu";
import { close as closeOverlay, isTopOverlay, open as openOverlay } from "../../ui/overlay";
import { EffortRow, ModelPicker } from "../chat/AgentControls";
import "../chat/toolbar.css";
import { useFileSearch } from "../palette/Palette";
import { fold, tabTitle } from "../palette/search";
import { displayCombo } from "../../next/settings/panes/shortcuts/actions";
import { newTerminalHere } from "./tabKeys";
import "./newTabMenu.css";

// S-SH-6 (M27-T03): "+" opens the reference app's new-tab menu (reference: tab-bar/create-menu/TabBarNewTabMenuContent.tsx:163-258):
// a search over this workspace, a separator, a row of create icons, a separator, the agents, "Worktree mới…" and "Cài đặt agent…".
// M27-T06a: in a worktree's or a folder's workspace the agent rows start the agent there, as one more tab of it.
// M27-T06c: those rows are the reference app's agent picker (AgentMenuItems.tsx:118-126, AgentLaunchPickerMenu.tsx:243-266): one
// row per agent, and a chevron at its end that opens the agent's "Configure" card.

const AGENTS = [
  { agent: "claude", name: "settings.s.claudeName", version: "claude_version" },
  { agent: "codex", name: "settings.s.codexName", version: "codex_version" },
] as const;
/** At most this many open tabs and files among the results (reference: open-tab-search.ts:38, TabBarCreateEntry.tsx:126). */
const LIMIT = 4;
/** The pointer's tooltip waits this long; one opens at once while another shows or this soon after (use-create-row-hover-tooltip.ts:4-5). */
const TIP_DELAY = 600;
const TIP_WARM = 300;

/** The card: 416 px, 4 px beside its row, 8 px inside the window (AgentLaunchSetupSubmenu.tsx:34-55,183-185). */
const CARD_WIDTH = 416;
const CARD_GAP = 4;
const EDGE = 8;
const EFFORTS = ["none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra"] as const;

type Agent = (typeof AGENTS)[number]["agent"];
/** What a card chose: the model and effort (null: the default) and the surface it last launched. */
type Choice = { model: string | null; effort: string | null; surface?: SessionMode };
/** Per workspace and agent, while the window lives; not saved (native-chat-launch-draft-source.ts:22,58-59). */
const choices = new Map<string, Choice>();
resetters.push(() => choices.clear());
type Result = { id: string; icon: IconName; label: string; detail?: string; path?: string; run: () => void };

const combo = (fallback: string, action: string) => resolveCombo(fallback, action);
const shown = (keys: string[] | null) => keys?.map(displayCombo).join(" / ");
const aria = (keys: string[] | null) => keys?.map(key => key.replace(/(^|\+)(?:ctrl|mod)(?=\+)/gi, "$1Control")).join(" ");

export function NewTabMenu({ anchor, onClose }: { anchor: HTMLElement; onClose: () => void }) {
  const t = useT();
  const api = useApi();
  const id = useId();
  const field = useRef<HTMLInputElement>(null);
  const icons = useRef<(HTMLButtonElement | null)[]>([]);
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(0);
  const workspace = useTabs(s => s.workspaces.find(w => w.key === s.current));
  const byId = useSessions(s => s.byId);
  const sessionId = useUi(s => s.currentSessionId);
  const projects = useProjects(s => s.projects);
  const appInfo = useAccounts(s => s.appInfo);
  const settings = useSettings(s => s.settings);
  /** The open card, and how many times it was asked for with the keyboard (each one puts the keyboard in its search). */
  const [card, setCard] = useState<{ agent: Agent; focus: number } | null>(null);
  const session = sessionId ? byId[sessionId] : undefined;
  const q = fold(query.trim());
  const files = useFileSearch(session?.id, q ? query.trim() : "");

  useEffect(() => {
    if (appInfo === null) void api.appInfo().then(info => useAccounts.setState({ appInfo: info }), () => undefined);
  }, [api, appInfo]);
  // Menu focuses its first row; the search field takes the keyboard after it (use-tab-entry-menu-return-focus.ts:40-46)
  useEffect(() => field.current?.focus({ preventScroll: true }), []);
  // the window losing focus closes it (use-tab-bar-create-menu-shell.ts:111-118)
  useEffect(() => {
    window.addEventListener("blur", onClose);
    return () => window.removeEventListener("blur", onClose);
  }, [onClose]);

  /** Closes, then runs: dialogs and the palette open once the menu has gone; those give the keyboard back to "+" when they close. */
  const finish = (run: () => void, back = false) => {
    useNewTabMenu.setState({ after: run });
    onClose();
    if (back && anchor.isConnected) anchor.focus({ preventScroll: true });
  };

  const create = [
    { icon: "terminal", label: t("settings.shortcut.new-terminal"), keys: combo("Ctrl+T", "new-terminal"), run: () => finish(newTerminalHere) },
    { icon: "file", label: t("newtab27.goToFile"), keys: combo("Ctrl+P", "go-to-file"), run: () => finish(() => useUi.getState().setPaletteOpen(true, "files"), true) },
  ] as const;
  // the default agent first (agent-launch-picker-rows.ts:33-43)
  const first = settings?.default_agent;
  const installed = appInfo ? AGENTS.filter(a => appInfo[a.version] !== null).sort((a, b) => Number(b.agent === first) - Number(a.agent === first)) : [];
  const projectId = session?.project_id;
  const repo = projectId !== undefined && projects.find(p => p.id === projectId)?.kind !== "folder";
  // M27-T06a: where the agent rows start an agent: in the open worktree (use-tab-agent-menu-launch.ts:85,105), or in the open folder,
  // where a plain create lands. A workspace whose worktree row is gone (s:) or that a team worker uses (the core refuses to join it,
  // db/sessions.rs:205-208) keeps Create: our own, the reference has neither.
  const key = workspace?.key ?? "";
  const worktreeId = key.startsWith("wt:") ? key.slice(3) : null;
  const worker = worktreeId !== null && Object.values(byId).some(s => s.worktree?.id === worktreeId && s.team?.role === "worker");
  const here = session && (key.startsWith("dir:") || (worktreeId !== null && !worker))
    ? { project_id: session.project_id, ...(worktreeId === null ? {} : { repo_id: session.worktree?.repo_id, worktree_id: worktreeId }), host_id: session.host_id }
    : null;
  // a session on another host is a terminal session (sessions/mod.rs:581-587): no chat there (agent-menu-row-presentation.ts:21-31)
  const host = session?.host_id.split(":")[0];
  const noChat = here && host !== "local" ? t(host === "wsl" ? "here27.noChatWsl" : host === "ssh" ? "here27.noChatSsh" : "here27.noChatHost") : null;
  // M27-T06c: "Open as" picks the surface, the chat unless it says terminal; where the chat cannot run, the terminal
  // (agent-launch-picker.ts:203-214; the reference's own default is the terminal, ours stays the chat)
  const openAs: SessionMode = settings?.default_mode === "terminal" ? "terminal" : "chat";
  const primary: SessionMode = noChat ? "terminal" : openAs;
  const remembered = (agent: Agent) => `${key}|${agent}`;
  /** A row click: what its card last launched, else the default surface (AgentLaunchPickerMenuRow.tsx:174-192). */
  const surfaceOf = (agent: Agent): SessionMode => (noChat ? "terminal" : choices.get(remembered(agent))?.surface ?? primary);
  /** One more tab of this workspace, opened (launch-agent-in-new-tab.ts:302-307); the keyboard goes to its message box or its terminal. */
  const start = (agent: Agent, mode: SessionMode, choice?: Choice) => finish(() => {
    // the optional keys are left out, not sent as null (as the Create dialog does)
    const picked = { ...(choice?.model ? { model: choice.model } : {}), ...(choice?.effort ? { effort: choice.effort } : {}) };
    api.sessionCreate({ ...here, agent, mode, ...picked } as CreateSessionInput).then(created => {
      useSessions.getState().upsert(created);
      flushSync(() => useUi.getState().openSession(created.id));
      // a terminal session's view takes the keyboard itself when it mounts (use-tab-agent-menu-launch.ts:138-144)
      if (mode === "chat") document.querySelector<HTMLTextAreaElement>(".composer textarea")?.focus();
    }, error => flash(describeError(error), { kind: "error" }));
  });
  /** A row, or an agent found by the search: here, the agent with its card's choice; elsewhere Create. */
  const launch = (agent: Agent) => (here ? start(agent, surfaceOf(agent), choices.get(remembered(agent)))
    : finish(() => useUi.getState().openCreate({ agent, projectId }), true));
  /** The pointer opens a card and leaves the keyboard where it is; a click or → puts it in the card's search. */
  const openCard = (agent: Agent, keyboard: boolean) => setCard(c => ({ agent, focus: keyboard ? (c?.focus ?? 0) + 1 : 0 }));
  /** The chevron's keys: → opens, ← ↑ ↓ Home End go back to the row and on (AgentLaunchSetupSubmenu.tsx:158-172). */
  function chevronKey(agent: Agent, e: KeyboardEvent<HTMLButtonElement>) {
    const row = e.currentTarget.previousElementSibling as HTMLElement;
    if (e.key === "ArrowRight") openCard(agent, true);
    else if (["ArrowLeft", "ArrowUp", "ArrowDown", "Home", "End"].includes(e.key)) {
      row.focus();
      if (e.key !== "ArrowLeft") row.dispatchEvent(new window.KeyboardEvent("keydown", { key: e.key, bubbles: true }));
    } else return;
    e.preventDefault();
    e.stopPropagation();
  }

  // The results, in the reference's order (TabBarCreateEntry.tsx:164-178): this workspace's tabs, create actions, agents, files.
  const results: Result[] = [];
  if (q) {
    const tabs: TabRef[] = [];
    for (const tab of workspace?.tabs ?? []) {
      const owner = byId[tab.session_id];
      if (tabs.length === LIMIT || !owner || tab.id === workspace?.active) continue;
      if (![tabTitle(tab, owner, t), tabPath(tab)].some(text => fold(text).includes(q))) continue;
      tabs.push(tab);
      results.push({
        id: `tab:${tab.id}`, label: t("newtab27.switch"), detail: tabTitle(tab, owner, t),
        icon: tab.kind === "session" ? (owner.agent === "blank" ? "terminal" : owner.agent) : tab.kind,
        run: () => finish(() => useUi.getState().openTab(tab)),
      });
    }
    create.forEach((item, i) => {
      if (fold(item.label).includes(q)) results.push({ id: `create:${i}`, icon: item.icon, label: item.label, run: item.run });
    });
    for (const a of installed) {
      if (fold(t(a.name)).includes(q)) results.push({ id: `agent:${a.agent}`, icon: a.agent, label: t("newtab27.launch"), detail: t(a.name), run: () => launch(a.agent) });
    }
    // a file shown as an open tab above is left out (TabBarCreateEntry.tsx:125-133)
    const covered = new Set(tabs.filter(tab => tab.kind === "file").map(tabPath));
    const paths = files && "paths" in files ? files.paths.slice(0, LIMIT).filter(path => !covered.has(path)) : [];
    for (const path of paths) {
      results.push({
        id: `file:${path}`, icon: "file", label: t("newtab27.openFile"), detail: path, path,
        run: () => finish(() => {
          const ui = useUi.getState();
          if (!session) return;
          if (ui.view !== "chat" || ui.currentSessionId !== session.id) ui.openSession(session.id);
          ui.openViewer({ kind: "file", sessionId: session.id, path });
        }),
      });
    }
  }
  const index = Math.min(selected, Math.max(0, results.length - 1));
  const option = (i: number) => `${id}-r${i}`;

  // The create row: one menu row whose ← → walk its icons (TabBarCreateRow.tsx:164-186). The keyboard cursor's tooltip shows at
  // once; the pointer's after TIP_DELAY, or at once while one shows or within TIP_WARM of one closing.
  const [active, setActive] = useState(0);
  const [rowFocused, setRowFocused] = useState(false);
  const [keyboardNav, setKeyboardNav] = useState(false);
  const keyboard = rowFocused && keyboardNav;
  const pointerInside = useRef(false);
  const [tip, setTip] = useState<number | null>(null);
  const hovered = useRef<number | null>(null);
  const warm = useRef(false);
  const timers = useRef<{ open?: number; warm?: number }>({});
  useEffect(() => () => { clearTimeout(timers.current.open); clearTimeout(timers.current.warm); }, []);
  const startWarm = () => {
    warm.current = true;
    clearTimeout(timers.current.warm);
    timers.current.warm = window.setTimeout(() => { warm.current = false; }, TIP_WARM);
  };
  const hover = (i: number | null) => {
    if (i !== null) {
      if (keyboard) startWarm();
      setKeyboardNav(false);
    }
    if (i === hovered.current) return;
    hovered.current = i;
    clearTimeout(timers.current.open);
    if (i === null) {
      if (tip !== null) { setTip(null); startWarm(); }
    } else if (tip !== null || warm.current) setTip(i);
    else timers.current.open = window.setTimeout(() => setTip(i), TIP_DELAY);
  };
  const tipAt = keyboard ? active : tip;

  function rowKey(e: KeyboardEvent<HTMLDivElement>) {
    setKeyboardNav(true);
    if (e.key === "ArrowLeft") setActive(Math.max(0, active - 1));
    else if (e.key === "ArrowRight") setActive(Math.min(create.length - 1, active + 1));
    else if (e.key === "Enter" || e.key === " ") create[active]!.run();
    // ↑ on the first row goes back to the search (use-tab-entry-menu-return-focus.ts:17-29)
    else if (e.key === "ArrowUp") field.current?.focus();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  function fieldKey(e: KeyboardEvent<HTMLInputElement>) {
    if (composing(e)) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const step = e.key === "ArrowDown" ? 1 : -1;
      if (results.length) setSelected((index + step + results.length) % results.length);
      else if (!q) {
        // with no results, ↓ goes to the first row below and ↑ to the last (TabBarCreateEntry.tsx:306-315)
        const rows = [...(field.current?.closest('[role="menu"]')?.querySelectorAll<HTMLElement>('[role="menuitem"]:not(:disabled)') ?? [])];
        (step === 1 ? rows[0] : rows.at(-1))?.focus();
      }
    } else if (e.key === "Enter") {
      e.preventDefault();
      // Enter on an empty search opens a new terminal here (TabBarCreateEntry.tsx:202-207)
      if (results.length) results[index]!.run();
      else if (!q) create[0].run();
    }
  }

  const placeholder = t("newtab27.search");
  const ctrlN = combo("Ctrl+N", "create");
  const body = <>
    <div className="ntm-search">
      <input ref={field} role="combobox" aria-label={placeholder} placeholder={placeholder} value={query} autoComplete="off" spellCheck={false}
        aria-autocomplete="list" aria-expanded={results.length > 0} aria-controls={results.length ? `${id}-list` : undefined}
        aria-activedescendant={results.length ? option(index) : undefined}
        onChange={e => { setQuery(e.target.value); setSelected(0); setCard(null); }} onKeyDown={fieldKey} />
    </div>
    {q ? <div className="ntm-results" id={`${id}-list`} role={results.length ? "listbox" : undefined} aria-label={results.length ? placeholder : undefined}>
      {results.length ? results.map((result, i) => (
        <button key={result.id} type="button" role="option" id={option(i)} aria-selected={i === index} tabIndex={-1} className="ntm-option"
          aria-label={result.detail ? `${result.label} · ${result.detail}` : result.label} title={result.path}
          onMouseDown={e => e.preventDefault()} onClick={result.run}>
          <Icon name={result.icon} size={14} />
          <span className="ntm-label">{result.label}</span>
          {result.detail && <><span className="ntm-dot" aria-hidden="true">·</span>{result.path
            ? <span className="ntm-detail"><span>{result.path.slice(result.path.lastIndexOf("/") + 1)}</span><span className="ntm-dir">{result.path.slice(0, Math.max(0, result.path.lastIndexOf("/")))}</span></span>
            : <span className="ntm-detail">{result.detail}</span>}</>}
        </button>
      )) : <div className="ntm-empty">{placeholder}</div>}
    </div> : <>
      <div className="menu-sep ntm-sep-top" role="separator" />
      <div role="menuitem" tabIndex={-1} aria-label={t("newtab27.row")} className="ntm-create" onKeyDown={rowKey}
        onFocus={e => { if (e.target === e.currentTarget) { setRowFocused(true); setKeyboardNav(!pointerInside.current); } }}
        onBlur={() => setRowFocused(false)}
        onPointerEnter={() => { pointerInside.current = true; }} onPointerLeave={() => { pointerInside.current = false; }}>
        {create.map((item, i) => (
          <button key={item.icon} ref={el => { icons.current[i] = el; }} type="button" tabIndex={-1} aria-label={item.label}
            aria-keyshortcuts={aria(item.keys)} className={`ntm-icon${keyboard && i === active ? " on" : ""}`}
            onPointerEnter={() => hover(i)} onPointerLeave={() => hover(null)} onClick={item.run}>
            <Icon name={item.icon} size={16} />
          </button>
        ))}
        <span className="sr-only" aria-live="polite">{keyboard ? create[active]!.label : ""}</span>
      </div>
      {tipAt !== null && icons.current[tipAt] && <RowTip anchor={icons.current[tipAt]!}>
        {create[tipAt]!.label}{shown(create[tipAt]!.keys) && <kbd className="ntm-tip-kbd">{shown(create[tipAt]!.keys)}</kbd>}
      </RowTip>}
      <div className="menu-sep" role="separator" />
      {appInfo && (installed.length ? installed.map(a => {
        const name = t(a.name);
        const label = t("here27.configure", { agent: name });
        const open = card?.agent === a.agent;
        const row = <button type="button" role="menuitem" tabIndex={-1} className="menu-item ntm-launch"
          title={here ? t(surfaceOf(a.agent) === "chat" ? "here27.chatTip" : "here27.cliTip", { agent: name }) : undefined}
          onClick={() => launch(a.agent)}
          onKeyDown={e => { if (here && e.key === "ArrowRight") { e.preventDefault(); openCard(a.agent, true); } }}>
          <Icon name={a.agent} size={14} />
          <span className="menu-label">{name}</span>
          {!here && repo && <> <span className="ntm-tag">{t("newtab27.worktreeTag")}</span></>}
          {/* the chat cannot run here while "Open as" asks for it (AgentLaunchPickerMenuRow.tsx:222-225) */}
          {noChat && openAs === "chat" && <> <span className="ntm-reason">{noChat}</span></>}
        </button>;
        if (!here) return <Fragment key={a.agent}>{row}</Fragment>;
        return <div key={a.agent} className="ntm-agent" data-open={open || undefined}>
          {row}
          <button type="button" tabIndex={-1} className="ntm-chevron" aria-label={label} aria-haspopup="dialog" aria-expanded={open}
            // move, not enter: rows that shift under a resting pointer open nothing (AgentLaunchSetupSubmenu.tsx:145-151)
            onPointerMove={e => { if (e.pointerType !== "touch" && !open) openCard(a.agent, false); }}
            onClick={() => openCard(a.agent, true)} onKeyDown={e => chevronKey(a.agent, e)}>
            <Icon name="chevr" size={14} />
          </button>
          {open && <AgentCard agent={a.agent} label={label} focus={card.focus} primary={primary} unavailable={noChat}
            initial={choices.get(remembered(a.agent)) ?? { model: settings?.worktree.default_model[a.agent] ?? null, effort: settings?.worktree.default_effort[a.agent] ?? null }}
            onChoice={choice => choices.set(remembered(a.agent), { ...choices.get(remembered(a.agent)), ...choice })}
            onLaunch={(surface, choice) => { choices.set(remembered(a.agent), { ...choice, surface }); start(a.agent, surface, choice); }}
            onClose={() => setCard(null)} onAway={() => field.current?.focus({ preventScroll: true })} />}
        </div>;
      }) : <button type="button" role="menuitem" tabIndex={-1} disabled className="menu-item ntm-launch ntm-none">{t("newtab27.noAgents")}</button>)}
      <button type="button" role="menuitem" tabIndex={-1} className="menu-item ntm-launch" aria-keyshortcuts={aria(ctrlN)}
        onClick={() => finish(openCreateForOpenSession, true)}>
        <Icon name="branch" size={14} />
        <span className="menu-label">{t("newtab27.newWorktree")}</span>
        {ctrlN && <kbd className="menu-kbd" aria-hidden="true">{shown(ctrlN)}</kbd>}
      </button>
      <button type="button" role="menuitem" tabIndex={-1} className="menu-item ntm-launch ntm-settings"
        onClick={() => finish(() => useUi.getState().openSettingsTarget({ pane: "agents" }))}>
        <Icon name="gear" size={16} />
        <span className="menu-label">{t("newtab27.agentSettings")}</span>
      </button>
    </>}
  </>;

  return <Menu label={t("settings.shortcut.new-tab")} anchor={anchor} gap={6} className="new-tab-menu" onClose={onClose}
    items={[{ kind: "custom", node: body }]} />;
}

type CardProps = {
  agent: Agent;
  label: string;
  /** Changes each time the keyboard asks for the card: the keyboard goes to its search. 0: the pointer opened it. */
  focus: number;
  /** The surface Enter starts, drawn last and filled. */
  primary: SessionMode;
  /** Why the chat cannot run here, if it cannot. */
  unavailable: string | null;
  initial: Choice;
  onChoice: (choice: Choice) => void;
  onLaunch: (surface: SessionMode, choice: Choice) => void;
  onClose: () => void;
  /** The card goes while it has the keyboard (another row's card opens): it goes back to the menu's search. */
  onAway: () => void;
};

/**
 * M27-T06c: an agent's "Configure" card, the reference app's setup submenu (AgentLaunchSetupSubmenu.tsx, AgentLaunchSetupPanel.tsx:
 * 224-409, AgentLaunchSetupFooter.tsx:51-90): our composer's model menu without Fast and Ultracode (they stay with a running chat),
 * then the two launch buttons. It is drawn inside the menu, whose press outside closes it, and is an overlay of its own, so Esc
 * closes it before the menu.
 */
function AgentCard(props: CardProps) {
  const { agent, label, focus, primary, unavailable } = props;
  const t = useT();
  const api = useApi();
  const id = useId();
  const root = useRef<HTMLDivElement>(null);
  // the newest props for the listeners and the effects below
  const latest = useRef(props);
  useLayoutEffect(() => { latest.current = props; });
  const [models, setModels] = useState<AgentModel[] | null>(null);
  const [choice, setChoice] = useState(props.initial);
  const [older, setOlder] = useState<boolean | null>(null);

  useEffect(() => {
    let live = true;
    api.agentModels(agent).then(list => { if (live) setModels(list); }, error => {
      if (!live) return;
      setModels([]);
      flash(describeError(error), { kind: "error" });
    });
    return () => { live = false; };
  }, [api, agent]);
  useEffect(() => {
    openOverlay(id);
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.key !== "Escape" || composing(e) || !isTopOverlay(id)) return;
      e.preventDefault();
      e.stopPropagation();
      back(".ntm-chevron");
    };
    document.addEventListener("keydown", onKey, true);
    return () => { document.removeEventListener("keydown", onKey, true); closeOverlay(id); };
  }, [id]);
  useEffect(() => {
    if (focus) root.current?.querySelector<HTMLInputElement>(".composer-model-search")?.focus({ preventScroll: true });
  }, [focus]);
  // the menu closes when the keyboard leaves it, so a card that goes with it hands it back first
  useLayoutEffect(() => {
    const el = root.current;
    return () => { if (el?.contains(document.activeElement)) latest.current.onAway(); };
  }, []);
  // beside its row on the side with room, else over the menu; as high as the row, inside the window
  useLayoutEffect(() => {
    const place = () => {
      const el = root.current!;
      const row = el.parentElement!.getBoundingClientRect();
      const width = Math.min(CARD_WIDTH, window.innerWidth - 2 * EDGE);
      const right = row.right + CARD_GAP;
      const x = right + width <= window.innerWidth - EDGE || window.innerWidth - row.right >= row.left ? right : row.left - CARD_GAP - width;
      el.style.left = `${Math.max(EDGE, Math.min(x, window.innerWidth - EDGE - width))}px`;
      el.style.top = `${Math.max(EDGE, Math.min(row.top, window.innerHeight - EDGE - el.offsetHeight))}px`;
    };
    place();
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  });

  /** Closes the card and gives the keyboard to the row or its chevron. */
  function back(to: ".ntm-launch" | ".ntm-chevron") {
    root.current?.parentElement?.querySelector<HTMLElement>(to)?.focus({ preventScroll: true });
    latest.current.onClose();
  }
  const list = models ?? [];
  const selected = list.find(m => (choice.model === null ? m.is_default : m.value === choice.model || !!m.aliases?.includes(choice.model)));
  const efforts = selected?.supported_efforts ?? [];
  const effortName = (value: string) => ((EFFORTS as readonly string[]).includes(value) ? t(`p4.effort.${value as (typeof EFFORTS)[number]}`) : value);
  const update = (next: Choice) => { setChoice(next); latest.current.onChoice(next); };
  // a model keeps the effort only if it has it (ModelChips.pickModel)
  const pickModel = (model: AgentModel) => {
    if (model !== selected) update({ model: model.value, effort: choice.effort !== null && model.supported_efforts.includes(choice.effort) ? choice.effort : null });
  };
  const other: SessionMode = primary === "chat" ? "terminal" : "chat";
  const run = (surface: SessionMode) => { if (surface === "terminal" || !unavailable) latest.current.onLaunch(surface, choice); };

  function keyCapture(e: KeyboardEvent<HTMLDivElement>) {
    if (composing(e)) return;
    const target = e.target as HTMLElement;
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      if (!e.repeat) run(other);
    } else if (e.key === "Enter" && target.matches(".composer-model-search")) {
      // on the current model (or with no list) Enter launches; on another it picks that model (AgentLaunchSetupPanel.tsx:258-275)
      const active = root.current!.querySelector('[role="option"][data-active="true"]');
      if (!(active ? active.getAttribute("aria-selected") === "true" : !(target as HTMLInputElement).value)) return;
      run(primary);
    } else if (e.key === "ArrowLeft" && !e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey
      // ← in a search with text, or on the effort slider, is theirs (agent-launch-submenu-keys.ts:5-14)
      && !(target instanceof HTMLInputElement && (target.type === "range" || target.value))) {
      back(".ntm-launch");
    } else return;
    e.preventDefault();
    e.stopPropagation();
  }

  return <div ref={root} role="dialog" aria-label={label} className="ntm-card" onKeyDownCapture={keyCapture}
    onKeyDown={e => {
      e.stopPropagation();
      // Enter on the effort slider launches too (AgentLaunchSetupPanel.tsx:234-246)
      if (e.key === "Enter" && !e.defaultPrevented && !composing(e) && e.target instanceof HTMLInputElement) {
        e.preventDefault();
        run(primary);
      }
    }}>
    <ModelPicker models={list} selected={selected} status={models === null ? t("composer.settings.loading") : null} onModel={pickModel}
      older={older ?? !!selected?.older} onOlder={() => setOlder(!(older ?? !!selected?.older))}
      effortRow={efforts.length ? <EffortRow efforts={efforts} effort={choice.effort ?? selected?.default_effort ?? null} nameEffort={effortName}
        onEffort={effort => update({ ...choice, effort })} fast={null} onFast={() => undefined} ultracode={null} onUltracode={() => undefined} /> : null} />
    {/* the other surface first, outlined, with Ctrl ↵; the one Enter starts last and filled (AgentLaunchSetupFooter.tsx:51-90) */}
    <div className="ntm-card-launch">
      {[other, primary].map(surface => {
        const off = surface === "chat" && unavailable !== null;
        const name = t(surface === "chat" ? "here27.launchChat" : "here27.launchTerminal");
        return <button key={surface} type="button" className={`btn btn-sm ${surface === primary ? "btn-default" : "btn-outline"}`}
          aria-label={name} aria-keyshortcuts={surface === primary ? "Enter" : "Control+Enter"} disabled={off}
          aria-describedby={off ? `${id}-why` : undefined} title={off ? unavailable : undefined} onClick={() => run(surface)}>
          <Icon name={surface === "chat" ? "chat" : "terminal"} size={14} />
          <span className="ntm-card-verb">{name}</span>
          <span className="ntm-card-key" aria-hidden="true">{surface === primary ? "↵" : "Ctrl ↵"}</span>
        </button>;
      })}
      {unavailable && <span id={`${id}-why`} hidden>{unavailable}</span>}
    </div>
  </div>;
}

/** A create icon's name and key, 6 px below it (reference: TabBarCreateRowIcons.tsx:87-94). */
function RowTip({ anchor, children }: { anchor: HTMLElement; children: ReactNode }) {
  const tip = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = tip.current!;
    const rect = anchor.getBoundingClientRect();
    const left = Math.max(8, Math.min(rect.left + (rect.width - el.offsetWidth) / 2, window.innerWidth - el.offsetWidth - 8));
    el.style.left = `${left}px`;
    el.style.top = `${rect.bottom + 6}px`;
    el.style.setProperty("--tooltip-arrow-x", `${rect.left + rect.width / 2 - left}px`);
  });
  return createPortal(<div ref={tip} role="tooltip" className="tooltip ntm-tip" data-side="bottom">{children}</div>, document.body);
}

