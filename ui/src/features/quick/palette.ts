import type { QuickCommand } from "../../bindings/QuickCommand";
import { t } from "../../i18n";
import { currentApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import type { PaletteSource } from "../palette/search";

const fold = (value: string) => value.normalize("NFD").replace(/\p{M}/gu, "").replace(/đ/gi, "d").toLowerCase();

export const quickCommandSource: PaletteSource = (query, data, translate) => {
  const current = () => data.sessions.find(session => session.id === useUi.getState().currentSessionId);
  // only terminal commands run from the palette until an agent prompt can start a session (see the pane)
  const inScope = (command: QuickCommand) => command.action === "terminal_command" && (command.scope.type === "global" || command.scope.project_id === current()?.project_id);
  const run = (id: string) => {
    // Re-read on activation: settings and the focused session may have changed since the results were built.
    const command = useSettings.getState().settings?.quick_commands.items.find(item => item.id === id);
    if (!command || !inScope(command)) return;
    const session = current(), ui = useUi.getState();
    if (!session || session.mode !== "terminal" || ui.view !== "chat" || ui.viewer) {
      flash(t("settings.q.noTerminal"));
      return;
    }
    void currentApi().ptyWrite(session.id, command.command + (command.append_enter ? "\r" : "")).catch(e => flash(errorText(e), { kind: "error" }));
  };
  const needle = fold(query.trim());
  return [{ id: "quick-commands", label: translate("settings.q.run"), items: (useSettings.getState().settings?.quick_commands.items ?? [])
    .filter(command => inScope(command) && [command.label, command.action === "terminal_command" ? command.command : command.prompt, translate("settings.q.run")].some(value => fold(value).includes(needle)))
    .map(command => ({ id: `quick-command-${command.id}`, title: command.label, sub: command.action === "terminal_command" ? command.command : command.prompt, badge: translate("settings.q.run"), icon: command.action === "terminal_command" ? "terminal" : "chat", run: () => run(command.id) })),
  }];
};
