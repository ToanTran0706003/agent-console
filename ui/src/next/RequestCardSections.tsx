import { useId, useState, type ReactNode } from "react";
import { useT } from "../i18n";
import { Icon } from "../ui/Icon";
import { composing } from "../ui/hotkeys";

export type RequestCardPlacement = { dockToggle?: ReactNode; inHistory?: boolean };

export function RequestCardSections({ title, meta, dockToggle, inHistory, children, actions }: RequestCardPlacement & {
  title: ReactNode;
  meta: ReactNode;
  children: ReactNode;
  actions: ReactNode;
}) {
  const t = useT();
  const bodyId = useId();
  const [collapsed, setCollapsed] = useState(false);
  return (
    <>
      <header className="ph request-card-header">
        <h3 className="request-card-heading">{title}</h3>
        {meta}
        {dockToggle ?? (inHistory && (
          <button type="button" className="btn btn-ghost btn-icon-sm chat-request-toggle"
            aria-label={t(collapsed ? "next.chat.expandHistoryRequest" : "next.chat.collapseHistoryRequest")}
            aria-expanded={!collapsed} aria-controls={bodyId} onClick={() => setCollapsed(value => !value)}>
            <Icon name={collapsed ? "chevron-up" : "chevd"} size={16} />
          </button>
        ))}
      </header>
      <div id={bodyId} className="request-card-content" hidden={collapsed} inert={collapsed}>
        <div className="request-card-detail">{children}</div>
        <footer className="acts request-card-actions" onKeyDown={event => {
          if ((event.key === "Enter" || event.key === " ") && (event.repeat || composing(event))) {
            event.preventDefault();
          }
        }}>
          {actions}
        </footer>
      </div>
    </>
  );
}
