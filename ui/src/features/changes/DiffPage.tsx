import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { useChanges } from "../../state/changes";
import { useTabs } from "../../state/tabs";
import { useUi, type Viewer } from "../../state/ui";
import { ErrorState } from "../../ui/ErrorState";
import { useHotkey } from "../../ui/hotkeys";
import { Icon, type IconName } from "../../ui/Icon";
import { ViewerBar } from "../../ui/ViewerBar";
import { Tooltip } from "../../ui/Tooltip";
import { useSettingsBlock } from "../settings/useSettingsBlock";
import { DiffView } from "./DiffView";
import { LETTERS } from "./FileList";
import { DIFF_RENDER_LIMIT, groupFiles, hunkStarts, parseUnifiedDiff, reconcile, statusLetter, visibleLines, type Group, type Selection } from "./diff";
import { useSessionChanges } from "./useSessionChanges";
import "./changes.css";

type Shown = { key: string; text: string } | { key: string; error: DescribedError };
const INITIAL_REVIEW = { hunk: null as number | null, limit: DIFF_RENDER_LIMIT };
const CHANGES_FIRST: Group[] = ["changes", "staged", "untracked"];
const STAGED_FIRST: Group[] = ["staged", "changes", "untracked"];

function NavButton({ label, shortcut, icon, enabled, onClick }: {
  label: string; shortcut: string; icon: IconName; enabled: boolean; onClick: () => void;
}) {
  return <Tooltip content={label}>
    <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={label} aria-keyshortcuts={shortcut}
      disabled={!enabled} onClick={onClick}><Icon name={icon} size={12} /></button>
  </Tooltip>;
}

/**
 * One file's diff in the main area, in place of the chat or terminal (S-DT-3). It follows the file: staged from the Changes
 * tab, the file moves to Staged and the staged side shows; once the file is no longer changed (committed, discarded, put
 * back by the agent) there is nothing left to show and its tab closes (M28-T08). The diff is read again with every new status,
 * and the status itself is kept fresh here (S-CG-4), so it follows the agent even with the Details pane shut.
 */
export function DiffPage(props: { session: Session; viewer: Extract<Viewer, { kind: "diff" }> }) {
  const { session, viewer } = props;
  const t = useT();
  const api = useApi();
  const { status, busy, error: changesError, commandFailed } = useSessionChanges(session.id);
  const [sourceControl] = useSettingsBlock("source_control");
  const [shown, setShown] = useState<Shown | null>(null);
  const [attempt, setAttempt] = useState(0);
  const open = { group: viewer.group, path: viewer.path };
  const selected = status ? reconcile(open, status) : open;
  const gone = selected === null;
  const group = selected?.group ?? viewer.group;
  const path = viewer.path;
  const key = `${group}:${path}`;
  const tabId = useTabs(s => s.strip.find(tab => tab.kind === "diff" && tab.session_id === session.id
    && tab.target === `${viewer.group}:${path}`)?.id);
  const scroll = useRef<HTMLDivElement>(null);
  const focusNextFile = useRef(false);
  const [review, setReview] = useState({ key, ...INITIAL_REVIEW });
  if (review.key !== key) setReview({ key, ...INITIAL_REVIEW });
  // The hunk at the top of the region after a scroll by wheel, bar or keys; hunk moves start here until one is picked.
  const [scrolled, setScrolled] = useState({ key, hunk: 0 });

  useEffect(() => {
    if (gone) useUi.getState().closeViewer();
  }, [gone]);

  useEffect(() => {
    let live = true;
    api.gitDiff(session.id, path, group === "staged").then(
      text => live && setShown({ key, text }),
      e => live && setShown({ key, error: describeError(e) }),
    );
    return () => {
      live = false;
    };
  }, [api, session.id, group, path, key, status, attempt]);

  const letter = statusLetter(open, status);
  const look = letter ? (LETTERS[letter] ?? LETTERS.M!) : null;
  const slash = path.lastIndexOf("/") + 1;
  const current = shown?.key === key ? shown : null;
  const text = current && "text" in current ? current.text : null;
  // A git diff filtered to just the new path can report a rename as an addition.
  const renamedFrom = letter === "R" ? status?.files.find(file => file.path === path)?.renamed_from : null;
  const lines = useMemo(() => {
    if (text === null) return null;
    const visible = visibleLines(parseUnifiedDiff(text));
    if (renamedFrom) {
      const head = visible[0];
      const note = { kind: "note" as const, text: "", fileNote: { ...head?.fileNote, rename: `${renamedFrom} → ${path}` } };
      if (head?.fileNote) visible[0] = note;
      else visible.unshift(note);
    }
    return visible;
  }, [text, renamedFrom, path]);
  const hunks = useMemo(() => lines ? hunkStarts(lines) : [], [lines]);
  const totals = useMemo(() => {
    let added = 0;
    let removed = 0;
    for (const line of lines ?? []) {
      if (line.kind === "add") added++;
      if (line.kind === "del") removed++;
    }
    return { added, removed };
  }, [lines]);
  const ordered = useMemo(() => {
    if (status === null) return [];
    const groups = groupFiles(status);
    const order = sourceControl.group_order === "staged_first" ? STAGED_FIRST : CHANGES_FIRST;
    return order.flatMap(group => groups[group].map(file => ({ group, path: file.path })));
  }, [status, sourceControl.group_order]);
  const fileIndex = ordered.findIndex(file => file.group === group && file.path === path);
  const canMoveFile = fileIndex >= 0 && tabId !== undefined && !busy;
  const previousFile = canMoveFile ? ordered[fileIndex - 1] : undefined;
  const nextFile = canMoveFile ? ordered[fileIndex + 1] : undefined;
  const hunkIndex = Math.min(review.hunk ?? (scrolled.key === key ? scrolled.hunk : 0), hunks.length - 1);
  const activeLine = review.hunk === null ? undefined : hunks[hunkIndex];

  useLayoutEffect(() => {
    if (!scroll.current) return;
    scroll.current.scrollTop = 0;
    scroll.current.scrollLeft = 0;
    if (focusNextFile.current) {
      focusNextFile.current = false;
      scroll.current.focus({ preventScroll: true });
    }
  }, [key]);

  useLayoutEffect(() => {
    const region = scroll.current;
    const hunk = region?.querySelector<HTMLElement>("[data-current-hunk]");
    if (region && hunk) region.scrollTop = hunk.offsetTop;
  }, [key, activeLine]);

  /** Only the `[` and `]` keys take the focus into the next diff; a press on the bar's buttons leaves it there. */
  function moveFile(target: Selection | undefined, focusDiff = false) {
    if (!target || !tabId) return;
    focusNextFile.current = focusDiff;
    // Queue the close before the open so the replacement is the tab the core keeps active.
    useTabs.getState().close([tabId]);
    useUi.getState().openViewer({ kind: "diff", sessionId: session.id, ...target });
  }

  function readScroll() {
    const region = scroll.current;
    if (!region) return;
    let hunk = 0;
    const rows = region.querySelectorAll<HTMLElement>(".dl.hunk");
    for (let i = 0; i < rows.length && rows[i]!.offsetTop <= region.scrollTop; i++) hunk = i;
    setScrolled(last => last.key === key && last.hunk === hunk ? last : { key, hunk });
  }

  function moveHunk(index: number) {
    const line = hunks[index];
    if (line === undefined) return;
    // Jumping past the render limit reveals just enough to include the destination.
    setReview({ key, hunk: index, limit: line < review.limit ? review.limit : line + DIFF_RENDER_LIMIT });
  }

  function stageOrUnstage() {
    const changes = useChanges.getState();
    if (!status || gone || changes.bySession[session.id]?.busy) return;
    void changes.run(session.id, () => group === "staged" ? api.gitUnstage(session.id, [path]) : api.gitStage(session.id, [path]))
      .catch(error => changes.fail(session.id, describeError(error)));
  }

  const canGoUp = hunkIndex > 0;
  const canGoDown = hunkIndex >= 0 && hunkIndex + 1 < hunks.length;
  useHotkey("[", () => moveFile(previousFile, true), { enabled: previousFile !== undefined });
  useHotkey("]", () => moveFile(nextFile, true), { enabled: nextFile !== undefined });
  useHotkey("alt+arrowup", () => moveHunk(hunkIndex - 1), { enabled: canGoUp });
  useHotkey("alt+arrowdown", () => moveHunk(hunkIndex + 1), { enabled: canGoDown });

  return (
    <div className="vw">
      <ViewerBar actions={
        <>
          <div className="diff-nav">
            <NavButton label={t("diff.prevFile")} shortcut="[" icon="chevl" enabled={previousFile !== undefined} onClick={() => moveFile(previousFile)} />
            <NavButton label={t("diff.nextFile")} shortcut="]" icon="chevr" enabled={nextFile !== undefined} onClick={() => moveFile(nextFile)} />
          </div>
          <div className="diff-nav">
            <NavButton label={t("diff.prevHunk")} shortcut="Alt+ArrowUp" icon="arrow-up" enabled={canGoUp} onClick={() => moveHunk(hunkIndex - 1)} />
            <NavButton label={t("diff.nextHunk")} shortcut="Alt+ArrowDown" icon="arrow-down" enabled={canGoDown} onClick={() => moveHunk(hunkIndex + 1)} />
          </div>
          {lines && <span className="diff-totals" role="img" aria-label={t("diff.totals", totals)}>
            <span className="diff-added" aria-hidden="true">+{totals.added}</span>{" "}
            <span className="diff-removed" aria-hidden="true">−{totals.removed}</span>
          </span>}
          <button type="button" className="btn btn-outline btn-xs" aria-disabled={busy || !status || gone || undefined}
            aria-busy={busy || undefined} onClick={stageOrUnstage}>
            {t(group === "staged" ? "diff.unstage" : "diff.stage")}
          </button>
        </>
      }>
        {look ? (
          <span className={`chg-st ${look.look}`} role="img" aria-label={t(look.word)}>
            <span aria-hidden="true">{letter}</span><span className="sr-only">{t(look.word)}</span>
          </span>
        ) : null}
        <Tooltip content={path}>
        <span className="chg-path" tabIndex={0} aria-label={path}>
          {slash > 0 ? <span className="dir">{path.slice(0, slash)}</span> : null}
          <span className="name">{path.slice(slash)}</span>
        </span>
        </Tooltip>
      </ViewerBar>
      {commandFailed && changesError && <ErrorState title={t("error.changesCommand")} error={changesError} />}
      <DiffView path={path} lines={lines} error={current && "error" in current ? current.error : null}
        scrollRef={scroll} onScroll={readScroll} limit={review.limit} activeLine={activeLine} onShowAll={() => setReview({ ...review, limit: Infinity })}
        onRetry={() => { setShown(null); setAttempt(n => n + 1); }} />
    </div>
  );
}
