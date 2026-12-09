import { memo, useEffect, useId, useState, type CSSProperties, type KeyboardEvent, type MouseEvent } from "react";
import { useShallow } from "zustand/react/shallow";
import type { Session } from "../../bindings/Session";
import type { SessionState } from "../../bindings/SessionState";
import { formatDateTime, locales, useT, type UiLanguage } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { openDevServer, useHostDevServers } from "../../state/devservers";
import { useProjects } from "../../state/projects";
import { useHosts } from "../../state/hosts";
import { useUi } from "../../state/ui";
import { useLedger } from "../../state/ledger";
import { useSettings } from "../../state/settings";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { composing } from "../../ui/hotkeys";
import { Tooltip } from "../../ui/Tooltip";
import { StateGlyph } from "../../ui/StateGlyph";
import { stateKey, statusVisual, teamLine, type StatusVisual } from "./status";
import { useLimitChips } from "../hosts/Watchdog";
import "./cards.css";

const sessionTimes = {
  vi: new Intl.DateTimeFormat(locales.vi, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }),
  en: new Intl.DateTimeFormat(locales.en, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }),
};
const sessionDates = new Intl.DateTimeFormat(locales.en, { month: "short", day: "numeric" });

/** A card's time: hh:mm today, else its day; null for a time that does not parse. */
export function cardTime(at: string, language: UiLanguage): string | null {
  const ms = Date.parse(at);
  if (!Number.isFinite(ms)) return null;
  return new Date(ms).toDateString() === new Date().toDateString() ? sessionTimes[language].format(ms)
    : language === "vi" ? formatDateTime(at).slice(0, 5) : sessionDates.format(ms);
}

/** A worktree card's button (M27-T06b): what it says for all its agents (`ids`) in place of its first session's own. */
export type CardRollup = { mark: StatusVisual; state: SessionState; unread: boolean; updatedAt: string; ids: string[] };

/** Mounted for one idle turn: editing metadata must not restart the cache lifetime. */
function CacheTimer({ session }: { session: Session }) {
  const t = useT();
  const ttl = useSettings(s => s.settings?.appearance.cache_timer_ttl_secs ?? 300);
  const [idleAt] = useState(() => Date.parse(session.updated_at));
  const until = idleAt + ttl * 1000;
  const left = () => Number.isFinite(until) ? Math.max(0, Math.ceil((until - Date.now()) / 1000)) : 0;
  const [seconds, setSeconds] = useState(left);
  useEffect(() => {
    setSeconds(left());
    if (!left()) return;
    const timer = window.setInterval(() => {
      const next = left();
      setSeconds(next);
      if (!next) window.clearInterval(timer);
    }, 1000);
    return () => window.clearInterval(timer);
  }, [until]);
  if (!seconds) return null;
  const time = `${String(Math.floor(seconds / 60)).padStart(2, "0")}:${String(seconds % 60).padStart(2, "0")}`;
  const label = t("settings.u.cacheRemaining", { time });
  return <Tooltip content={label}><span className="cache-timer" aria-label={label}>{time}</span></Tooltip>;
}

/**
 * A session in the sidebar (S-SB-6): the status icon, the title (semibold while unread, with "Unread:" for screen
 * readers, selected while open, a pin when pinned) and, in the detailed layout, a muted metadata line.
 * The tooltip names the state, because the colour never stands alone (S-GL-7). Right click,
 * the Menu key and Shift+F10 ask for the context menu at a point (S-SB-7).
 */
function SessionCardImpl(props: {
  session: Session;
  child?: boolean;
  depth?: number;
  showProject?: boolean;
  /** How many sessions are nested under this one in the list it is drawn in. */
  childCount?: number;
  terminalCount?: number;
  /** A team lead's counts: its second line, its name and its tooltip say them. */
  teamWorkers?: number;
  teamWaiting?: number;
  layout: "detailed" | "compact";
  rollup?: CardRollup;
  selected?: boolean;
  onSelectionAnchor?(card: HTMLButtonElement): void;
  onToggleSelection?(id: string): void;
  onSelectRange?(id: string, card: HTMLButtonElement): void;
  onOpen(id: string): void;
  onContextMenu(id: string, x: number, y: number): void;
}) {
  const { session: s, child, depth = child ? 1 : 0, showProject, childCount = 0, terminalCount = 0, layout, rollup, onOpen, onContextMenu } = props;
  const unread = rollup?.unread ?? s.unread;
  const updatedAt = rollup?.updatedAt ?? s.updated_at;
  const t = useT();
  const cacheTimer = useSettings(s => s.settings?.appearance.cache_timer ?? false) && s.agent === "claude" && s.mode === "chat";
  const language = useUi(u => u.language);
  const time = cardTime(updatedAt, language);
  const terminals = terminalCount > 0 ? t("sidebar.terminalCount", { n: terminalCount }) : null;
  const detailsId = useId();
  const hosts = useHosts(x => x.hosts);
  const host = hosts.find(h => h.id === s.host_id);
  const hostLabel = s.host_id !== "local" ? host ? hosts.some(h => h.id !== host.id && h.name === host.name) ? `${host.name} · ${host.id}` : host.name : s.host_id : null;
  const limits = useLimitChips(s);
  const api = useApi();
  // S-OPS-11: the ports this session listens on, the lowest first; one reader per host however many cards show it
  const servers = useHostDevServers(s.host_id).filter(d => d.sessionId === s.id);
  const dev = servers[0];
  const devText = dev ? servers.length > 1 ? t("op17.chipMore", { port: String(dev.port), n: servers.length - 1 }) : t("op17.chip", { port: String(dev.port) }) : "";
  const devHost = s.host_id === "local" ? { id: "local", kind: "local" as const } : host;
  const badge = useLedger(useShallow(l => l.badges[s.id]));
  const open = useUi(u => u.view === "chat" && (rollup ? rollup.ids.includes(u.currentSessionId ?? "") : u.currentSessionId === s.id));
  const project = useProjects(p => (showProject ? p.projects.find(x => x.id === s.project_id) : undefined));
  const branch = s.worktree?.branch ?? "";
  const slug = branch.split("/").at(-1) ?? "";
  const titleSlug = s.title.normalize("NFD").replace(/\p{M}/gu, "").replace(/[đĐ]/g, "d").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-/, "").slice(0, 40).replace(/-$/, "");
  const redundant = slug !== "" && slug === titleSlug;
  const counts = teamLine(t, { n: props.teamWorkers ?? 0, m: props.teamWaiting ?? 0 });
  const otherMeta = Boolean(hostLabel || dev || project || s.ticket || s.note || childCount || counts || badge?.logged || badge?.not_logged || badge?.tried);
  const hasMeta = layout === "detailed" && (otherMeta || (branch !== "" && (!redundant || open)));
  const classes = ["ns", "wc", layout, hasMeta ? "has-meta" : "", redundant && !hasMeta ? "branch-only" : "", unread ? "unread" : "", child ? "child" : "", open ? "on" : ""].filter(Boolean).join(" ");
  const label = `${unread ? `${t("sidebar.unread")} ` : ""}${s.title} · ${t(stateKey(rollup?.state ?? s.state))}${rollup ? ` · ${t("wtcard27.count", { count: rollup.ids.length })}` : ""}${s.permission_mode === "bypass" ? ` · ${t("mode.bypass.badgeTitle")}` : ""}${devText ? ` · ${devText}` : ""}${counts ? ` · ${counts}` : ""}${hostLabel ? ` · ${hostLabel}` : ""}${s.watchdog_frozen ? ` · ${t("ub23.frozen")}` : ""}${limits.map(k => ` · ${t(`ub23.over.${k}`)}`).join("")}`;

  // Mouse only, inside the card's button: the keyboard opens it from Details (S-OPS-11), the card stays one control.
  const devChip = dev && (
    <Tooltip content={t("op17.chipTitle", { port: String(dev.port) })}>
      <span className="wdev" onClick={e => {
        e.stopPropagation();
        if (devHost) void openDevServer(api, devHost, dev.port).catch(error => flash(describeError(error)));
      }}>{layout === "compact" ? t("op17.chipShort", { port: String(dev.port) }) : devText}</span>
    </Tooltip>
  );

  function menuFromKeyboard(e: KeyboardEvent<HTMLButtonElement>) {
    if (e.key !== "ContextMenu" && !(e.shiftKey && e.key === "F10")) return;
    e.preventDefault();
    const box = e.currentTarget.getBoundingClientRect();
    onContextMenu(s.id, box.left + 24, box.bottom);
  }

  return (
    <Tooltip content={[label, project?.name, branch, s.ticket, s.note].filter(Boolean).join(" · ")} side="right">
    <button
      type="button"
      className={classes}
      data-session-id={s.id}
      aria-label={label}
      aria-describedby={time || terminals ? detailsId : undefined}
      aria-current={open ? "true" : undefined}
      aria-pressed={props.onToggleSelection ? Boolean(props.selected) : undefined}
      style={{ "--thread-depth": depth } as CSSProperties}
      onClick={e => {
        if (e.shiftKey && props.onSelectRange) {
          props.onSelectRange(s.id, e.currentTarget);
          return;
        }
        props.onSelectionAnchor?.(e.currentTarget);
        if (e.ctrlKey && props.onToggleSelection) props.onToggleSelection(s.id);
        else onOpen(s.id);
      }}
      onContextMenu={(e: MouseEvent) => {
        e.preventDefault();
        onContextMenu(s.id, e.clientX, e.clientY);
      }}
      onKeyDown={e => {
        if (e.key === " " && props.onToggleSelection && !composing(e)) {
          e.preventDefault();
          if (!e.repeat) {
            props.onSelectionAnchor?.(e.currentTarget);
            props.onToggleSelection(s.id);
          }
        } else menuFromKeyboard(e);
      }}
      onKeyUp={e => {
        if (e.key === " " && props.onToggleSelection && !composing(e)) e.preventDefault();
      }}
    >
      {(time || terminals) && <span id={detailsId} hidden>
        {time && t("look06.updated", { time: formatDateTime(updatedAt) })}{time && terminals ? " " : null}{terminals}
      </span>}
      {props.onToggleSelection && <span className="session-selection-check" aria-hidden="true">{props.selected && <Icon name="check" size={12} />}</span>}
      <StateGlyph visual={rollup?.mark ?? statusVisual(s)} />
      <span className="wtx">
        <span className="w1">
          {unread ? <span className="srx">{t("sidebar.unread")}</span> : null}
          <span className="wt">{s.title}</span>
          {layout === "compact" && hostLabel && <span className="wmeta">{hostLabel}</span>}
          {layout === "compact" && devChip}
          {unread ? <Icon name="eye" size={12} /> : null}
          {s.pinned ? <Icon name="pin" size={12} /> : null}
          {s.permission_mode === "bypass" ? (
            <Tooltip content={t("mode.bypass.badgeTitle")}><span className="wbp" aria-label={t("mode.bypass.badgeTitle")}><Icon name="alert" size={12} />{t("mode.bypass.badge")}</span></Tooltip>
          ) : null}
          {s.watchdog_frozen ? <span className="wfrozen">{t("ub23.frozen")}</span> : null}
          {limits.map(k => <span key={k} className="wlimit">{t(`ub23.over.${k}`)}</span>)}
          {(time || terminals) && <span className="session-time">
            {time && <time dateTime={updatedAt}>{time}</time>}
            {terminals && <span>{terminals}</span>}
          </span>}
        </span>
        {layout === "detailed" ? (
          <span className="w2">
            {hostLabel && <span className="wmeta whost">{hostLabel}</span>}
            {devChip}
            {project ? (
              <span className="wpj" aria-label={project.name}>
                {project.name}
              </span>
            ) : null}
            {branch && <span className={`wbr${redundant ? " redundant" : ""}`}>{slug}</span>}
            {s.ticket ? <span className="wmeta">{s.ticket}</span> : null}
            {badge?.logged ? <span className="wmeta">{t("ledger.chip.logged")}</span> : null}
            {badge?.not_logged ? <span className="wmeta">{t("ledger.chip.notLogged")}</span> : null}
            {badge && badge.tried > 0 ? <span className="wmeta">{t("ledger.chip.tried", { n: badge.tried })}</span> : null}
            {s.note ? (
              <Tooltip content={s.note}><span className="wmeta wmeta-icon" aria-label={s.note}>
                <Icon name="file" size={12} />
              </span></Tooltip>
            ) : null}
            {childCount > 0 ? <span className="wmeta">{t("sidebar.children", { n: childCount })}</span> : null}
            {counts ? <span className="wteam">{counts}</span> : null}
          </span>
        ) : null}
      </span>
      {cacheTimer && <span className="cache-timer-slot">{s.state === "waiting_input" && <CacheTimer key={s.id} session={s} />}</span>}
    </button>
    </Tooltip>
  );
}

export const SessionCard = memo(SessionCardImpl);

/**
 * A row of the sidebar's list. `lead` is the lead whose team (S-TEAM-14) the row is in: one of its workers (`worker`), or a
 * session nested under one of them, which goes wherever that worker goes. Neither is set for any other row.
 */
export type CardRow = { session: Session; child: boolean; depth: number; lead?: string; worker?: true };

/**
 * The list as the sidebar draws it: each session followed by its children (and theirs) that are in the list, the
 * children flagged to be indented. A worker is a child of its lead when that is in the list too, in the same project, and
 * the worker has no listed parent of its own. A session whose parent is not in the list (deleted, hidden, finished) is top level.
 */
export function cardTree(list: Session[]): CardRow[] {
  const byId = new Map(list.map(s => [s.id, s]));
  /** Where a session hangs: its `parent_id`, else its lead. */
  const up = (s: Session): { id: string; viaLead: boolean } | null => {
    if (s.parent_id && byId.has(s.parent_id)) return { id: s.parent_id, viaLead: false };
    const lead = s.team?.role === "worker" ? byId.get(s.team.lead_id) : undefined;
    return lead && lead.project_id === s.project_id ? { id: lead.id, viaLead: true } : null;
  };
  const kids = new Map<string, { session: Session; viaLead: boolean }[]>();
  const tops: Session[] = [];
  for (const s of list) {
    const at = up(s);
    if (at) kids.set(at.id, [...(kids.get(at.id) ?? []), { session: s, viaLead: at.viaLead }]);
    else tops.push(s);
  }
  const out: CardRow[] = [];
  const seen = new Set<string>();
  const walk = (s: Session, depth: number, lead?: string, worker?: true) => {
    if (seen.has(s.id)) return;
    seen.add(s.id);
    out.push({ session: s, child: depth > 0, depth, ...(lead ? { lead } : {}), ...(worker ? { worker } : {}) });
    for (const c of kids.get(s.id) ?? []) {
      const joins = c.viaLead && lead === undefined; // a lead's own worker starts its team; whatever hangs under one stays in it
      walk(c.session, depth + 1, joins ? s.id : lead, joins ? true : undefined);
    }
  };
  for (const s of tops) walk(s, 0);
  for (const s of list) walk(s, 0); // only a parent cycle leaves anything here: show it rather than lose it
  return out;
}
