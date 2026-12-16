import { useEffect, useMemo, useRef, useState } from "react";
import { useT } from "../i18n";
import type { Api } from "../ipc/api";
import { useApi } from "../ipc/context";
import { describeError, type DescribedError } from "../ipc/errorText";
import { useChanges } from "../state/changes";
import { EMPTY_FILES, useFiles } from "../state/files";
import { useSessions } from "../state/sessions";
import { useSettings } from "../state/settings";
import { useUi } from "../state/ui";
import { flash } from "../ui/flash";
import { ErrorState } from "../ui/ErrorState";
import { Icon } from "../ui/Icon";
import { Menu, type MenuItem } from "../ui/Menu";
import { Tooltip } from "../ui/Tooltip";
import { useSessionChanges } from "../features/changes/useSessionChanges";
import { FileTree } from "../features/files/FileTree";
import { absolutePath, FOLDER_PAGE, marksOf, rowsOf, rowsOfPaths, type EntryRow } from "../features/files/tree";
import "../features/files/files.css";

/** How long the filter box waits for the typing to pause before it asks the core (ms). */
const FIND_AFTER_MS = 200;

type Found = { query: string; paths: string[]; truncated: boolean; error: DescribedError | null };

/** The files whose path holds `query`, asked for once the typing pauses; the last answer stays on screen until the next one comes. `null` without a query. */
function useFound(api: Api, sessionId: string, query: string, attempt: number): Found | null {
  const [found, setFound] = useState<Found | null>(null);
  const wanted = query.trim();
  useEffect(() => {
    if (wanted === "") return;
    let live = true;
    const timer = setTimeout(() => {
      api.filesFind(sessionId, wanted).then(
        ({ paths, truncated }) => live && setFound({ query: wanted, paths, truncated, error: null }),
        e => live && setFound({ query: wanted, paths: [], truncated: false, error: describeError(e) }),
      );
    }, FIND_AFTER_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [api, sessionId, wanted, attempt]);
  return wanted === "" ? null : found;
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
  const { dirs, open, error, failedDir, refreshing } = useFiles(s => s.bySession[sessionId]) ?? EMPTY_FILES;
  const { status } = useSessionChanges(sessionId);
  const viewer = useUi(s => s.viewer);
  const showGitIgnored = useSettings(s => s.settings?.appearance.show_git_ignored ?? true);
  const [query, setQuery] = useState("");
  const [attempt, setAttempt] = useState(0);
  const found = useFound(api, sessionId, query, attempt);
  const [limits, setLimits] = useState<ReadonlyMap<string, number>>(new Map());
  const [menu, setMenu] = useState<{ row: EntryRow; x: number; y: number; anchor?: HTMLElement } | null>(null);

  useEffect(() => {
    void useFiles.getState().refresh(api, sessionId);
  }, [api, sessionId]);

  // The agent writes in this folder. A new or a removed file shows in the worktree's status, so when the changed files are
  // no longer the same ones the folders that were read are read again. (The first status is not a change.)
  const changed = useMemo(() => (status ? JSON.stringify(status.files) : null), [status]);
  const before = useRef<string | null>(null);
  useEffect(() => {
    if (before.current !== null && changed !== null && changed !== before.current) void useFiles.getState().refresh(api, sessionId);
    before.current = changed;
  }, [api, sessionId, changed]);

  const marks = useMemo(() => marksOf(status), [status]);
  const rows = useMemo(() => (found ? rowsOfPaths(found.paths) : rowsOf(dirs, open, showGitIgnored, limits)), [found, dirs, open, showGitIgnored, limits]);
  const openPath = viewer?.kind === "file" && viewer.sessionId === sessionId ? viewer.path : null;
  const searchError = found?.query === query.trim() ? found.error : null;

  function activate(row: EntryRow) {
    if (row.kind === "file") useUi.getState().openViewer({ kind: "file", sessionId, path: row.path });
    else if (!found) void useFiles.getState().toggle(api, sessionId, row.path);
  }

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
        <div className="fl-search">
          <Icon name="search" size={14} />
          <input className="input input-compact" type="search" value={query} onChange={e => setQuery(e.target.value)} aria-label={t("files.filter")} placeholder={t("files.filterPh")} />
          {query !== "" ? (
            <span className="fl-clear"><Tooltip content={t("files.clear")}>
            <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("files.clear")} onClick={() => setQuery("")}>
              <Icon name="x" size={12} />
            </button>
            </Tooltip></span>
          ) : null}
        </div>
        <Tooltip content={t("changes.refresh")}>
        <button
          type="button"
          className="btn btn-ghost btn-icon-xs"
          aria-label={t("changes.refresh")}
          onClick={() => {
            void useFiles.getState().refresh(api, sessionId);
            void useChanges.getState().load(api, sessionId);
          }}
        >
          <Icon name="refresh" size={14} />
        </button>
        </Tooltip>
        <Tooltip content={t("files.collapseAll")}>
        <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("files.collapseAll")} onClick={() => useFiles.getState().collapseAll(sessionId)}>
          <Icon name="collapse-all" size={14} />
        </button>
        </Tooltip>
      </header>
      <div className="fl-body">
        {error !== null ? <ErrorState title={t(failedDir ? "error.folderLoad" : "error.filesLoad")} error={error}
          retrying={failedDir ? open.has(failedDir) : refreshing}
          onRetry={() => {
            const files = useFiles.getState();
            const current = files.bySession[sessionId];
            if (!failedDir) void files.refresh(api, sessionId);
            else if (!current?.open.has(failedDir)) void files.toggle(api, sessionId, failedDir);
          }} /> : searchError !== null ? <ErrorState title={t("error.filesSearch")} error={searchError}
          onRetry={() => setAttempt(n => n + 1)} /> : null}
        <FileTree
          rows={rows}
          label={t("files.tree")}
          openPath={openPath}
          marks={marks}
          onActivate={activate}
          onMore={dir => setLimits(now => new Map(now).set(dir, (now.get(dir) ?? FOLDER_PAGE) + FOLDER_PAGE))}
          onMenu={(row, at, anchor) => setMenu({ row, ...at, anchor })}
        />
        {found && found.paths.length === 0 && found.error === null ? <p className="fl-note">{t("files.noMatch")}</p> : null}
        {found?.truncated ? <p className="fl-note">{t("files.truncated", { n: found.paths.length })}</p> : null}
        {!found && dirs[""] !== undefined && rows.length === 0 ? <p className="fl-note">{t("files.empty")}</p> : null}
      </div>
      {menu ? <Menu items={items(menu.row)} label={t("files.menu")} point={menu} anchor={menu.anchor} onClose={() => setMenu(null)} /> : null}
    </section>
  );
}
