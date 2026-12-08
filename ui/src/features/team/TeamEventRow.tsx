import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { StateGlyph } from "../../ui/StateGlyph";
import { TEAM_TOOL, type TeamBlock } from "../chat/group";

const HANDLE = /^w([1-9]\d*)$/;
const text = (value: unknown) => typeof value === "string" ? value : "";
const firstLine = (value: string) => value.split(/\r?\n/).find(line => line.trim()) ?? "";

/**
 * The worker a lead knows as `wN`: the core names it `<lead's creature>-wN` (team/launch.rs `worker_name`); a worker the user
 * renamed is found by its place among the lead's workers by start time, which is how the core numbers them.
 */
function workerOf(byId: Record<string, Session>, leadId: string, handle: string): Session | undefined {
  const n = HANDLE.exec(handle)?.[1];
  const lead = byId[leadId];
  if (!n || !lead) return undefined;
  const workers = Object.values(byId).filter(s => s.team?.role === "worker" && s.team.lead_id === leadId);
  return workers.find(s => s.title === `${lead.creature}-w${n}`)
    ?? workers.sort((a, b) => a.created_at.localeCompare(b.created_at))[Number(n) - 1];
}

/** The words of one team call ("Chờ Worker 1"), for its line here and for the running-step line (M28-T03). */
export function teamCallText(t: ReturnType<typeof useT>, toolName: string, input: unknown, output = ""): string {
  const fields = input !== null && typeof input === "object" ? input as Record<string, unknown> : {};
  const tool = toolName.slice(TEAM_TOOL.length);
  const handle = text(fields.worker) || (/"worker"\s*:\s*"(w\d+)"/.exec(output)?.[1] ?? "");
  const n = HANDLE.exec(handle)?.[1];
  const name = n ? t("team.worker", { n: Number(n) }) : "";
  const title = text(fields.title);
  return tool === "team_create_worker" ? name ? t("team.call.create", { worker: name, title }) : t("team.call.createNew", { title })
    : tool === "team_send" ? t("team.call.send", { worker: name || handle, text: firstLine(text(fields.text)) })
    : tool === "team_wait" ? name ? t("team.call.wait", { worker: name }) : t("team.call.waitAny")
    : tool === "team_status" ? t("team.call.status")
    : tool === "team_stop" ? t("team.call.stop", { worker: name || handle })
    : tool;
}

/**
 * One call of a lead to its team, as one line instead of its JSON (S-TEAM-3): "Tạo Worker 2: <title>", "Nhắn Worker 1: <first
 * line>", "Chờ Worker 1", "Dừng Worker 3", with **Mở** to open the worker it names. A call still running shows the working
 * mark, a failed one the failure mark with the reason as its tooltip.
 */
export function TeamEventRow({ sessionId, block }: { sessionId: string; block: TeamBlock }) {
  const t = useT();
  const start = block.item.event.type === "tool_started" ? block.item.event : null;
  const end = block.end?.event.type === "tool_finished" ? block.end.event : null;
  const input = start?.input !== null && typeof start?.input === "object" ? start.input as Record<string, unknown> : {};
  const tool = start?.name.slice(TEAM_TOOL.length) ?? "";
  // A new worker's handle is in the call's answer: {"worker":"w2","status":"started"}.
  const handle = text(input.worker) || (/"worker"\s*:\s*"(w\d+)"/.exec(end?.output_preview ?? "")?.[1] ?? "");
  const worker = useSessions(s => workerOf(s.byId, sessionId, handle));
  const n = HANDLE.exec(handle)?.[1];
  const name = n ? t("team.worker", { n: Number(n) }) : "";
  const line = teamCallText(t, start?.name ?? "", input, end?.output_preview);
  const agent = text(input.agent);
  const meta = tool === "team_create_worker" && (agent === "claude" || agent === "codex")
    ? `${t(`agent.${agent}`)} · ${t(input.edit === true ? "team.call.edit" : "team.call.readOnly")}` : null;
  const failed = end?.ok === false;
  return <div className="team-call" data-tool={tool}>
    {end === null ? <StateGlyph visual="work" label={t("state.working")} />
      : failed ? <span title={end.output_preview || undefined}><StateGlyph visual="fail" label={t("team.status.failed")} /></span>
      : <Icon name="users" size={14} />}
    <span className="team-call-text" title={line}>{line}</span>
    {meta ? <span className="team-call-meta">{meta}</span> : null}
    {worker && name ? <button type="button" className="btn btn-ghost btn-xs" aria-label={t("team.call.openWorker", { worker: name })}
      onClick={() => useUi.getState().openSession(worker.id)}>{t("team.call.open")}</button> : null}
  </div>;
}
