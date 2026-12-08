import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type WheelEvent } from "react";
import { useT } from "../../i18n";
import { resetters } from "../../state/registry";
import { useSessions } from "../../state/sessions";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { BulkSleepDialogs } from "../sidebar/bulkSleep";
import { SleepConfirm } from "../sidebar/SleepConfirm";
import { runningWorkers } from "../sidebar/SessionMenu";
import { StopLeadDialog } from "../team/StopLeadDialog";
import { requestCloseTab, sleepThenClose, stopLeadThenClose, useClosing } from "./closing";
import { useTabDrag } from "./reorder";
import { SessionTab } from "./SessionTab";
import { TabMenu } from "./TabMenu";
import "./tabs.css";

/** The open session's workers, counted live while the question about them is open (S-TEAM-9). */
function StopLead({ id }: { id: string }) {
  const n = useSessions(s => runningWorkers(s.byId, id).length);
  return <StopLeadDialog n={n} onClose={() => useClosing.setState({ asking: null })} onChoose={stopWorkers => { void stopLeadThenClose(id, stopWorkers); }} />;
}

/** Each workspace's strip scroll position (M28-T07), for its return; this run only. */
const scrolls = new Map<string, number>();
resetters.push(() => scrolls.clear());

/**
 * The tabs of the open workspace, in the title bar (S-SH-4, M28-T07). A click opens the session; × (and middle-click, Delete, the
 * palette's "Đóng tab") puts it to sleep as Sleep does, through the same questions, and then removes the tab.
 */
export function SessionTabs() {
  const t = useT();
  const ids = useTabs(s => s.tabs);
  const workspace = useTabs(s => s.current);
  // a tab is drawn only for a session that exists; the key is a string, so it only changes when a session comes or goes
  const known = useSessions(s => ids.filter(id => Object.hasOwn(s.byId, id)).join("\n"));
  const selectedId = useUi(s => (s.view === "chat" ? s.currentSessionId : null));
  const asking = useClosing(s => s.asking);
  const [menu, setMenu] = useState<{ id: string; anchor: HTMLButtonElement } | null>(null);
  const openMenu = useCallback((id: string, anchor: HTMLButtonElement) => setMenu({ id, anchor }), []);
  // opening a tab, by a click on it while its menu is open too, closes the menu
  const openTab = useCallback((id: string) => {
    setMenu(null);
    useUi.getState().openSession(id);
  }, []);
  const strip = useRef<HTMLDivElement>(null);
  const drag = useTabDrag();
  const tabs = known ? known.split("\n") : [];
  // one tab stop: the selected tab, or the first one while another screen is open
  const tabbable = selectedId !== null && tabs.includes(selectedId) ? selectedId : tabs[0];

  // another workspace's strip comes back where it was left; the selected tab's scroll below runs after this
  useLayoutEffect(() => {
    if (strip.current) strip.current.scrollLeft = workspace === null ? 0 : scrolls.get(workspace) ?? 0;
  }, [workspace]);
  const remember = () => { if (workspace !== null && strip.current) scrolls.set(workspace, strip.current.scrollLeft); };

  // the selected tab stays in view when there are more tabs than the bar has room for
  useEffect(() => {
    if (selectedId === null) return;
    strip.current?.querySelector<HTMLElement>(`[data-tab-session="${CSS.escape(selectedId)}"]`)?.scrollIntoView?.({ inline: "nearest", block: "nearest" });
  }, [selectedId, known]);

  // a tab that goes while its menu is open (a background Sleep closed it) takes the menu with it; the lost focus goes back to the strip
  useEffect(() => {
    if (!menu || tabs.includes(menu.id)) return;
    setMenu(null);
    if (document.activeElement === null || document.activeElement === document.body) {
      strip.current?.querySelector<HTMLElement>('[role=tab][tabindex="0"]')?.focus({ preventScroll: true });
    }
  }, [menu, known]);

  // arrows, Home and End move the focus; Enter or Space (the button's own click) opens, Delete closes
  const move = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    const list = [...event.currentTarget.querySelectorAll<HTMLElement>("[role=tab]")];
    const index = list.indexOf(document.activeElement as HTMLElement);
    if (index === -1) return;
    const target = event.key === "ArrowRight" ? (index + 1) % list.length
      : event.key === "ArrowLeft" ? (index + list.length - 1) % list.length
      : event.key === "Home" ? 0 : event.key === "End" ? list.length - 1 : null;
    if (target === null) return;
    event.preventDefault();
    list[target]!.focus();
  };
  // the wheel over the strip scrolls it sideways; Ctrl + wheel is the interface scale's (T26)
  const wheel = (event: WheelEvent<HTMLDivElement>) => {
    if (event.ctrlKey || event.deltaY === 0 || !strip.current) return;
    strip.current.scrollLeft += event.deltaY;
  };

  return <>
    <div className="session-tabs" role="tablist" aria-label={t("tabs.label")} aria-orientation="horizontal" ref={strip} onKeyDown={move} onWheel={wheel} onScroll={remember} {...drag}>
      {tabs.map(id => <SessionTab key={id} id={id} selected={id === selectedId} tabbable={id === tabbable} onOpen={openTab} onClose={requestCloseTab} onMenu={openMenu} />)}
    </div>
    {menu && tabs.includes(menu.id) && <TabMenu id={menu.id} anchor={menu.anchor} onClose={() => setMenu(null)} />}
    <BulkSleepDialogs source="tabs" />
    {asking?.kind === "sleep" ? <SleepConfirm onClose={() => useClosing.setState({ asking: null })} onConfirm={() => { void sleepThenClose(asking.id); }} /> : null}
    {asking?.kind === "stop" ? <StopLead id={asking.id} /> : null}
  </>;
}
