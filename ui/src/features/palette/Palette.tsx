import { ErrorMessage } from "../../ui/ErrorState";
import { useEffect, useId, useMemo, useRef, useState } from "react";
import { shallow } from "zustand/shallow";
import { openCreateForOpenSession } from "../../app/newSession";
import type { FileMatches } from "../../bindings/FileMatches";
import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useTabs } from "../../state/tabs";
import { useUi, type Viewer } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { StateGlyph } from "../../ui/StateGlyph";
import { Modal } from "../../ui/Modal";
import "../../ui/primitives.css";
import { composing, useHotkey } from "../../ui/hotkeys";
import { useOverlayStore } from "../../ui/overlay";
import { statusVisual } from "../sidebar/status";
import { DiffLetter } from "../tabs/FileTab";
import { useSessionSearchSource } from "../usage/useSessionSearchSource";
import { buildOpenTabs, buildResults, buildTabResults, fold, type Group, type PaletteItem, type PaletteSession } from "./search";
import { appActions } from "./appActions";
import "./palette.css";
import { LostSessions } from "../hosts/LostSessions";

const FILE_LIMIT = 50;
const AGENT_ROWS = [
  { agent: "claude", icon: "claude", label: "omnibox.newClaude" },
  { agent: "codex", icon: "codex", label: "omnibox.newCodex" },
  { agent: "blank", icon: "terminal", label: "omnibox.newTerminal" },
] as const;

function usePaletteSessions() {
  const snapshot = useRef<{ byId: Record<string, Session>; rows: PaletteSession[] }>(undefined);
  return useSessions(({ byId }) => {
    const previous = snapshot.current;
    if (previous?.byId === byId) return previous.rows;
    const rows = Object.values(byId).map((session): PaletteSession => ({
      id: session.id,
      title: session.title,
      ticket: session.ticket,
      branch: session.worktree?.branch,
      project_id: session.project_id,
      state: session.state,
      visual: statusVisual(session),
      updated_at: session.updated_at,
      mode: session.mode,
    }));
    const stableRows = previous && previous.rows.length === rows.length &&
      rows.every((row, index) => shallow(row, previous.rows[index])) ? previous.rows : rows;
    snapshot.current = { byId, rows: stableRows };
    return stableRows;
  });
}

export function Palette() {
  const open = useUi(s => s.paletteOpen);
  const t = useT();
  const [lost, setLost] = useState(false);
  useHotkey("mod+p", () => useUi.getState().setPaletteOpen(true, "files"), { allowInInput: true });
  return <>
    {open && <OpenPalette onLost={() => setLost(true)} />}
    {lost && <Modal title={t("ub21.title")} closeLabel={t("common.close")} onClose={() => setLost(false)} size="list"><LostSessions hideHeading /></Modal>}
  </>;
}

function useFileSearch(sessionId: string | undefined, query: string) {
  const api = useApi();
  const [result, setResult] = useState<{ sessionId: string; query: string; data: FileMatches | { error: DescribedError } }>();
  useEffect(() => {
    setResult(undefined);
    if (!sessionId || !query) return;
    let active = true;
    const timer = setTimeout(() => {
      const finish = (data: FileMatches | { error: DescribedError }) => {
        if (active) setResult({ sessionId, query, data });
      };
      void api.filesFind(sessionId, query).then(finish, e => finish({ error: describeError(e) }));
    }, 100);
    return () => { active = false; clearTimeout(timer); };
  }, [api, sessionId, query]);
  return result && result.sessionId === sessionId && result.query === query ? result.data : undefined;
}

function OpenPalette({ onLost }: { onLost: () => void }) {
  const t = useT();
  const sessions = usePaletteSessions();
  const byId = useMemo(() => new Map(sessions.map(session => [session.id, session])), [sessions]);
  const projects = useProjects(s => s.projects);
  const paletteMode = useUi(s => s.paletteMode);
  const filesMode = paletteMode === "files";
  const contentsMode = paletteMode === "contents";
  const tabMode = paletteMode === "tab";
  const currentSessionId = useUi(s => s.currentSessionId);
  // S-SH-4: the tab that is selected now (the chat shows its session), the one "Đóng tab" closes
  const selectedTab = useUi(s => s.view === "chat" ? s.currentSessionId : null);
  useTabs(s => selectedTab !== null && s.tabs.includes(selectedTab) && !s.pinned.has(selectedTab));
  const openTabs = useTabs(s => tabMode ? s.tabs : null);
  // S-UX-7 (M28-T09): every workspace's tabs, for the "Tab đang mở" group; the ages count from the palette's opening
  const workspaces = useTabs(s => s.workspaces);
  const currentWorkspace = useTabs(s => s.current);
  const seen = useTabs(s => s.seen);
  const [now] = useState(Date.now);
  const session = (filesMode || tabMode) && currentSessionId ? byId.get(currentSessionId) : undefined;
  const [query, setQuery] = useState("");
  const sessionSearchError = useSessionSearchSource(filesMode || tabMode ? "" : query);
  const fileResult = useFileSearch(session?.id, query.trim());
  const matches = fileResult && "paths" in fileResult ? fileResult : undefined;
  const fileError = fileResult && "error" in fileResult ? fileResult.error : undefined;
  const searchError = filesMode || tabMode ? fileError : sessionSearchError;
  const [selected, setSelected] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const row = useRef<HTMLDivElement>(null);
  const openedFile = useRef<Viewer | null>(null);
  const id = useId();
  const isTop = useOverlayStore(s => [...s.open].at(-1) === id);
  const listId = `${id}-list`;
  const close = () => useUi.getState().setPaletteOpen(false);
  const currentProject = () => {
    const sid = useUi.getState().currentSessionId;
    return sid ? useSessions.getState().byId[sid]?.project_id : undefined;
  };
  const resetQuery = () => {
    setQuery("");
    setSelected(0);
  };
  const actions = tabMode || filesMode ? [] : appActions(t, {
    onLost,
    onGoToFile: () => {
      resetQuery();
      useUi.getState().setPaletteMode("files");
    },
    onNewTab: () => {
      resetQuery();
      useUi.getState().setPaletteMode("tab");
    },
  });
  const modeActions = actions.filter(action => action.id === "go-to-file" || action.id === "new-tab");
  const groups: Group[] = openTabs ? buildTabResults(query, sessions, openTabs, t) : filesMode ? [] : buildResults(query, {
    sessions, projects, actions,
    onCreate: name => useUi.getState().openCreate({ name, projectId: currentProject() }),
  }, t).filter(group => !contentsMode || group.id === "session-contents");
  const allMode = paletteMode === "all";
  const tabGroup = allMode ? buildOpenTabs(query, { workspaces, current: currentWorkspace, seen }, byId, projects, t, now) : null;
  if (tabGroup) groups.unshift(tabGroup);
  // with no query, a digit picks one of the first nine rows (M28-T09)
  const digits = allMode && query === "";
  const paths = matches?.paths.slice(0, FILE_LIMIT) ?? [];
  let fileItems: PaletteItem[] = [];
  if (session && paths.length) {
    fileItems = paths.map(path => {
      const split = path.lastIndexOf("/");
      return {
        id: path, icon: "file", title: path.slice(split + 1), sub: path.slice(0, Math.max(0, split)), badge: "",
        run: () => {
          const ui = useUi.getState();
          if (ui.view !== "chat" || ui.currentSessionId !== session.id) ui.openSession(session.id);
          ui.openViewer({ kind: "file", sessionId: session.id, path });
        },
      };
    });
    groups.push({ id: "files", label: t("details.tab.files"), items: fileItems });
  }
  if (tabMode) {
    const q = fold(query.trim());
    const agents = AGENT_ROWS.map(({ agent, icon, label }): PaletteItem => ({
      id: agent, icon, title: t(label), badge: "",
      run: () => useUi.getState().openCreate({ agent, projectId: currentProject() }),
    })).filter(item => fold(item.title).includes(q));
    groups.push({
      id: "create", label: t("palette.createGroup"),
      items: [...agents, { id: "new-session", icon: "plus", title: t("omnibox.newSession"), badge: "", run: openCreateForOpenSession }],
    });
  }
  const title = filesMode ? session ? t("palette.filesTitle", { name: session.title }) : t("palette.goToFile")
    : tabMode ? t("settings.shortcut.new-tab") : contentsMode ? t("settings.s.contents") : t("palette.title");
  const placeholder = tabMode ? t("omnibox.placeholder") : filesMode || contentsMode ? title : t("palette.placeholder");
  const emptyLine = filesMode
    ? !session ? t("palette.filesNoSession") : !query.trim() ? t("palette.filesHint") : matches ? t("palette.filesNone") : ""
    : contentsMode ? t(query.trim() ? "palette.contentsNone" : "palette.contentsHint") : t("palette.empty");
  const items = groups.flatMap(g => g.items);
  const mixedKinds = !tabMode && query.trim() !== "" && new Set(groups.map(g => g.id === "recent" || g.id === "open-tabs" ? "sessions" : g.id === "create" ? "actions" : g.id)).size > 1;
  const index = Math.min(selected, Math.max(0, items.length - 1));
  const run = (item = items[index]) => {
    if (!item) return;
    if (fileItems.includes(item)) {
      item.run();
      openedFile.current = useUi.getState().viewer;
      close();
      return;
    }
    if (!modeActions.includes(item)) close();
    item.run();
  };
  const options = { allowInInput: true, allowWithOverlay: true, enabled: isTop };
  useHotkey("arrowdown", () => setSelected((index + 1) % Math.max(1, items.length)), options);
  useHotkey("arrowup", () => setSelected((index - 1 + items.length) % Math.max(1, items.length)), options);
  useHotkey("enter", () => run(), options);
  useEffect(() => () => {
    const viewer = openedFile.current;
    if (!viewer) return;
    // After unmount, let Modal finish restoring its opener before checking for lost focus.
    queueMicrotask(() => {
      const ui = useUi.getState();
      // the file's path, first in its view's bar (M28-T08: the bar has no Back button; Tab goes on into the file)
      if (document.activeElement === document.body && ui.view === "chat" && ui.viewer === viewer) {
        document.querySelector<HTMLElement>('.chat-panel .vw-title [tabindex="0"]')?.focus();
      }
    });
  }, []);
  // a block body: Chromium answers scrollIntoView() with a Promise, and an effect must return a clean-up function or nothing
  useEffect(() => {
    row.current?.scrollIntoView?.({ block: "nearest" });
  }, [index, query, items[index]?.id]);

  let next = 0;
  return (
    <Modal id={id} variant="palette" title={title} onClose={close}>
        <div className="palette-input">
          <Icon name="search" size={20} />
          <input ref={input} autoFocus role="combobox" aria-label={title} aria-autocomplete="list" aria-expanded="true"
            aria-controls={listId} aria-activedescendant={items[index] ? `${id}-option-${index}` : undefined}
            placeholder={placeholder} value={query} onChange={e => { setQuery(e.target.value); setSelected(0); }}
            onKeyDown={e => {
              const item = digits && /^[1-9]$/.test(e.key) && !e.ctrlKey && !e.altKey && !e.metaKey && !composing(e) ? items[Number(e.key) - 1] : undefined;
              if (!item) return;
              e.preventDefault();
              run(item);
            }} />
        </div>
        {searchError && <div role="alert" className="settings-error"><ErrorMessage error={searchError} /></div>}
        <div id={listId} role="listbox" aria-label={title} className="palette-list">
          {groups.map(group => (
            <div key={group.id} role="group" aria-label={group.label}>
              {!filesMode && <div className="palette-heading section-label" aria-hidden="true">{group.label}</div>}
              {group.items.map(item => {
                const i = next++;
                const session = byId.get(item.sessionId ?? item.id);
                return (
                  <div key={item.id} id={`${id}-option-${i}`} role="option" aria-selected={i === index} aria-label={[item.title, item.sub, item.chip, item.age, item.badge].filter(Boolean).join(" · ")} title={item.status ? item.badge : undefined}
                    className="palette-row" ref={i === index ? row : undefined}
                    onMouseEnter={() => setSelected(i)} onMouseMove={() => setSelected(i)} onMouseDown={e => e.preventDefault()} onClick={() => run(item)}>
                    {item.status ? <StateGlyph visual={session?.visual ?? "idle"} /> : <Icon name={item.icon ?? "search"} />}
                    <span className="palette-text"><b>{item.title}</b>{item.diff && <DiffLetter tab={item.diff} />}{item.sub && <small>{item.sub}</small>}</span>
                    {item.chip && <span className="palette-chip badge badge-outline">{item.chip}</span>}
                    {item.age && <span className="palette-age">{item.age}</span>}
                    {item.kbd && <kbd className="kbd">{item.kbd}</kbd>}{mixedKinds && <span className="palette-badge badge badge-secondary">{group.id === "open-tabs" ? t("palette.openTab") : group.id === "sessions" || group.id === "recent" || group.id === "session-contents" ? t("palette.sessions") : group.id === "projects" ? t("palette.project") : group.id === "settings" ? t("sidebar.settings") : t("palette.action")}</span>}
                    {digits && i < 9 && <kbd className="kbd palette-digit">{i + 1}</kbd>}
                  </div>
                );
              })}
            </div>
          ))}
          {items.length === 0 && emptyLine && <div className="palette-empty">{emptyLine}</div>}
        </div>
        <div className="palette-footer">
          {matches && (matches.truncated || matches.paths.length > FILE_LIMIT) && (
            <div className="palette-file-limit">{t("palette.filesTruncated", { n: paths.length })}</div>
          )}
          <div className="palette-keys">
            <span><kbd className="kbd">↑</kbd> <kbd className="kbd">↓</kbd> {t("palette.move")}</span>
            <span><kbd className="kbd">Enter</kbd> {t("palette.open")}</span>
            {digits && items.length > 0 && <span><kbd className="kbd">1–9</kbd> {t("palette.pick")}</span>}
            <span><kbd className="kbd">Esc</kbd> {t("palette.close")}</span>
          </div>
        </div>
    </Modal>
  );
}
