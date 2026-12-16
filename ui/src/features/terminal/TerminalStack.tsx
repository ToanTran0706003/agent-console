import "./terminal.css";
import { createContext, useContext, useLayoutEffect, useRef, useState, type Dispatch, type ReactNode, type SetStateAction } from "react";
import { createPortal } from "react-dom";
import { useShallow } from "zustand/react/shallow";
import { useSessions } from "../../state/sessions";
import { useTabs } from "../../state/tabs";
import { TerminalView } from "./TerminalView";
import { ErrorBoundary } from "../../app/ErrorBoundary";

/** The terminal views kept mounted, the shown one first: a terminal session's (`session:<id>`) and a terminal tab's (`tab:<id>`). */
export const KEEP_TERMINALS = 3;

const TAB = "tab:";
const SESSION = "session:";

export function TerminalStack({ id }: { id?: string }) {
  const [recent, setRecent] = useState<string[]>([]);
  const wanted = id === undefined ? recent : [id, ...recent.filter(key => key !== id)];
  const tabs = useTabs(useShallow(s => wanted.map(key => (key.startsWith(TAB) ? s.workspaces.flatMap(w => w.tabs).find(tab => tab.id === key.slice(TAB.length)) : undefined))));
  const sessions = useSessions(useShallow(s => wanted.map((key, i) => s.byId[key.startsWith(TAB) ? tabs[i]?.session_id ?? "" : key.slice(SESSION.length)])));
  // The stores already drop a deleted session, a pruned project and a closed tab.
  const kept = wanted.flatMap((key, i) => {
    const session = sessions[i];
    const tab = tabs[i];
    if (!session || (key.startsWith(TAB) ? !tab : session.mode !== "terminal")) return [];
    return [{ key, session, tab }];
  }).slice(0, KEEP_TERMINALS);
  if (kept.length !== recent.length || kept.some((view, index) => view.key !== recent[index])) {
    setRecent(kept.map(view => view.key));
  }

  return kept.map(({ key, session, tab }) => {
    const hidden = key !== id;
    return (
      <div key={key} className={hidden ? undefined : "chat-slot"} data-testid={hidden ? undefined : "terminal-slot"}
        hidden={hidden} inert={hidden} aria-hidden={hidden || undefined}>
        <ErrorBoundary fallback="inline"><TerminalView session={session} tab={tab} hidden={hidden} /></ErrorBoundary>
      </div>
    );
  });
}

type Slot = { node: HTMLDivElement; id: string };
const StackSlot = createContext<Dispatch<SetStateAction<Slot | null>> | null>(null);

/** The main chat and the meeting stage can replace each other. Keep one portal container across both. */
export function TerminalStackScope({ children }: { children: ReactNode }) {
  const [slot, setSlot] = useState<Slot | null>(null);
  const [host] = useState(() => {
    const node = document.createElement("div");
    node.className = "chat-slot";
    return node;
  });
  const parked = useRef<HTMLDivElement>(null);
  const target = slot?.node;
  useLayoutEffect(() => {
    (target ?? parked.current)?.appendChild(host);
  }, [host, target]);
  return (
    <StackSlot.Provider value={setSlot}>
      {children}
      <div hidden ref={parked} />
      {createPortal(<TerminalStack id={slot?.id} />, host)}
    </StackSlot.Provider>
  );
}

/** Where the stack's shown view goes: `id` is `session:<id>` for a terminal session, `tab:<id>` for a terminal tab (M27-T02). */
export function TerminalSlot({ id }: { id?: string }) {
  const setSlot = useContext(StackSlot);
  const node = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (!setSlot || !id || !node.current) return;
    const slot = { node: node.current, id };
    setSlot(slot);
    return () => setSlot(current => current === slot ? null : current);
  }, [id, setSlot]);

  if (!setSlot) return <TerminalStack id={id} />;
  return id ? <div className="chat-slot" ref={node} /> : null;
}
