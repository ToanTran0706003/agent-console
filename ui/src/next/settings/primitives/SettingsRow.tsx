import { Children, cloneElement, isValidElement, useId, type ReactNode, type ReactElement } from "react";
import type { DescribedError } from "../../../ipc/errorText";
import { ErrorMessage } from "../../../ui/ErrorState";
import { Icon } from "../../../ui/Icon";

export function SettingsRow({ id, label, description, hint, error, children }: { id?: string; label: string; description?: string; hint?: ReactNode; error?: string | DescribedError; children: ReactNode }) {
  const generated = useId();
  const detailId = `${generated}-description`, hintId = `${generated}-hint`, errorId = `${generated}-error`;
  const describedBy = [description && detailId, hint != null && hintId, error && errorId].filter(Boolean).join(" ") || undefined;
  const controls = Children.map(children, child => {
    if (!isValidElement(child)) return child;
    const element = child as ReactElement<{ id?: string; className?: string; type?: string; "aria-describedby"?: string; "aria-invalid"?: boolean }>;
    if (typeof element.type !== "string") return child;
    const kind = element.type;
    const primitive = kind === "select" ? "select" : kind === "textarea" ? "textarea" : kind === "input" ? element.props.type === "checkbox" ? "checkbox" : "input" : undefined;
    const control = cloneElement(element, {
      ...(primitive ? { className: [primitive, element.props.className].filter(Boolean).join(" ") } : {}),
      ...(element.props.id === id ? { "aria-describedby": describedBy, "aria-invalid": !!error } : {}),
    });
    return kind === "select" ? <span className="select-wrap">{control}</span> : control;
  });
  return <div className="settings-field" data-settings-row data-row={id} data-settings-section={id} data-settings-search-title={label}>
    <div className="settings-label"><label htmlFor={id}>{label}</label>{description && <p id={detailId} className="settings-description">{description}</p>}{hint != null && <p id={hintId} className="settings-description">{hint}</p>}</div>
    <div className="settings-control">{controls}{error && <div id={errorId} className="settings-error" role="alert"><Icon name="alert" size={12} /><ErrorMessage error={error} /></div>}</div>
  </div>;
}
