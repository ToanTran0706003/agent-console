import type { FoldBlock, ReceiptBlock } from "./group";
import { locales, useT } from "../../i18n";
import { useUi } from "../../state/ui";
import { Icon } from "../../ui/Icon";
import { StateGlyph } from "../../ui/StateGlyph";

export function formatDuration(ms: number, t: ReturnType<typeof useT>): string {
  const seconds = Math.floor(ms / 1000);
  return [seconds >= 60 ? t("look07.minutes", { n: Math.floor(seconds / 60) }) : "", seconds < 60 || seconds % 60 ? t("look07.seconds", { n: seconds % 60 }) : ""].filter(Boolean).join(" ");
}

/** What a turn did after its duration: commands, files with their lines, tokens, cost; the parts it knows. */
function receiptFacts(block: ReceiptBlock, t: ReturnType<typeof useT>, language: keyof typeof locales): string[] {
  const event = block.item.event;
  if (event.type !== "turn_completed") return [];
  const parts: string[] = [];
  if (block.commands) parts.push(t("look07.commands", { n: block.commands }));
  if (block.files) parts.push(`${t("look07.files", { n: block.files })} +${t("look07.number", { n: block.added })} −${t("look07.number", { n: block.removed })}`);
  if (event.input_tokens !== null || event.output_tokens !== null) parts.push(t("look07.tokens", { n: (event.input_tokens ?? 0) + (event.output_tokens ?? 0) }));
  if (event.cost_usd !== null) parts.push(`≈${new Intl.NumberFormat(locales[language], { style: "currency", currency: "USD" }).format(event.cost_usd)}`);
  return parts;
}

const joined = (parts: string[]) => parts.map((part, i) => <span key={i}>{i > 0 ? <span className="receipt-separator"> · </span> : null}{part}</span>);

/** A turn's receipt where it ended, for a turn with no prompt above it to carry its line (S-VI-5). */
export function TurnReceipt({ block }: { block: ReceiptBlock }) {
  const t = useT();
  const language = useUi(s => s.language);
  const event = block.item.event;
  if (event.type !== "turn_completed") return null;
  const parts = [t("look07.complete")];
  if (event.duration_ms !== null) parts.push(formatDuration(event.duration_ms, t));
  return <div className="turn-receipt"><StateGlyph visual="done" /><span>{joined([...parts, ...receiptFacts(block, t, language)])}</span></div>;
}

/**
 * S-CH-2, S-VI-5: a finished turn's line under its prompt. "Đã làm 1 phút 3 giây ›" opens the work the turn folded, and the
 * receipt's facts follow it. A turn with nothing folded has the words without the button.
 */
export function TurnFold({ block, onToggle }: { block: FoldBlock; onToggle: (seq: number) => void }) {
  const t = useT();
  const language = useUi(s => s.language);
  const event = block.receipt.item.event;
  if (event.type !== "turn_completed") return null;
  const label = event.duration_ms === null ? t("look07.complete") : t("turn.worked", { time: formatDuration(event.duration_ms, t) });
  const facts = receiptFacts(block.receipt, t, language);
  return <div className="turn-fold">
    {block.folds > 0
      ? <button type="button" className="turn-fold-toggle" aria-expanded={block.open} onClick={() => onToggle(block.receipt.item.seq)}>
          {label}<Icon name="chevr" size={12} />
        </button>
      : <span className="turn-fold-toggle">{label}</span>}
    {facts.length ? <span className="turn-fold-facts">{facts.map((fact, i) => <span key={i}>
      {i > 0 || block.folds === 0 ? <span className="receipt-separator"> · </span> : null}{fact}
    </span>)}</span> : null}
  </div>;
}
