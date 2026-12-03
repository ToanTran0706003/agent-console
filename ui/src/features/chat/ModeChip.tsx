import { useRef, useState } from "react";
import type { PermissionMode } from "../../bindings/PermissionMode";
import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { Menu, type MenuItem } from "../../ui/Menu";
import { Tooltip } from "../../ui/Tooltip";
import { ChipLabel } from "../../ui/ChipLabel";

/** The modes an agent can be put in (S-PM-1): Codex has no plan mode. */
export const modesOf = (agent: Session["agent"]): PermissionMode[] => (agent === "claude" ? ["ask", "accept_edits", "plan", "bypass"] : ["ask", "accept_edits", "bypass"]);

/** What a mode lets the agent do without asking, in words, for the tooltip of the chip. */
export function modeHint(t: ReturnType<typeof useT>, mode: PermissionMode, agent: Session["agent"]): string {
  if (mode === "accept_edits") return t(agent === "codex" ? "mode.accept_edits.hint.codex" : "mode.accept_edits.hint");
  return t(`mode.${mode}.hint`);
}

/**
 * The chip in the toolbar of the message box that says how freely the agent may act without asking, and changes it
 * (S-PM-1). Bypass is red, and is two steps inside the menu: the first press turns the item into the warning, the second
 * confirms (no browser dialog). A running Claude confirms the change itself, so the chip follows `session-changed`.
 */
export function ModeChip({ session }: { session: Session }) {
  const t = useT();
  const api = useApi();
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLButtonElement>(null);
  const mode = session.permission_mode;
  const agent = t(`agent.${session.agent}`);
  const items: MenuItem[] = [
    { kind: "head", label: t("mode.label") },
    ...modesOf(session.agent).flatMap(
      (m): MenuItem[] => [...(m === "bypass" ? [{ kind: "sep" as const }] : []), {
        kind: "item",
        label: t(`mode.${m}`),
        checked: m === mode,
        danger: m === "bypass",
        confirmLabel: m === "bypass" && mode !== "bypass" ? t("mode.bypass.confirm", { agent }) : undefined,
        onSelect: () => void api.sessionSetPermissionMode(session.id, m).catch(e => flash(describeError(e))),
      }],
    ),
  ];
  return (
    <>
      <Tooltip content={`${t("mode.label")}: ${t(`mode.${mode}`)} · ${modeHint(t, mode, session.agent)}`}>
      <button
        ref={anchor}
        type="button"
        className={`btn btn-ghost btn-xs cchip cchip-mode mode-${mode}`}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={`${t("mode.label")}: ${t(`mode.${mode}`)}`}
        onClick={() => setOpen(o => !o)}
      >
        <Icon name={mode === "bypass" ? "alert" : "sliders"} size={14} />
        <ChipLabel value={t(`mode.${mode}`)} options={modesOf(session.agent).map(m => t(`mode.${m}`))} />
        <Icon name="chevrons-up-down" size={12} />
      </button>
      </Tooltip>
      {open ? <Menu items={items} anchor={anchor.current ?? undefined} placement="above" label={t("mode.label")} onClose={() => setOpen(false)} /> : null}
    </>
  );
}
