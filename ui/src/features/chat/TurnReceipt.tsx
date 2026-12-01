import type { ReceiptBlock } from "./group";
import { locales, useT } from "../../i18n";
import { useUi } from "../../state/ui";
import { StateGlyph } from "../../ui/StateGlyph";

export function formatDuration(ms: number, t: ReturnType<typeof useT>): string {
  const seconds = Math.floor(ms / 1000);
  return [seconds >= 60 ? t("look07.minutes", { n: Math.floor(seconds / 60) }) : "", seconds < 60 || seconds % 60 ? t("look07.seconds", { n: seconds % 60 }) : ""].filter(Boolean).join(" ");
}

export function TurnReceipt({ block }: { block: ReceiptBlock }) {
  const t = useT();
  const language = useUi(s => s.language);
  const event = block.item.event;
  if (event.type !== "turn_completed") return null;
  const parts = [t("look07.complete")];
  if (event.duration_ms !== null) {
    parts.push(formatDuration(event.duration_ms, t));
  }
  if (block.commands) parts.push(t("look07.commands", { n: block.commands }));
  if (block.files) parts.push(`${t("look07.files", { n: block.files })} +${t("look07.number", { n: block.added })} −${t("look07.number", { n: block.removed })}`);
  if (event.input_tokens !== null || event.output_tokens !== null) parts.push(t("look07.tokens", { n: (event.input_tokens ?? 0) + (event.output_tokens ?? 0) }));
  if (event.cost_usd !== null) parts.push(`≈${new Intl.NumberFormat(locales[language], { style: "currency", currency: "USD" }).format(event.cost_usd)}`);
  return <div className="turn-receipt"><StateGlyph visual="done" /><span>{parts.map((part, i) => <span key={i}>{i > 0 ? <span className="receipt-separator"> · </span> : null}{part}</span>)}</span></div>;
}
