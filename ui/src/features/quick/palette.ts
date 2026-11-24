import type { CreateSessionInput } from "../../bindings/CreateSessionInput";
import type { QuickCommand } from "../../bindings/QuickCommand";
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

export const quickCommandSource: PaletteSource = (query, data, translate) => {
  const current = () => data.sessions.find(session => session.id === useUi.getState().currentSessionId);
  const inScope = (command: QuickCommand) => command.scope.type === "global" || command.scope.project_id === current()?.project_id;
  const run = (id: string) => {
    // Re-read on activation: settings and the focused session may have changed since the results were built.
    const command = useSettings.getState().settings?.quick_commands.items.find(item => item.id === id);
    if (!command || !inScope(command)) return;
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
  };
  const needle = fold(query.trim());
  return [{ id: "quick-commands", label: translate("settings.q.run"), items: (useSettings.getState().settings?.quick_commands.items ?? [])
    .filter(command => inScope(command) && [command.label, command.action === "terminal_command" ? command.command : command.prompt, translate("settings.q.run")].some(value => fold(value).includes(needle)))
    .map(command => ({ id: `quick-command-${command.id}`, title: command.label, sub: command.action === "terminal_command" ? command.command : command.prompt, badge: translate("settings.q.run"), icon: command.action === "terminal_command" ? "terminal" : "chat", run: () => run(command.id) })),
  }];
};
