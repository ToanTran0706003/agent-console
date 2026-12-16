import { useEffect } from "react";
import { useT } from "../../i18n";
import { showSession } from "../../app/sessionKeys";
import { useUi } from "../../state/ui";
import { useNav } from "../../state/nav";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { resolveCombo, useHotkey } from "../../ui/hotkeys";
import { anyOpen } from "../../ui/overlay";
import { displayCombo } from "../../next/settings/panes/shortcuts/actions";

function navigate(direction: "back" | "forward") {
  const ui = useUi.getState();
  if (ui.view === "settings") {
    if (direction === "back") ui.closeSettings();
    return;
  }
  const id = useNav.getState()[direction]();
  if (id !== null) showSession(id);
}

export function NavButtons() {
  const t = useT();
  const { history, cursor, canBack, canForward } = useNav();
  const backTitle = useSessions(s => s.byId[history[cursor - 1] ?? ""]?.title);
  const forwardTitle = useSessions(s => s.byId[history[cursor + 1] ?? ""]?.title);
  useSettings(s => s.settings?.shortcuts.bindings);
  return <>{(["back", "forward"] as const).map(direction => {
    const title = direction === "back" ? backTitle : forwardTitle;
    const name = title ? t(`nav.${direction}`, { title }) : t(`settings.shortcut.nav-${direction}`);
    const key = resolveCombo("", `nav-${direction}`)?.map(displayCombo).join(" / ");
    return <Tooltip key={direction} content={key ? `${name} (${key})` : name} side="bottom">
      <button type="button" className="btn btn-ghost btn-icon-sm" aria-label={name}
        disabled={!(direction === "back" ? canBack : canForward)} onClick={() => navigate(direction)}>
        <Icon name={direction === "back" ? "chevl" : "chevr"} />
      </button>
    </Tooltip>;
  })}</>;
}

export function useNavKeys() {
  useHotkey("", () => navigate("back"), { actionId: "nav-back", allowInInput: true, outsideTerminal: true });
  useHotkey("", () => navigate("forward"), { actionId: "nav-forward", allowInInput: true, outsideTerminal: true });
  useEffect(() => {
    const isNavigation = (event: MouseEvent) => (event.button === 3 || event.button === 4) &&
      !(event.target instanceof Element && event.target.closest(".term-host, .xterm"));
    const prevent = (event: MouseEvent) => { if (isNavigation(event)) event.preventDefault(); };
    const move = (event: MouseEvent) => {
      if (!isNavigation(event)) return;
      event.preventDefault();
      if (!anyOpen()) navigate(event.button === 3 ? "back" : "forward");
    };
    window.addEventListener("mousedown", prevent);
    window.addEventListener("auxclick", prevent);
    window.addEventListener("mouseup", move);
    return () => {
      window.removeEventListener("mousedown", prevent);
      window.removeEventListener("auxclick", prevent);
      window.removeEventListener("mouseup", move);
    };
  }, []);
}
