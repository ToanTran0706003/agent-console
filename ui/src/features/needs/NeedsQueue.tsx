import { useEffect, useId, useMemo, useRef, useState, type JSX } from "react";
import type { Session } from "../../bindings/Session";
import type { SessionPeek } from "../../bindings/SessionPeek";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useProjects } from "../../state/projects";
import { needsYouCount, useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { useHotkey } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { Menu } from "../../ui/Menu";
import { usePeeks } from "../grid/SplitView";
import { needsQueue, type NeedItem } from "./needs";
import "./needs.css";

export function NeedsQueue(): JSX.Element {
  const t = useT();
  const byId = useSessions(s => s.byId);
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLButtonElement>(null);
  const count = needsYouCount(Object.values(byId));
  const label = t("needs.button", { n: count });
  const [beforeCount, afterCount] = t("needs.button", { n: "{n}" }).split("{n}") as [string, string];
  return <>
    {(count > 0 || open) && <button ref={anchor} type="button" className="btn btn-ghost btn-sm needs-trigger" aria-label={label} aria-haspopup="menu" aria-expanded={open} onClick={() => { if (open) anchor.current?.focus({ preventScroll: true }); setOpen(!open); }}>
      <Icon name="hand" size={14} />
      <span>{beforeCount.trimEnd()}</span><span className="needs-count">{label.slice(beforeCount.length, label.length - afterCount.length)}</span>{afterCount}
    </button>}
    {open && <NeedsPopover byId={byId} anchor={anchor.current ?? undefined} onClose={() => setOpen(false)} />}
  </>;
}

/** Mount reads and hotkeys with the popover, so closing also cancels pending peek timers. */
function NeedsPopover({ byId, anchor, onClose }: { byId: Record<string, Session>; anchor?: HTMLButtonElement; onClose: () => void }): JSX.Element {
  const t = useT();
  const api = useApi();
  const projects = useProjects(s => s.projects);
  const rowId = useId();
  const sessions = useMemo(() => Object.values(byId), [byId]);
  const [cursor, setCursor] = useState<{ id: string | null; index: number }>({ id: null, index: 0 });
  const [answered, setAnswered] = useState(new Set<string>());
  const answering = useRef(new Set<string>());
  const permissionPeeks = usePeeks(sessions.filter(s => s.state === "needs_permission").map(s => s.id));
  const errorPeeks = usePeeks(sessions.filter(s => s.state === "error").map(s => s.id));
  const peeks = { ...permissionPeeks, ...errorPeeks };
  const available: Record<string, SessionPeek> = {};
  for (const [id, peek] of Object.entries(peeks)) if (peek) {
    const pending = peek.pending_permission;
    available[id] = pending && answered.has(JSON.stringify([id, pending.request_id])) ? { ...peek, pending_permission: null } : peek;
  }
  const items = needsQueue(sessions, available);
  const found = items.findIndex(item => item.sessionId === cursor.id);
  const index = Math.max(0, Math.min(found >= 0 ? found : cursor.index, items.length - 1));
  const current = items[index];
  const openButtons = useRef(new Map<string, HTMLButtonElement>());
  const focusFromRow = useRef(false);
  const [focusStep, setFocusStep] = useState(0);
  const currentId = current?.sessionId;
  useEffect(() => {
    // Tabbing or clicking a row action keeps the button the user chose.
    if (focusFromRow.current) { focusFromRow.current = false; return; }
    if (!currentId) return;
    const button = openButtons.current.get(currentId);
    button?.focus({ preventScroll: true });
    button?.scrollIntoView?.({ block: "nearest" });
  }, [currentId, focusStep]);
  const select = (i: number) => setCursor({ id: items[i]?.sessionId ?? null, index: i });
  const openSession = (item: NeedItem) => {
    useUi.getState().openSession(item.sessionId);
    onClose();
  };
  const answer = (item: NeedItem, type: "allow" | "deny") => {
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
      flash(errorText(e));
    });
  };
  const keys = { enabled: true, allowWithOverlay: true };
  useHotkey("a", e => { if (!e.repeat && current) answer(current, "allow"); }, keys);
  useHotkey("d", () => current && answer(current, "deny"), keys);
  useHotkey("n", () => { if (items.length) { select((index + 1) % items.length); setFocusStep(step => step + 1); } }, keys);
  useHotkey("o", () => current && openSession(current), keys);

  return <Menu className="needs-popover" label={t("needs.title")} anchor={anchor} onClose={onClose} items={[
      { kind: "head", label: t("needs.title") },
      { kind: "custom", node: items.length === 0 ? <p className="needs-empty">{t("needs.empty")}</p> : <div className="needs-list">
        {items.map((item, i) => {
          const session = byId[item.sessionId]!;
          const project = projects.find(p => p.id === item.projectId);
          const from = t("needs.from", { project: project?.name ?? item.projectId, session: session.title });
          const pending = peeks[item.sessionId]?.pending_permission;
          const detail = item.kind === "permission" && pending ? `${pending.tool} · ${pending.input_summary}` : item.kind === "error" ? `${t("needs.kind.error")}${peeks[item.sessionId]?.last_error ? ` · ${peeks[item.sessionId]!.last_error}` : ""}` : item.kind === "reply" ? t("needs.kind.reply") : t("needs.kind.question");
          return <div key={item.sessionId} role="group" aria-labelledby={`${rowId}-${i}-from`} aria-describedby={`${rowId}-${i}-detail`} aria-current={i === index ? "true" : undefined} data-session-id={item.sessionId} className="needs-row" onFocusCapture={() => { if (currentId !== item.sessionId) focusFromRow.current = true; select(i); }}>
            <div id={`${rowId}-${i}-from`} className="needs-from" title={from}>{from}</div>
            <div id={`${rowId}-${i}-detail`} className={`needs-detail${item.kind === "permission" ? " needs-tool" : ""}`} title={detail}><span className="needs-summary">{detail}</span>{item.risky && <span className="needs-risk"><Icon name="alert" size={12} /> {t("needs.risky")}</span>}</div>
            <div className="needs-actions">
              {item.kind === "permission" && <>
                <button type="button" className="btn btn-default btn-xs" onClick={() => answer(item, "allow")}>{t(item.risky ? "needs.openToAllow" : "needs.allow")}</button>
                <button type="button" className="btn btn-ghost btn-xs" onClick={() => answer(item, "deny")}>{t("needs.deny")}</button>
              </>}
              <button ref={button => { if (button) openButtons.current.set(item.sessionId, button); else openButtons.current.delete(item.sessionId); }} type="button" className="btn btn-ghost btn-xs" onClick={() => openSession(item)}>{t("needs.open")}</button>
            </div>
          </div>;
        })}
      </div> },
      { kind: "custom", node: <footer className="needs-keys">{([ ["A", "needs.allow"], ["D", "needs.deny"], ["N", "needs.next"], ["O", "needs.open"], ["Esc", "needs.close"] ] as const).map(([key, label]) => <span key={key}><kbd className="kbd">{key}</kbd> {t(label)}</span>)}</footer> },
    ]} />;
}
