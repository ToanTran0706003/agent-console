import type { Ref, ToggleEvent } from "react";
import { useT } from "../i18n";
import { withErrorTitle, type DescribedError } from "../ipc/errorText";
import { flash } from "./flash";
import { Icon } from "./Icon";
import "./primitives.css";

type ErrorDisplayProps = {
  error: DescribedError;
  title?: string;
};

type ErrorStateProps = ErrorDisplayProps & {
  onRetry?: () => void;
  size?: "inline" | "page";
  retryLabel?: string;
  retrying?: boolean;
  retryRef?: Ref<HTMLButtonElement>;
};

export function ErrorDetails({ detail, onToggle }: { detail: string; onToggle?: (event: ToggleEvent<HTMLDetailsElement>) => void }) {
  const t = useT();
  return detail ? <details key={detail} className="error-state-diagnostics" onToggle={onToggle}>
    <summary>{t("error.details")}</summary>
    <div className="error-state-detail raw-detail" translate="no" tabIndex={0}>{detail}</div>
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

export function CopyErrorDetails({ error: { code, title, detail } }: { error: DescribedError }) {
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

  return <button type="button" className="btn btn-ghost btn-sm" onClick={() => void copy()}>{t("error.copy")}</button>;
}

export function ErrorState({ error, title, onRetry, size = "inline", retryLabel, retrying, retryRef }: ErrorStateProps) {
  const t = useT();
  const Heading = size === "page" ? "h1" : "h3";
  const shown = withErrorTitle(error, title);

  return (
    <section className={`error-state error-state-${size}`} role="alert">
      <Heading className="error-state-title"><Icon name="alert" /><span>{shown.title}</span></Heading>
      <ErrorDetails detail={shown.detail} />
      <div className="error-state-actions">
        {onRetry ? <button ref={retryRef} type="button" className="btn btn-outline btn-sm" disabled={retrying} aria-busy={retrying} onClick={onRetry}>{retryLabel ?? t("error.retry")}</button> : null}
        <CopyErrorDetails error={shown} />
      </div>
    </section>
  );
}
