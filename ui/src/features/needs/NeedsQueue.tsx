import { useMemo, useRef, useState, type JSX } from "react";
import type { Session } from "../../bindings/Session";
import type { SessionPeek } from "../../bindings/SessionPeek";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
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
  const count = Object.values(byId).filter(s => s.state === "needs_permission" || s.state === "error").length;
  const label = t("needs.button", { n: count });
  return <>
    {count > 0 && <button ref={anchor} type="button" className="btn btn-ghost btn-sm needs-trigger" aria-label={label} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
      <Icon name="hand" size={14} />
      <span>{label}</span>
    </button>}
    {open && <NeedsPopover byId={byId} anchor={anchor.current ?? undefined} onClose={() => setOpen(false)} />}
  </>;
}

/** Mount reads and hotkeys with the popover, so closing also cancels pending peek timers. */
function NeedsPopover({ byId, anchor, onClose }: { byId: Record<string, Session>; anchor?: HTMLButtonElement; onClose: () => void }): JSX.Element {
  const t = useT();
  const api = useApi();
  const projects = useProjects(s => s.projects);
  const sessions = useMemo(() => Object.values(byId), [byId]);
  const [cursor, setCursor] = useState<{ id: string | null; index: number }>({ id: null, index: 0 });
  const answered = useRef(new Set<string>());
  const peeks = usePeeks(sessions.filter(s => s.state === "needs_permission").map(s => s.id));
  const available: Record<string, SessionPeek> = {};
  for (const [id, peek] of Object.entries(peeks)) if (peek) available[id] = peek;
  const items = needsQueue(sessions, available);
  const found = items.findIndex(item => item.sessionId === cursor.id);
  const index = Math.max(0, Math.min(found >= 0 ? found : cursor.index, items.length - 1));
  const current = items[index];
  const select = (i: number) => setCursor({ id: items[i]?.sessionId ?? null, index: i });
  const openSession = (item: NeedItem) => {
    useUi.getState().openSession(item.sessionId);
    onClose();
    if (anchor?.isConnected) anchor.focus({ preventScroll: true });
  };
  const answer = (item: NeedItem, type: "allow" | "deny") => {
    if (item.kind !== "permission" || !item.requestId) return;
    const key = JSON.stringify([item.sessionId, item.requestId]);
    if (answered.current.has(key)) return;
    answered.current.add(key);
    api.sessionPermission(item.sessionId, item.requestId, type === "allow" ? { type } : { type, reason: null }).catch(e => {
      answered.current.delete(key);
      flash(errorText(e));
    });
  };
  const keys = { enabled: true, allowWithOverlay: true };
  useHotkey("a", () => current && answer(current, "allow"), keys);
  useHotkey("d", () => current && answer(current, "deny"), keys);
  useHotkey("n", () => { if (items.length) select((index + 1) % items.length); }, keys);
  useHotkey("o", () => current && openSession(current), keys);
  useHotkey("enter", () => current && openSession(current), keys);

  return <Menu className="needs-popover" label={t("needs.title")} anchor={anchor} onClose={onClose} items={[
      { kind: "head", label: t("needs.title") },
      { kind: "custom", node: items.length === 0 ? <p className="needs-empty">{t("needs.empty")}</p> : <div role="listbox" aria-label={t("needs.title")}>
        {items.map((item, i) => {
          const session = byId[item.sessionId]!;
          const project = projects.find(p => p.id === item.projectId);
          const from = t("needs.from", { project: project?.name ?? item.projectId, session: session.title });
          const pending = peeks[item.sessionId]?.pending_permission;
          const detail = item.kind === "permission" && pending ? `${pending.tool} · ${pending.input_summary}` : item.kind === "error" ? `${t("needs.kind.error")}${peeks[item.sessionId]?.last_error ? ` · ${peeks[item.sessionId]!.last_error}` : ""}` : t("needs.kind.question");
          return <div key={item.sessionId} role="option" aria-label={from} aria-selected={i === index} data-session-id={item.sessionId} className="needs-row" onFocusCapture={() => select(i)}>
            <div className="needs-from" title={from}>{from}</div>
            <div className={`needs-detail${item.kind === "permission" ? " needs-tool" : ""}`} title={detail}>{detail}</div>
            <div className="needs-actions">
              {item.kind === "permission" && <>
                <button type="button" className="btn btn-default btn-xs" onClick={() => answer(item, "allow")}>{t("needs.allow")}</button>
                <button type="button" className="btn btn-ghost btn-xs" onClick={() => answer(item, "deny")}>{t("needs.deny")}</button>
              </>}
              <button type="button" className="btn btn-ghost btn-xs" onClick={() => openSession(item)}>{t("needs.open")}</button>
            </div>
          </div>;
        })}
      </div> },
      { kind: "custom", node: <footer className="needs-keys"><span aria-hidden="true">{["A", "D", "N", "O", "Esc"].map(key => <kbd key={key} className="kbd">{key}</kbd>)}</span><span>{t("needs.keys")}</span></footer> },
    ]} />;
}
