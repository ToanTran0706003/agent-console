import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { PermissionDecision } from "../../bindings/PermissionDecision";
import type { Session } from "../../bindings/Session";
import type { SessionPeek } from "../../bindings/SessionPeek";
import type { SessionState } from "../../bindings/SessionState";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { sessionsListReady, useSessions } from "../../state/sessions";
import { useTeam } from "../../state/team";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { useHotkey } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { teamCounts } from "../sidebar/status";
import { GridPane } from "./GridPane";
import { filterGrid, GRID_FILTERS, GRID_PAGE, gridColumns, gridColumnsFor, type GridFilter } from "./layout";
import "./grid.css";

/** How long a burst of events of a session is waited out before its pane reads it again. */
const PEEK_DELAY_MS = 300;
/** A running shell terminal sends no `transcript-appended`, so its pane reads its tail this often by itself. */
const TAIL_EVERY_MS = 1000;
/** The states in which a session's process runs: the others cannot print, and a state change is an event. */
const RUNNING: ReadonlySet<SessionState> = new Set(["starting", "working", "needs_permission", "waiting_input"]);

/**
 * What every pane shows: `sessionPeek` of each session in view, read when it comes into view and again 300 ms after the
 * last `transcript-appended` or `session-changed` of that session (the bursts of a running turn make one read). A pane of
 * a running terminal session also reads once a second without an event (S-RS-11).
 */
export function usePeeks(ids: string[], lines?: number): Record<string, SessionPeek | undefined> {
  const api = useApi();
  const [peeks, setPeeks] = useState<Record<string, SessionPeek>>({});
  const watched = useRef(new Set<string>());
  const timers = useRef(new Map<string, ReturnType<typeof setTimeout>>());
  const reads = useRef(new Map<string, number>()); // the newest read of each session: an older answer arriving late is dropped

  const read = useCallback(
    (id: string) => {
      const mine = (reads.current.get(id) ?? 0) + 1;
      reads.current.set(id, mine);
      (lines === undefined ? api.sessionPeek(id) : api.sessionPeek(id, lines)).then(
        peek => {
          if (watched.current.has(id) && reads.current.get(id) === mine) setPeeks(now => ({ ...now, [id]: peek }));
        },
        () => {}, // ponytail: a pane that cannot read its session shows its title and its reply box; the next event reads again
      );
    },
    [api, lines],
  );
  const soon = useCallback(
    (id: string) => {
      if (!watched.current.has(id)) return;
      clearTimeout(timers.current.get(id));
      timers.current.set(
        id,
        setTimeout(() => {
          timers.current.delete(id);
          read(id);
        }, PEEK_DELAY_MS),
      );
    },
    [read],
  );

  const byId = useSessions(s => s.byId);
  const tail = ids.filter(id => byId[id]?.mode === "terminal" && RUNNING.has(byId[id].state)).join("\n");
  useEffect(() => {
    if (!tail) return;
    const every = setInterval(() => {
      for (const id of tail.split("\n")) if (watched.current.has(id)) read(id); // one interval, all the running terminals
    }, TAIL_EVERY_MS);
    return () => clearInterval(every);
  }, [tail, read]);

  const key = ids.join("\n");
  useEffect(() => {
    const now = new Set(ids);
    for (const id of watched.current) if (!now.has(id)) {
      clearTimeout(timers.current.get(id));
      timers.current.delete(id);
      reads.current.set(id, (reads.current.get(id) ?? 0) + 1);
    }
    setPeeks(peeks => Object.fromEntries(Object.entries(peeks).filter(([id]) => now.has(id))));
    for (const id of now) if (!watched.current.has(id)) read(id);
    watched.current = now;
  }, [key, read]);
  useEffect(() => {
    const offs = [api.on("transcript-appended", e => soon(e.session_id)), api.on("session-changed", s => soon(s.id))];
    return () => {
      for (const off of offs) off();
      for (const timer of timers.current.values()) clearTimeout(timer);
      timers.current.clear();
    };
  }, [api, soon]);
  return peeks;
}

/**
 * Every session that is not done on one screen (S-SV-1..4): filter pills with their counts, a pane per session, and the
 * keys to go through them and answer without leaving the grid. The sessions come from `useSessions`, read by `App`.
 */
export function SplitView() {
  const t = useT();
  const api = useApi();
  const byId = useSessions(s => s.byId);
  const sessionsReady = useSessions(sessionsListReady);
  const requests = useTeam(s => s.pending);
  const hostId = useUi(s => s.hostFilter);
  const target = useUi(s => s.gridTarget);
  const [appliedTarget, setAppliedTarget] = useState(target);
  const [filter, setFilter] = useState<GridFilter>(target?.kind === "errors" ? "need" : target?.kind ?? "all");
  const [errorsFirst, setErrorsFirst] = useState(target?.kind === "errors");
  const [limit, setLimit] = useState(GRID_PAGE);
  const [pageHost, setPageHost] = useState(hostId);
  const section = useRef<HTMLElement>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const node = section.current;
    if (!node) return;
    const measure = () => setWidth(Math.max(0, node.clientWidth - 32));
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    return () => observer.disconnect();
  }, []);
  const focusId = useRef<string | null>(null);
  // the ring sits on a session (so it stays on it when the panes change places); `index` is where it goes when that session leaves
  const [cursor, setCursor] = useState<{ id: string | null; index: number }>({ id: null, index: 0 });
  if (target && appliedTarget !== target) {
    setAppliedTarget(target);
    setFilter(target?.kind === "errors" ? "need" : target?.kind ?? "all");
    setErrorsFirst(target?.kind === "errors");
    setLimit(GRID_PAGE);
    setCursor({ id: null, index: 0 });
  }
  // Reset before committing: an effect would briefly peek the previous page size on the new host.
  if (pageHost !== hostId) {
    setPageHost(hostId);
    setLimit(GRID_PAGE);
    setCursor({ id: null, index: 0 });
  }
  const all = useMemo(() => Object.values(byId), [byId]);
  const counts = useMemo(() => Object.fromEntries(GRID_FILTERS.map(f => [f, filterGrid(all, f, hostId).length])) as Record<GridFilter, number>, [all, hostId]);
  const shown = useMemo(() => {
    const list = filterGrid(all, filter, hostId);
    return errorsFirst ? list.sort((a, b) => Number(b.state === "error") - Number(a.state === "error")) : list;
  }, [all, filter, hostId, errorsFirst]);
  const visible = shown.slice(0, limit);
  const peeks = usePeeks(visible.map(s => s.id));
  const terminalKey = visible.filter(s => s.mode === "terminal" && s.host_id === "local" && RUNNING.has(s.state))
    .map(s => `${s.id}:${s.state}:${s.updated_at}`).join("|");
  const [hosted, setHosted] = useState<{ key: string; ids: Set<string> }>();
  useEffect(() => {
    setHosted(undefined);
    if (!terminalKey) return;
    let live = true;
    void api.ptyList().then(list => {
      if (live) setHosted({ key: terminalKey, ids: new Set(list.filter(pty => pty.hosted).map(pty => pty.id)) });
    }, () => undefined);
    return () => { live = false; };
  }, [api, terminalKey]);
  useLayoutEffect(() => {
    if (target) useUi.setState({ gridTarget: null });
  }, [target]);
  useLayoutEffect(() => {
    if (focusId.current === null) return;
    section.current?.querySelector<HTMLButtonElement>(`[data-session-id="${CSS.escape(focusId.current)}"] .gp-title`)?.focus();
    focusId.current = null;
  }, [visible]);
  const inputs = useRef(new Map<string, HTMLInputElement>());
  const answered = useRef(new Set<string>());

  const columns = width > 0 ? gridColumnsFor(visible.length, width) : gridColumns(visible.length);
  const found = cursor.id === null ? -1 : visible.findIndex(s => s.id === cursor.id);
  const index = Math.max(0, Math.min(found >= 0 ? found : cursor.index, visible.length - 1));
  const current: Session | undefined = visible[index];

  const select = (to: number) => {
    const i = Math.max(0, Math.min(to, visible.length - 1));
    setCursor({ id: visible[i]?.id ?? null, index: i });
  };
  const choose = (f: GridFilter) => {
    setErrorsFirst(false);
    setFilter(f);
    setLimit(GRID_PAGE);
    setCursor({ id: null, index: 0 });
  };
  const open = (s: Session) => useUi.getState().openSession(s.id);

  /** Answers what `s` waits for. Once per request: the pane has not heard of the answer yet when a key is pressed twice. */
  const answer = (s: Session, decision: PermissionDecision) => {
    const pending = peeks[s.id]?.pending_permission;
    if (!pending || answered.current.has(pending.request_id)) return;
    if (pending.risky && decision.type !== "deny") {
      open(s);
      flash(t("needs.riskyOpen"));
      return;
    }
    answered.current.add(pending.request_id);
    api.sessionPermission(s.id, pending.request_id, decision).catch(e => {
      answered.current.delete(pending.request_id);
      flash(describeError(e));
    });
  };

  // S-SV-4. `useHotkey` leaves the letters to a field while the user types in one and stays silent behind a dialog.
  const keys = { enabled: visible.length > 0 };
  useHotkey("arrowright", () => select(index + 1), keys);
  useHotkey("arrowleft", () => select(index - 1), keys);
  useHotkey("arrowdown", () => select(index + columns), keys);
  useHotkey("arrowup", () => select(index - columns), keys);
  useHotkey("j", () => select(index + 1), keys);
  useHotkey("k", () => select(index - 1), keys);
  useHotkey("a", e => { if (!e.repeat && current) answer(current, { type: "allow" }); }, keys);
  useHotkey("d", () => current && answer(current, { type: "deny", reason: null }), keys);
  useHotkey("o", () => current && open(current), keys);
  const focusReply = () => current && inputs.current.get(current.id)?.focus();
  useHotkey("r", focusReply, keys);
  useHotkey(
    "enter",
    e => {
      // Enter is the grid's only while nothing else holds the cursor: a focused button (a pane's Allow, the sidebar) is pressed as usual
      if (e.target instanceof HTMLButtonElement) e.target.click();
      else focusReply();
    },
    keys,
  );

  return (
    <section ref={section} className="split" aria-label={t("sidebar.splitView")}>
      <div className="gbar">
        <div className="gcount" aria-label={sessionsReady ? t("grid.title", { n: counts.all }) : undefined}>
          <span>{t("look12.title")}</span>
          {sessionsReady ? <b>{counts.all}</b> : null}
        </div>
        <div className="gfs">
          {GRID_FILTERS.map(f => (
            <button key={f} type="button" className={`btn btn-ghost btn-xs gf${filter === f ? " on" : ""}`} aria-pressed={filter === f} onClick={() => choose(f)}>
              {t(`grid.${f}`)} {sessionsReady && <b>{counts[f]}</b>}
            </button>
          ))}
        </div>
        <span className="gkey-hints" aria-hidden="true">
          <span className="gkey"><kbd className="kbd">J K</kbd><span className="gkey-word">{t("look12.keySelect")}</span></span>
          <span className="gkey"><kbd className="kbd">A</kbd><span className="gkey-word">{t("look12.keyAllow")}</span></span>
          <span className="gkey"><kbd className="kbd">D</kbd><span className="gkey-word">{t("look12.keyDeny")}</span></span>
          <span className="gkey"><kbd className="kbd">R</kbd><span className="gkey-word">{t("look12.keyReply")}</span></span>
          <span className="gkey"><kbd className="kbd">O</kbd><span className="gkey-word">{t("look12.keyOpen")}</span></span>
        </span>
        <Tooltip content={t("grid.keys")}><button type="button" className="btn btn-ghost btn-icon-sm gkeyb" aria-label={t("grid.shortcuts")} onClick={() => flash(t("grid.keys"))}>
          <Icon name="info" size={16} />
        </button></Tooltip>
      </div>
      {shown.length === 0 ? (
        sessionsReady && <p className="gnone">{t("grid.empty")}</p>
      ) : (
        <div className="gridv" style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}>
          {visible.map((s, i) => (
            <GridPane
              key={s.id}
              session={s}
              peek={peeks[s.id]}
              hosted={hosted?.key === terminalKey && hosted.ids.has(s.id)}
              team={sessionsReady && s.team?.role === "lead" ? teamCounts(all, s.id, requests) : undefined}
              selected={i === index}
              onSelect={() => select(i)}
              onOpen={() => open(s)}
              onAnswer={decision => answer(s, decision)}
              inputRef={el => {
                if (el) inputs.current.set(s.id, el);
                else inputs.current.delete(s.id);
              }}
            />
          ))}
        </div>
      )}
      {sessionsReady && shown.length > limit ? (
        <button type="button" className="btn btn-outline btn-sm gmore" onClick={() => {
          const next = shown[limit]!;
          focusId.current = next.id;
          setCursor({ id: next.id, index: limit });
          setLimit(limit + GRID_PAGE);
        }}>{t("grid.more", { n: Math.min(GRID_PAGE, shown.length - limit) })}</button>
      ) : null}
    </section>
  );
}
