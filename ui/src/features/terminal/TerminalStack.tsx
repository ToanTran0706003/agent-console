import { createContext, useContext, useLayoutEffect, useRef, useState, type Dispatch, type ReactNode, type SetStateAction } from "react";
import { createPortal } from "react-dom";
import { useShallow } from "zustand/react/shallow";
import type { Session } from "../../bindings/Session";
import { useSessions } from "../../state/sessions";
import { TerminalView } from "./TerminalView";
import { ErrorBoundary } from "../../app/ErrorBoundary";

export const KEEP_TERMINALS = 3;

export function TerminalStack({ sessionId }: { sessionId?: string }) {
  const [recent, setRecent] = useState<string[]>([]);
  const sessions = useSessions(useShallow(s => recent.map(id => s.byId[id])));
  const current = useSessions(s => sessionId ? s.byId[sessionId] : undefined);
  const active = current?.mode === "terminal" ? current : undefined;
  // The store already handles both session removal and project pruning.
  const kept = sessions.filter((session): session is Session => session?.mode === "terminal");
  if (active && active.id !== kept[0]?.id) {
    const previous = kept.findIndex(session => session.id === active.id);
    if (previous !== -1) kept.splice(previous, 1);
    kept.unshift(active);
    kept.length = Math.min(kept.length, KEEP_TERMINALS);
  }
  if (kept.length !== recent.length || kept.some((session, index) => session.id !== recent[index])) {
    setRecent(kept.map(session => session.id));
  }

  return kept.map(session => {
    const hidden = session.id !== active?.id;
    return (
      <div key={session.id} className={hidden ? undefined : "chat-slot"} data-testid={hidden ? undefined : "terminal-slot"}
        hidden={hidden} inert={hidden} aria-hidden={hidden || undefined}>
        <ErrorBoundary fallback="inline"><TerminalView session={session} hidden={hidden} /></ErrorBoundary>
      </div>
    );
  });
}

type Slot = { node: HTMLDivElement; sessionId: string };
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
      {createPortal(<TerminalStack sessionId={slot?.sessionId} />, host)}
    </StackSlot.Provider>
  );
}

export function TerminalSlot({ sessionId }: { sessionId?: string }) {
  const setSlot = useContext(StackSlot);
  const node = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (!setSlot || !sessionId || !node.current) return;
    const slot = { node: node.current, sessionId };
    setSlot(slot);
    return () => setSlot(current => current === slot ? null : current);
  }, [sessionId, setSlot]);

  if (!setSlot) return <TerminalStack sessionId={sessionId} />;
  return sessionId ? <div className="chat-slot" ref={node} /> : null;
}
