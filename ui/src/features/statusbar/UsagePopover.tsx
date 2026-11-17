import { useEffect, useState } from "react";
import type { Account } from "../../bindings/Account";
import type { Provider } from "../../bindings/Provider";
import type { UsageSnapshot } from "../../bindings/UsageSnapshot";
import { useT, type Key } from "../../i18n";
import { useApi } from "../../ipc/context";
import { useUi } from "../../state/ui";
import { useUsage } from "../../state/usage";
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
 */
export function UsagePopover(props: { anchor: HTMLElement; onClose: () => void }) {
  const t = useT();
  const api = useApi();
  const language = useUi(s => s.language);
  const byKey = useUsage(s => s.byKey);
  const [accounts, setAccounts] = useState<Account[]>([]);
  useEffect(() => {
    let live = true;
    api.accountsList().then(
      list => live && setAccounts(list),
      () => {}, // the rows then carry the account ids
    );
    return () => {
      live = false;
    };
  }, [api]);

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
    { kind: "sep" },
    { kind: "item", icon: "users", label: t("status.manage"), onSelect: () => useUi.getState().openSettings("accounts") },
  ];
  return <Menu label={t("status.usage")} items={items} anchor={props.anchor} placement="above" onClose={props.onClose} />;
}
