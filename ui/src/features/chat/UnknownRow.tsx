import { useT } from "../../i18n";
import { copy } from "../../ui/copy";

export function UnknownRow({ raw }: { raw: string }) {
  const t = useT();
  return (
    <div className="tr-sys">
      <span>{t("chat.unknownRow")}</span>
      <details className="raw-detail tr-unknown-details">
        <summary>{t("chat.details")}</summary>
        <pre translate="no">{raw}</pre>
        <button type="button" className="btn btn-ghost btn-xs" onClick={() => copy(raw, t("chat.copied"))}>
          {t("chat.copy")}
        </button>
      </details>
    </div>
  );
}
