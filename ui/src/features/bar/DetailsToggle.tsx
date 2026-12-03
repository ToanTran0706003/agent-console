import { useT } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";

export function DetailsToggle() {
  const t = useT();
  const currentSessionId = useUi(s => s.currentSessionId);
  const view = useUi(s => s.view);
  const detailsOpen = useUi(s => s.detailsOpen);
  const sessionOpen = useSessions(s => !!currentSessionId && s.byId[currentSessionId] !== undefined);
  const enabled = view === "chat" && sessionOpen;
  const shown = enabled && detailsOpen;
  const name = t("chat.details");
  return <Tooltip content={name} side="bottom">
    <button type="button" className="btn btn-ghost btn-icon-sm tb-details" aria-label={name}
      aria-pressed={shown} aria-controls={shown ? "session-details" : undefined} disabled={!enabled}
      onClick={() => useUi.getState().setDetailsOpen(!detailsOpen)}>
      <Icon name={shown ? "sidebarRightOn" : "sidebarRight"} />
    </button>
  </Tooltip>;
}
