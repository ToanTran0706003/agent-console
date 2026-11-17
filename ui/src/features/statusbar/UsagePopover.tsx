import { useEffect } from "react";
import type { Provider } from "../../bindings/Provider";
import type { UsageSnapshot } from "../../bindings/UsageSnapshot";
import { useT, type Key } from "../../i18n";
import { errorText } from "../../ipc/errorText";
import { useAccounts } from "../../state/accounts";
import { useUi } from "../../state/ui";
import { useUsage } from "../../state/usage";
import { flash } from "../../ui/flash";
import { Menu, type MenuItem } from "../../ui/Menu";
import { chipLevel, resetLine } from "./chips";

const WINDOWS: Record<string, Key> = {
  five_hour: "status.window.five_hour",
  seven_day: "status.window.seven_day",
  seven_day_opus: "status.window.seven_day_opus",
};
const ORDER = Object.keys(WINDOWS);
const PROVIDERS: Provider[] = ["claude", "codex"];

/**
 * Every account's readings: one row per account and window with a bar, the percent and when it resets, and a link to
 * Settings › Accounts. It opens over the chip that was pressed (the bar is at the bottom of the window). A window
 * whose name the app does not know is shown by its own name, and a reading of an account that is gone by the account's id.
 * A provider with two accounts or more also lists them, the default one checked: choosing another makes it the default
 * for new sessions (S-AC-11).
 */
export function UsagePopover(props: { provider: Provider; anchor: HTMLElement; onClose: () => void }) {
  const t = useT();
  const language = useUi(s => s.language);
  const byKey = useUsage(s => s.byKey);
  const accounts = useAccounts(s => s.list);
  // a list that cannot be read leaves the rows with the account ids
  useEffect(() => {
    useAccounts.getState().load().catch(() => {});
  }, []);
  const own = accounts.filter(a => a.provider === props.provider);

  const label = (id: string) => accounts.find(a => a.id === id)?.label ?? id;
  const rank = (s: UsageSnapshot) => [PROVIDERS.indexOf(s.provider), ORDER.indexOf(s.window) === -1 ? ORDER.length : ORDER.indexOf(s.window)] as const;
  const rows = Object.values(byKey)
    .filter(s => Number.isFinite(s.used_percent))
    .sort((a, b) => rank(a)[0] - rank(b)[0] || label(a.account_id).localeCompare(label(b.account_id)) || rank(a)[1] - rank(b)[1] || a.window.localeCompare(b.window));
  const now = new Date();

  const items: MenuItem[] = [
    { kind: "head", label: t("status.usage") },
    {
      kind: "custom",
      node: (
        <div className="usg">
          {rows.map(s => {
            const percent = Math.max(0, Math.round(s.used_percent));
            const window = WINDOWS[s.window];
            return (
              <div className="ur" key={`${s.account_id}|${s.window}`}>
                <span>
                  {label(s.account_id)} · {window ? t(window) : s.window}
                </span>
                <b>{percent}%</b>
                <i className="ub">
                  <i className={chipLevel(percent)} style={{ width: `${Math.min(100, percent)}%` }} />
                </i>
                <small>{resetLine(s.resets_at, now, language)}</small>
              </div>
            );
          })}
        </div>
      ),
    },
    ...(own.length > 1
      ? [
          { kind: "sep" } satisfies MenuItem,
          { kind: "head", label: t("status.defaultAccount", { provider: t(`status.provider.${props.provider}`) }) } satisfies MenuItem,
          ...own.map(
            (a): MenuItem => ({
              kind: "item",
              label: a.label,
              checked: a.is_default,
              onSelect: () => {
                if (a.is_default) return;
                useAccounts
                  .getState()
                  .setDefault(a.id)
                  .then(
                    () => flash(t("accounts.defaultSet", { provider: t(`status.provider.${props.provider}`), label: a.label })),
                    e => flash(errorText(e)),
                  );
              },
            }),
          ),
        ]
      : []),
    { kind: "sep" },
    { kind: "item", icon: "users", label: t("status.manage"), onSelect: () => useUi.getState().openSettings("accounts") },
  ];
  return <Menu label={t("status.usage")} items={items} anchor={props.anchor} placement="above" onClose={props.onClose} />;
}
