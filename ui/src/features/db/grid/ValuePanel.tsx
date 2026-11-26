import { useEffect, useMemo, useRef, useState } from "react";
import { useT } from "../../../i18n";
import { copy } from "../../../ui/copy";
import { JsonTree } from "./JsonTree";

const LIMIT = 1_048_576;
export function ValuePanel({ value, onClose }: { value: string | null; onClose(): void }) {
  const t = useT();
  const close = useRef<HTMLButtonElement>(null);
  const [raw, setRaw] = useState(false);
  const preview = useMemo(() => {
    if (value === null) return { text: null, capped: false, json: false };
    // At most 1 MiB code units are encoded, even for an arbitrarily large cell.
    const bytes = new TextEncoder().encode(value.slice(0, LIMIT));
    const capped = value.length > LIMIT || bytes.length > LIMIT;
    const text = capped ? new TextDecoder().decode(bytes.subarray(0, LIMIT), { stream: true }) : value;
    let json = false;
    if (!capped) try { const parsed: unknown = JSON.parse(text); json = parsed !== null && typeof parsed === "object"; } catch { /* Plain text stays readable. */ }
    return { text, capped, json };
  }, [value]);
  useEffect(() => { close.current?.focus({ preventScroll: true }); }, []);
  return <section className="db-grid-preview" aria-label={t("db.grid.value")}>
    <div className="db-grid-preview-head">
      <span className="db-grid-clip">{t("db.grid.value")}</span>
      <div className="db-grid-preview-actions">
        <button type="button" className="btn btn-ghost btn-xs" onClick={() => copy(value ?? "NULL", t("chat.copied"))}>{t("db.grid.valueCopy")}</button>
        {preview.json && <button type="button" className="btn btn-ghost btn-xs" aria-pressed={raw} onClick={() => setRaw(current => !current)}>{t("db.grid.raw")}</button>}
        <button ref={close} type="button" className="btn btn-ghost btn-xs" onClick={onClose}>{t("common.close")}</button>
      </div>
    </div>
    {preview.capped && <p className="db-grid-value-note" role="status">{t("db.grid.valueCapped")}</p>}
    {preview.json && !raw ? <JsonTree value={preview.text!} />
      : <pre tabIndex={0} className={value === null ? "db-grid-null" : undefined}>{preview.text ?? t("db.grid.null")}</pre>}
  </section>;
}
