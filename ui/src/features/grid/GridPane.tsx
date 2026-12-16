import { Delivery, DeliveryListError, useDeliveries } from "../../next/Delivery";
import { useRef, useState, type KeyboardEvent, type Ref } from "react";
import type { PermissionDecision } from "../../bindings/PermissionDecision";
import type { Session } from "../../bindings/Session";
import type { SessionPeek } from "../../bindings/SessionPeek";
import { formatDateTime, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { StateGlyph } from "../../ui/StateGlyph";
import { agentError, COMMAND_TOOLS } from "../chat/group";
import { TurnReceipt } from "../chat/TurnReceipt";
import { signInAgainFor } from "../../state/accounts";
import { useProjects } from "../../state/projects";
import { useHosts } from "../../state/hosts";
import { stateKey, statusVisual, teamLine, type TeamCounts } from "../sidebar/status";
import { composing } from "../../ui/hotkeys";
import "../sidebar/cards.css";
import "./grid.css";

/** The agent's last words for a three-line preview: the marks of markdown (code fences, backticks, bold) are noise at this size. */
const LIVE: ReadonlySet<Session["state"]> = new Set(["starting", "working", "needs_permission", "waiting_input"]);

const plain = (markdown: string) => markdown.replace(/```[\w-]*/g, "").replace(/`|\*\*/g, "");

/**
 * One session of the split view (S-SV-3), small enough to read at a glance: its title and state; one block for what it
 * needs (the permission it waits for, else its error, else its last words); Allow and Deny when something is asked; and a
 * reply line. The keys that move between panes and answer them are `SplitView`'s.
 */
export function GridPane(props: {
  session: Session;
  peek: SessionPeek | undefined;
  /** A team lead's counts (`teamCounts`), the same line its sidebar card has. */
  team?: TeamCounts;
  hosted?: boolean;
  selected: boolean;
  onSelect: () => void;
  onOpen: () => void;
  onAnswer: (decision: PermissionDecision) => void;
  inputRef: Ref<HTMLInputElement>;
}) {
  const { session: s, peek, team, selected, onSelect, onOpen, onAnswer, inputRef } = props;
  const t = useT();
  const api = useApi();
  const project = useProjects(state => state.projects.find(project => project.id === s.project_id)?.name);
  const host = useHosts(state => state.hosts.find(host => host.id === s.host_id)?.name);
  const [text, setText] = useState("");
  const sending = useRef(false);
  const pending = peek?.pending_permission ?? null;
  // a terminal session runs the agent in its PTY and a blank one has none: there is no chat to answer
  const chat = s.mode === "chat" && s.agent !== "blank";
  const terminal = s.mode === "terminal" && s.agent !== "blank" && LIVE.has(s.state);
  const deliveries = useDeliveries(s.mode === "terminal" && s.agent !== "blank" ? s.id : undefined);
  const typeable = chat || terminal;
  const blocked = terminal && (s.host_id !== "local" || !props.hosted);
  const visual = statusVisual(s);
  // asleep with nothing unread: nothing to read or answer, so the pane is its title, its state and the reply box (S-SV-1)
  const quiet = s.state === "sleeping" && !s.unread && !pending;
  const counts = team ? teamLine(t, team) : null;

  const submit = async (steer: boolean) => {
    const body = text.trim();
    if (!typeable || blocked || body === "" || sending.current) return;
    sending.current = true;
    if (chat) setText("");
    try {
      if (chat) {
        const outcome = await api.sessionSend(s.id, body, [], steer);
        if (outcome.type === "queued") flash(t("grid.queued"));
      } else {
        await api.terminalSendText(s.id, body);
        setText(now => now === text ? "" : now);
      }
    } catch (e) {
      if (chat) setText(now => (now === "" ? body : `${body} ${now}`)); // nothing went: the message comes back
      const said = describeError(e);
      flash(said, signInAgainFor(said, s.agent));
    } finally {
      sending.current = false;
    }
  };

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    // a key of an IME composition (Telex, VNI) is the IME's: its Enter confirms the word, its Esc cancels it (S-GL-10)
    if (composing(e)) return;
    if (e.key === "Escape") {
      e.currentTarget.blur(); // S-SV-4: out of the box, and the keys of the grid work again
      return;
    }
    if (e.key !== "Enter") return;
    e.preventDefault();
    void submit(e.ctrlKey || e.metaKey);
  };

  let need = null;
  if (pending) {
    // the tool's name is on the state line; a shell command reads after a `$`
    need = (
      <Tooltip content={pending.input_summary}><span className={`gp-cmd${COMMAND_TOOLS.has(pending.tool) ? " shell" : ""}`}>
        <span>{pending.input_summary}</span>
      </span></Tooltip>
    );
  } else if (peek?.last_error != null) {
    const { title, detail } = agentError(peek.last_error, t);
    need = detail === null ? <span className="gp-err">{title}</span> : (
      <Tooltip content={<span className="raw-detail" translate="no">{detail}</span>}>
        <span className="gp-err" tabIndex={0}>{title}</span>
      </Tooltip>
    );
  } else if (peek?.last_agent_text) {
    need = <span className="gp-text">{plain(peek.last_agent_text)}</span>;
  }

  return (
    <div role="group" aria-label={s.title} className={`gp${selected ? " sel" : ""}${quiet ? " quiet" : ""}`} data-session-id={s.id} data-selected={selected} onPointerDown={onSelect}>
      <div className="gp-head">
        <Tooltip content={`${s.title} · ${s.worktree?.branch ?? s.cwd}`}>
          <button type="button" className="btn btn-ghost btn-xs gp-title" onClick={onOpen}>
            <span>{s.title}</span>
          </button>
        </Tooltip>
        <span className="gp-meta"><Icon name={s.agent === "blank" ? "terminal" : s.agent} size={12} />
          {t(s.agent === "blank" ? "look12.shell" : s.agent === "claude" ? "status.provider.claude" : "status.provider.codex")} · {project ?? s.project_id}
          {s.host_id === "local" ? null : <> · {host ?? s.host_id}</>}
        </span>
        <span className={`gp-chip ${visual}`}>
          <StateGlyph visual={visual} size={12} />
          {t(stateKey(s.state))}
          {pending ? <span className="gp-tool">{pending.tool}</span> : null}
          <time dateTime={s.updated_at} title={formatDateTime(s.updated_at)}>{formatDateTime(s.updated_at).slice(-5)}</time>
        </span>
        {counts ? <span className="gp-team">{counts}</span> : null}
      </div>
      {quiet || need === null ? null : <div className={`gp-need${pending ? " perm" : ""}`}>{need}</div>}
      {s.mode === "terminal" && s.agent === "blank" && peek?.terminal_tail?.length ? <div className="gp-terminal" translate="no">
        {peek.terminal_tail.slice(-3).map((line, i) => <div key={i}>{line}</div>)}
      </div> : null}
      {/* the turn before a question: its receipt would make the tallest pane, which every pane matches, taller still (S-SV-1) */}
      {!pending && peek?.last_turn_completed ? <TurnReceipt block={{ kind: "receipt", item: peek.last_turn_completed, commands: 0, files: 0, added: 0, removed: 0 }} /> : null}
      <div className="gp-act">
        {pending ? (
          <div className="gp-btns">
            <button type="button" className="btn btn-default btn-xs gp-btn ok" onClick={() => onAnswer({ type: "allow" })}>
              {t(pending.risky ? "needs.openToAllow" : "perm.allow")}
              <kbd className="kbd" aria-hidden="true">A</kbd>
            </button>
            <button type="button" className="btn btn-outline btn-xs gp-btn no" onClick={() => onAnswer({ type: "deny", reason: null })}>
              {t("perm.deny")}
              <kbd className="kbd" aria-hidden="true">D</kbd>
            </button>
          </div>
        ) : null}
        {typeable ? <input
          ref={inputRef}
          className={`${selected ? "input input-compact" : "gp-reply-line"} gp-reply`}
          type="text"
          value={text}
          aria-disabled={blocked || undefined}
          aria-label={t("grid.replyTo", { title: s.title })}
          placeholder={t(selected ? chat ? "grid.reply" : "grid.typeTerminal" : "look12.reply")}
          onChange={e => setText(e.target.value)}
          onKeyDown={onKeyDown}
          onFocus={onSelect}
        /> : null}
        {!typeable || terminal ? (
          // no chat to answer: the same row, the same size, and the one thing to do here is open the terminal
          <button type="button" className="btn btn-outline btn-sm gp-open" onClick={onOpen}>
            <Icon name="terminal" size={14} />
            {t("m33.openTerminal")}
          </button>
        ) : null}
      </div>
      {deliveries.error && <DeliveryListError error={deliveries.error} refresh={deliveries.refresh} loading={deliveries.loading} />}
      {deliveries.rows.map(row => <Delivery key={row.item.id} row={row} blocked={!terminal || blocked} refresh={deliveries.refresh}
        stale={deliveries.loading || Boolean(deliveries.error)} />)}
      {blocked && <div className="gp-need">{t("m33.unhostedReply")}</div>}
    </div>
  );
}
