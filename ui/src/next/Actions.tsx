import { accountCommands } from "./accounts/Accounts";
import { useEffect, useState } from "react";
import { switchInternalUi } from "../app/reload";
import type { Session } from "../bindings/Session";
import type { TabRef } from "../bindings/TabRef";
import { quickCommandInScope, runQuickCommand } from "../features/quick/palette";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useCommands } from "../state/commands";
import { useSessions } from "../state/sessions";
import { useSettings } from "../state/settings";
import { useTabs, type Workspace } from "../state/tabs";
import { useUi } from "../state/ui";
import { flash } from "../ui/flash";
import { composing, useHotkey } from "../ui/hotkeys";
import { Menu } from "../ui/Menu";
import { displayCombo } from "../features/settings/panes/shortcuts/actions";
import { Modal } from "../ui/Modal";
import { Palette } from "./Palette";
import { binding, defaultCombo, type Action } from "./shortcuts";

function Shortcut({ action, palette }: { action: Action; palette: boolean }) {
  const { id, slot } = action;
  useHotkey(defaultCombo(id, slot), event => {
    if (event.repeat) return;
    if (palette) useUi.getState().setPaletteMode(id === "go-to-file" ? "files" : "all");
    else action.run();
  }, {
    actionId: slot === undefined ? id : undefined,
    allowInInput: id !== "rename",
    allowWithOverlay: palette && (id === "palette" || id === "go-to-file"),
    outsideTerminal: id === "tab-recent" || id === "close-file-tab",
  });
  return null;
}

function currentSession() {
  const id = useUi.getState().currentSessionId;
  return id ? useSessions.getState().byId[id] : undefined;
}

const tabMenu = ["rename", "pin-tab", "split-right", "split-down", "move-pane", "move-tab-left", "move-tab-right", "close-tab", "reopen-tab"];

export function Actions({ items, active, workspace, anchor, closeMenu }: {
  items: Action[]; active?: TabRef; workspace?: Workspace; anchor?: HTMLButtonElement; closeMenu: () => void;
}) {
  const t = useT();
  const api = useApi();
  const open = useUi(s => s.paletteOpen);
  const current = useUi(s => s.currentSessionId);
  const sessions = useSessions(s => s.byId);
  const session = current ? sessions[current] : undefined;
  const commands = useCommands(s => current ? s.bySession[current] : undefined);
  const bindings = useSettings(s => s.settings?.shortcuts.bindings);
  const quick = useSettings(s => s.settings?.quick_commands.items);
  const [rename, setRename] = useState<Session>();
  useEffect(() => { setRename(undefined); }, [current, active?.id]);
  const [loading, setLoading] = useState(false);
  const closed = useTabs(s => s.closed);
  const last = closed.filter(entry => (!workspace || entry.key === workspace.key) && sessions[entry.tab.session_id]).at(-1);
  const tabs = workspace?.tabs ?? [];
  const recent = workspace?.recent.flatMap(id => tabs.filter(tab => tab.id === id)) ?? [];
  const unavailable = t("next.actions.disabled");
  const close = items.find(item => item.id === "close-tab")!;
  async function reload() {
    setLoading(true);
    try {
      const result = await api.keybindingsReload();
      flash(t(result.invalid.length ? "settings.k.file.issues" : "settings.k.file.success",
        { applied: result.applied, count: result.invalid.length }), { kind: result.invalid.length ? "warning" : "info" });
    } catch (error) { flash(describeError(error), { kind: "error" }); }
    finally { setLoading(false); }
  }

  const actions: Action[] = [
    ...items,
    ...accountCommands(),
    { id: "go-to-file", label: t("next.actions.files"), icon: "file", run: () => useUi.getState().setPaletteOpen(true, "files") },
    { id: "view", label: t("create.mode") + " · " + t(session?.mode === "terminal" ? "create.modeMessages" : "create.modeTerminal"),
      reason: t("next.frame.unavailable"), run: () => {} },
    { id: "rename", label: t("next.actions.rename"), reason: active?.kind === "session" && active.session_id === session?.id ? undefined : unavailable,
      run: () => setRename(session) },
    { id: "close-file-tab", label: t("settings.shortcut.close-file-tab"), reason: active?.kind === "file" || active?.kind === "diff" ? close.reason : unavailable, run: close.run },
    { id: "reopen-tab", label: t("settings.shortcut.reopen-tab"), reason: !last || last.tab.kind === "terminal" ? unavailable : undefined,
      run: () => {
        for (let tab = useTabs.getState().reopen(); tab; tab = useTabs.getState().reopen()) {
          if (sessions[tab.session_id]) return useUi.getState().openTab(tab);
        }
      } },
    { id: "reload", label: t("settings.k.file.reload") + " · " + t("grid.shortcuts"), icon: "keyboard",
      reason: loading ? t("next.frame.loading") : undefined, run: reload },
  ];
  if (import.meta.env.VITE_INTERNAL_BUILD === "1") {
    actions.push({ id: "internal-current", label: t("internal.current"), run: () => switchInternalUi("current") });
  }
  for (const direction of [1, -1]) {
    const slot = direction === 1 ? 0 : 1;
    const index = tabs.findIndex(tab => tab.id === active?.id);
    const to = index + direction;
    actions.push({ id: direction === 1 ? "move-tab-right" : "move-tab-left",
      label: t(direction === 1 ? "settings.shortcut.move-tab-right" : "settings.shortcut.move-tab-left"),
      reason: active && tabs[to] ? undefined : unavailable, run: () => active && useTabs.getState().move(active.id, to) });
    for (const id of ["tab-cycle", "tab-recent"] as const) {
      const list = id === "tab-cycle" ? tabs : recent.concat(tabs.filter(tab => !recent.includes(tab)));
      const at = list.findIndex(tab => tab.id === active?.id);
      const tab = list[(at + direction + list.length) % list.length];
      actions.push({ id, slot, label: t("settings.shortcut." + id) + (slot ? " ←" : " →"),
        reason: list.length > 1 ? undefined : unavailable, run: () => tab && useUi.getState().openTab(tab) });
    }
  }
  tabs.slice(0, 9).forEach((tab, slot) => actions.push({ id: "tab-number", slot,
    label: t("palette.openTab") + " " + (slot + 1), detail: tab.target ?? sessions[tab.session_id]?.title,
    run: () => useUi.getState().openTab(tab) }));
  for (const id of ["create", "changes", "new-terminal", "new-tab", "open-database", "new-claude-session", "new-codex-session"] as const)
    actions.push({ id, label: t("settings.shortcut." + id), reason: t("next.frame.unavailable"), run: () => {} });
  for (const command of quick ?? []) {
    if (!quickCommandInScope(command, session)) continue;
    const terminal = command.action === "terminal_command";
    actions.push({ id: "quick-" + command.id, label: command.label, icon: terminal ? "terminal" : "chat",
      reason: terminal ? t("next.frame.unavailable") : !session ? t("settings.q.noProject") : undefined,
      run: () => runQuickCommand(command.id, currentSession) });
  }
  for (const command of commands ?? []) actions.push({ id: "slash-" + command.name, label: "/" + command.name,
    detail: command.description, reason: t("next.frame.unavailable"), run: () => {} });

  return <>
    {actions.filter(action => !action.reason && (defaultCombo(action.id, action.slot) || bindings?.[action.id]?.length)).map(action => <Shortcut key={action.id + ":" + action.slot} action={action} palette={open} />)}
    {anchor && <Menu label={t("titlebar.commands")} className="tab-commands" anchor={anchor} onClose={closeMenu} returnFocusOnTab
      items={tabMenu.map(id => {
        const action = actions.find(item => item.id === id)!;
        return { kind: "item", id, label: action.label, icon: action.icon, disabled: !!action.reason,
          kbd: binding(id, bindings ?? {}).keys.map(displayCombo).join(" / "), onSelect: action.run };
      })} />}
    {open && <Palette actions={actions} />}
    {rename && rename.id === current && <Rename session={rename} close={() => setRename(undefined)} />}
  </>;
}

function Rename({ session, close }: { session: Session; close: () => void }) {
  const api = useApi();
  const t = useT();
  const [value, setValue] = useState(session.title);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const title = value.trim();
  async function save() {
    if (!title || busy) return;
    setBusy(true);
    try {
      useSessions.getState().upsert(await api.sessionUpdate(session.id, { title }));
      close();
    } catch (failure) { setError(describeError(failure).title); setBusy(false); }
  }
  return <Modal variant="palette" title={t("next.actions.rename")} onClose={close} closeDisabled={busy}>
    <form className="rename-session" onSubmit={event => { event.preventDefault(); void save(); }}>
      <label>{t("next.actions.rename")}
        <input value={value} disabled={busy} onChange={event => setValue(event.target.value)}
          onFocus={event => event.target.select()} onKeyDown={event => { if (event.key === "Enter" && composing(event)) event.preventDefault(); }} />
      </label>
      {error && <p role="alert">{error}</p>}
      <div><button type="button" disabled={busy} onClick={close}>{t("common.cancel")}</button>
        <button type="submit" disabled={busy || !title} aria-busy={busy}>{t("common.save")}</button></div>
    </form>
  </Modal>;
}
