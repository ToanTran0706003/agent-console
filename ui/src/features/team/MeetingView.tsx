import { useEffect, useMemo, useRef, useState } from "react";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useSessions } from "../../state/sessions";
import { useTranscript } from "../../state/transcript";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { useHotkey } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { ChatView } from "../chat/ChatView";
import { groupTranscript } from "../chat/group";
import { TaskCard } from "../chat/TaskCard";
import { dismissDetailsOnEscape } from "../details/DetailsPane";
import { usePeeks } from "../grid/SplitView";
import { buildMembers, type Member } from "./members";
import { TeamStrip } from "./TeamStrip";
import "./team.css";

const EMPTY_ITEMS: import("../../bindings/TranscriptItem").TranscriptItem[] = [];

function BackShortcut({ onBack }: { onBack(): void }) {
  useHotkey("escape", e => {
    if (dismissDetailsOnEscape(e)) return;
    if (useUi.getState().selectedSessions.size) return;
    onBack();
  }, { priority: true });
  return null;
}

export function MeetingView({ leadId }: { leadId: string }) {
  const t = useT();
  const api = useApi();
  const sessions = useSessions(s => s.byId);
  const currentId = useUi(s => s.currentSessionId);
  const language = useUi(s => s.language);
  const items = useTranscript(s => s.bySession[leadId]) ?? EMPTY_ITEMS;
  const lead = sessions[leadId];
  const [subagent, setSubagent] = useState<{ key: string; from: string | null } | null>(null);
  const hydratedLead = useRef<string | null>(null);
  useEffect(() => {
    // A tile pick records its target lead, so the switch to that lead preserves the new selection.
    setSubagent(selected => selected?.from === currentId ? selected : null);
  }, [currentId]);
  const [chips, setChips] = useState(() => window.matchMedia("(max-height: 799px)").matches);
  useEffect(() => {
    const media = window.matchMedia("(max-height: 799px)");
    const update = () => setChips(media.matches);
    update();
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, []);
  // Direct worker opens need the lead's tasks too; live additions use App's existing transcript subscription.
  useEffect(() => {
    if (currentId !== leadId && hydratedLead.current !== leadId) {
      hydratedLead.current = leadId;
      // sessionOpen marks the lead read; that is acceptable because its tile is on screen.
      void useTranscript.getState().fetch(api, leadId).catch(e => flash(errorText(e)));
    }
  }, [api, leadId, currentId]);
  const members = useMemo(() => lead ? buildMembers(lead, Object.values(sessions), items) : [], [lead, sessions, items, language]);
  const tasks = useMemo(() => groupTranscript(items).filter(b => b.kind === "task"), [items]);
  const selected = (subagent?.from === currentId ? members.find(m => m.key === subagent.key) : undefined)
    ?? members.find(m => m.sessionId === currentId) ?? members[0];
  const strip = members.filter(m => m !== selected);
  const peeks = usePeeks(members.flatMap(m => m.sessionId ? [m.sessionId] : []));
  const pick = (member: Member) => {
    if (member.sessionId) {
      setSubagent(null);
      useUi.getState().openSession(member.sessionId);
    } else {
      useUi.getState().openSession(leadId);
      setSubagent({ key: member.key, from: leadId });
    }
  };
  const back = () => { setSubagent(null); useUi.getState().openSession(leadId); };
  const nth = (i: number) => { if (strip[i]) pick(strip[i]); };
  useHotkey("1", () => nth(0));
  useHotkey("2", () => nth(1));
  useHotkey("3", () => nth(2));
  useHotkey("4", () => nth(3));
  useHotkey("5", () => nth(4));
  useHotkey("6", () => nth(5));
  useHotkey("7", () => nth(6));
  useHotkey("8", () => nth(7));
  useHotkey("9", () => nth(8));
  const task = selected?.taskId ? tasks.find(b => b.id === selected.taskId) : undefined;
  return <section className="meeting-view" aria-label={t("team.meeting")}>
    <div className="team-stage">
      {selected?.kind !== "lead" ? <div className="team-stage-back"><button type="button" className="btn btn-ghost btn-sm" onClick={back}>
        <Icon name="chevl" size={14} />{t("team.back")}
      </button></div> : null}
      {task ? <><div className="team-task"><TaskCard key={task.id} block={task} expanded /></div>
        <p className="subnote"><Icon name="info" size={14} />{t("team.subnote")}</p></>
        : <ChatView sessionId={selected?.sessionId ?? leadId} />}
      {selected && selected.kind !== "lead" ? <BackShortcut key={selected.key} onBack={back} /> : null}
    </div>
    <TeamStrip members={strip} chips={chips} sessions={sessions} tasks={tasks} peeks={peeks}
      taskTimes={Object.fromEntries(items.map(item => [item.seq, item.at]))} onSelect={pick} />
  </section>;
}
