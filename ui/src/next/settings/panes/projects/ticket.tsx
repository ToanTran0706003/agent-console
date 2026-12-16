import { useEffect, useState } from "react";
import { useT } from "../../../../i18n";
import type { DescribedError } from "../../../../ipc/errorText";
import { TextControl } from "../../../../features/settings/controls";
import { Field } from "../../../../features/settings/Field";

/** What the two common trackers write, as the core's `regex` reads it: `ABC-123` (Jira, Linear) and `#123` (GitHub). */
export const TICKET_PRESETS = { jira: String.raw`\b[A-Z][A-Z0-9]{1,9}-\d+\b`, github: String.raw`#\d+` } as const;
type TicketKind = "none" | "jira" | "github" | "custom";
const kindOf = (pattern: string | null): TicketKind =>
  !pattern ? "none" : pattern === TICKET_PRESETS.jira ? "jira" : pattern === TICKET_PRESETS.github ? "github" : "custom";

/**
 * "Mẫu ticket": a choice of tracker first. A preset saves its own pattern; the regular expression is asked for only under
 * Custom, where any stored pattern shows exactly as it is stored. A refused save keeps the typed text and shows the core's message.
 */
export function TicketRow({ pattern, error, save }: { pattern: string | null; error?: string | DescribedError; save(pattern: string | null): Promise<boolean> }) {
  const t = useT();
  const stored = kindOf(pattern);
  // Custom stays chosen while its text is edited, also before any text is saved.
  const [custom, setCustom] = useState(stored === "custom");
  useEffect(() => setCustom(stored === "custom"), [stored, pattern]);
  const kind: TicketKind = custom ? "custom" : stored;
  const choose = (next: TicketKind) => {
    setCustom(next === "custom");
    if (next === "custom" || next === stored) return;
    void save(next === "none" ? null : TICKET_PRESETS[next]);
  };
  return <Field id="projects.ticket" label={t("settings.projects.ticket")} description={t("settings.g2.ticketDescription")} error={error}>
    <select id="projects.ticket" className="select" value={kind} onChange={e => choose(e.target.value as TicketKind)}>
      <option value="none">{t("settings.look18.ticket.none")}</option>
      <option value="jira">{t("settings.look18.ticket.jira")}</option>
      <option value="github">{t("settings.look18.ticket.github")}</option>
      <option value="custom">{t("settings.g2.custom")}</option>
    </select>
    {kind === "custom" && <TextControl id="projects.ticket-custom" className="input-mono" label={t("settings.look18.ticketRegex")} value={pattern ?? ""} placeholder={t("settings.projects.ticketPlaceholder")} save={text => save(text || null)} />}
  </Field>;
}
