import { useEffect, useRef, useState } from "react";
import type { QuickCommand } from "../../bindings/QuickCommand";
import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { resolveCombo } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { Menu, type MenuItem } from "../../ui/Menu";
import { Tooltip } from "../../ui/Tooltip";
import { quickCommandInScope, runQuickCommand } from "../quick/palette";
import { CommandForm, newQuickCommand } from "../../next/settings/panes/quick-commands/CommandForm";
import { displayCombo } from "../../next/settings/panes/shortcuts/actions";
import { useSettingsBlock } from "../../next/settings/useSettingsBlock";
import { useSessionActions } from "./sessionActions";

/** The open session, read when a command runs (the palette reads it the same way). */
const openSession = (): Session | undefined => {
  const id = useUi.getState().currentSessionId;
  return id ? useSessions.getState().byId[id] : undefined;
};

/**
 * S-SH-1 (M22-T01m): the "…" right after the tabs' "+". Its menu runs the quick commands of the open session's scope exactly
 * as the palette runs them (S-SE-11), opens the quick-command Add form in place, offers the open session's own actions
 * (M22-T01n, `useSessionActions`), and opens the palette (Ctrl+K).
 */
export function CommandsMenu() {
  const t = useT();
  const [open, setOpen] = useState(false);
  const [adding, setAdding] = useState<QuickCommand | null>(null);
  // the palette refuses to open over another overlay, this menu included: it opens once the menu has closed
  const [afterClose, setAfterClose] = useState<(() => void) | null>(null);
  const anchor = useRef<HTMLButtonElement>(null);
  const [block, setBlock] = useSettingsBlock("quick_commands");
  useSettings(s => s.settings?.shortcuts.bindings);
  const paletteKeys = resolveCombo("Ctrl+K", "palette");
  const projects = useProjects(s => s.projects);
  const currentSessionId = useUi(s => s.currentSessionId);
  const session = useSessions(s => (currentSessionId ? s.byId[currentSessionId] : undefined));
  // M22-T01n: the open session's own actions, while the chat view shows it (where its header used to be)
  const chat = useUi(s => s.view === "chat");
  const actions = useSessionActions(chat ? session : undefined);
  useEffect(() => {
    if (open || !afterClose) return;
    setAfterClose(null);
    afterClose();
  }, [open, afterClose]);

  const name = t("titlebar.commands");
  const items: MenuItem[] = [
    ...block.items.filter(command => quickCommandInScope(command, session)).map((command): MenuItem => ({
      kind: "item", id: `command:${command.id}`, label: command.label, icon: command.action === "terminal_command" ? "terminal" : "chat",
      onSelect: () => runQuickCommand(command.id, openSession),
    })),
    { kind: "item", id: "add-command", label: t("titlebar.addCommand"), icon: "plus", onSelect: () => {
      // as Settings › Quick commands adds one with no filter: in the open session's project, else global
      const projectId = session?.project_id;
      setAdding(newQuickCommand(projectId && projects.some(p => p.id === projectId) ? { type: "project", project_id: projectId } : { type: "global" }));
    } },
    ...(actions.items.length ? [{ kind: "sep" } as const, ...actions.items] : []),
    { kind: "sep" },
    { kind: "item", id: "palette", label: t("titlebar.palette"), icon: "search",
      kbd: paletteKeys?.map(displayCombo).join(" / "),
      keyShortcuts: paletteKeys?.map(key => key.replace(/(^|\+)(?:ctrl|mod)(?=\+)/gi, "$1Control")).join(" "),
      onSelect: () => setAfterClose(() => () => useUi.getState().setPaletteOpen(true)) },
  ];

  return <>
    <Tooltip content={name} side="bottom"><button ref={anchor} type="button" className="btn btn-ghost btn-icon-sm tb-commands"
      aria-label={name} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}><Icon name="dots" /></button></Tooltip>
    {open && <Menu label={name} anchor={anchor.current ?? undefined} items={items} returnFocusOnTab onClose={() => setOpen(false)} />}
    {adding && <CommandForm initial={adding} editing={false} onClose={() => setAdding(null)}
      onSave={command => setBlock({ ...block, items: [...block.items, command] })} />}
    {actions.dialogs}
  </>;
}
