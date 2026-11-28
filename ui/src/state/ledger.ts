import { create } from "zustand";
import type { LedgerBadge } from "../bindings/LedgerBadge";
import type { Api } from "../ipc/api";
import { describeError } from "../ipc/errorText";
import { flash } from "../ui/flash";
import { resetters } from "./registry";

export const LEDGER_REFRESH_MS = 500;

type LedgerState = {
  badges: Record<string, LedgerBadge>;
  load(api: Api): Promise<void>;
  reviewSessionId: string | null;
  openReview(id: string): void;
  closeReview(): void;
};

export const useLedger = create<LedgerState>()(set => ({
  badges: {},
  load: async api => {
    const badges = await api.ledgerBadges();
    set({ badges: Object.fromEntries(badges.map(b => [b.session_id, b])) });
  },
  reviewSessionId: null,
  openReview: id => set({ reviewSessionId: id }),
  closeReview: () => set({ reviewSessionId: null }),
}));

resetters.push(() => useLedger.setState({ badges: {}, reviewSessionId: null }));

/** Startup and event subscriptions live together so App only mounts the review dialog. */
export function subscribeLedger(api: Api): () => void {
  let live = true;
  let generation = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let trailing = false;
  const refresh = () => {
    const request = ++generation;
    void api.ledgerBadges().then(badges => {
      if (live && request === generation) useLedger.setState({ badges: Object.fromEntries(badges.map(b => [b.session_id, b])) });
    }, error => { if (live && request === generation) flash(describeError(error), { key: "ledger-badges" }); });
  };
  const sessionChanged = () => {
    if (timer !== undefined) { trailing = true; return; }
    refresh();
    timer = setTimeout(() => {
      timer = undefined;
      if (trailing) { trailing = false; refresh(); }
    }, LEDGER_REFRESH_MS);
  };
  const offs = [
    api.on("ledger-changed", badge => {
      ++generation; // An older full snapshot must not overwrite this newer event.
      useLedger.setState(s => ({ badges: { ...s.badges, [badge.session_id]: badge } }));
    }),
    api.on("session-changed", sessionChanged),
    api.on("projects-changed", refresh),
    api.on("session-removed", ({ id }) => {
      ++generation;
      useLedger.setState(s => ({
        badges: Object.fromEntries(Object.entries(s.badges).filter(([key]) => key !== id)),
        reviewSessionId: s.reviewSessionId === id ? null : s.reviewSessionId,
      }));
    }),
  ];
  refresh();
  return () => { live = false; clearTimeout(timer); for (const off of offs) off(); };
}
