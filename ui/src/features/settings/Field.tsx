import { useId, type ReactNode } from "react";

export function Field({ id, label, error, description, children }: { id?: string; label: string; error?: string; description?: string; children: ReactNode }) {
  const generated = useId();
  const detailId = `${generated}-description`;
  const errorId = `${generated}-error`;
  return <div className="settings-field" data-row={id}>
    <label htmlFor={id}>{label}</label>
    <div className="settings-control" aria-describedby={[description && detailId, error && errorId].filter(Boolean).join(" ") || undefined}>
      {children}
      {description && <p id={detailId} className="settings-description">{description}</p>}
      {error && <p id={errorId} className="settings-error" role="alert">{error}</p>}
    </div>
  </div>;
}
