import { useEffect, useRef, useState, type ReactNode, type Ref, type RefObject, type ToggleEvent } from "react";
import { useT } from "../i18n";
import { withErrorTitle, type DescribedError } from "../ipc/errorText";
import { flash } from "./flash";
import { Icon } from "./Icon";
import { Modal } from "./Modal";
import "./primitives.css";

type ErrorDisplayProps = {
  error: DescribedError;
  title?: string;
};

type ErrorStateProps = ErrorDisplayProps & {
  className?: string;
  onRetry?: () => void;
  size?: "inline" | "page";
  retryLabel?: string;
  retrying?: boolean;
  retryRef?: Ref<HTMLButtonElement>;
};

export function ErrorDetails({ detail, onToggle, children }: { detail: string; onToggle?: (event: ToggleEvent<HTMLDetailsElement>) => void; children?: ReactNode }) {
  const t = useT();
  return detail || children ? <details key={detail} className="error-state-diagnostics" onToggle={onToggle}>
    <summary>{t("error.details")}</summary>
    {detail && <div className="error-state-detail raw-detail" translate="no" tabIndex={0}>{detail}</div>}
    {children}
  </details> : null;
}

export function ErrorMessage({ error, title }: Omit<ErrorDisplayProps, "error"> & { error: DescribedError | string }) {
  if (typeof error === "string") return error;
  const shown = withErrorTitle(error, title);
  return <div>
    <strong>{shown.title}</strong>
    {shown.explanation && <div>{shown.explanation}</div>}
    <ErrorDetails detail={shown.detail} />
    <CopyErrorDetails error={shown} />
  </div>;
}

export function CopyErrorDetails({ error: { code, title, detail }, outlined }: { error: DescribedError; outlined?: boolean }) {
  const t = useT();

  async function copy() {
    const diagnostic = code ? `[${code}]${detail ? ` ${detail}` : ""}` : detail;
    try {
      await navigator.clipboard.writeText(diagnostic ? `${title}\n\n${diagnostic}` : title);
      flash(t("error.copied"), { kind: "success" });
    } catch {
      flash(t("error.copyFailed"), { kind: "error" });
    }
  }

  return <button type="button" className={`btn ${outlined ? "btn-outline" : "btn-ghost"} btn-sm`} onClick={() => void copy()}>{t("error.copy")}</button>;
}

/** A list error stays in its section. The icon rail opens the same controls in a keyboard-accessible dialog. */
export function SidebarLoadError({ error, title, onRetry, retrying, collapsed, fallbackFocus }: {
  error: DescribedError;
  title: string;
  onRetry: () => void;
  retrying: boolean;
  collapsed: boolean;
  fallbackFocus?: RefObject<HTMLElement | null>;
}) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const shown = withErrorTitle(error, title);
  if (collapsed) return <>
    <div className="sidebar-load-warning">
      <span className="sr-only" role="alert">{title}</span>
      <button type="button" className="btn btn-ghost btn-icon" aria-label={title} aria-haspopup="dialog"
        aria-expanded={open} onClick={() => setOpen(true)}><Icon name="alert" size={16} /></button>
    </div>
    {open && <Modal title={title} closeLabel={t("common.close")} onClose={() => setOpen(false)} size="confirm" fallbackFocus={fallbackFocus}>
      <SidebarErrorContent error={shown} retrying={retrying} onRetry={onRetry} inDialog />
    </Modal>}
  </>;
  return <SidebarErrorContent error={shown} retrying={retrying} onRetry={onRetry} />;
}

function SidebarErrorContent({ error, retrying, onRetry, inDialog }: {
  error: DescribedError;
  retrying: boolean;
  onRetry: () => void;
  inDialog?: boolean;
}) {
  const t = useT();
  const retryButton = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const button = retryButton.current;
    if (!button) return;
    const active = document.activeElement;
    if (inDialog || active === document.body || active === button.closest(".sidebar")) button.focus();
  }, [inDialog]);

  // Keep the focused retry control in the tab order while it is busy. If the user moves, leave focus there.
  return <section className="error-state sidebar-load-error" role="alert">
    {inDialog ? <span className="sr-only">{error.title}</span> :
      <h3 className="error-state-title"><Icon name="alert" /><span>{error.title}</span></h3>}
    <button ref={retryButton} type="button" className="btn btn-outline btn-xs"
      aria-disabled={retrying || undefined} aria-busy={retrying || undefined}
      onClick={() => { if (!retrying) onRetry(); }}>{t("error.retry")}</button>
    <ErrorDetails detail={error.detail}><CopyErrorDetails error={error} /></ErrorDetails>
  </section>;
}

export function ErrorState({ error, title, onRetry, size = "inline", retryLabel, retrying, retryRef, className }: ErrorStateProps) {
  const t = useT();
  const Heading = size === "page" ? "h1" : "h3";
  const shown = withErrorTitle(error, title);

  return (
    <section className={`error-state error-state-${size}${className ? ` ${className}` : ""}`} role="alert">
      <Heading className="error-state-title"><Icon name="alert" /><span>{shown.title}</span></Heading>
      <ErrorDetails detail={shown.detail} />
      <div className="error-state-actions">
        {onRetry ? <button ref={retryRef} type="button" className="btn btn-outline btn-sm" disabled={retrying} aria-busy={retrying} onClick={onRetry}>{retryLabel ?? t("error.retry")}</button> : null}
        <CopyErrorDetails error={shown} />
      </div>
    </section>
  );
}
