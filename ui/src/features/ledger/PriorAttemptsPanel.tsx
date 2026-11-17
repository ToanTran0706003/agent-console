import { useEffect, useState } from "react";
import type { PriorAttempts } from "../../bindings/PriorAttempts";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import "./ledger.css";

export function PriorAttemptsPanel({ projectId, text }: { projectId: string; text: string }) {
  const api = useApi();
  const t = useT();
  const [result, setResult] = useState<{ projectId: string; text: string; prior: PriorAttempts } | null>(null);

  useEffect(() => {
    let live = true;
    setResult(null);
    const timer = setTimeout(() => {
      api.ledgerPriorForText(projectId, text).then(
        prior => { if (live) setResult(prior ? { projectId, text, prior } : null); },
        () => { if (live) setResult(null); },
      );
    }, 300);
    return () => { live = false; clearTimeout(timer); };
  }, [api, projectId, text]);

  if (!result || result.projectId !== projectId || result.text !== text) return null;
  const { ticket, section } = result.prior;
  return (
    <aside className="ledger-prior">
      <h3>{t("ledger.prior.title", { ticket })}</h3>
      <p>{t("ledger.prior.retest", { date: section.last_retest ?? t("ledger.prior.notRecorded") })}</p>
      <p>{t("ledger.prior.rejected", { n: section.rejected.length })}</p>
      <ul>{section.rejected.map((r, i) => <li key={i}>{r.approach} — {r.evidence ?? t("ledger.prior.notRecorded")}</li>)}</ul>
      <p className="ledger-prior-footnote">{t("ledger.prior.footnote")}</p>
    </aside>
  );
}
