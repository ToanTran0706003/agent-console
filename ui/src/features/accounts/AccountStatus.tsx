import type { Provider } from "../../bindings/Provider";
import { useT } from "../../i18n";
import { statusKey, useAccounts } from "../../state/accounts";
import "./accounts.css";

/** "max" → "Max": the plan as the CLI names it, for a person to read. */
const plan = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/**
 * Who is logged in under a login folder (S-AC-5, S-AC-10): "Logged in as ada@example.com · Max", "Not logged in", "Using an
 * API key", or that the tool is not installed. The reading is the store's (`useAccounts.check`); until it is there the
 * text says it is being read. It never shows a key or a token: the core does not send one.
 */
export function AccountStatus(props: { provider: Provider; configDir: string | null }) {
  const { provider, configDir } = props;
  const t = useT();
  const entry = useAccounts(s => s.status[statusKey(provider, configDir)]);
  // until the tools are read nothing is known to be missing
  const installed = useAccounts(s => s.health === null || s.health[provider] !== null);
  let tone = "muted";
  let text: string;
  if (!installed) {
    tone = "bad";
    text = t("accounts.status.missing", { cli: t(`agent.${provider}`) });
  } else if (entry === undefined || entry === "checking") {
    text = t("accounts.status.checking");
  } else if (entry === "failed") {
    tone = "bad";
    text = t("accounts.status.failed");
  } else if (entry.state === "logged_out") {
    tone = "warn";
    text = t("accounts.status.loggedOut");
  } else if (entry.state === "unknown") {
    text = t("accounts.status.unknown");
  } else {
    tone = "ok";
    text =
      entry.method === "api_key"
        ? t("accounts.status.apiKey")
        : entry.email
          ? t("accounts.status.loggedInAs", { who: [entry.email, entry.plan && plan(entry.plan)].filter(Boolean).join(" · ") })
          : t("accounts.status.loggedIn");
  }
  return <span className={`acc-status ${tone}`}>{text}</span>;
}
