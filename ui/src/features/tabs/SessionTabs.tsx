import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type WheelEvent } from "react";
import type { TabRef } from "../../bindings/TabRef";
import { useT } from "../../i18n";
import { resetters } from "../../state/registry";
import { useSessions } from "../../state/sessions";
import { useTabs } from "../../state/tabs";
import { shownTabKey, tabKey, useUi } from "../../state/ui";
import { BulkSleepDialogs } from "../sidebar/bulkSleep";
import { SleepConfirm } from "../sidebar/SleepConfirm";
import { runningWorkers } from "../sidebar/SessionMenu";
import { StopLeadDialog } from "../team/StopLeadDialog";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { requestCloseTab, sleepThenClose, stopLeadThenClose, useClosing } from "./closing";
import { CloseTerminalDialog, closeTerminals } from "./CloseTerminal";
import { FileTab } from "./FileTab";
import { useTabDrag } from "./reorder";
import { SessionTab } from "./SessionTab";
import { TabMenu } from "./TabMenu";
import { TerminalTab } from "./TerminalTab";
import { TabSwitcher } from "./TabSwitcher";
import "./tabs.css";

/** The open session's workers, counted live while the question about them is open (S-TEAM-9). */
function StopLead({ id }: { id: string }) {
  const n = useSessions(s => runningWorkers(s.byId, id).length);
  return <StopLeadDialog n={n} onClose={() => useClosing.setState({ asking: null })} onChoose={stopWorkers => { void stopLeadThenClose(id, stopWorkers); }} />;
}

/** Each workspace's strip scroll position (M28-T07), for its return; this run only. */
const scrolls = new Map<string, number>();
resetters.push(() => scrolls.clear());

/** What the strip hides (M28-T09): whether it overflows, and whether tabs are out of view before and after it (the buttons' ends). */
type Edges = { overflow: boolean; before: boolean; after: boolean };
const FITS: Edges = { overflow: false, before: false, after: false };

/**
 * The tabs of the open workspace, in the title bar (S-SH-4, M28-T07). A click opens the session; × (and middle-click, Delete, the
 * palette's "Đóng tab") puts it to sleep as Sleep does, through the same questions, and then removes the tab. A file or diff tab
 * (M28-T08) shows its file, a terminal tab (M27-T02) its shell; closing one only removes it (a terminal's shell ends with it).
 */
export function SessionTabs() {
  const t = useT();
  const all = useTabs(s => s.strip);
  const workspace = useTabs(s => s.current);
  // a tab is drawn only for a session that exists; the key is a string, so it only changes when a session comes or goes
  const known = useSessions(s => all.filter(tab => Object.hasOwn(s.byId, tab.session_id)).map(tab => tab.id).join("\n"));
  const shown = useUi(shownTabKey);
  const asking = useClosing(s => s.asking);
  // the menu's tab, by tab id
  const [menu, setMenu] = useState<{ id: string; anchor: HTMLButtonElement } | null>(null);
  const openMenu = useCallback((id: string, anchor: HTMLButtonElement) => setMenu({ id, anchor }), []);
  // opening a tab, by a click on it while its menu is open too, closes the menu
  const openTab = useCallback((id: string) => {
    setMenu(null);
    useUi.getState().openSession(id);
  }, []);
  const openFile = useCallback((tab: TabRef) => {
    setMenu(null);
    useUi.getState().openTab(tab);
  }, []);
  const closeFile = useCallback((tab: TabRef) => useUi.getState().closeFileTabs([tab.id]), []);
  const closeTerminal = useCallback((tab: TabRef) => closeTerminals([tab.id]), []);
  const strip = useRef<HTMLDivElement>(null);
  const [edges, setEdges] = useState(FITS);
  const drag = useTabDrag();
  const drawn = new Set(known ? known.split("\n") : []);
  const tabs = all.filter(tab => drawn.has(tab.id));
  const selectedId = tabs.find(tab => tabKey(tab) === shown)?.id ?? null;
  // one tab stop: the selected tab, or the first one while another screen is open
  const tabbable = selectedId ?? tabs[0]?.id;
  const menuTab = menu ? tabs.find(tab => tab.id === menu.id) : undefined;

  // another workspace's strip comes back where it was left; the selected tab's scroll below runs after this
  useLayoutEffect(() => {
    if (strip.current) strip.current.scrollLeft = workspace === null ? 0 : scrolls.get(workspace) ?? 0;
  }, [workspace]);
  // M28-T09: the scroll buttons follow what the strip hides: on a scroll, a resize of the strip or of a tab, a tab more or less
  const measure = useCallback(() => {
    const element = strip.current;
    if (!element) return;
    const hidden = element.scrollWidth - element.clientWidth;
    const next = hidden > 1 ? { overflow: true, before: element.scrollLeft > 1, after: element.scrollLeft < hidden - 1 } : FITS;
    setEdges(edges => (edges.overflow === next.overflow && edges.before === next.before && edges.after === next.after ? edges : next));
  }, []);
  useLayoutEffect(measure, [measure, known, workspace]);
  useEffect(() => {
    const element = strip.current;
    if (!element || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    for (const tab of element.children) observer.observe(tab);
    return () => observer.disconnect();
  }, [measure, known]);
  const onScroll = () => {
    if (workspace !== null && strip.current) scrolls.set(workspace, strip.current.scrollLeft);
    measure();
  };
  // a button moves the strip by three quarters of its width (at least 120 px)
  const scrollStrip = (direction: 1 | -1) => {
    const element = strip.current;
    const still = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    element?.scrollBy?.({ left: direction * Math.max(120, element.clientWidth * 0.75), behavior: still ? "auto" : "smooth" });
  };

  // the selected tab stays in view when there are more tabs than the bar has room for; the scroll buttons coming in take room from the
  // strip, so their arrival puts it in view again (M28-T10)
  useEffect(() => {
    if (selectedId === null) return;
    strip.current?.querySelector<HTMLElement>(`[data-tab-id="${CSS.escape(selectedId)}"]`)?.scrollIntoView?.({ inline: "nearest", block: "nearest" });
  }, [selectedId, known, edges.overflow]);

  // a tab that goes while its menu is open (a background Sleep closed it) takes the menu with it; the lost focus goes back to the strip
  useEffect(() => {
    if (!menu || menuTab) return;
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

  const scrollButton = (direction: 1 | -1) => {
    const label = t(direction === 1 ? "tabs.scrollRight" : "tabs.scrollLeft");
    return <Tooltip content={label} side="bottom">
      <button type="button" className="btn btn-ghost btn-icon-xs tab-strip-scroll" aria-label={label}
        disabled={direction === 1 ? !edges.after : !edges.before} onClick={() => scrollStrip(direction)}>
        <Icon name={direction === 1 ? "chevr" : "chevl"} size={12} />
      </button>
    </Tooltip>;
  };

  return <>
    <div className="tab-strip">
      {edges.overflow && scrollButton(-1)}
      <div className="session-tabs" role="tablist" aria-label={t("tabs.stripLabel")} aria-orientation="horizontal" ref={strip}
        onKeyDown={move} onWheel={wheel} onScroll={onScroll} {...drag}>
        {tabs.map(tab => tab.kind === "session"
          ? <SessionTab key={tab.id} id={tab.session_id} tabId={tab.id} selected={tab.id === selectedId} tabbable={tab.id === tabbable} onOpen={openTab} onClose={requestCloseTab} onMenu={openMenu} />
          : tab.kind === "terminal"
            ? <TerminalTab key={tab.id} tab={tab} selected={tab.id === selectedId} tabbable={tab.id === tabbable} onOpen={openFile} onClose={closeTerminal} onMenu={openMenu} />
            : <FileTab key={tab.id} tab={tab} selected={tab.id === selectedId} tabbable={tab.id === tabbable} onOpen={openFile} onClose={closeFile} onMenu={openMenu} />)}
      </div>
      {edges.overflow && scrollButton(1)}
    </div>
    <TabSwitcher />
    {menu && menuTab && <TabMenu tab={menuTab} anchor={menu.anchor} onClose={() => setMenu(null)} />}
    <BulkSleepDialogs source="tabs" />
    {asking?.kind === "sleep" ? <SleepConfirm text={asking.text && t(asking.text)} onClose={() => useClosing.setState({ asking: null })} onConfirm={() => { void sleepThenClose(asking.id); }} /> : null}
    {asking?.kind === "stop" ? <StopLead id={asking.id} /> : null}
    <CloseTerminalDialog />
  </>;
}
