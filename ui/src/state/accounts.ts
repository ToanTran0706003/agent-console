import { create } from "zustand";
import type { Account } from "../bindings/Account";
import type { AgentKind } from "../bindings/AgentKind";
import type { AppInfo } from "../bindings/AppInfo";
import type { OrcaImportStatus } from "../bindings/OrcaImportStatus";
import type { AuthStatus } from "../bindings/AuthStatus";
import type { HealthReport } from "../bindings/HealthReport";
import type { Provider } from "../bindings/Provider";
import { t } from "../i18n";
import { currentApi } from "../ipc/context";
import { describeError, withErrorTitle, type DescribedError } from "../ipc/errorText";
import { statusKey } from "../ipc/seed";
import { flash } from "../ui/flash";
import { resetters } from "./registry";
import { useSessions } from "./sessions";
import { useUi } from "./ui";
import { useUsage } from "./usage";

export { statusKey };
export type StatusEntry = AuthStatus | "checking" | "failed";

/** Distinguish Codex workspaces sharing an email without inventing display names. */
export function accountDetail(account: Account, accounts: Account[]): string {
  if (account.provider !== "codex") return account.organization ?? "";
  const peers = accounts.filter(a => a.provider === "codex" && a.label.toLowerCase() === account.label.toLowerCase());
  const workspaces = peers.map(a => a.organization).filter(Boolean);
  const needsId = peers.length > 1 && (workspaces.length !== peers.length || new Set(workspaces).size !== peers.length);
  let length = Math.min(8, account.id.length);
  while (needsId && length < account.id.length && peers.some(a => a.id !== account.id && a.id.startsWith(account.id.slice(0, length)))) length++;
  return [account.organization, needsId ? account.id.slice(0, length) : null].filter(Boolean).join(" · ");
}

export function accountDisplayLabel(account: Account, accounts: Account[]): string {
  const detail = accountDetail(account, accounts);
  return account.provider === "codex" && detail ? `${account.label} (${detail})` : account.label;
}
/**
 * A failed sign-in, titled for the person. "Sign in again" as another person (S-AC-4) names who signed in and who to sign
 * in as: the core puts both in its English detail, and the message says them in the user's language.
 */
function loginError(e: unknown, provider: Provider): DescribedError {
  const error = describeError(e);
  const other = error.code === "reauth_other_account" ? /^You signed in as (.+?)\. Sign in again as (.+)\.$/.exec(error.detail) : null;
  if (other?.[1] && other[2]) return { ...error, title: t("accounts.reauthOtherAccount", { email: other[1], account: other[2] }) };
  return withErrorTitle(error, t(`accounts.${provider}.failed`));
}

type PendingLogin = { requestId: string; accountId: string | null; url: string | null };
type AccountsState = {
  list: Account[];
  loaded: boolean;
  orcaImport: OrcaImportStatus | null;
  health: HealthReport | null;
  appInfo: AppInfo | null;
  status: Record<string, StatusEntry>;
  pending: Partial<Record<Provider, PendingLogin>>;
  setupOpen: boolean;
  targetProvider: Provider | null;
  openSetup(): void;
  closeSetup(): void;
  load(): Promise<void>;
  syncOrca(): Promise<void>;
  set(list: Account[]): void;
  check(provider: Provider, configDir: string | null): Promise<void>;
  checkAccounts(provider?: Provider): Promise<void>;
  refreshHealth(): Promise<void>;
  select(provider: Provider, id: string | null): Promise<void>;
  login(provider: Provider, accountId?: string): Promise<void>;
  /** S-AC-7: the code Claude's sign-in page shows, to the provider's running sign-in. */
  sendCode(provider: Provider, code: string): Promise<void>;
  cancel(provider: Provider): Promise<void>;
  remove(id: string): Promise<void>;
  reset(): void;
};

export const useAccounts = create<AccountsState>()((set, get) => ({
  list: [], loaded: false, orcaImport: null, health: null, appInfo: null, status: {}, pending: {}, setupOpen: false, targetProvider: null,
  openSetup: () => set({ setupOpen: true }),
  closeSetup: () => set({ setupOpen: false }),
  load: async () => {
    if (!get().loaded) set({ list: (await currentApi().accountsList()).filter(a => a.config_dir !== null), loaded: true });
  },
  syncOrca: async () => {
    const result = await currentApi().syncOrcaAccounts();
    get().set(result.accounts);
    set({ orcaImport: result });
    const ids = new Set(result.accounts.map(a => a.id));
    useUsage.setState(s => ({ byKey: Object.fromEntries(Object.entries(s.byKey).filter(([, reading]) => reading.account_id.startsWith("system:") || ids.has(reading.account_id))) }));
    await useSessions.getState().load(currentApi());
  },
  set: list => set({ list: list.filter(a => a.config_dir !== null), loaded: true }),
  check: async (provider, configDir) => {
    const key = statusKey(provider, configDir);
    set(s => ({ status: { ...s.status, [key]: "checking" } }));
    let entry: StatusEntry;
    try { entry = await currentApi().authStatus(provider, configDir); }
    catch { entry = "failed"; }
    set(s => ({ status: { ...s.status, [key]: entry } }));
  },
  checkAccounts: async provider => {
    const seen = new Set<string>();
    const logins: { provider: Provider; config_dir: string | null }[] = [
      ...(["claude", "codex"] as const).filter(p => !provider || p === provider).map(provider => ({ provider, config_dir: null })),
      ...get().list.filter(a => !provider || a.provider === provider),
    ];
    await Promise.all(logins.flatMap(a => {
      const key = statusKey(a.provider, a.config_dir);
      if (seen.has(key)) return [];
      seen.add(key);
      return [get().check(a.provider, a.config_dir)];
    }));
  },
  refreshHealth: async () => {
    const api = currentApi();
    // healthCheck probes the CLIs again and refreshes what appInfo answers from, so appInfo comes after it
    await api.healthCheck().then(health => set({ health }), () => set({ health: null }));
    set({ appInfo: await api.appInfo() });
  },
  select: async (provider, id) => {
    try { set({ list: await currentApi().accountSelect(provider, id) }); }
    catch (e) {
      flash(withErrorTitle(describeError(e), t(`accounts.${provider}.failed`)));
      throw e;
    }
  },
  login: async (provider, accountId) => {
    if (get().pending[provider]) return;
    const requestId = crypto.randomUUID();
    set(s => ({ pending: { ...s.pending, [provider]: { requestId, accountId: accountId ?? null, url: null } } }));
    try {
      const list = await currentApi().accountLogin(provider, accountId ?? null, requestId, url => {
        set(s => {
          const pending = s.pending[provider];
          return pending?.requestId === requestId ? { pending: { ...s.pending, [provider]: { ...pending, url } } } : {};
        });
      });
      get().set(list);
      await get().checkAccounts(provider);
      if (provider === "claude" && !accountId) flash(`${t("accounts.claude.updated")} ${t("accounts.claude.added")}`);
    } catch (e) {
      if (accountId) await get().checkAccounts(provider);
      const error = loginError(e, provider);
      const message = error.detail.replace(/^invalid:\s*/i, "");
      if (message !== "cancelled") {
        flash(error);
        throw e;
      }
    } finally {
      set(s => {
        const pending = { ...s.pending };
        if (pending[provider]?.requestId === requestId) delete pending[provider];
        return { pending };
      });
    }
  },
  sendCode: async (provider, code) => {
    const pending = get().pending[provider];
    if (pending) await currentApi().accountLoginCode(pending.requestId, code.trim());
  },
  cancel: async provider => {
    const pending = get().pending[provider];
    if (pending) await currentApi().accountLoginCancel(pending.requestId);
  },
  remove: async id => {
    const api = currentApi();
    set({ list: await api.accountRemove(id) });
    useUsage.setState(s => ({ byKey: Object.fromEntries(Object.entries(s.byKey).filter(([, reading]) => reading.account_id !== id)) }));
    await useSessions.getState().load(api);
  },
  reset: () => set({ list: [], loaded: false, orcaImport: null, health: null, appInfo: null, status: {}, pending: {}, setupOpen: false, targetProvider: null }),
}));
resetters.push(() => useAccounts.getState().reset());

/**
 * S-AC-17: a launch of `agent` refused because its account is signed out ("<e-mail>: Sign in to this account again.")
 * offers that account's Sign in again. It opens Settings › Accounts at the provider, where the sign-in shows its link and
 * code field, and starts the account row's own sign-in. The account is the provider's choice, which every launch uses,
 * found by its e-mail; the same e-mail of the other provider is never it. Any other error, or no such account, offers
 * nothing.
 */
export function signInAgainFor(error: DescribedError, agent: AgentKind | undefined): { action?: { label: string; onClick(): void } } {
  const email = error.code === "account_signed_out" ? /^(.+): Sign in to this account again\.$/.exec(error.detail)?.[1]?.toLowerCase() : undefined;
  if (!email || (agent !== "claude" && agent !== "codex")) return {};
  const same = useAccounts.getState().list.filter(a => a.provider === agent && a.label.toLowerCase() === email);
  const account = same.find(a => a.is_default) ?? (same.length === 1 ? same[0] : undefined);
  if (!account) return {};
  return { action: { label: t("accounts.signInAgain"), onClick: () => {
    useAccounts.setState({ targetProvider: account.provider });
    useUi.getState().openSettings("accounts");
    // its failure is flashed by login, as from the account's row
    void useAccounts.getState().login(account.provider, account.id).catch(() => {});
  } } };
}
