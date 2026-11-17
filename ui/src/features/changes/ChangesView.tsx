import { useCallback, useEffect, useRef, useState } from "react";
import type { GitStatus } from "../../bindings/GitStatus";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { Icon } from "../../ui/Icon";
import { CommitBox } from "./CommitBox";
import { DiffView } from "./DiffView";
import { FileList, type Group, type Selection } from "./FileList";
import { groupFiles } from "./diff";
import "./changes.css";

/** How long after the last `file_changed` event the list refreshes (S-CG-4): an agent writes files in bursts. */
const REFRESH_AFTER_MS = 1000;

const GROUP_IDS: Group[] = ["staged", "changes", "untracked"];

/**
 * After a new status: keep the picked file, follow it to the list it moved to (staging a file moves it from Changes to
 * Staged), or let go of it when it is no longer changed.
 */
function reconcile(selected: Selection | null, status: GitStatus): Selection | null {
  if (selected === null) return null;
  const groups = groupFiles(status);
  if (groups[selected.group].some(f => f.path === selected.path)) return selected;
  const moved = GROUP_IDS.find(id => groups[id].some(f => f.path === selected.path));
  return moved ? { group: moved, path: selected.path } : null;
}

type Shown = { key: string; text: string } | { key: string; error: string };

/**
 * The Changes tab (S-CG-1..4): the worktree's `git status` as Staged / Changes / Untracked, the diff of the picked file
 * beside it, and a commit box under the list. It loads when it opens, on Refresh, and one second after the last
 * `file_changed` event of this session. Every git failure is shown in the view (never a dialog) and leaves the list as it was.
 */
export function ChangesView(props: { sessionId: string }) {
  const { sessionId } = props;
  const t = useT();
  const api = useApi();
  const [status, setStatus] = useState<GitStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [selected, setSelected] = useState<Selection | null>(null);
  const [shown, setShown] = useState<Shown | null>(null);
  // Which request may still change the list: every status request and every git command takes the next number, so a
  // slow answer that was overtaken (by a click, or by a newer refresh) is dropped instead of undoing it.
  const latest = useRef(0);
  useEffect(
    () => () => {
      latest.current++; // unmounted: nothing in flight may touch the state any more
    },
    [],
  );

  const load = useCallback(async () => {
    const mine = ++latest.current;
    setLoading(true);
    try {
      const next = await api.gitStatus(sessionId);
      if (mine !== latest.current) return;
      setStatus(next);
      setSelected(s => reconcile(s, next));
      setError(null);
    } catch (e) {
      if (mine === latest.current) setError(errorText(e));
    } finally {
      if (mine === latest.current) setLoading(false);
    }
  }, [api, sessionId]);

  useEffect(() => {
    void load();
  }, [load]);

  // S-CG-4: a refresh one second after the last file the agent changed in this session
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const off = api.on("transcript-appended", ({ session_id, item }) => {
      if (session_id !== sessionId || item.event.type !== "file_changed") return;
      clearTimeout(timer);
      timer = setTimeout(() => void load(), REFRESH_AFTER_MS);
    });
    return () => {
      off();
      clearTimeout(timer);
    };
  }, [api, sessionId, load]);

  // The diff of the picked file; it is read again with every new status, since the file may have changed under it.
  useEffect(() => {
    if (selected === null) {
      setShown(null);
      return;
    }
    const key = `${selected.group}:${selected.path}`;
    let live = true;
    api.gitDiff(sessionId, selected.path, selected.group === "staged").then(
      text => live && setShown({ key, text }),
      e => live && setShown({ key, error: errorText(e) }),
    );
    return () => {
      live = false;
    };
  }, [api, sessionId, selected, status]);

  /** Runs one git command and shows the status it answers with. Rejects with git's message; callers decide where it is shown. */
  const mutate = useCallback(async (command: () => Promise<GitStatus>) => {
    latest.current++; // an older status request is stale from now on
    setBusy(true);
    try {
      const next = await command();
      latest.current++; // and so is one that started while this ran
      setStatus(next);
      setSelected(s => reconcile(s, next));
      setError(null);
    } finally {
      setBusy(false);
    }
  }, []);
  const change = (command: () => Promise<GitStatus>) => mutate(command).catch(e => setError(errorText(e)));

  const groups = status ? groupFiles(status) : { staged: [], changes: [], untracked: [] };
  const clean = status !== null && status.files.length === 0;
  const pick = selected && `${selected.group}:${selected.path}`;
  const current = shown !== null && shown.key === pick ? shown : null;

  return (
    <section className="changes" aria-label={t("chat.tabChanges")}>
      <header className="chg-head">
        {status ? (
          <>
            <span className="chg-branch" title={status.upstream ?? undefined}>
              <Icon name="branch" size={12} />
              <span className="bn">{status.branch}</span>
            </span>
            {status.ahead > 0 || status.behind > 0 ? (
              <span className="chg-ab">
                <span title={t("changes.ahead", { n: status.ahead })}>↑{status.ahead}</span>
                <span title={t("changes.behind", { n: status.behind })}>↓{status.behind}</span>
              </span>
            ) : null}
          </>
        ) : null}
        <span className="sp" />
        <button type="button" className={`chg-refresh${loading ? " spin" : ""}`} aria-label={t("changes.refresh")} title={t("changes.refresh")} onClick={() => void load()}>
          <Icon name="refresh" size={14} />
        </button>
      </header>
      {error !== null ? (
        <p className="chg-error" role="alert">
          {error}
        </p>
      ) : null}
      <div className="chg-body">
        <div className="chg-side">
          <div className="chg-list">
            {clean ? <p className="chg-clean">{t("changes.clean")}</p> : null}
            <FileList
              groups={groups}
              selected={selected}
              busy={busy}
              onSelect={setSelected}
              onStage={path => void change(() => api.gitStage(sessionId, [path]))}
              onUnstage={path => void change(() => api.gitUnstage(sessionId, [path]))}
              onDiscard={path => void change(() => api.gitDiscard(sessionId, [path]))}
            />
          </div>
          <CommitBox hasStaged={groups.staged.length > 0} busy={busy} onCommit={message => mutate(() => api.gitCommit(sessionId, message))} />
        </div>
        <DiffView
          path={selected?.path ?? null}
          text={current && "text" in current ? current.text : null}
          error={current && "error" in current ? current.error : null}
        />
      </div>
    </section>
  );
}
