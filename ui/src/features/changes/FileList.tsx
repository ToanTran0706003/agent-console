import { useEffect, useRef, useState } from "react";
import type { GitFileStatus } from "../../bindings/GitFileStatus";
import type { GroupOrder } from "../../bindings/GroupOrder";
import { useT, type Key } from "../../i18n";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import type { Group, Selection } from "./diff";

const GROUPS: { id: Group; label: Key }[] = [
  { id: "staged", label: "changes.group.staged" },
  { id: "changes", label: "changes.group.changes" },
  { id: "untracked", label: "changes.group.untracked" },
];

/** What a status letter looks like and says: `?` is an untracked file, which reads as a new one. */
export const LETTERS: Record<string, { look: string; word: Key }> = {
  M: { look: "mod", word: "changes.status.M" },
  T: { look: "mod", word: "changes.status.T" },
  A: { look: "add", word: "changes.status.A" },
  "?": { look: "add", word: "changes.status.q" },
  D: { look: "del", word: "changes.status.D" },
  R: { look: "ren", word: "changes.status.R" },
  C: { look: "ren", word: "changes.status.C" },
  U: { look: "con", word: "changes.status.U" },
};

/** How long the discard button keeps asking "click again" before it goes back. */
const CONFIRM_MS = 3000;

/**
 * The three lists of the Changes tab, each a labelled group with its count; an empty one is not drawn. A row picks the
 * file (its diff opens beside the list) and carries the buttons: Stage or Unstage, and Discard, which asks twice
 * (S-GL-5: no browser dialogs). Only one row asks at a time, and it stops asking after 3 s.
 */
export function FileList(props: {
  groups: Record<Group, GitFileStatus[]>;
  groupOrder: GroupOrder;
  selected: Selection | null;
  busy: boolean;
  onSelect(selection: Selection): void;
  onStage(path: string): void;
  onUnstage(path: string): void;
  onDiscard(path: string): void;
}) {
  const { groups, selected, busy } = props;
  const orderedGroups = props.groupOrder === "changes_first" ? [GROUPS[1]!, GROUPS[0]!, GROUPS[2]!] : GROUPS;
  const t = useT();
  const [asking, setAsking] = useState<string | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);

  function discard(group: Group, path: string) {
    const key = `${group}:${path}`;
    clearTimeout(timer.current);
    if (asking === key) {
      setAsking(null);
      props.onDiscard(path);
      return;
    }
    setAsking(key);
    timer.current = setTimeout(() => setAsking(null), CONFIRM_MS);
  }

  return (
    <>
      {orderedGroups.filter(g => groups[g.id].length > 0).map(g => (
        <section key={g.id} className="chg-group" role="group" aria-label={t(g.label)}>
          <h3 className="chg-gh">
            <span>{t(g.label)}</span>
            <span className="chip-count chg-count" data-testid="group-count" aria-label={String(groups[g.id].length)}>
              {groups[g.id].length}
            </span>
          </h3>
          <ul className="chg-rows">
            {groups[g.id].map(f => {
              const letter = g.id === "staged" ? f.index : f.worktree;
              const { look, word } = LETTERS[letter] ?? LETTERS.M!;
              const on = selected?.group === g.id && selected.path === f.path;
              const confirming = asking === `${g.id}:${f.path}`;
              const slash = f.path.lastIndexOf("/") + 1;
              return (
                <li key={f.path} className={`chg-row${on ? " on" : ""}`}>
                  <button type="button" className="chg-pick" aria-label={`${f.path}, ${t(word)}`} aria-current={on ? "true" : undefined} onClick={() => props.onSelect({ group: g.id, path: f.path })}>
                    <span className={`chg-st ${look}`} role="img" aria-label={t(word)}>
                      <span aria-hidden="true">{letter}</span><span className="sr-only">{t(word)}</span>
                    </span>
                    <Tooltip content={f.renamed_from ? `${f.renamed_from} → ${f.path}` : f.path}>
                    <span className="chg-path">
                      {f.renamed_from ? (
                        <>
                          <span className="old">{f.renamed_from}</span>
                          <span className="arrow"> → </span>
                        </>
                      ) : null}
                      {slash > 0 ? <span className="dir">{f.path.slice(0, slash)}</span> : null}
                      <span className="name">{f.path.slice(slash)}</span>
                    </span>
                    </Tooltip>
                  </button>
                  <span className="chg-acts">
                    {g.id === "staged" ? (
                      <Tooltip content={t("changes.unstageAria", { path: f.path })}>
                      <button
                        type="button"
                        className="btn btn-ghost btn-icon-xs"
                        disabled={busy}
                        aria-label={t("changes.unstageAria", { path: f.path })}
                        onClick={() => props.onUnstage(f.path)}
                      >
                        <Icon name="min" size={14} />
                      </button>
                      </Tooltip>
                    ) : (
                      <>
                        <Tooltip content={confirming ? `${t("changes.discardConfirm")} ${f.path}` : t("changes.discardAria", { path: f.path })}>
                        <button
                          type="button"
                          className={`btn btn-ghost btn-icon-xs${confirming ? " chg-confirm" : ""}`}
                          disabled={busy}
                          aria-label={confirming ? `${t("changes.discardConfirm")} ${f.path}` : t("changes.discardAria", { path: f.path })}
                          onClick={() => discard(g.id, f.path)}
                        >
                          <Icon name={confirming ? "trash" : "undo"} size={14} />
                          {confirming ? <span className="sr-only">{t("changes.discardConfirm")}</span> : null}
                        </button>
                        </Tooltip>
                        <Tooltip content={t("changes.stageAria", { path: f.path })}>
                        <button
                          type="button"
                          className="btn btn-ghost btn-icon-xs"
                          disabled={busy}
                          aria-label={t("changes.stageAria", { path: f.path })}
                          onClick={() => props.onStage(f.path)}
                        >
                          <Icon name="plus" size={14} />
                        </button>
                        </Tooltip>
                      </>
                    )}
                  </span>
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </>
  );
}
