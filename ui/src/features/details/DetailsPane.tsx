import { useEffect, useState, type ReactNode } from "react";
import type { Account } from "../../bindings/Account";
import { useT, type Key } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useChanges } from "../../state/changes";
import { useHosts } from "../../state/hosts";
import { useLedger } from "../../state/ledger";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useUi, type DetailsTab } from "../../state/ui";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { ChangesView } from "../changes/ChangesView";
import { FilesView } from "../files/FilesView";
import { stateKey, statusVisual } from "../sidebar/status";
import "./details.css";

const TABS: { key: DetailsTab; label: Key }[] = [
  { key: "details", label: "details.tab.details" },
  { key: "changes", label: "details.tab.changes" },
  { key: "files", label: "details.tab.files" },
];

const pad = (n: number) => String(n).padStart(2, "0");

/** `dd/MM/yyyy HH:mm` in local time; the same in both languages, so it never reads as month/day. */
function formatCreated(iso: string): string {
  const at = new Date(iso);
  if (Number.isNaN(at.getTime())) return iso;
  return `${pad(at.getDate())}/${pad(at.getMonth() + 1)}/${at.getFullYear()} ${pad(at.getHours())}:${pad(at.getMinutes())}`;
}

/**
 * The right column of the chat view (S-DT-1, S-DT-2), in tabs (user decision 17/11/2026). Details: where a session lives
 * (project, repo, worktree, branch, base, host), who runs it (agent, account), its ticket and start time, then its note (saved
 * when the box loses focus and the text changed), its parent and children, and the buttons that open the worktree in VS Code
 * or in Explorer. A session with no worktree (a folder project) has no worktree, branch, base or buttons. Changes: the
 * worktree's git changes (S-CG-*), counted on the tab whichever tab is open, so that tab's panel stays mounted (hidden).
 * Files: the session's folder as a tree (S-DT-4), mounted only while its tab is open.
 */
export function DetailsPane(props: { sessionId: string }) {
  const t = useT();
  const api = useApi();
  const byId = useSessions(s => s.byId);
  const session = byId[props.sessionId];
  const tab = useUi(s => s.detailsTab);
  const changed = useChanges(s => s.bySession[props.sessionId]?.status?.files.length) ?? 0;
  const project = useProjects(s => s.projects.find(p => p.id === session?.project_id));
  const host = useHosts(s => s.hosts.find(h => h.id === session?.host_id));
  // `null` until the list arrives, so a session's account is not shown by its id for a moment
  const [accounts, setAccounts] = useState<Account[] | null>(null);
  useEffect(() => {
    let live = true;
    api.accountsList().then(
      list => live && setAccounts(list),
      () => live && setAccounts([]),
    );
    return () => {
      live = false;
    };
  }, [api]);
  if (!session) return null;

  const worktree = session.worktree;
  const repo = project?.repos.find(r => r.id === worktree?.repo_id);
  const parent = session.parent_id ? byId[session.parent_id] : undefined;
  const children = Object.values(byId)
    .filter(s => s.parent_id === session.id)
    .sort((a, b) => a.created_at.localeCompare(b.created_at));
  const account =
    session.account_id === null ? t("details.accountDefault") : accounts === null ? "…" : (accounts.find(a => a.id === session.account_id)?.label ?? session.account_id);
  const fail = (e: unknown) => flash(errorText(e));

  async function copyPath() {
    if (!worktree) return;
    try {
      await navigator.clipboard.writeText(worktree.path);
      flash(t("details.copied"));
    } catch (e) {
      fail(e);
    }
  }

  const rows: { term: string; value: ReactNode }[] = [
    { term: t("details.project"), value: project?.name ?? "–" },
    ...(worktree ? [{ term: t("details.repo"), value: repo?.name ?? "–" }] : []),
    ...(worktree
      ? [
          {
            term: t("details.worktree"),
            value: (
              <span className="dt-path">
                <code title={worktree.path}>{worktree.path}</code>
                <button type="button" className="dt-copy" aria-label={t("details.copy")} title={t("details.copy")} onClick={() => void copyPath()}>
                  <Icon name="copy" size={14} />
                </button>
              </span>
            ),
          },
          { term: t("details.branch"), value: <code>{worktree.branch}</code> },
          { term: t("details.base"), value: <code>{worktree.base_ref}</code> },
        ]
      : []),
    { term: t("details.host"), value: host ? (host.kind === "local" ? t("host.local") : host.name) : session.host_id },
    { term: t("details.agent"), value: t(`agent.${session.agent}`) },
    { term: t("details.account"), value: account },
    { term: t("details.ticket"), value: session.ticket ?? "–" },
    { term: t("details.created"), value: formatCreated(session.created_at) },
  ];

  return (
    <aside className="details" aria-label={t("details.title")}>
      <div className="dt-tabs" role="tablist" aria-label={t("details.tabs")}>
        {TABS.map(x => (
          <button
            key={x.key}
            type="button"
            role="tab"
            id={`dt-tab-${x.key}`}
            aria-selected={tab === x.key}
            aria-controls={`dt-panel-${x.key}`}
            className={tab === x.key ? "on" : ""}
            onClick={() => useUi.getState().setDetailsTab(x.key)}
          >
            {t(x.label)}
            {x.key === "changes" && changed > 0 ? <span className="dt-n">{changed}</span> : null}
          </button>
        ))}
      </div>

      <div className="dt-panel dt-info" role="tabpanel" id="dt-panel-details" aria-labelledby="dt-tab-details" hidden={tab !== "details"}>
        <header className="dt-head">
          <span className="dt-av" aria-hidden="true">
            <Icon name={session.mode === "terminal" ? "terminal" : "chat"} size={20} />
          </span>
          <h2 title={session.title}>{session.title}</h2>
          <p className={`dt-state ${statusVisual(session)}`}>{t(stateKey(session.state))}</p>
        </header>

        <dl className="dt-list">
          {rows.map(row => (
            <div className="dt-row" key={row.term}>
              <dt>{row.term}</dt>
              <dd>{row.value}</dd>
            </div>
          ))}
        </dl>

        <label className="dt-note">
          <span>{t("details.note")}</span>
          {/* uncontrolled: the key starts it over when the note changes elsewhere (the Edit details menu) */}
          <textarea
            key={`${session.id}:${session.note}`}
            defaultValue={session.note}
            rows={3}
            placeholder={t("details.notePh")}
            aria-label={t("details.note")}
            onBlur={e => {
              const note = e.currentTarget.value;
              if (note !== session.note) api.sessionUpdate(session.id, { note }).catch(fail);
            }}
          />
        </label>

        {parent ? (
          <div className="dt-links" role="group" aria-label={t("details.parent")}>
            <h3>{t("details.parent")}</h3>
            <button type="button" onClick={() => useUi.getState().openSession(parent.id)}>
              {parent.title}
            </button>
          </div>
        ) : null}
        {children.length > 0 ? (
          <div className="dt-links" role="group" aria-label={t("details.children")}>
            <h3>{t("details.children")}</h3>
            {children.map(child => (
              <button key={child.id} type="button" onClick={() => useUi.getState().openSession(child.id)}>
                {child.title}
              </button>
            ))}
          </div>
        ) : null}

        {worktree ? (
          <div className="dt-actions">
            <button type="button" onClick={() => void api.openInEditor(worktree.path).catch(fail)}>
              <Icon name="file" size={14} />
              {t("details.openCode")}
            </button>
            <button type="button" onClick={() => void api.openFolder(worktree.path).catch(fail)}>
              <Icon name="folder" size={14} />
              {t("details.openFolder")}
            </button>
          </div>
        ) : null}
        {session.ticket && project?.config.ledger ? (
          <div className="dt-actions">
            <button type="button" onClick={() => useLedger.getState().openReview(session.id)}>
              {t("ledger.draftButton")}
            </button>
          </div>
        ) : null}
      </div>

      <div className="dt-panel" role="tabpanel" id="dt-panel-changes" aria-labelledby="dt-tab-changes" hidden={tab !== "changes"}>
        <ChangesView sessionId={session.id} />
      </div>

      <div className="dt-panel" role="tabpanel" id="dt-panel-files" aria-labelledby="dt-tab-files" hidden={tab !== "files"}>
        {/* only while its tab is open: the tree reads the folder, and the Details and Changes tabs have no use for that */}
        {tab === "files" ? <FilesView key={session.id} sessionId={session.id} /> : null}
      </div>
    </aside>
  );
}
