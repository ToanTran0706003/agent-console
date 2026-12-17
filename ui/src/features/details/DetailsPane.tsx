import { useCallback, useEffect, useId, useRef, useState, type ReactNode } from "react";
import type { Account } from "../../bindings/Account";
import { formatDateTime, useT, type Key } from "../../i18n";
import type { Api } from "../../ipc/api";
import { useApi } from "../../ipc/context";
import { describeError, type DescribedError } from "../../ipc/errorText";
import { useChanges } from "../../state/changes";
import { openDevServer, useHostDevServers } from "../../state/devservers";
import { useHosts } from "../../state/hosts";
import { useLedger } from "../../state/ledger";
import { formatRam, useMonitor, useMonitorPolling } from "../../state/monitor";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { sidebarIsCollapsed, useUi, type DetailsTab } from "../../state/ui";
import { ErrorState } from "../../ui/ErrorState";
import { flash } from "../../ui/flash";
import { composing, isLocalEscape } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { anyOpen } from "../../ui/overlay";
import { Tooltip } from "../../ui/Tooltip";
import { ChangesView } from "../../next/ChangesView";
import { FilesView } from "../../next/FilesView";
import { LimitsEditor } from "../hosts/Watchdog";
import { detailsOverlays } from "./overlay";
import "./details.css";

const overlays = () => {
  const ui = useUi.getState();
  return detailsOverlays(window.innerWidth, sidebarIsCollapsed(ui) ? 60 : ui.sidebarWidth);
};
export const NOTE_SAVE_MS = 800;

const detailsToggle = () => document.querySelector<HTMLButtonElement>('button[aria-controls="session-details"]');

function dismissDetails(event: Event, button = detailsToggle()) {
  event.preventDefault();
  button?.focus();
  useUi.getState().setDetailsOpen(false);
}

export function dismissDetailsOnEscape(event: KeyboardEvent): boolean {
  if (event.key !== "Escape" || composing(event) || isLocalEscape(event) || anyOpen() ||
      !document.getElementById("session-details") || !overlays()) return false;
  event.stopPropagation();
  dismissDetails(event);
  return true;
}

const TABS: { key: DetailsTab; label: Key }[] = [
  { key: "details", label: "details.tab.details" },
  { key: "changes", label: "details.tab.changes" },
  { key: "files", label: "details.tab.files" },
];

type NoteView = {
  text: string;
  saved: boolean;
  error: DescribedError | null;
};

type NoteDraft = {
  view: NoteView;
  savedText: string;
  timer?: ReturnType<typeof setTimeout>;
  saving: boolean;
  flushQueued: boolean;
  notify?: (view: NoteView) => void;
};

// Pending saves and failures survive closing and reopening the pane during this app session.
const pendingNotes = new WeakMap<Api, Map<string, NoteDraft>>();

export function SessionNote({ sessionId, note }: { sessionId: string; note: string }) {
  const t = useT();
  const api = useApi();
  const errorId = useId();
  const field = useRef<HTMLTextAreaElement>(null);
  const errorBlock = useRef<HTMLDivElement>(null);
  const [draft] = useState<NoteDraft>(() => pendingNotes.get(api)?.get(sessionId) ?? {
    view: { text: note, saved: false, error: null },
    savedText: note,
    saving: false,
    flushQueued: false,
  });
  const [view, setView] = useState(draft.view);

  const publish = useCallback((view: NoteView) => {
    draft.view = view;
    draft.notify?.(view);
  }, [draft]);

  const save = useCallback(async (): Promise<void> => {
    clearTimeout(draft.timer);
    draft.timer = undefined;
    if (draft.saving) {
      draft.flushQueued = true;
      return;
    }
    const text = draft.view.text;
    if (text === draft.savedText) {
      pendingNotes.get(api)?.delete(sessionId);
      return;
    }

    draft.saving = true;
    try {
      await api.sessionUpdate(sessionId, { note: text });
      draft.savedText = text;
      if (draft.view.text === text) {
        pendingNotes.get(api)?.delete(sessionId);
        publish({ text, saved: true, error: null });
      }
    } catch (error) {
      if (draft.view.text === text) {
        publish({ text, saved: false, error: describeError(error) });
      }
    } finally {
      draft.saving = false;
      if (draft.flushQueued) {
        draft.flushQueued = false;
        if (draft.view.text !== text) void save();
      }
    }
  }, [api, draft, publish, sessionId]);

  useEffect(() => {
    draft.notify = view => {
      if (view.saved && errorBlock.current?.contains(document.activeElement)) field.current?.focus();
      setView(view);
    };
    setView(draft.view);
    return () => {
      draft.notify = undefined;
      if (draft.timer !== undefined) void save();
    };
  }, [draft, save]);

  useEffect(() => {
    // Follow edits made elsewhere only while this field has no unsaved edit or write in flight.
    if (draft.saving || draft.view.text !== draft.savedText || note === draft.savedText) return;
    draft.savedText = note;
    publish({ text: note, saved: false, error: null });
  }, [draft, note, publish]);

  function change(text: string) {
    let notes = pendingNotes.get(api);
    if (!notes) pendingNotes.set(api, notes = new Map());
    notes.set(sessionId, draft);
    publish({ text, saved: false, error: null });
    clearTimeout(draft.timer);
    draft.flushQueued = false;
    draft.timer = setTimeout(() => void save(), NOTE_SAVE_MS);
  }

  return (
    <div className="dt-note">
      <label className="section-label" htmlFor={`${errorId}-field`}>
        {t("details.note")}
      </label>
      <textarea
        ref={field}
        id={`${errorId}-field`}
        className="textarea"
        value={view.text}
        rows={3}
        placeholder={t("details.notePh")}
        aria-invalid={view.error ? true : undefined}
        aria-describedby={view.error ? errorId : undefined}
        onChange={e => change(e.currentTarget.value)}
        onBlur={() => void save()}
      />
      <small className="dt-note-status" aria-live="polite" role="status">
        {view.saved ? t("details.noteSaved") : ""}
      </small>
      {view.error ? (
        <div ref={errorBlock} id={errorId}>
          <ErrorState title={t("details.noteSaveFailed")} error={view.error} onRetry={() => void save()} />
        </div>
      ) : null}
    </div>
  );
}

/**
 * The right column of the chat view (S-DT-1, S-DT-2), in tabs (user decision 17/11/2026). Details: where a session lives
 * (project, repo, worktree, branch, base, host), who runs it (agent, account), its ticket and start time, then its note (saved
 * on pause, blur or close), its parent and children, and the buttons that open the worktree in VS Code
 * or in Explorer. A session with no worktree (a folder project) has no worktree, branch, base or buttons. Changes: the
 * worktree's git changes (S-CG-*), counted on the tab whichever tab is open, so that tab's panel stays mounted (hidden).
 * Files: the session's folder as a tree (S-DT-4), mounted only while its tab is open.
 */
export function DetailsPane(props: { sessionId: string }) {
  const t = useT();
  const api = useApi();
  const byId = useSessions(s => s.byId);
  const session = byId[props.sessionId];
  const usage = useMonitor(s => s.sessions[props.sessionId]);
  const tab = useUi(s => s.detailsTab);
  useMonitorPolling({ sessions: tab === "details" && session?.host_id === "local" });
  const changed = useChanges(s => s.bySession[props.sessionId]?.status?.files.length) ?? 0;
  const project = useProjects(s => s.projects.find(p => p.id === session?.project_id));
  const host = useHosts(s => s.hosts.find(h => h.id === session?.host_id));
  // S-OPS-11: the session's dev servers, each with Mở (the keyboard's way to the card's chip)
  const servers = useHostDevServers(session?.host_id ?? null).filter(d => d.sessionId === props.sessionId);
  const pane = useRef<HTMLElement>(null);
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (!event.defaultPrevented) dismissDetailsOnEscape(event);
    }
    function onPointerDown(event: PointerEvent) {
      if (!overlays() || !pane.current || anyOpen() || !(event.target instanceof Node)) return;
      const button = detailsToggle();
      if (pane.current.contains(event.target) || button?.contains(event.target)) return;
      dismissDetails(event, button);
    }
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("pointerdown", onPointerDown, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("pointerdown", onPointerDown, true);
    };
  }, []);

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
    session.account_id === null ? t("details.accountDefault") : accounts === null ? t("details.loading") : (accounts.find(a => a.id === session.account_id)?.label ?? session.account_id);
  const fail = (e: unknown) => flash(describeError(e));
  const devHost = session.host_id === "local" ? { id: "local", kind: "local" as const } : host;
  const value = (text: string | null | undefined, mono = false, description?: string, empty = false) => {
    const label = text?.trim() ? text : t("details.none");
    return <Tooltip content={description ?? label}><span aria-label={description} className={`dt-value${mono ? " dt-mono" : ""}${!text?.trim() || empty ? " empty" : ""}`}>{label}</span></Tooltip>;
  };
  const slash = worktree ? Math.max(worktree.path.lastIndexOf("/"), worktree.path.lastIndexOf("\\")) + 1 : 0;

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
    { term: t("details.project"), value: value(project?.name) },
    ...(worktree ? [{ term: t("details.repo"), value: value(repo?.name) }] : []),
    ...(worktree
      ? [
          {
            term: t("details.worktree"),
            value: (
              <span className="dt-path">
                <Tooltip content={worktree.path}>
                  <code aria-label={worktree.path}>
                    <span className="dir">{worktree.path.slice(0, slash)}</span>
                    <span className="name">{worktree.path.slice(slash)}</span>
                  </code>
                </Tooltip>
                <Tooltip content={t("details.copy")}>
                <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("details.copy")} onClick={() => void copyPath()}>
                  <Icon name="copy" size={14} />
                </button>
                </Tooltip>
              </span>
            ),
          },
          { term: t("details.branch"), value: value(worktree.branch, true) },
          { term: t("details.base"), value: value(worktree.base_ref, true) },
        ]
      : []),
    { term: t("details.host"), value: value(host ? (host.kind === "local" ? t("host.local") : host.name) : session.host_id) },
    ...(servers.length ? [{ term: t("op17.devServer"), value: (
      <span className="dt-dev">
        {servers.map(d => (
          <span key={d.port} className="dt-dev-port">
            <code>:{d.port}</code>
            <button type="button" className="btn btn-ghost btn-xs" aria-label={t("op17.openPort", { port: String(d.port) })} disabled={!devHost}
              onClick={() => { if (devHost) void openDevServer(api, devHost, d.port).catch(fail); }}>{t("op17.open")}</button>
          </span>
        ))}
      </span>
    ) }] : []),
    { term: t("vm10.resources"), value: session.host_id === "local" && usage ? value(t("vm10.sessionUsage", {
      cpu: Math.round(usage.cpu_pct), ram: formatRam(t, usage.ram_mb),
    }), false, t("vm10.usage", {
      cpu: Math.round(usage.cpu_pct),
      ram: formatRam(t, usage.ram_mb),
      n: usage.processes,
    })) : value(session.host_id === "local" ? null : t("vm10.unknown"), false, undefined, true) },
    { term: t("details.agent"), value: value(t(`agent.${session.agent}`)) },
    { term: t("details.account"), value: value(account) },
    { term: t("details.ticket"), value: value(session.ticket) },
    { term: t("details.created"), value: value(formatDateTime(session.created_at)) },
  ];

  return (
    <aside ref={pane} id="session-details" className="details" aria-label={t("details.title")}>
      <div className="dt-tabs tab-line" role="tablist" aria-label={t("details.tabs")}>
        {TABS.map(x => (
          <button
            key={x.key}
            type="button"
            role="tab"
            id={`dt-tab-${x.key}`}
            aria-selected={tab === x.key}
            aria-controls={`dt-panel-${x.key}`}
            tabIndex={tab === x.key ? 0 : -1}
            onClick={() => useUi.getState().setDetailsTab(x.key)}
            onKeyDown={event => {
              const index = TABS.findIndex(item => item.key === x.key);
              const next = event.key === "ArrowRight" ? (index + 1) % TABS.length
                : event.key === "ArrowLeft" ? (index + TABS.length - 1) % TABS.length
                : event.key === "Home" ? 0 : event.key === "End" ? TABS.length - 1 : null;
              if (next === null) return;
              event.preventDefault();
              const key = TABS[next]!.key;
              useUi.getState().setDetailsTab(key);
              document.getElementById(`dt-tab-${key}`)?.focus();
            }}
          >
            {t(x.label)}
            {x.key === "changes" && changed > 0 ? <span className="chip-count" aria-label={String(changed)}>{changed}</span> : null}
          </button>
        ))}
      </div>

      <div className="dt-panel dt-info" role="tabpanel" id="dt-panel-details" aria-labelledby="dt-tab-details" hidden={tab !== "details"}>
        <h3 className="section-label dt-section-title">{t("details.tab.details")}</h3>
        <dl className="dt-list">
          {rows.map(row => (
            <div className="dt-row" key={row.term}>
              <dt>{row.term}</dt>
              <dd>{row.value}</dd>
            </div>
          ))}
        </dl>

        <SessionNote key={session.id} sessionId={session.id} note={session.note} />
        <LimitsEditor key={`limits-${session.id}`} label={t("ub23.limits.session")} limits={session.limits} note
          onSave={l => api.sessionSetLimits(session.id, l).then(s => useSessions.getState().upsert(s))} />

        {parent ? (
          <div className="dt-links" role="group" aria-label={t("details.parent")}>
            <h3 className="section-label">{t("details.parent")}</h3>
            <button type="button" className="btn btn-ghost btn-sm" aria-label={parent.title} onClick={() => useUi.getState().openSession(parent.id)}>
              <Tooltip content={parent.title}><span className="dt-value">{parent.title}</span></Tooltip>
            </button>
          </div>
        ) : null}
        {children.length > 0 ? (
          <div className="dt-links" role="group" aria-label={t("details.children")}>
            <h3 className="section-label">{t("details.children")}</h3>
            {children.map(child => (
              <button key={child.id} type="button" className="btn btn-ghost btn-sm" aria-label={child.title} onClick={() => useUi.getState().openSession(child.id)}>
                <Tooltip content={child.title}><span className="dt-value">{child.title}</span></Tooltip>
              </button>
            ))}
          </div>
        ) : null}

        {worktree ? (
          <div className="dt-actions">
            <button type="button" className="btn btn-ghost btn-sm" onClick={() => void api.openInEditor(worktree.path).catch(fail)}>
              <Icon name="code" size={14} />
              {t("details.openCode")}
            </button>
            <button type="button" className="btn btn-ghost btn-sm" onClick={() => void api.openFolder(worktree.path).catch(fail)}>
              <Icon name="folder" size={14} />
              {t("details.openFolder")}
            </button>
          </div>
        ) : null}
        {session.ticket && project?.config.ledger ? (
          <div className="dt-actions">
            <button type="button" className="btn btn-ghost btn-sm" onClick={() => useLedger.getState().openReview(session.id)}>
              {t("ledger.draftButton")}
            </button>
          </div>
        ) : null}
      </div>

      <div className="dt-panel" role="tabpanel" id="dt-panel-changes" aria-labelledby="dt-tab-changes" hidden={tab !== "changes"}>
        <ChangesView sessionId={session.id} legacy />
      </div>

      <div className="dt-panel" role="tabpanel" id="dt-panel-files" aria-labelledby="dt-tab-files" hidden={tab !== "files"}>
        {/* only while its tab is open: the tree reads the folder, and the Details and Changes tabs have no use for that */}
        {tab === "files" ? <FilesView key={session.id} sessionId={session.id} /> : null}
      </div>
    </aside>
  );
}
