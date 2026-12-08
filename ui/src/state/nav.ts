import { create } from "zustand";
import { useTabs } from "./tabs";
import { useSessions } from "./sessions";
import { resetters } from "./registry";

type History = { history: string[]; cursor: number; canBack: boolean; canForward: boolean };
const snapshot = (history: string[], cursor: number): History => ({
  history, cursor, canBack: cursor > 0, canForward: cursor >= 0 && cursor < history.length - 1,
});
export const useNav = create<History & {
  push(id: string): void; back(): string | null; forward(): string | null; reset(): void;
}>()((set, get) => {
  const step = (direction: number) => {
    prune();
    const { history, cursor } = get();
    const next = cursor + direction;
    if (next < 0 || next >= history.length) return null;
    set(snapshot(history, next));
    return history[next]!;
  };
  return {
    ...snapshot([], -1),
    push: id => {
      const { history, cursor } = get();
      // Opening the result of back/forward keeps the cursor; an ordinary new visit drops the forward branch.
      if (history[cursor] === id) return;
      const next = [...history.slice(0, cursor + 1), id].slice(-50);
      set(snapshot(next, next.length - 1));
    },
    back: () => step(-1), forward: () => step(1),
    reset: () => set(snapshot([], -1)),
  };
});

function prune() {
  const { history, cursor } = useNav.getState();
  // S-SH-5 (M28-T07): an entry is a session, and so its workspace; it stays while the session has a tab in any workspace
  const { workspaces, opening } = useTabs.getState();
  const open = new Set([...opening, ...workspaces.flatMap(w => w.tabs.filter(tab => tab.kind === "session").map(tab => tab.session_id))]);
  const sessions = useSessions.getState();
  const kept: string[] = [];
  let nextCursor = -1;
  history.forEach((id, index) => {
    if (!open.has(id) || (sessions.loaded && sessions.byId[id] === undefined)) return;
    if (kept.at(-1) !== id) kept.push(id);
    if (index <= cursor) nextCursor = kept.length - 1;
  });
  if (kept.length !== history.length) useNav.setState(snapshot(kept, nextCursor));
}
// Wire after module initialization: tabs imports flash/i18n, which imports ui and this store.
export function subscribeNav() {
  const offs = [useTabs.subscribe(prune), useSessions.subscribe(prune)];
  return () => offs.forEach(off => off());
}
resetters.push(() => useNav.getState().reset());
