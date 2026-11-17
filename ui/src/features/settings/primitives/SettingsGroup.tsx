import type { ReactNode } from "react";

export function SettingsGroup({ title, description, action, children }: { title?: string; description?: string; action?: ReactNode; children: ReactNode }) {
  return <section className="settings-group" data-settings-group>
    {(title || description || action) && <header className="settings-group-heading"><div>{title && <h3 data-settings-group-heading>{title}</h3>}{description && <p className="settings-description">{description}</p>}</div>{action}</header>}
    <div className="settings-group-card" data-settings-group-card>{children}</div>
  </section>;
}
