import { useT } from "../../i18n";
import { useSettings } from "../../state/settings";
import { sidebarIsCollapsed, useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { resolveCombo } from "../../ui/hotkeys";
import { displayCombo } from "../settings/panes/shortcuts/actions";

export function SidebarToggle() {
  const t = useT();
  const collapsed = useUi(sidebarIsCollapsed);
  useSettings(s => s.settings?.shortcuts.bindings);
  const key = resolveCombo("Ctrl+B")?.map(displayCombo).join(" / ");
  const name = t(collapsed ? "sidebar.expand" : "sidebar.collapse");
  return <Tooltip content={key ? `${name} (${key})` : name} side="bottom">
    <button type="button" className="btn btn-ghost btn-icon-sm" aria-label={name} aria-pressed={!collapsed}
      onClick={() => { const ui = useUi.getState(); ui.setSidebarCollapsed(!sidebarIsCollapsed(ui)); }}>
      <Icon name="sidebar" />
    </button>
  </Tooltip>;
}
