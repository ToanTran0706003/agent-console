import { useEffect, useLayoutEffect, useState, type RefObject } from "react";
import { createPortal } from "react-dom";
import type { Session } from "../bindings/Session";
import type { TabRef } from "../bindings/TabRef";
import { ErrorBoundary } from "../app/ErrorBoundary";
import { shellEnded } from "../features/tabs/terminalShells";
import { useTerminalCloses } from "../features/tabs/CloseTerminal";
import { describeError } from "../ipc/errorText";
import { flash } from "../ui/flash";
import { useApi } from "../ipc/context";
import { useSessions } from "../state/sessions";
import { useTabs } from "../state/tabs";
import { useUi } from "../state/ui";
import { useT } from "../i18n";
import { Modal } from "../ui/Modal";
import { TerminalPane } from "./TerminalPane";

type Root = RefObject<HTMLDivElement | null>;

export function TerminalTabs({ root, visible, focused }: { root: Root; visible: (string | null)[]; focused?: string }) {
  const api = useApi();
  const sessions = useSessions(s => s.byId);
  const workspaces = useTabs(s => s.workspaces);
  const [recent, keep] = useState<string[]>([]);
  const tabs = workspaces.flatMap(w => w.tabs).filter(tab => tab.kind === "terminal" ||
    (tab.kind === "session" && sessions[tab.session_id]?.mode === "terminal"));
  const shown = tabs.filter(tab => visible.includes(tab.id)).map(tab => tab.id);
  const ids = shown.concat(recent.filter(id => !shown.includes(id) && tabs.some(tab => tab.id === id))).slice(0, Math.max(3, shown.length));
  if (ids.length !== recent.length || ids.some((id, i) => recent[i] !== id)) keep(ids);
  const sessionId = tabs.find(tab => tab.id === focused)?.session_id;
  useEffect(() => api.on("term-ended", shellEnded), [api]);
  useEffect(() => {
    if (sessionId) void api.sessionFocus(sessionId).catch(e => flash(describeError(e)));
  }, [api, sessionId]);
  return <>
    {ids.map(id => {
      const tab = tabs.find(t => t.id === id)!;
      const session = sessions[tab.session_id];
      return session && <Owner key={id} root={root} tab={tab} session={session} hidden={!shown.includes(id)} active={focused === id} />;
    })}
    <RunningWork />
  </>;
}

// React owns the portal, while the layout can replace the destination on any split or move.
function Owner({ root, tab, session, hidden, active }: {
  root: Root; tab: TabRef; session: Session; hidden: boolean; active: boolean;
}) {
  const [container] = useState(() => document.createElement("div"));
  useLayoutEffect(() => {
    const slot = Array.from(root.current?.querySelectorAll<HTMLElement>("[data-terminal]") ?? [])
      .find(el => el.dataset.terminal === tab.id);
    if (!slot) container.remove();
    else if (container.parentElement !== slot) slot.appendChild(container);
  });
  useLayoutEffect(() => () => container.remove(), [container]);
  const activate = () => { if (!active && !hidden) useUi.getState().openTab(tab); };
  return createPortal(<div className="terminal-pane" onPointerDownCapture={activate} onFocusCapture={activate}>
    <ErrorBoundary fallback="inline"><TerminalPane session={session} tab={tab.kind === "terminal" ? tab : undefined}
      hidden={hidden} active={active && !hidden} /></ErrorBoundary>
  </div>, container);
}

function RunningWork() {
  const t = useT();
  const id = useTerminalCloses(q => q[0]);
  const tab = useTabs(s => s.workspaces.flatMap(w => w.tabs).find(x => x.id === id));
  function answer(stop: boolean) {
    if (!id || useTerminalCloses.getState()[0] !== id) return;
    useTerminalCloses.setState(q => q.slice(1), true);
    if (stop && tab) useUi.getState().closeFileTabs([id]);
  }
  useEffect(() => { if (id && !tab) answer(false); }, [id, tab]);
  if (!tab) return null;
  return <Modal variant="palette" role="alertdialog" title={t("term.stopTitle")} onClose={() => answer(false)}>
    <div className="session-create">
      <h2>{t("term.stopTitle")}</h2>
      <span>{t("next.terminal.runningWork", { n: tab.target ?? "" })}</span>
      <div className="create-row create-end">
        <button autoFocus onClick={() => answer(false)}>{t("common.cancel")}</button>
        <button className="danger" onClick={() => answer(true)}>{t("term.stopAndClose")}</button>
      </div>
    </div>
  </Modal>;
}
