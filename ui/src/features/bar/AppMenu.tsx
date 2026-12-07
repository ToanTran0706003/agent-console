import { useRef, useState } from "react";
import { useT } from "../../i18n";
import { useSettings } from "../../state/settings";
import { Icon } from "../../ui/Icon";
import { Menu, type MenuItem } from "../../ui/Menu";
import { Tooltip } from "../../ui/Tooltip";
import { appActions } from "../palette/appActions";

export function AppMenu() {
  const t = useT();
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLButtonElement>(null);
  useSettings(s => s.settings?.shortcuts.bindings);
  const items: MenuItem[] = [];
  let group: number | undefined;
  for (const action of appActions(t).sort((a, b) => (a.menuGroup ?? Infinity) - (b.menuGroup ?? Infinity))) {
    if (action.menuGroup === undefined) continue;
    if (group !== undefined && group !== action.menuGroup) items.push({ kind: "sep" });
    group = action.menuGroup;
    items.push({ kind: "item", id: action.id, label: action.title, icon: action.icon, kbd: action.kbd, onSelect: action.run });
  }
  return <>
    <Tooltip content={t("bar.menu")} side="bottom"><button ref={anchor} type="button" className="btn btn-ghost btn-icon-sm"
      aria-label={t("bar.menu")} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}><Icon name="dots" /></button></Tooltip>
    {open && <Menu label={t("bar.menu")} anchor={anchor.current ?? undefined} items={items} returnFocusOnTab onClose={() => setOpen(false)} />}
  </>;
}
