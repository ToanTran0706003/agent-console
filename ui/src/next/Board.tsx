import { useLayoutEffect, useEffect, useRef, useState, type KeyboardEvent } from "react";
import type { Session } from "../bindings/Session";
import type { PermissionDecision } from "../bindings/PermissionDecision";
import { agentError } from "../features/chat/group";
import { usePeeks } from "../features/grid/SplitView";
import { stateKey } from "../features/sidebar/status";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { signInAgainFor } from "../state/accounts";
import { useHosts } from "../state/hosts";
import { useMonitor, useMonitorPolling } from "../state/monitor";
import { sessionsListReady, useSessions } from "../state/sessions";
import { flash } from "../ui/flash";
import { composing } from "../ui/hotkeys";
import { Icon } from "../ui/Icon";
import "./Board.css";

const groups = ["waiting", "error", "running", "idle"] as const;
type Group = typeof groups[number];
function group(s: Session): Group {
  if (s.state === "needs_permission" || s.state === "waiting_input") return "waiting";
  if (s.state === "error") return "error";
  if (s.state === "working" || s.state === "starting") return "running";
  return "idle";
}

export function boardColumns(width: number) {
  return Math.max(1, Math.min(4, Math.floor(width / 440)));
}

type Position = { id: string; group: Group; at: string };
function arrange(sessions: Session[], previous: Position[]) {
  return sessions.map(s => {
    const old = previous.find(p => p.id === s.id && p.group === group(s));
    return old ?? { id: s.id, group: group(s), at: s.updated_at };
  }).sort((a, b) => groups.indexOf(a.group) - groups.indexOf(b.group) || b.at.localeCompare(a.at));
}

function compactTime(iso: string, t: ReturnType<typeof useT>) {
  const minutes = Math.abs(Math.round((Date.parse(iso) - Date.now()) / 60000));
  if (!Number.isFinite(minutes)) return "";
  if (minutes === 0) return t("next.sidebar.time.now");
  const unit = minutes < 60 ? "minute" : minutes < 1440 ? "hour" : "day";
  return t(`next.sidebar.time.${unit}`, { n: Math.round(minutes / (unit === "minute" ? 1 : unit === "hour" ? 60 : 1440)) });
}

export function Board({ open, start }: { open: (id: string) => void; start: () => void }) {
  const t = useT();
  const api = useApi();
  const byId = useSessions(s => s.byId);
  const ready = useSessions(sessionsListReady);
  const sessionError = useSessions(s => s.error);
  const hosts = useHosts(s => s.hosts);
  const snapshots = useMonitor(s => s.snapshots);
  useMonitorPolling();
  const all = Object.values(byId);
  const [machine, setMachine] = useState<string | null>(null);
  const [filters, setFilters] = useState<Group[]>([]);
  const [manual, setManual] = useState<number | null>(null);
  const [width, setWidth] = useState(0);
  const [selected, setSelected] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [typing, setTyping] = useState(false);
  const [sending, setSending] = useState(false);
  const busy = useRef(false);
  const section = useRef<HTMLElement>(null);
  const grid = useRef<HTMLDivElement>(null);
  const reply = useRef<HTMLInputElement>(null);
  const answered = useRef(new Set<string>());
  const machineName = (id: string) => id === "local" ? t("host.local") : hosts.find(h => h.id === id)?.name ?? id;
  const machines = [...new Set(all.map(s => s.host_id))].sort((a, b) =>
    Number(b === "local") - Number(a === "local") || machineName(a).localeCompare(machineName(b)));
  const offline = (s: Session) => {
    const host = hosts.find(h => h.id === s.host_id);
    const state = snapshots[s.host_id]?.state;
    return s.state === "disconnected" || !!host && (!host.enabled || host.ssh_checked === false) || state === "stopped" || state === "unreachable";
  };
  const onMachine = all.filter(s => !machine || s.host_id === machine);
  const shown = onMachine.filter(s => !filters.length || filters.includes(group(s)));
  const [positions, setPositions] = useState<Position[]>([]);
  const next = arrange(all, positions);
  const changed = next.length !== positions.length || next.some((p, i) => p !== positions[i]);
  if (changed && !(typing && text)) setPositions(next);
  // During a draft, preserve the displayed order and append newly created sessions.
  const ids = [...new Set([...positions.map(p => p.id), ...next.map(p => p.id)])];
  const display = ids.flatMap(id => shown.filter(s => s.id === id));
  const peeks = usePeeks(display.map(s => s.id), 14);
  const target = display.find(s => s.id === selected);
  if (selected && !target) {
    setSelected(null);
    setText("");
  }
  function select(id: string | null) {
    if (id !== selected) { setSelected(id); setText(""); }
  }

  useLayoutEffect(() => {
    const node = grid.current;
    if (!node) return;
    const measure = () => setWidth(node.clientWidth);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    section.current?.focus();
    return () => observer.disconnect();
  }, []);

  // FLIP: a session's card keeps its identity when its urgency changes.
  const rectangles = useRef(new Map<string, DOMRect>());
  useLayoutEffect(() => {
    const before = rectangles.current;
    const after = new Map<string, DOMRect>();
    const reduced = typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
    for (const node of grid.current?.querySelectorAll<HTMLElement>("[data-session-id]") ?? []) {
      const id = node.dataset.sessionId!;
      const rect = node.getBoundingClientRect();
      const previous = before.get(id);
      after.set(id, rect);
      if (!reduced && previous && (rect.x !== previous.x || rect.y !== previous.y)) {
        node.animate?.([{ transform: `translate(${previous.x - rect.x}px, ${previous.y - rect.y}px)` }, { transform: "none" }], { duration: 200, easing: "ease-out" });
      }
    }
    rectangles.current = after;
  }, [ids.join("\n"), shown.map(s => s.id).join("\n"), manual, width]);

  const terminalKey = target?.mode === "terminal" ? `${target.id}:${target.state}:${target.updated_at}` : "";
  const [terminals, setTerminals] = useState<{ key: string; ids: string[]; hosted: string[] }>();
  useEffect(() => {
    if (!terminalKey) return;
    let live = true;
    void api.ptyList().then(list => {
      if (live) setTerminals({ key: terminalKey, ids: list.map(p => p.id), hosted: list.filter(p => p.hosted).map(p => p.id) });
    }, () => undefined);
    return () => { live = false; };
  }, [api, terminalKey]);
  const terminalReady = terminals?.key === terminalKey && !!target && (group(target) === "running" || group(target) === "waiting") && (target.agent === "blank"
    ? terminals.ids.includes(target.id) : target.host_id === "local" && terminals.hosted.includes(target.id));
  const reason = !target ? t("next.board.select") : offline(target) ? t("next.sidebar.disconnected")
    : target.mode === "terminal" && !terminalReady || target.mode === "chat" && target.agent === "blank"
      ? t("next.board.unavailable") : undefined;
  const replyLabel = target ? t("next.board.reply", { title: target.title, machine: machineName(target.host_id) }) : t("next.board.select");

  async function send() {
    const body = text.trim();
    if (!target || reason || !body || busy.current || !useSessions.getState().byId[target.id]) return;
    if (target.mode === "terminal" && /[\x00-\x1f\x7f-\x9f]/.test(body)) { flash(t("next.board.unavailable")); return; }
    busy.current = true;
    setSending(true);
    try {
      if (target.mode === "chat") {
        const outcome = await api.sessionSend(target.id, body, [], false);
        if (outcome.type === "queued") flash(t("grid.queued"));
      } else if (target.agent === "blank") {
        await api.ptyWrite(target.id, body + "\r");
      } else {
        await api.terminalSendText(target.id, body);
      }
      setText(now => now === text ? "" : now);
    } catch (error) {
      const said = describeError(error);
      flash(said, signInAgainFor(said, target.agent));
    } finally {
      busy.current = false;
      setSending(false);
    }
  }

  function answer(s: Session, decision: PermissionDecision) {
    const pending = peeks[s.id]?.pending_permission;
    const key = `${s.id}:${pending?.request_id}`;
    if (!pending || offline(s) || answered.current.has(key)) return;
    if (pending.risky && decision.type !== "deny") { open(s.id); flash(t("needs.riskyOpen")); return; }
    answered.current.add(key);
    void api.sessionPermission(s.id, pending.request_id, decision).catch(error => {
      answered.current.delete(key);
      flash(describeError(error));
    });
  }
  const allow = (s: Session) => answer(s, { type: "allow" });
  const deny = (s: Session) => answer(s, { type: "deny", reason: null });
  function keys(e: KeyboardEvent<HTMLElement>) {
    if (composing(e) || e.ctrlKey || e.altKey || e.metaKey || e.target instanceof HTMLInputElement) return;
    const index = display.findIndex(s => s.id === selected);
    const key = e.key.toLowerCase();
    if (key === "j" || key === "k") {
      const to = index < 0 ? 0 : Math.max(0, Math.min(display.length - 1, index + (key === "j" ? 1 : -1)));
      select(display[to]?.id ?? null);
      grid.current?.querySelectorAll<HTMLElement>("[data-session-id]")[to]?.scrollIntoView?.({ block: "nearest" });
    } else if (key === "a" && target && !e.repeat) allow(target);
    else if (key === "d" && target && !e.repeat) deny(target);
    else if (key === "enter" && target && !(e.target instanceof HTMLButtonElement)) open(target.id);
    else if (key === "/" && target) reply.current?.focus();
    else return;
    e.preventDefault();
  }

  return <section ref={section} className="session-board" aria-label={t("next.board.title")} tabIndex={-1} onKeyDown={keys}>
    <div className="board-controls">
      <div className="board-segment" role="group" aria-label={t("next.machine.title")}>
        <button type="button" aria-pressed={!machine} onClick={() => setMachine(null)}>{t("next.board.all")}</button>
        {machines.map(id => <button type="button" key={id} title={machineName(id)} aria-pressed={machine === id} onClick={() => setMachine(id)}>{machineName(id)}</button>)}
      </div>
      <div className="board-filters" role="group" aria-label={t("next.board.title")}>
        {groups.map(g => <button type="button" key={g} aria-pressed={filters.includes(g)} onClick={() => setFilters(now => now.includes(g) ? now.filter(f => f !== g) : [...now, g])}>
          <span className="board-dot" data-group={g} />{t(`next.board.${g}`)} <b>{onMachine.filter(s => group(s) === g).length}</b>
        </button>)}
      </div>
      <span className="board-spacer" />
      <div className="board-segment" role="group" aria-label={t("next.board.columns")}>
        {[null, 2, 3, 4].map(n => <button type="button" key={n ?? "auto"} aria-pressed={manual === n} onClick={() => setManual(n)}>{n ?? t("next.board.auto")}</button>)}
      </div>
    </div>
    <div className="board-grid" ref={grid} data-columns={manual ?? boardColumns(width)}>
      {!ready && !display.length && (sessionError ? <div className="board-empty" role="alert">
        {t("next.frame.failed")} <button type="button" className="btn btn-ghost" onClick={() => void useSessions.getState().load(api).catch(() => undefined)}>{t("next.frame.retry")}</button>
      </div> : <div className="board-empty" role="status">{t("next.frame.loading")}</div>)}
      {ready && !display.length && <div className="board-empty"><span>{t(all.length ? "next.board.noMatch" : "sidebar.noSessions")}</span>
        {!all.length && <button type="button" className="btn btn-default" onClick={start}>{t("sidebar.newWorkspace")}</button>}</div>}
      {display.map(s => {
        const peek = peeks[s.id];
        const pending = peek?.pending_permission;
        const shell = s.mode === "terminal" && s.agent === "blank";
        const disconnected = offline(s);
        return <article key={s.id} role="group" aria-label={s.title} data-session-id={s.id} data-group={group(s)} data-selected={selected === s.id}
          data-offline={disconnected} className="board-card" tabIndex={0} onClick={() => select(s.id)} onFocus={() => select(s.id)} onDoubleClick={() => open(s.id)}>
          <header className="board-card-head">
            <span className="board-dot" data-group={group(s)} />
            <Icon name={s.agent === "blank" ? "terminal" : s.agent} size={14} />
            <span className="board-card-title" title={s.title}>{s.title}</span>
            {(!machine || disconnected) && <span className="board-machine" title={machineName(s.host_id)}>{!machine && machineName(s.host_id)}{disconnected && <> · {t("next.sidebar.disconnected")}</>}</span>}
            <time dateTime={s.updated_at}>{compactTime(s.updated_at, t)}</time>
          </header>
          <div className="board-card-body">
            {shell ? <div className="board-tail" translate="no">{peek?.terminal_tail.map((line, index) => <div key={index}>{line}</div>)}</div>
              : <div className="board-agent-text">{peek?.last_agent_text?.replace(/```[\w-]*/g, "").replace(/`|\*\*/g, "")}</div>}
            <div className="board-card-status" title={pending?.input_summary}>{pending?.input_summary ?? (peek?.last_error ? agentError(peek.last_error, t).title : t(stateKey(s.state)))}</div>
            {pending && <div className="board-permission" onDoubleClick={e => e.stopPropagation()}>
              <button type="button" disabled={disconnected} className="btn btn-default btn-xs" onClick={e => { e.stopPropagation(); allow(s); }}>{t(pending.risky ? "needs.openToAllow" : "perm.allow")}</button>
              <button type="button" disabled={disconnected} className="btn btn-outline btn-xs" onClick={e => { e.stopPropagation(); deny(s); }}>{t("perm.deny")}</button>
            </div>}
          </div>
        </article>;
      })}
    </div>
    <form className="board-reply" onSubmit={e => { e.preventDefault(); void send(); }}>
      <label htmlFor="board-reply-input">{replyLabel}</label>
      <input ref={reply} id="board-reply-input" className="input" value={text} disabled={!!reason || sending} onChange={e => setText(e.target.value)}
        onFocus={() => setTyping(true)} onBlur={() => setTyping(false)} onKeyDown={e => {
          if (!composing(e) && e.key === "Escape") { e.preventDefault(); section.current?.focus(); }
        }} />
      {target && reason && <span className="board-reply-reason">{reason}</span>}
      <button type="submit" className="btn btn-default" disabled={!!reason || sending || !text.trim()}>{t("next.board.send")}</button>
    </form>
  </section>;
}
