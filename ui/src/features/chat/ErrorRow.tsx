import type { JSX } from "react";
import { useT } from "../../i18n";
import { CopyErrorDetails } from "../../ui/ErrorState";
import { Icon } from "../../ui/Icon";
import { agentError, type Block } from "./group";
import "./chat.css";

export function ErrorRow({ message, settled }: { message: string; settled: boolean }): JSX.Element {
  const t = useT();
  const { title, detail } = agentError(message, t);
  return (
    <div className="tr-sys err" data-settled={settled}>
      <div className="tr-error-title"><Icon name="alert" size={16} />{title}</div>
      {detail && <details className="tr-error-details">
        <summary>{t("chat.error.details")}</summary>
        <div className="raw-detail" translate="no" tabIndex={0}>{detail}</div>
        <CopyErrorDetails error={{ code: null, title, detail }} />
      </details>}
    </div>
  );
}

/** Indexes of error blocks that a later finished turn without error has settled. */
export function settledErrors(blocks: Block[]): Set<number> {
  const settled = new Set<number>();
  let pending: number[] = [];
  let failed = false;
  for (const [index, block] of blocks.entries()) {
    if (block.kind === "user" && block.item.event.type === "user_message" && !block.item.event.steered) {
      failed = false;
    } else if (block.kind === "error") {
      pending.push(index);
      failed = true;
    } else if (block.kind === "receipt") {
      // Both adapters can append an error immediately after the failed turn's receipt.
      if (!failed && blocks[index + 1]?.kind !== "error") {
        for (const error of pending) settled.add(error);
        pending = [];
      }
      failed = false;
    }
  }
  return settled;
}
