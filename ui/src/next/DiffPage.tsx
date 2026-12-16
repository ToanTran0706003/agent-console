import { useEffect, useState } from "react";
import type { Session } from "../bindings/Session";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError, type DescribedError } from "../ipc/errorText";
import { useUi, type Viewer } from "../state/ui";
import { ViewerBar } from "../ui/ViewerBar";
import { Tooltip } from "../ui/Tooltip";
import { DiffView } from "../features/changes/DiffView";
import { LETTERS } from "../features/changes/FileList";
import { reconcile, statusLetter } from "../features/changes/diff";
import { useSessionChanges } from "../features/changes/useSessionChanges";
import "../features/changes/changes.css";

type Shown = { key: string; text: string } | { key: string; error: DescribedError };

/**
 * One file's diff in the main area, in place of the chat or terminal (S-DT-3). It follows the file: staged from the Changes
 * tab, the file moves to Staged and the staged side shows; once the file is no longer changed (committed, discarded, put
 * back by the agent) there is nothing left to show and its tab closes (M28-T08). The diff is read again with every new status,
 * and the status itself is kept fresh here (S-CG-4), so it follows the agent even with the Details pane shut.
 */
export function DiffPage(props: { tabId?: string; session: Session; viewer: Extract<Viewer, { kind: "diff" }> }) {
  const { session, viewer } = props;
  const t = useT();
  const api = useApi();
  const { status } = useSessionChanges(session.id);
  const [shown, setShown] = useState<Shown | null>(null);
  const [attempt, setAttempt] = useState(0);
  const open = { group: viewer.group, path: viewer.path };
  const selected = status ? reconcile(open, status) : open;
  const gone = selected === null;
  const group = selected?.group ?? viewer.group;
  const path = viewer.path;
  const key = JSON.stringify([session.id, status?.branch, group, path]);

  useEffect(() => {
    if (!gone) return;
    if (props.tabId) useUi.getState().closeFileTabs([props.tabId]);
    else useUi.getState().closeViewer();
  }, [gone, props.tabId]);

  useEffect(() => {
    if (gone) return;
    let live = true;
    api.gitDiff(session.id, path, group === "staged").then(
      text => live && setShown({ key, text }),
      e => live && setShown({ key, error: describeError(e) }),
    );
    return () => {
      live = false;
    };
  }, [api, session.id, group, path, status, attempt, gone, key]);

  const letter = statusLetter(open, status);
  const look = letter ? (LETTERS[letter] ?? LETTERS.M!) : null;
  const slash = path.lastIndexOf("/") + 1;
  const current = shown !== null && shown.key === key ? shown : null;

  return (
    <div className="vw">
      <ViewerBar>
        {look ? (
          <Tooltip content={t(look.word)}><span className={`chg-st ${look.look}`} role="img" aria-label={t(look.word)}>
            <span aria-hidden="true">{letter === "?" ? "U" : letter}</span><span className="sr-only">{t(look.word)}</span>
          </span></Tooltip>
        ) : null}
        <Tooltip content={path}>
        <span className="chg-path" tabIndex={0} aria-label={path}>
          {slash > 0 ? <span className="dir">{path.slice(0, slash)}</span> : null}
          <span className="name">{path.slice(slash)}</span>
        </span>
        </Tooltip>
      </ViewerBar>
      <DiffView path={path} text={current && "text" in current ? current.text : null} error={current && "error" in current ? current.error : null}
        onRetry={() => { setShown(null); setAttempt(n => n + 1); }} />
    </div>
  );
}
