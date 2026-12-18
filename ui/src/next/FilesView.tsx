import { useEffect, useId, useMemo, useRef, useState } from "react";
import { useT } from "../i18n";
import type { Api } from "../ipc/api";
import { useApi } from "../ipc/context";
import { describeError, type DescribedError } from "../ipc/errorText";
import { useChanges } from "../state/changes";
import { EMPTY_FILES, useFiles, watchFiles } from "../state/files";
import { useProjects } from "../state/projects";
import { useSessions } from "../state/sessions";
import { useSettings } from "../state/settings";
import { useUi } from "../state/ui";
import { flash } from "../ui/flash";
import { ErrorState } from "../ui/ErrorState";
import { Icon } from "../ui/Icon";
import { Menu, type MenuItem } from "../ui/Menu";
import { Tooltip } from "../ui/Tooltip";
import { composing } from "../ui/hotkeys";
import { useSessionChanges } from "../features/changes/useSessionChanges";
import { FileTree } from "../features/files/FileTree";
import { absolutePath, FOLDER_PAGE, marksOf, rowsOf, rowsOfPaths, type EntryRow } from "../features/files/tree";
import { useSettingsBlock } from "./settings/useSettingsBlock";
import "../features/files/files.css";
import "./Changes.css";

/** How long the filter box waits for the typing to pause before it asks the core (ms). */
const FIND_AFTER_MS = 200;

type Found = { sessionId: string; attempt: number; paths: string[]; truncated: boolean; error: DescribedError | null };

/** The files whose path holds `query`, asked for once the typing pauses. */
function useFound(api: Api, sessionId: string, query: string, attempt: number): Found | null {
  const [found, setFound] = useState<Found | null>(null);
  const wanted = query.trim();
  useEffect(() => {
    if (wanted === "") return;
    let live = true;
    const timer = setTimeout(() => {
      api.filesFind(sessionId, wanted).then(
        ({ paths, truncated }) => live && setFound({ sessionId, attempt, paths, truncated, error: null }),
        e => live && setFound({ sessionId, attempt, paths: [], truncated: false, error: describeError(e) }),
      );
    }, FIND_AFTER_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [api, sessionId, wanted, attempt]);
  return wanted && found?.sessionId === sessionId && found.attempt === attempt ? found : null;
}

/**
 * The Details pane's Files tab (S-DT-4..6, S-DT-8, S-DT-10): the session's folder (its worktree, or the project's folder) as a tree.
 * A folder is read when it is opened; ignored entries are hidden or dimmed by the appearance setting. Files that changed
 * show the letter and colour of the Changes tab. The box above filters by name over the whole folder (the core looks, once the typing pauses) and shows the
 * matches as a tree. A file opens in the main area (S-DT-7). The tree follows the agent: when the worktree's changed files are
 * not the same any more, the folders already read are read again.
 */
export function FilesView(props: { sessionId: string }) {
  const { sessionId } = props;
  const t = useT();
  const api = useApi();
  const session = useSessions(s => s.byId[sessionId]);
  const remote = Boolean(session && session.host_id !== "local");
  const projectName = useProjects(s => s.projects.find(project => project.id === session?.project_id)?.name);
  const { dirs, open, error, failedDir, refreshing } = useFiles(s => s.bySession[sessionId]) ?? EMPTY_FILES;
  const { status } = useSessionChanges(sessionId);
  const viewer = useUi(s => s.viewer);
  const [appearance, setAppearance] = useSettingsBlock("appearance");
  const [searchOpen, setSearchOpen] = useState(false);
  const searchId = useId();
  const searchButton = useRef<HTMLButtonElement>(null);
  const searchInput = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState("");
  const [attempt, setAttempt] = useState(0);
  const searching = query.trim() !== "";
  const found = useFound(api, sessionId, query, attempt);
  const [limits, setLimits] = useState<ReadonlyMap<string, number>>(new Map());
  const [menu, setMenu] = useState<{ row: EntryRow; x: number; y: number; anchor?: HTMLElement } | null>(null);
  const [overflow, setOverflow] = useState<HTMLElement>();

  useEffect(() => watchFiles(api, sessionId), [api, sessionId]);

  // The agent writes in this folder. A new or a removed file shows in the worktree's status, so when the changed files are
  // no longer the same ones the folders that were read are read again. (The first status is not a change.)
  const changed = useMemo(() => (status ? JSON.stringify(status.files) : null), [status]);
  const before = useRef<string | null>(null);
  useEffect(() => {
    if (!remote && before.current !== null && changed !== null && changed !== before.current) {
      void useFiles.getState().refresh(api, sessionId, { coalesce: true });
    }
    before.current = changed;
  }, [api, sessionId, changed, remote]);

  const marks = useMemo(() => marksOf(status), [status]);
  const rows = useMemo(() => rowsOf(dirs, open, appearance.show_git_ignored, limits), [dirs, open, appearance.show_git_ignored, limits]);
  const matches = useMemo(() => found ? rowsOfPaths(found.paths) : [], [found]);
  const openPath = viewer?.kind === "file" && viewer.sessionId === sessionId ? viewer.path : null;
  function changeQuery(next: string) {
    if (next.trim() !== query.trim()) setAttempt(n => n + 1);
    setQuery(next);
  }
  function closeSearch() {
    changeQuery("");
    setSearchOpen(false);
    searchButton.current?.focus();
  }
  function openFile(row: EntryRow) {
    if (row.kind === "file") useUi.getState().openViewer({ kind: "file", sessionId, path: row.path });
  }

  function activate(row: EntryRow) {
    if (row.kind === "file") openFile(row);
    else void useFiles.getState().toggle(api, sessionId, row.path);
  }
  const openRowMenu = (row: EntryRow, at: { x: number; y: number }, anchor?: HTMLElement) => setMenu({ row, ...at, anchor });

  const fail = (e: unknown) => flash(describeError(e));
  const items = (row: EntryRow): MenuItem[] => {
    const full = absolutePath(session?.cwd ?? "", row.path);
    return [
      { kind: "head", label: row.name },
      {
        kind: "item",
        label: t("files.copyPath"),
        icon: "copy",
        onSelect: () => void navigator.clipboard.writeText(full).then(() => flash(t("details.copied")), fail),
      },
      ...(session && (row.kind === "file" || session.host_id === "local") ? [{
        kind: "item" as const, label: t("details.openCode"), icon: "file" as const,
        onSelect: () => void (row.kind === "file" ? api.openInEditorAt(session.host_id, full, 1) : api.openInEditor(full)).catch(fail),
      }] : []),
    ];
  };

  return (
    <section className="files" aria-label={t("details.tab.files")}>
      <header className="fl-head">
        <div className="fl-context">
          {projectName && <Tooltip content={projectName}><span className="fl-name">{projectName}</span></Tooltip>}
        </div>
        <Tooltip content={t("next.files.search")}>
          <button ref={searchButton} type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("next.files.search")}
            aria-expanded={searchOpen} aria-controls={searchOpen ? searchId : undefined}
            onClick={() => searchOpen ? closeSearch() : setSearchOpen(true)}>
            <Icon name="search" size={14} />
          </button>
        </Tooltip>
        <Tooltip content={t("files.collapseAll")}>
        <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("files.collapseAll")} onClick={() => useFiles.getState().collapseAll(sessionId)}>
          <Icon name="collapse-all" size={14} />
        </button>
        </Tooltip>
        <Tooltip content={t("changes.refresh")}>
        <button
          type="button"
          className="btn btn-ghost btn-icon-xs"
          aria-label={t("changes.refresh")}
          aria-busy={refreshing}
          onClick={() => {
            void useFiles.getState().refresh(api, sessionId);
            void useChanges.getState().load(api, sessionId, { manual: true });
            if (searching) setAttempt(n => n + 1);
          }}
        >
          <Icon name="refresh" size={14} />
        </button>
        </Tooltip>
        <Tooltip content={t("next.files.more")}>
          <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("next.files.more")}
            aria-haspopup="menu" aria-expanded={Boolean(overflow)}
            onClick={e => setOverflow(overflow ? undefined : e.currentTarget)}>
            <Icon name="dots" size={14} />
          </button>
        </Tooltip>
      </header>
      {searchOpen && <div className="fl-search-row" id={searchId}>
        <div className="fl-search">
          <Icon name="search" size={14} />
          <input ref={searchInput} autoFocus className="input input-compact" type="search" value={query}
            onChange={e => changeQuery(e.target.value)} aria-label={t("files.filter")} placeholder={t("files.filterPh")}
            onKeyDown={e => {
              if (e.key === "Escape" && !composing(e)) {
                e.preventDefault();
                e.stopPropagation();
                closeSearch();
              }
            }} />
          {query !== "" && <span className="fl-clear"><Tooltip content={t("files.clear")}>
            <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("files.clear")}
              onClick={() => { changeQuery(""); searchInput.current?.focus(); }}>
              <Icon name="x" size={12} />
            </button>
          </Tooltip></span>}
        </div>
      </div>}
      <div className="fl-body" hidden={searching}>
        {(remote || error !== null) && <p className="fl-note" role="status">{t("m39b.files.stale")}
          {error === null && <button type="button" className="btn btn-ghost btn-sm" disabled={refreshing}
            onClick={() => void useFiles.getState().refresh(api, sessionId)}>{t("error.retry")}</button>}
        </p>}
        {error !== null ? <ErrorState title={t(failedDir ? "error.folderLoad" : "error.filesLoad")} error={error}
          retrying={failedDir ? open.has(failedDir) : refreshing}
          onRetry={() => {
            const files = useFiles.getState();
            const current = files.bySession[sessionId];
            if (!failedDir) void files.refresh(api, sessionId);
            else if (!current?.open.has(failedDir)) void files.toggle(api, sessionId, failedDir);
          }} /> : !dirs[""] && !remote ? <p className="fl-note" role="status">{t("next.files.loading")}</p> : null}
        <FileTree
          rows={rows}
          label={t("files.tree")}
          openPath={openPath}
          marks={marks}
          onActivate={activate}
          onMore={dir => setLimits(now => new Map(now).set(dir, (now.get(dir) ?? FOLDER_PAGE) + FOLDER_PAGE))}
          onMenu={openRowMenu}
        />
        {dirs[""] !== undefined && rows.length === 0 ? <p className="fl-note" role="status">{t("files.empty")}</p> : null}
      </div>
      {searching && <section className="fl-body fl-results" aria-label={t("next.files.results")}>
        {!found ? <p className="fl-note" role="status">{t("next.files.searching")}</p>
          : found.error ? <ErrorState title={t("error.filesSearch")} error={found.error} onRetry={() => setAttempt(n => n + 1)} />
          : matches.length === 0 ? <p className="fl-note" role="status">{t("files.noMatch")}</p>
          : <>
            {found.truncated && <p className="fl-note" role="status">{t("files.truncated", { n: found.paths.length })}</p>}
            <FileTree rows={matches} label={t("files.tree")} openPath={openPath} marks={marks} onActivate={openFile}
              onMore={() => { /* Search returns a capped snapshot without folder paging. */ }} onMenu={openRowMenu} />
          </>}
      </section>}
      {overflow && <Menu anchor={overflow} align="end" label={t("next.files.more")} className="workspace-session-menu"
        onClose={() => setOverflow(undefined)} items={[
          { kind: "item", label: t("settings.u.gitIgnored"), checked: appearance.show_git_ignored, onSelect: () => {
            const current = useSettings.getState().settings?.appearance ?? appearance;
            void setAppearance({ ...current, show_git_ignored: !current.show_git_ignored }).catch(fail);
          } },
          ...(session?.host_id === "local" ? [{
            kind: "item" as const, label: t("details.openCode"), icon: "file" as const,
            onSelect: () => void api.openInEditor(session.cwd).catch(fail),
          }] : []),
        ]} />}
      {menu ? <Menu items={items(menu.row)} label={t("files.menu")} point={menu} anchor={menu.anchor} onClose={() => setMenu(null)} /> : null}
    </section>
  );
}
