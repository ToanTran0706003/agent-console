import { useEffect, useId, useMemo, useRef, useState, type JSX } from "react";
import type { Session } from "../../bindings/Session";
import type { SessionPeek } from "../../bindings/SessionPeek";
import type { SpawnRequest } from "../../bindings/SpawnRequest";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useProjects } from "../../state/projects";
import { sessionsListReady, useSessions } from "../../state/sessions";
import { useTeam } from "../../state/team";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { composing, useHotkey } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { StateGlyph } from "../../ui/StateGlyph";
import { Menu } from "../../ui/Menu";
import { usePeeks } from "../grid/SplitView";
import { needsCount, needsQueue, type NeedItem } from "./needs";
import { statusVisual } from "../sidebar/status";
import "./needs.css";

/** How long the Allow of an edit worker stays armed (ms): the second press has to come within this. */
const ARM_MS = 5000;
/** A session has one row, whatever it is asking; a spawn request has its own (a lead can have several, next to its own row). */
const rowKey = (item: NeedItem) => item.kind === "spawn" ? `spawn:${item.requestId}` : `session:${item.sessionId}`;

type Trigger = "titlebar" | "ledger";

export function NeedsQueue({ trigger = "titlebar" }: { trigger?: Trigger }) {
  const sessionsReady = useSessions(sessionsListReady);
  return sessionsReady ? <LoadedNeedsQueue trigger={trigger} /> : null;
}

function LoadedNeedsQueue({ trigger }: { trigger: Trigger }): JSX.Element {
  const t = useT();
  const byId = useSessions(s => s.byId);
  const requests = useTeam(s => s.pending);
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLButtonElement>(null);
  const sessions = Object.values(byId);
  const count = needsCount(sessions, requests);
  const label = t("needs.button", { n: count });
  const displayLabel = t("look05.needs", { n: count });
  const [beforeCount, afterCount] = t("look05.needs", { n: "{n}" }).split("{n}") as [string, string];
  return <>
    {(count > 0 || open) && <button ref={anchor} type="button" className={`btn btn-ghost btn-sm needs-trigger needs-trigger-${trigger}`} aria-label={trigger === "ledger" ? displayLabel : label} aria-haspopup="menu" aria-expanded={open} onClick={() => { if (open) anchor.current?.focus({ preventScroll: true }); setOpen(!open); }}>
      <StateGlyph visual="attention" size={12} />
      {beforeCount}<span className="needs-count">{displayLabel.slice(beforeCount.length, displayLabel.length - afterCount.length)}</span>{afterCount}
    </button>}
    {open && <NeedsPopover byId={byId} requests={requests} anchor={anchor.current ?? undefined} onClose={() => setOpen(false)} />}
  </>;
}

/** Mount reads and hotkeys with the popover, so closing also cancels pending peek timers. */
function NeedsPopover({ byId, requests, anchor, onClose }: { byId: Record<string, Session>; requests: SpawnRequest[]; anchor?: HTMLButtonElement; onClose: () => void }): JSX.Element {
  const t = useT();
  const api = useApi();
  const projects = useProjects(s => s.projects);
  const rowId = useId();
  const sessions = useMemo(() => Object.values(byId), [byId]);
  const [cursor, setCursor] = useState<{ id: string | null; index: number }>({ id: null, index: 0 });
  const [answered, setAnswered] = useState(new Set<string>());
  const [armed, setArmed] = useState<{ key: string; until: number }>();
  const answering = useRef(new Set<string>());
  const permissionPeeks = usePeeks(sessions.filter(s => s.state === "needs_permission").map(s => s.id));
  const errorPeeks = usePeeks(sessions.filter(s => s.state === "error").map(s => s.id));
  const peeks = { ...permissionPeeks, ...errorPeeks };
  const available: Record<string, SessionPeek> = {};
  for (const [id, peek] of Object.entries(peeks)) if (peek) {
    const pending = peek.pending_permission;
    available[id] = pending && answered.has(JSON.stringify([id, pending.request_id])) ? { ...peek, pending_permission: null } : peek;
  }
  const items = needsQueue(sessions, available, requests);
  const found = items.findIndex(item => rowKey(item) === cursor.id);
  const index = Math.max(0, Math.min(found >= 0 ? found : cursor.index, items.length - 1));
  const current = items[index];
  // an Allow stays armed only while its request is in the list
  const armedKey = armed && items.some(item => rowKey(item) === armed.key) ? armed.key : undefined;
  const openButtons = useRef(new Map<string, HTMLButtonElement>());
  const allowButtons = useRef(new Map<string, HTMLButtonElement>());
  const focusFromRow = useRef(false);
  const [focusStep, setFocusStep] = useState(0);
  const currentKey = current && rowKey(current);
  useEffect(() => {
    // Tabbing or clicking a row action keeps the button the user chose.
    if (focusFromRow.current) { focusFromRow.current = false; return; }
    if (!currentKey) return;
    const button = openButtons.current.get(currentKey);
    button?.focus({ preventScroll: true });
    button?.scrollIntoView?.({ block: "nearest" });
  }, [currentKey, focusStep]);
  useEffect(() => {
    if (!armed) return;
    const disarm = () => setArmed(undefined);
    const timer = setTimeout(disarm, Math.max(0, armed.until - Date.now()));
    window.addEventListener("blur", disarm);
    return () => { clearTimeout(timer); window.removeEventListener("blur", disarm); };
  }, [armed]);
  const select = (i: number) => setCursor({ id: items[i] ? rowKey(items[i]!) : null, index: i });
  const openSession = (item: NeedItem) => {
    useUi.getState().openSession(item.sessionId);
    onClose();
  };
  // S-TEAM-7: reading is one press; a worker that can edit files needs two (the first arms Allow, the second, within ARM_MS, answers).
  const answerSpawn = (item: NeedItem, allow: boolean) => {
    const request = requests.find(r => r.request_id === item.requestId);
    if (!request) return;
    const key = rowKey(item);
    if (allow && request.edit && !(armedKey === key && armed && Date.now() < armed.until)) {
      setArmed({ key, until: Date.now() + ARM_MS });
      // the armed button has the focus, so Enter, Space and A all mean "again", and leaving it takes the arming back
      allowButtons.current.get(key)?.focus({ preventScroll: true });
      return;
    }
    setArmed(undefined);
    if (answering.current.has(key)) return;
    answering.current.add(key);
    api.teamSpawnAnswer(request.request_id, allow).catch(e => {
      answering.current.delete(key);
      flash(describeError(e));
    });
  };
  const answer = (item: NeedItem, type: "allow" | "deny") => {
    if (item.kind === "spawn") return answerSpawn(item, type === "allow");
    if (item.kind !== "permission" || !item.requestId) return;
    if (type === "allow" && item.risky) {
      openSession(item);
      flash(t("needs.riskyOpen"));
      return;
    }
    const key = JSON.stringify([item.sessionId, item.requestId]);
    if (answering.current.has(key)) return;
    answering.current.add(key);
    setAnswered(now => new Set(now).add(key));
    api.sessionPermission(item.sessionId, item.requestId, type === "allow" ? { type } : { type, reason: null }).catch(e => {
      answering.current.delete(key);
      setAnswered(now => { const next = new Set(now); next.delete(key); return next; });
      flash(describeError(e));
    });
  };
  const keys = { enabled: true, allowWithOverlay: true };
  useHotkey("a", e => { if (!e.repeat && current) answer(current, "allow"); }, keys);
  useHotkey("d", () => current && answer(current, "deny"), keys);
  useHotkey("n", () => { if (items.length) { setArmed(undefined); select((index + 1) % items.length); setFocusStep(step => step + 1); } }, keys);
  useHotkey("o", () => current && openSession(current), keys);

  return <Menu className="needs-popover" label={t("needs.title")} anchor={anchor} onClose={onClose} items={[
      { kind: "head", label: t("needs.title") },
      { kind: "custom", node: items.length === 0 ? <p className="needs-empty">{t("needs.empty")}</p> : <>
        <div className="needs-list">
        {items.map((item, i) => {
          const key = rowKey(item);
          const session = byId[item.sessionId];
          if (!session) return null;
          const spawn = item.kind === "spawn" ? requests.find(r => r.request_id === item.requestId) : undefined;
          const project = projects.find(p => p.id === item.projectId);
          const from = t("needs.from", { project: project?.name ?? item.projectId, session: session.title });
          const pending = peeks[item.sessionId]?.pending_permission;
          const detail = spawn ? t(spawn.edit ? "needs.spawn.edit" : "needs.spawn.readOnly", { title: spawn.title, agent: t(`agent.${spawn.agent}`) })
            : item.kind === "permission" && pending ? `${pending.tool} · ${pending.input_summary}` : item.kind === "error" ? `${t("needs.kind.error")}${peeks[item.sessionId]?.last_error ? ` · ${peeks[item.sessionId]!.last_error}` : ""}` : item.kind === "reply" ? t("needs.kind.reply") : t("needs.kind.question");
          const isArmed = armedKey === key;
          return <div key={key} role="group" aria-labelledby={`${rowId}-${i}-from`} aria-describedby={`${rowId}-${i}-detail`} aria-current={i === index ? "true" : undefined}
            data-session-id={item.kind === "spawn" ? undefined : item.sessionId} data-request-id={item.kind === "spawn" ? item.requestId : undefined} className="needs-row"
            onFocusCapture={() => { if (currentKey !== key) focusFromRow.current = true; select(i); }}>
            <div id={`${rowId}-${i}-from`} className="needs-from" title={from}>{from}</div>
            <div id={`${rowId}-${i}-detail`} className={`needs-detail${item.kind === "permission" ? " needs-tool" : ""}${spawn ? " needs-spawn" : ""}`} title={detail}><StateGlyph visual={spawn ? "attention" : statusVisual(session)} /><span className="needs-summary">{detail}</span>{item.risky && <span className="needs-risk"><Icon name="alert" size={12} /> {t("needs.risky")}</span>}</div>
            <div className="needs-actions">
              {item.kind === "permission" && <>
                <button type="button" className="btn btn-default btn-xs" onClick={() => answer(item, "allow")}>{t(item.risky ? "needs.openToAllow" : "needs.allow")}</button>
                <button type="button" className="btn btn-ghost btn-xs" onClick={() => answer(item, "deny")}>{t("needs.deny")}</button>
              </>}
              {spawn && <>
                <button ref={button => { if (button) allowButtons.current.set(key, button); else allowButtons.current.delete(key); }} type="button"
                  className={`btn btn-xs ${spawn.edit ? (isArmed ? "btn-outline perm-armed" : "btn-destructive") : "btn-default"}`}
                  onClick={() => answer(item, "allow")} onBlur={() => setArmed(now => now?.key === key ? undefined : now)}
                  onKeyDown={e => {
                    if (composing(e)) return;
                    // A held Enter or Space repeats the click: the repeat of the key that armed this must never be the second press.
                    if (e.repeat && (e.key === "Enter" || e.key === " ")) e.preventDefault();
                  }}>
                  {spawn.edit
                    ? <span className="perm-label"><span aria-hidden="true" className="perm-sizer">{t("perm.allowAgain")}</span><span>{t(isArmed ? "perm.allowAgain" : "needs.allow")}</span></span>
                    : t("needs.allow")}
                </button>
                <button type="button" className="btn btn-ghost btn-xs" onClick={() => answer(item, "deny")}>{t("needs.deny")}</button>
              </>}
              <button ref={button => { if (button) openButtons.current.set(key, button); else openButtons.current.delete(key); }} type="button" className="btn btn-ghost btn-xs" onClick={() => openSession(item)}>{t("needs.open")}</button>
            </div>
          </div>;
        })}
        </div>
        <span className="sr-only" aria-live="polite">{armedKey ? t("perm.allowAgain") : ""}</span>
      </> },
      { kind: "custom", node: <footer className="needs-keys">{([ ["A", "needs.allow"], ["D", "needs.deny"], ["N", "needs.next"], ["O", "needs.open"], ["Esc", "needs.close"] ] as const).map(([key, label]) => <span key={key}><kbd className="kbd">{key}</kbd> {t(label)}</span>)}</footer> },
    ]} />;
}
