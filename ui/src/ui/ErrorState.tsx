import type { Ref } from "react";
import { useT } from "../i18n";
import { flash } from "./flash";
import { Icon } from "./Icon";
import "./primitives.css";

type ErrorStateProps = {
  title: string;
  detail?: string;
  onRetry?: () => void;
  size?: "inline" | "page";
  retryLabel?: string;
  retrying?: boolean;
  retryRef?: Ref<HTMLButtonElement>;
  copyDetail?: string;
};

export function ErrorState({ title, detail, onRetry, size = "inline", retryLabel, retrying, retryRef, copyDetail = detail }: ErrorStateProps) {
  const t = useT();
  const Heading = size === "page" ? "h1" : "h3";

  async function copy() {
    try {
      await navigator.clipboard.writeText(copyDetail ? `${title}\n\n${copyDetail}` : title);
      flash(t("error.copied"), { kind: "success" });
    } catch {
      flash(t("error.copyFailed"), { kind: "error" });
    }
  }

  return (
    <section className={`error-state error-state-${size}`} role="alert">
      <Heading className="error-state-title"><Icon name="alert" /><span>{title}</span></Heading>
      {detail ? <div className="error-state-detail raw-detail" translate="no" tabIndex={0}>{detail}</div> : null}
      <div className="error-state-actions">
        {onRetry ? <button ref={retryRef} type="button" className="btn btn-outline btn-sm" disabled={retrying} aria-busy={retrying} onClick={onRetry}>{retryLabel ?? t("error.retry")}</button> : null}
        <button type="button" className="btn btn-ghost btn-sm" onClick={() => void copy()}>{t("error.copy")}</button>
      </div>
    </section>
  );
}
