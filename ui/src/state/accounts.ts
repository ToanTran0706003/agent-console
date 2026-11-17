import { create } from "zustand";
import type { Account } from "../bindings/Account";
import type { AuthStatus } from "../bindings/AuthStatus";
import type { HealthReport } from "../bindings/HealthReport";
import type { Provider } from "../bindings/Provider";
import { currentApi } from "../ipc/context";
import { statusKey } from "../ipc/seed";
import { resetters } from "./registry";
import { useSessions } from "./sessions";

export { statusKey };

/** What a login's status is while it is read, and when it could not be read at all. */
export type StatusEntry = AuthStatus | "checking" | "failed";

/**
 * The dialogs of the accounts feature. One at a time: `login` is the CLI's own sign-in in a terminal, `add` makes a
 * login of its own for another account, `pick` chooses the default account of a provider or, with `sessionId`, the
 * account of one session.
 */
export type AccountDialog =
  | { kind: "login"; provider: Provider; configDir: string | null; label: string }
  | { kind: "add" }
  | { kind: "pick"; provider: Provider; sessionId?: string };

type AccountsState = {
  list: Account[];
  loaded: boolean;
  /** Which tools are installed (the welcome flow and the account rows say "not installed" from it); `null` until it is read, and when it could not be. */
  health: HealthReport | null;
  status: Record<string, StatusEntry>;
  dialog: AccountDialog | null;
  /** The welcome flow was asked for ("Run setup again"); on a first run `settings.onboarding_done` opens it instead. */
  setupOpen: boolean;
  openDialog(dialog: AccountDialog): void;
  closeDialog(): void;
  openSetup(): void;
  closeSetup(): void;
  /** Reads the accounts, once. */
  load(): Promise<void>;
  /** Every account command answers with the whole list. */
  set(list: Account[]): void;
  /** Reads who is logged in under this login (the CLI starts, so it takes a moment): "checking" meanwhile. */
  check(provider: Provider, configDir: string | null): Promise<void>;
  /** Reads every login the accounts use (of one provider, or all), once per login folder. */
  checkAccounts(provider?: Provider): Promise<void>;
  /** Asks which tools are installed (it starts each of them for its version). */
  refreshHealth(): Promise<void>;
  /** Makes the account its provider's default. Sessions that followed the default were pinned to the old one by the core, so they are read again. */
  setDefault(id: string): Promise<void>;
  remove(id: string): Promise<void>;
  reset(): void;
};

export const useAccounts = create<AccountsState>()((set, get) => ({
  list: [],
  loaded: false,
  health: null,
  status: {},
  dialog: null,
  setupOpen: false,
  openDialog: dialog => set({ dialog }),
  closeDialog: () => set({ dialog: null }),
  openSetup: () => set({ setupOpen: true }),
  closeSetup: () => set({ setupOpen: false }),
  load: async () => {
    if (get().loaded) return;
    set({ list: await currentApi().accountsList(), loaded: true });
  },
  set: list => set({ list, loaded: true }),
  check: async (provider, configDir) => {
    const key = statusKey(provider, configDir);
    set(s => ({ status: { ...s.status, [key]: "checking" } }));
    let entry: StatusEntry;
    try {
      entry = await currentApi().authStatus(provider, configDir);
    } catch {
      entry = "failed";
    }
    set(s => ({ status: { ...s.status, [key]: entry } }));
  },
  checkAccounts: async provider => {
    const seen = new Set<string>();
    const reads = get().list.filter(a => provider === undefined || a.provider === provider).flatMap(a => {
      const key = statusKey(a.provider, a.config_dir);
      if (seen.has(key)) return [];
      seen.add(key);
      return [get().check(a.provider, a.config_dir)];
    });
    await Promise.all(reads);
  },
  refreshHealth: async () => {
    set({ health: await currentApi().healthCheck().catch(() => null) });
  },
  setDefault: async id => {
    const api = currentApi();
    set({ list: await api.accountSetDefault(id) });
    await useSessions.getState().load(api);
  },
  remove: async id => {
    const api = currentApi();
    set({ list: await api.accountRemove(id) });
    // the core sets the account of the sessions on it to none
    await useSessions.getState().load(api);
  },
  reset: () => set({ list: [], loaded: false, health: null, status: {}, dialog: null, setupOpen: false }),
}));

resetters.push(() => useAccounts.getState().reset());
