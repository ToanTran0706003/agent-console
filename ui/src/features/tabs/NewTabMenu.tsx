import { Fragment, useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal, flushSync } from "react-dom";
import { openCreateForOpenSession, useNewTabMenu } from "../../app/newSession";
import type { CreateSessionInput } from "../../bindings/CreateSessionInput";
import type { SessionMode } from "../../bindings/SessionMode";
import type { TabRef } from "../../bindings/TabRef";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useAccounts } from "../../state/accounts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useTabs } from "../../state/tabs";
import { tabPath, useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { composing, resolveCombo } from "../../ui/hotkeys";
import { Icon, type IconName } from "../../ui/Icon";
import { Menu } from "../../ui/Menu";
import { useFileSearch } from "../palette/Palette";
import { fold, tabTitle } from "../palette/search";
import { displayCombo } from "../settings/panes/shortcuts/actions";
import { newTerminalHere } from "./tabKeys";
import "./newTabMenu.css";

// S-SH-6 (M27-T03): "+" opens the reference app's new-tab menu (reference: tab-bar/create-menu/TabBarNewTabMenuContent.tsx:163-258):
// a search over this workspace, a separator, a row of create icons, a separator, the agents, "Worktree mới…" and "Cài đặt agent…".
// M27-T06a: in a worktree's or a folder's workspace the agent rows start the agent there, as one more tab of it.

const AGENTS = [
  { agent: "claude", name: "settings.s.claudeName", version: "claude_version" },
  { agent: "codex", name: "settings.s.codexName", version: "codex_version" },
] as const;
/** At most this many open tabs and files among the results (reference: open-tab-search.ts:38, TabBarCreateEntry.tsx:126). */
const LIMIT = 4;
/** The pointer's tooltip waits this long; one opens at once while another shows or this soon after (use-create-row-hover-tooltip.ts:4-5). */
const TIP_DELAY = 600;
const TIP_WARM = 300;

type Agent = (typeof AGENTS)[number]["agent"];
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
  const installed = appInfo ? AGENTS.filter(a => appInfo[a.version] !== null) : [];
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
  /** One more tab of this workspace, opened (launch-agent-in-new-tab.ts:302-307); the keyboard goes to its message box or its terminal. */
  const start = (agent: Agent, mode: SessionMode) => finish(() => {
    // the optional keys are left out, not sent as null (as the Create dialog does)
    api.sessionCreate({ ...here, agent, mode } as CreateSessionInput).then(created => {
      useSessions.getState().upsert(created);
      flushSync(() => useUi.getState().openSession(created.id));
      // a terminal session's view takes the keyboard itself when it mounts (use-tab-agent-menu-launch.ts:138-144)
      if (mode === "chat") document.querySelector<HTMLTextAreaElement>(".composer textarea")?.focus();
    }, error => flash(describeError(error), { kind: "error" }));
  });
  /** An agent found by the search: what its first row that runs does (here, the chat; on another host, the terminal), else Create. */
  const launch = (agent: Agent) => (here ? start(agent, noChat ? "terminal" : "chat")
    : finish(() => useUi.getState().openCreate({ agent, projectId }), true));
  // here: the chat rows, then the "(CLI)" rows, which run the agent in a terminal (agent-menu-row-presentation.ts:78-83)
  const rows = [...installed.map(a => ({ ...a, cli: false })), ...(here ? installed.map(a => ({ ...a, cli: true })) : [])];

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
        onChange={e => { setQuery(e.target.value); setSelected(0); }} onKeyDown={fieldKey} />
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
      {appInfo && (rows.length ? rows.map((row, i) => {
        const name = t(row.name);
        const off = !row.cli && noChat !== null;
        return <Fragment key={`${row.agent}${row.cli ? ":cli" : ""}`}>
          {/* one separator before the first "(CLI)" row, and only with a row above it (AgentMenuItems.tsx:131-132,166) */}
          {row.cli && i > 0 && !rows[i - 1]!.cli && <div className="menu-sep" role="separator" />}
          <button type="button" role="menuitem" tabIndex={-1} className="menu-item ntm-launch" disabled={off}
            title={here && !off ? t(row.cli ? "here27.cliTip" : "here27.chatTip", { agent: name }) : undefined}
            onClick={() => (row.cli ? start(row.agent, "terminal") : launch(row.agent))}>
            <Icon name={row.agent} size={14} />
            <span className="menu-label">{row.cli ? `${name} ${t("here27.cli")}` : name}</span>
            {!here && repo && <> <span className="ntm-tag">{t("newtab27.worktreeTag")}</span></>}
            {off && <> <span className="ntm-reason">{noChat}</span></>}
          </button>
        </Fragment>;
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

