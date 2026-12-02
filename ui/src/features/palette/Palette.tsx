import { ErrorMessage } from "../../ui/ErrorState";
import { useEffect, useId, useMemo, useRef, useState } from "react";
import { reloadWindow } from "../../app/reload";
import { shallow } from "zustand/shallow";
import type { FileMatches } from "../../bindings/FileMatches";
import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { useAccounts } from "../../state/accounts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useTabs } from "../../state/tabs";
import { sidebarIsCollapsed, useUi, type Viewer } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { StateGlyph } from "../../ui/StateGlyph";
import { Modal } from "../../ui/Modal";
import "../../ui/primitives.css";
import { useHotkey } from "../../ui/hotkeys";
import { useOverlayStore } from "../../ui/overlay";
import { statusVisual } from "../sidebar/status";
import { requestCloseTab } from "../tabs/closing";
import { useSessionSearchSource } from "../usage/useSessionSearchSource";
import { buildResults, type Group, type PaletteItem, type PaletteSession } from "./search";
import "./palette.css";
import { LostSessions } from "../hosts/LostSessions";

const FILE_LIMIT = 50;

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
  const currentSessionId = useUi(s => s.currentSessionId);
  // S-SH-4: the tab that is selected now (the chat shows its session), the one "Đóng tab" closes
  const selectedTab = useUi(s => s.view === "chat" ? s.currentSessionId : null);
  const hasTab = useTabs(s => selectedTab !== null && s.tabs.includes(selectedTab));
  const session = filesMode && currentSessionId ? byId.get(currentSessionId) : undefined;
  const [query, setQuery] = useState("");
  const sessionSearchError = useSessionSearchSource(filesMode ? "" : query);
  const fileResult = useFileSearch(session?.id, query.trim());
  const matches = fileResult && "paths" in fileResult ? fileResult : undefined;
  const fileError = fileResult && "error" in fileResult ? fileResult.error : undefined;
  const searchError = filesMode ? fileError : sessionSearchError;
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
  const action = (id: string, title: string, icon: PaletteItem["icon"], run: () => void, kbd?: string): PaletteItem =>
    ({ id, title, icon, run, kbd, badge: t("palette.action") });
  const goToFile = action("go-to-file", t("palette.goToFile"), "file", () => {
    setQuery("");
    setSelected(0);
    useUi.getState().setPaletteMode("files");
  }, "Ctrl+P");
  const actions: PaletteItem[] = [
    action("split", t("sidebar.splitView"), "grid", () => useUi.getState().setView("grid")),
    action("open-database", t("db.open"), "database", () => useUi.getState().setView("db")),
    action("new", t("create.title"), "plus", () => useUi.getState().openCreate({ projectId: currentProject() }), "Ctrl+N"),
    ...(hasTab && selectedTab !== null ? [action("close-tab", t("palette.closeTab"), "x", () => requestCloseTab(selectedTab))] : []),
    action("addProject", t("sidebar.addProject"), "folder", () => useUi.getState().openDialog({ kind: "addProject" })),
    action("theme", t("palette.toggleTheme"), "moon", () => {
      const ui = useUi.getState();
      ui.setTheme(ui.theme === "dark" ? "light" : "dark");
    }),
    action("language", t("palette.switchLanguage"), "chat", () => {
      const ui = useUi.getState();
      ui.setLanguage(ui.language === "vi" ? "en" : "vi");
    }),
    action("lost-sessions", t("ub21.title"), "terminal", onLost),
    goToFile,
    action("sidebar", t("palette.toggleSidebar"), "chevl", () => {
      const ui = useUi.getState();
      ui.setSidebarCollapsed(!sidebarIsCollapsed(ui));
    }, "Ctrl+B"),
    action("setupAccounts", t("palette.setupAccounts"), "users", () => useAccounts.getState().openSetup()),
    { ...action("reload-window", t("rs.reload"), "refresh", () => reloadWindow()), sub: t("rs.reload.hint") },
  ];
  const groups: Group[] = filesMode ? [] : buildResults(query, {
    sessions, projects, actions,
    onCreate: name => useUi.getState().openCreate({ name, projectId: currentProject() }),
  }, t).filter(group => !contentsMode || group.id === "session-contents");
  const paths = matches?.paths.slice(0, FILE_LIMIT) ?? [];
  if (session && paths.length) {
    groups.push({
      id: "files",
      label: t("details.tab.files"),
      items: paths.map(path => {
        const split = path.lastIndexOf("/");
        return {
          id: path, icon: "file", title: path.slice(split + 1), sub: path.slice(0, Math.max(0, split)), badge: "",
          run: () => {
            const ui = useUi.getState();
            if (ui.view !== "chat" || ui.currentSessionId !== session.id) ui.openSession(session.id);
            ui.openViewer({ kind: "file", sessionId: session.id, path });
          },
        };
      }),
    });
  }
  const title = filesMode ? session ? t("palette.filesTitle", { name: session.title }) : t("palette.goToFile") : contentsMode ? t("settings.s.contents") : t("palette.title");
  const emptyLine = filesMode
    ? !session ? t("palette.filesNoSession") : !query.trim() ? t("palette.filesHint") : matches ? t("palette.filesNone") : ""
    : contentsMode ? t(query.trim() ? "palette.contentsNone" : "palette.contentsHint") : t("palette.empty");
  const items = groups.flatMap(g => g.items);
  const mixedKinds = query.trim() !== "" && new Set(groups.map(g => g.id === "recent" ? "sessions" : g.id === "create" ? "actions" : g.id)).size > 1;
  const index = Math.min(selected, Math.max(0, items.length - 1));
  const run = (item = items[index]) => {
    if (!item) return;
    if (filesMode) {
      item.run();
      openedFile.current = useUi.getState().viewer;
      close();
      return;
    }
    if (item !== goToFile) close();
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
      if (document.activeElement === document.body && ui.view === "chat" && ui.viewer === viewer) {
        document.querySelector<HTMLButtonElement>(".chat-panel .vw-back")?.focus();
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
            placeholder={filesMode || contentsMode ? title : t("palette.placeholder")} value={query} onChange={e => { setQuery(e.target.value); setSelected(0); }} />
        </div>
        {searchError && <div role="alert" className="settings-error"><ErrorMessage error={searchError} /></div>}
        <div id={listId} role="listbox" aria-label={title} className="palette-list">
          {groups.map(group => (
            <div key={group.id} role="group" aria-label={group.label}>
              {!filesMode && <div className="palette-heading" aria-hidden="true">{group.label}</div>}
              {group.items.map(item => {
                const i = next++;
                const session = byId.get(item.id);
                return (
                  <div key={item.id} id={`${id}-option-${i}`} role="option" aria-selected={i === index} aria-label={[item.title, item.sub, item.badge].filter(Boolean).join(" · ")} title={item.status ? item.badge : undefined}
                    className="palette-row" ref={i === index ? row : undefined}
                    onMouseEnter={() => setSelected(i)} onMouseMove={() => setSelected(i)} onMouseDown={e => e.preventDefault()} onClick={() => run(item)}>
                    <span className="palette-mark" aria-hidden="true" data-selected={i === index}>›</span>
                    {item.status ? <StateGlyph visual={session?.visual ?? "idle"} /> : <Icon name={item.icon ?? "search"} />}
                    <span className="palette-text"><b>{item.title}</b>{item.sub && <small>{item.sub}</small>}</span>
                    {item.kbd && <kbd className="kbd">{item.kbd}</kbd>}{mixedKinds && <span className="palette-badge badge badge-secondary">{group.id === "sessions" || group.id === "recent" || group.id === "session-contents" ? t("palette.sessions") : group.id === "projects" ? t("palette.project") : group.id === "settings" ? t("sidebar.settings") : t("palette.action")}</span>}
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
            <span><kbd className="kbd">Esc</kbd> {t("palette.close")}</span>
          </div>
        </div>
    </Modal>
  );
}
