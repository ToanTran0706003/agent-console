import { useLayoutEffect, useRef } from "react";
import { useT } from "../../i18n";
import { useSettings } from "../../state/settings";
import { sidebarIsCollapsed, useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { resolveCombo } from "../../ui/hotkeys";
import { displayCombo } from "../settings/panes/shortcuts/actions";

/** The toggle moves between the sidebar and the title bar when pressed (M22-T01o); the keyboard focus moves with it. */
let focusNext = false;

export function SidebarToggle() {
  const t = useT();
  const button = useRef<HTMLButtonElement>(null);
  const collapsed = useUi(sidebarIsCollapsed);
  useSettings(s => s.settings?.shortcuts.bindings);
  useLayoutEffect(() => {
    if (!focusNext) return;
    focusNext = false;
    button.current?.focus({ preventScroll: true });
  }, []);
  const key = resolveCombo("Ctrl+B")?.map(displayCombo).join(" / ");
  const name = t("palette.toggleSidebar");
  return <Tooltip content={key ? `${name} (${key})` : name} side="bottom">
    <button ref={button} type="button" className="btn btn-ghost btn-icon-sm" aria-label={name} aria-pressed={!collapsed}
      onClick={() => {
        focusNext = document.activeElement === button.current;
        const ui = useUi.getState();
        ui.setSidebarCollapsed(!sidebarIsCollapsed(ui));
        // the moved toggle takes the focus while it mounts, in this same update; later mounts never do
        setTimeout(() => { focusNext = false; });
      }}>
      <Icon name="sidebar" />
    </button>
  </Tooltip>;
}
