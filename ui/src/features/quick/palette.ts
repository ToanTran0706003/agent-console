import type { CreateSessionInput } from "../../bindings/CreateSessionInput";
import type { QuickCommand } from "../../bindings/QuickCommand";
import type { Session } from "../../bindings/Session";
import { t } from "../../i18n";
import { currentApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import type { PaletteSource } from "../palette/search";

const fold = (value: string) => value.normalize("NFD").replace(/\p{M}/gu, "").replace(/đ/gi, "d").toLowerCase();

/**
 * An agent prompt starts a chat session of its agent in `projectId` (Codex, any other agent is Claude), shows it, then sends
 * the prompt. The core takes that send while the session is still starting: a user message moves `starting` to `working`
 * (`sessions/state.rs`), Claude keeps it in its stdin until it is up and Codex waits for its thread (`agents/codex.rs`).
 * The open asks for the transcript before the send, so its answer can come after `transcript-appended` has brought the prompt:
 * the transcript store keeps what is newer than the snapshot (`load`), and the prompt stays on screen.
 */
async function launch(command: QuickCommand, projectId: string): Promise<void> {
  const agent = command.agent === "codex" ? "codex" : "claude";
  // the palette has closed and the core makes the worktree and starts the agent before it answers: say so now
  flash(t("settings.q.starting", { agent: t(`agent.${agent}`) }));
  const api = currentApi();
  // the optional keys are left out, not sent as null (as the Create dialog does)
  const session = await api.sessionCreate({ project_id: projectId, agent, mode: "chat" } as CreateSessionInput);
  useSessions.getState().upsert(session);
  useUi.getState().openSession(session.id);
  await api.sessionSend(session.id, command.prompt, [], false);
}

/** What running a command needs of the open session (the palette passes its own, smaller session rows). */
type OpenSession = Pick<Session, "id" | "project_id" | "mode">;

/** A saved command applies where the user is: a global one always, a project's one while a session of that project is open. */
export const quickCommandInScope = (command: QuickCommand, session: OpenSession | undefined) =>
  command.scope.type === "global" || command.scope.project_id === session?.project_id;

/**
 * Runs the saved command `id` for the session `current()` returns, read again now: settings and the open session may have
 * changed since a list showing it was built. An agent prompt starts a chat session in that session's project; a terminal
 * command is written to that session's terminal, which must be the one on screen. The palette and the title bar's commands
 * menu (M22-T01m) both run commands through here.
 */
export function runQuickCommand(id: string, current: () => OpenSession | undefined): void {
  const command = useSettings.getState().settings?.quick_commands.items.find(item => item.id === id);
  if (!command || !quickCommandInScope(command, current())) return;
  const session = current();
  if (command.action === "agent_prompt") {
    if (!session) {
      flash(t("settings.q.noProject"));
      return;
    }
    launch(command, session.project_id).catch(e => flash(describeError(e), { kind: "error" }));
    return;
  }
  const ui = useUi.getState();
  if (!session || session.mode !== "terminal" || ui.view !== "chat" || ui.viewer) {
    flash(t("settings.q.noTerminal"));
    return;
  }
  void currentApi().ptyWrite(session.id, command.command + (command.append_enter ? "\r" : "")).catch(e => flash(describeError(e), { kind: "error" }));
}

export const quickCommandSource: PaletteSource = (query, data, translate) => {
  const current = () => data.sessions.find(session => session.id === useUi.getState().currentSessionId);
  const needle = fold(query.trim());
  return [{ id: "quick-commands", label: translate("settings.q.run"), items: (useSettings.getState().settings?.quick_commands.items ?? [])
    .filter(command => quickCommandInScope(command, current()) && [command.label, command.action === "terminal_command" ? command.command : command.prompt, translate("settings.q.run")].some(value => fold(value).includes(needle)))
    .map(command => ({ id: `quick-command-${command.id}`, title: command.label, sub: command.action === "terminal_command" ? command.command : command.prompt, badge: translate("settings.q.run"), icon: command.action === "terminal_command" ? "terminal" : "chat", run: () => runQuickCommand(command.id, current) })),
  }];
};
