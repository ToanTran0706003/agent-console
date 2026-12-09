import { memo, useMemo, useState, type ComponentProps, type CSSProperties } from "react";
import { create } from "zustand";
import type { Session } from "../../bindings/Session";
import { useT, type UiLanguage } from "../../i18n";
import { resetters } from "../../state/registry";
import { useUi } from "../../state/ui";
import { composing } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { StateGlyph } from "../../ui/StateGlyph";
import { SessionCard, cardTime, type CardRollup } from "./SessionCard";
import { stateKey, statusVisual } from "./status";
import { ROLLUP, type SidebarEntry } from "./worktreeGroups";
import "./cards.css";

type WorktreeEntry = Extract<SidebarEntry, { kind: "worktree" }>;
type Agent = Session["agent"];

/** The worktrees whose agent rows are open: window memory, reset on reload (reference: worktree-card-agents-expansion-state.ts:23-25). */
export const useAgentLists = create<{ open: ReadonlySet<string> }>(() => ({ open: new Set() }));
resetters.push(() => useAgentLists.setState({ open: new Set() }));

/** Open or close a worktree card's agent rows, from the pill or from outside the card (reference: the same file, :71-80). */
export function setAgentList(worktreeId: string, open: boolean) {
  useAgentLists.setState(({ open: was }) => {
    const next = new Set(was);
    if (open) next.add(worktreeId);
    else next.delete(worktreeId);
    return { open: next };
  });
}

const AGENT_NAME = { claude: "agent.claude", codex: "agent.codex", blank: "agent.blank" } as const;
const agentIcon = (agent: Agent) => agent === "blank" ? "terminal" : agent;

/** A state group's icons: one per agent kind, the most used first, at most 3 (reference: worktree-card-agent-summary.ts:264-289). */
function iconAgents(members: Session[]): Agent[] {
  const counts = new Map<Agent, number>();
  for (const s of members) counts.set(s.agent, (counts.get(s.agent) ?? 0) + 1);
  return [...counts.keys()].sort((a, b) => counts.get(b)! - counts.get(a)!).slice(0, 3);
}

function AgentIcon({ agent }: { agent: Agent }) {
  return <span className="wtc-icon" data-agent={agent}><Icon name={agentIcon(agent)} size={12} /></span>;
}

/** One agent of the card (reference: worktree-card-compact-agent-row.tsx:193-345): its mark, kind, title, " - " state, time. */
function AgentRow(props: { session: Session; open: boolean; language: UiLanguage; onOpen(id: string): void; onContextMenu(id: string, x: number, y: number): void }) {
  const { session: s, open, onOpen, onContextMenu } = props;
  const t = useT();
  const state = t(stateKey(s.state));
  const time = cardTime(s.updated_at, props.language);
  return (
    <button
      type="button"
      className={`wtc-row${s.unread ? " unread" : ""}${open ? " on" : ""}`}
      data-agent-id={s.id}
      aria-label={`${s.unread ? `${t("sidebar.unread")} ` : ""}${s.title} · ${t(AGENT_NAME[s.agent])} · ${state}`}
      aria-current={open ? "true" : undefined}
      onClick={e => {
        e.stopPropagation();
        onOpen(s.id);
      }}
      onContextMenu={e => {
        e.preventDefault();
        e.stopPropagation();
        onContextMenu(s.id, e.clientX, e.clientY);
      }}
      onKeyDown={e => {
        if (composing(e) || (e.key !== "ContextMenu" && !(e.shiftKey && e.key === "F10"))) return;
        e.preventDefault();
        const box = e.currentTarget.getBoundingClientRect();
        onContextMenu(s.id, box.left + 24, box.bottom);
      }}
    >
      <StateGlyph visual={statusVisual(s)} />
      <AgentIcon agent={s.agent} />
      <span className="wtc-line"><span className="wtc-lead">{s.title}</span><span className="wtc-trail"> - {state}</span></span>
      {time && <time className="wtc-time" dateTime={s.updated_at}>{time}</time>}
    </button>
  );
}

/**
 * A worktree that two or more sessions share (M27-T06b, S-SB-6): its first session's card with the rolled-up state, then
 * the reference's classic agents pill (activity/worktree-card-compact-agents.tsx:86-239) and, open, a row per agent.
 * The card is a button, so the pill and the rows sit beside it in the tree, never inside it.
 */
function WorktreeCardImpl({ entry, onOpenAgent, ...card }: Omit<ComponentProps<typeof SessionCard>, "session" | "rollup"> & {
  entry: WorktreeEntry;
  onOpenAgent(id: string): void;
}) {
  const t = useT();
  const { sessions, mark } = entry;
  const head = sessions[0]!;
  const language = useUi(u => u.language);
  const current = useUi(u => u.view === "chat" && sessions.some(s => s.id === u.currentSessionId) ? u.currentSessionId : null);
  const open = useAgentLists(s => s.open.has(entry.worktreeId));
  // the rows stay drawn once opened, so closing can animate (reference: worktree-card-compact-agents.tsx:51-56)
  const [drawn, setDrawn] = useState(open);
  if (open && !drawn) setDrawn(true);
  const rollup = useMemo<CardRollup>(() => ({
    mark,
    state: (sessions.find(s => statusVisual(s) === mark) ?? head).state,
    unread: sessions.some(s => s.unread),
    updatedAt: sessions.reduce((last, s) => Date.parse(s.updated_at) > Date.parse(last) ? s.updated_at : last, head.updated_at),
    ids: sessions.map(s => s.id),
  }), [sessions, mark, head]);
  const groups = ROLLUP.flatMap(visual => {
    const members = sessions.filter(s => statusVisual(s) === visual);
    return members.length ? [{ visual, members, icons: iconAgents(members) }] : [];
  });
  const shown = groups.slice(0, 3);
  const more = groups.slice(3).reduce((n, group) => n + group.members.length, 0);
  const subject = t("wtcard27.count", { count: sessions.length });
  const agents = sessions.map(s => `${t(AGENT_NAME[s.agent])} · ${t(stateKey(s.state))}`).join("; ");

  return (
    <div className="wtc" data-worktree-id={entry.worktreeId} style={{ "--thread-depth": card.depth ?? (card.child ? 1 : 0) } as CSSProperties}>
      <SessionCard {...card} session={head} rollup={rollup} />
      <div className="wtc-agents" role="group" aria-label={t("wtcard27.agents")}>
        <button
          type="button"
          className={`wtc-pill${open ? " open" : ""}`}
          aria-expanded={open}
          aria-label={open ? t("wtcard27.collapse", { subject }) : t("wtcard27.expand", { subject, agents })}
          onClick={e => {
            e.stopPropagation();
            setAgentList(entry.worktreeId, !open);
          }}
          onKeyDown={e => {
            if (!composing(e) && (e.key === "Enter" || e.key === " ")) e.stopPropagation();
          }}
        >
          {open ? <span className="wtc-subject">{subject}</span> : <>
            <span className="wtc-groups" aria-hidden="true">
              {shown.map(group => (
                <span key={group.visual} className="wtc-group">
                  <StateGlyph visual={group.visual} />
                  <span className="wtc-icons">{group.icons.map(agent => <AgentIcon key={agent} agent={agent} />)}</span>
                  {group.members.length > group.icons.length && <span className="wtc-more">+{group.members.length - group.icons.length}</span>}
                </span>
              ))}
            </span>
            {more > 0 && <span className="wtc-more" aria-hidden="true">+{more}</span>}
          </>}
          <Icon name="chevd" size={12} />
        </button>
        <div className={`wtc-grid${open ? " open" : ""}`} aria-hidden={!open} inert={!open}>
          <div className="wtc-clip">
            {drawn && <div className="wtc-rows">
              {sessions.map(s => <AgentRow key={s.id} session={s} open={s.id === current} language={language}
                onOpen={onOpenAgent} onContextMenu={card.onContextMenu} />)}
            </div>}
          </div>
        </div>
      </div>
    </div>
  );
}

export const WorktreeCard = memo(WorktreeCardImpl);
