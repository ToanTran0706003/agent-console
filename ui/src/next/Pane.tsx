import { useChanges } from "../state/changes";
import { reconcile as reconcileDiff } from "../features/changes/diff";
import { DiffPage } from "./DiffPage";
import { FilePage } from "../features/files/FilePage";
import { Chat } from "./Chat";
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import type { Session } from "../bindings/Session";
import type { TabRef } from "../bindings/TabRef";
import { useT } from "../i18n";
import { useSessions } from "../state/sessions";
import { useTabs, type Workspace } from "../state/tabs";
import { tabPath, useUi, viewerOf } from "../state/ui";
import { composing } from "../ui/hotkeys";
import { Icon } from "../ui/Icon";
import { StateGlyph } from "../ui/StateGlyph";
import { Menu, type MenuItem } from "../ui/Menu";
import { Tooltip } from "../ui/Tooltip";
import { absolutePath } from "../features/files/tree";
import { leaves, move, reconcile, resize, split, type Branch, type Layout, type Leaf, type Node } from "./panes";
import { closeTerminals } from "../features/tabs/CloseTerminal";
import { TerminalTabs } from "./TerminalTabs";
import { Actions } from "./Actions";
import type { Action } from "./shortcuts";
import { ProviderMark } from "./ProviderMark";

const empty = reconcile(undefined, [], null);
function removeEmptyPane(node: Node, key: string): Node | null {
  if ("ids" in node) return node.key === key ? null : node;
  const first = removeEmptyPane(node.first, key);
  const second = removeEmptyPane(node.second, key);
  return first && second ? { ...node, first, second } : first ?? second;
}

export type CreationTarget = { workspace: string | null; leaf: string; sessionId?: string };
export function Pane({ frame, tabActions, finding, closeFind, start, focusedTarget, pendingCreation, created, onCreatedFocus }: {
  frame: Action[];
  tabActions: (session?: Session, target?: CreationTarget) => [Action, Action, Action];
  finding?: string;
  closeFind: () => void;
  start: Action;
  focusedTarget: RefObject<CreationTarget>;
  pendingCreation?: { title: string; target: CreationTarget };
  created?: { id: string; target: CreationTarget };
  onCreatedFocus: () => void;
}) {
  const t = useT();
  const workspace = useTabs(s => s.workspaces.find(w => w.key === s.current));
  const changes = useChanges(s => s.bySession);
  const sessions = useSessions(s => s.byId);
  const [saved, setSaved] = useState<{ workspace?: Workspace; layouts: Map<string, Layout> }>({ layouts: new Map() });
  const drag = useRef<{ id: string; workspace: string } | null>(null);
  const [dragging, setDragging] = useState(false);
  const [anchor, setAnchor] = useState<HTMLButtonElement>();
  const [paneMenu, setPaneMenu] = useState<{ key: string; anchor: HTMLButtonElement }>();
  const [newMenu, setNewMenu] = useState<string>();
  const [over, setOver] = useState<string | null>(null);
  const tabs = workspace?.tabs ?? [];
  const ids = tabs.map(tab => tab.id);
  const layout = workspace ? saved.layouts.get(workspace.key) ?? empty : empty;
  const commit = (next: Layout) => {
    if (workspace) setSaved({ workspace, layouts: new Map(saved.layouts).set(workspace.key, next) });
  };
  // Keep only membership and focus here. The store owns order, pins and reconciliation after failed writes.
  if (workspace !== saved.workspace) {
    const layouts = new Map(saved.layouts);
    if (workspace) {
      const existing = layouts.get(workspace.key);
      const target = created?.target;
      const createdIsActive = created && tabs.some(tab =>
        tab.id === workspace.active && tab.kind === "session" && tab.session_id === created.id);
      const focus = createdIsActive && target?.workspace === workspace.key && existing &&
        leaves(existing.tree).some(leaf => leaf.key === target.leaf) ? { ...existing, focus: target.leaf } : existing;
      layouts.set(workspace.key, reconcile(focus, ids, workspace.active));
    }
    for (const key of layouts.keys()) if (!useTabs.getState().workspaces.some(w => w.key === key)) layouts.delete(key);
    setSaved({ workspace, layouts });
  }
  const items = leaves(layout.tree);
  const restoreFocus = useRef(false);
  const root = useRef<HTMLDivElement>(null);
  const workspaceKey = workspace?.key ?? null;
  const pendingLeaf = pendingCreation?.target.workspace === workspaceKey
    ? items.find(item => item.key === pendingCreation.target.leaf) ?? items.find(item => item.key === layout.focus)
    : undefined;
  useLayoutEffect(() => {
    const strips = [...root.current!.querySelectorAll<HTMLElement>(".strip[data-tauri-drag-region]")];
    const controls = root.current!.closest(".desktop")?.querySelector<HTMLElement>(".right-tools");
    if (!controls) return;
    function reserve() {
      const boundary = controls!.getBoundingClientRect().left;
      // An uneven split can put the window controls above more than one pane.
      for (const strip of strips) {
        const bounds = strip.getBoundingClientRect();
        const overlap = Math.max(4, Math.min(bounds.width, bounds.right - boundary));
        strip.style.setProperty("--strip-window-reserve", `${overlap}px`);
      }
    }
    reserve();
    const observer = new ResizeObserver(reserve);
    for (const strip of strips) observer.observe(strip);
    observer.observe(controls);
    window.addEventListener("resize", reserve);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", reserve);
    };
  }, [layout.tree, workspaceKey]);
  useLayoutEffect(() => {
    const cleanups = [...root.current!.querySelectorAll<HTMLElement>(".strip [role=tablist]")].map(list => {
      const update = () => {
        list.toggleAttribute("data-fade-start", list.scrollLeft > 1);
        list.toggleAttribute("data-fade-end", list.scrollWidth - list.clientWidth - list.scrollLeft > 1);
      };
      const wheel = (event: WheelEvent) => {
        if (!event.deltaY || list.scrollWidth <= list.clientWidth) return;
        event.preventDefault();
        list.scrollLeft += event.deltaY * (event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? list.clientWidth : 1);
      };
      const observer = new ResizeObserver(update);
      observer.observe(list);
      for (const tab of list.children) observer.observe(tab);
      list.addEventListener("scroll", update);
      list.addEventListener("wheel", wheel, { passive: false });
      update();
      return () => {
        observer.disconnect();
        list.removeEventListener("scroll", update);
        list.removeEventListener("wheel", wheel);
      };
    });
    return () => cleanups.forEach(cleanup => cleanup());
  }, [layout.tree, workspaceKey]);
  useEffect(() => {
    if (pendingLeaf) root.current?.querySelector<HTMLElement>(".pending-pane")?.focus();
  }, [pendingLeaf?.key, pendingCreation]);
  useLayoutEffect(() => {
    const tab = created && tabs.find(tab => tab.kind === "session" && tab.session_id === created.id && tab.id === workspace?.active);
    if (!tab) return;
    const stripTab = Array.from(root.current?.querySelectorAll<HTMLElement>("[data-tab]") ?? [])
      .find(element => element.dataset.tab === tab.id);
    const element = stripTab?.querySelector<HTMLElement>('[role="tab"]');
    if (element) {
      element.focus();
      onCreatedFocus();
    }
  });
  useLayoutEffect(() => {
    if (restoreFocus.current) {
      restoreFocus.current = false;
      const focused = root.current?.querySelector<HTMLElement>('[data-focused="true"]');
      (focused?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]') ??
        focused?.querySelector<HTMLElement>('[role="tabpanel"]'))?.focus();
    }
    root.current?.querySelectorAll<HTMLElement>('.tab[data-active="true"]').forEach(tab =>
      tab.scrollIntoView?.({ block: "nearest", inline: "nearest" }));
  }, [layout, workspace]);
  useLayoutEffect(() => {
    drag.current = null;
    setDragging(false);
    setOver(null);
    setPaneMenu(undefined);
    setNewMenu(undefined);
  }, [workspace?.key]);

  function diffTitle(tab: TabRef) {
    const item = viewerOf(tab);
    if (item.kind !== "diff") return "";
    const status = changes[tab.session_id]?.status;
    const side = status ? reconcileDiff(item, status)?.group ?? item.group : item.group;
    return t("changes.group." + side) + " · " + item.path.split("/").pop();
  }
  function activate(item: Leaf, id = item.active) {
    const tab = tabs.find(tab => tab.id === id);
    if (tab && (workspace?.active !== id || layout.focus !== item.key)) useUi.getState().openTab(tab);
    else if (layout.focus !== item.key) commit({ tree: layout.tree, focus: item.key });
  }
  function close(...targets: TabRef[]) {
    const closable = targets.filter(tab => !tab.pinned);
    if (!closable.length) return;
    restoreFocus.current = true;
    const sessionIds = closable.filter(tab => tab.kind === "session").map(tab => tab.session_id);
    const terminalIds = closable.filter(tab => tab.kind === "terminal").map(tab => tab.id);
    const fileIds = closable.filter(tab => tab.kind === "file" || tab.kind === "diff").map(tab => tab.id);
    if (sessionIds.length) useUi.getState().closeTabs(sessionIds);
    if (terminalIds.length) closeTerminals(terminalIds);
    if (fileIds.length) useUi.getState().closeFileTabs(fileIds);
  }
  function transfer(id: string, target: string, before?: string) {
    const tab = tabs.find(tab => tab.id === id);
    if (!tab) return;
    const next = move(layout, id, target);
    const dest = leaves(next.tree).find(l => l.key === target);
    if (!dest) return;
    restoreFocus.current = true;
    const index = before ? ids.indexOf(before) : Math.max(...dest.ids.filter(key => key !== id).map(key => ids.indexOf(key)));
    if (index >= 0) useTabs.getState().move(id, index);
    commit(reconcile(next, useTabs.getState().strip.map(t => t.id), id));
    useUi.getState().openTab(tab);
  }
  function tabKey(event: KeyboardEvent<HTMLButtonElement>, tab: TabRef, item: Leaf) {
    if (composing(event)) return;
    if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
      event.preventDefault();
      setAnchor(event.currentTarget);
      return;
    }
    const step = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
    if (step) {
      event.preventDefault();
      const index = item.ids.indexOf(tab.id);
      const target = item.ids[(index + step + item.ids.length) % item.ids.length]!;
      if (event.ctrlKey && event.shiftKey) useTabs.getState().move(tab.id, ids.indexOf(target));
      else event.currentTarget.closest('[role="tablist"]')?.querySelectorAll<HTMLButtonElement>('[role="tab"]')[(index + step + item.ids.length) % item.ids.length]?.focus();
    } else if (event.key === "Delete") {
      event.preventDefault();
      close(tab);
    }
  }

  function splitPane(node: Leaf, axis: "right" | "down") {
    const active = tabs.find(tab => tab.id === node.active);
    if (!active) return;
    if (active.id !== workspace?.active) useUi.getState().openTab(active);
    restoreFocus.current = true;
    commit(split(layout, node.key, axis));
  }
  const pinTab = (tab: TabRef) => useTabs.getState().pin(tab.id, !tab.pinned);
  const nextPane = (node: Leaf) => items[(items.indexOf(node) + 1) % items.length]!;
  function closePane(node: Leaf) {
    if (node.ids.length) {
      close(...tabs.filter(tab => node.ids.includes(tab.id)));
      return;
    }
    const tree = removeEmptyPane(layout.tree, node.key);
    if (!tree) return;
    restoreFocus.current = true;
    commit(reconcile({ tree, focus: layout.focus }, ids, workspace?.active ?? null));
  }
  const focused = items.find(item => item.key === layout.focus)!;
  const selected = tabs.find(tab => tab.id === focused.active);
  const workspaceTab = tabs.find(tab => tab.id === workspace?.active);
  const workspaceSession = workspaceTab && sessions[workspaceTab.session_id];
  function targetFor(leaf: Leaf, session?: Session): CreationTarget {
    return { workspace: workspaceKey, leaf: leaf.key, sessionId: session?.id ?? workspaceSession?.id };
  }
  useLayoutEffect(() => {
    focusedTarget.current = targetFor(focused, selected && sessions[selected.session_id]);
  });
  const unavailable = t("next.actions.disabled");
  const splits = (["right", "down"] as const).map(axis => ({
    id: "split-" + axis, axis, label: t(axis === "right" ? "next.pane.splitRight" : "next.pane.splitDown"),
    reason: selected ? undefined : unavailable, run: () => splitPane(focused, axis),
  }));
  const paneActions: Action[] = [
    ...splits,
    { id: "move-pane", label: t("next.actions.move"), icon: "chevr", reason: selected && items.length > 1 ? undefined : unavailable,
      run: () => selected && transfer(selected.id, nextPane(focused).key) },
    { id: "pin-tab", label: t(selected?.pinned ? "session.unpin" : "session.pin"), icon: "pin",
      reason: selected ? undefined : unavailable, run: () => selected && pinTab(selected) },
    { id: "close-tab", label: t("settings.shortcut.close-tab"), icon: "x",
      reason: selected && !selected.pinned ? undefined : unavailable, run: () => selected && close(selected) },
  ];

  const tabIndex = focused.ids.indexOf(selected?.id ?? "");
  const closeActions: Action[] = [
    { id: "close-others", label: t("next.pane.closeOthers"), ids: focused.ids.filter(id => id !== selected?.id) },
    { id: "close-left", label: t("next.pane.closeLeft"), ids: focused.ids.slice(0, tabIndex) },
    { id: "close-right", label: t("next.pane.closeRight"), ids: focused.ids.slice(tabIndex + 1) },
  ].map(({ id, label, ids }) => {
    const targets = tabs.filter(tab => ids.includes(tab.id) && !tab.pinned);
    return { id, label, reason: selected && targets.length ? undefined : unavailable, run: () => close(...targets) };
  });
  function renderNode(node: Node, top = true, right = true): React.ReactNode {
    if ("first" in node) {
      const remainder = 1 - node.fraction;
      return <div className="split" data-axis={node.axis} key={node.key}>
        <div style={{ flexGrow: node.fraction }}>{renderNode(node.first, top, right && node.axis === "down")}</div>
        <Seam node={node} change={fraction => commit(resize(layout, node.key, fraction))} />
        <div style={{ flexGrow: remainder }}>{renderNode(node.second, top && node.axis === "right", right)}</div>
      </div>;
    }
    const active = tabs.find(tab => tab.id === node.active);
    const preview = active && active.kind !== "session" ? viewerOf(active) : null;
    const session = active && sessions[active.session_id];
    const paneMenuLabel = t("next.pane.actions");
    const menuOpen = paneMenu?.key === node.key;
    const canClosePane = items.length > 1 && !tabs.some(tab => node.ids.includes(tab.id) && tab.pinned) && node !== pendingLeaf;
    const terminal = active && (active.kind === "terminal" || (active.kind === "session" && session?.mode === "terminal"));
    const glow = layout.focus === node.key ? "focus"
      : active?.kind === "session" && session?.state === "working" && session.agent !== "blank" ? session.agent : undefined;
    return <section className="pane" key={node.key} data-focused={layout.focus === node.key}
      data-glow={glow} data-over={over === node.key} onDragOver={event => {
        if (drag.current?.workspace !== workspace?.key || !drag.current) return;
        event.preventDefault();
        setOver(node.key);
      }} onDragLeave={event => { if (!(event.relatedTarget instanceof Element) || !event.currentTarget.contains(event.relatedTarget)) setOver(null); }}
      onDrop={event => {
        event.preventDefault();
        const source = drag.current;
        drag.current = null;
        setDragging(false);
        setOver(null);
        if (source && source.workspace === workspace?.key)
          transfer(source.id, node.key, (event.target as HTMLElement).closest<HTMLElement>("[data-tab]")?.dataset.tab);
      }}>
      <div className="strip" data-top-right={top && right || undefined} data-tauri-drag-region={top || undefined}>
        <div role="tablist" aria-label={t("next.pane.tabs")}>
          {node.ids.map(id => {
            const tab = tabs.find(tab => tab.id === id);
            if (!tab) return null;
            const owner = sessions[tab.session_id];
            const title = tab.kind === "session" ? owner?.title ?? t("next.frame.loading")
              : tab.kind === "terminal" ? t("create.modeTerminal") + " " + tab.target : tab.kind === "diff" ? diffTitle(tab) : tab.target ?? t("next.frame.unavailable");
            const agent = tab.kind === "session" && owner?.agent !== "blank" ? owner : undefined;
            const state = agent?.state;
            const showState = state === "working" || state === "waiting_input" || state === "needs_permission" || state === "error";
            const path = tabPath(tab);
            const detail = agent?.worktree?.branch ?? (path && owner ? absolutePath(owner.cwd, path) : path);
            const tooltip = dragging || anchor || paneMenu || newMenu ? null : <><div>{title}</div>{state === "sleeping" && <div>{t("state.sleeping")}</div>}{detail && <div>{detail}</div>}</>;
            return <div key={id} className="tab" data-tab={id} data-active={id === node.active}
              onMouseDown={event => { if (event.button === 1) event.preventDefault(); }}
              onAuxClick={event => { if (event.button === 1) close(tab); }}>
              <Tooltip content={tooltip} side="bottom">
              <button role="tab" aria-selected={id === node.active} aria-label={title}
                tabIndex={id === node.active ? 0 : -1} draggable aria-keyshortcuts="Control+Shift+ArrowLeft Control+Shift+ArrowRight Delete"
                onDragStart={() => { if (workspace) { drag.current = { id, workspace: workspace.key }; setDragging(true); } }}
                onDragEnd={() => { drag.current = null; setDragging(false); setOver(null); }}
                aria-haspopup="menu" onContextMenu={event => {
                  event.preventDefault();
                  event.currentTarget.focus();
                  setAnchor(event.currentTarget);
                }}
                onFocus={() => activate(node, id)} onClick={event => {
                  activate(node, id);
                  const pane = event.currentTarget.closest("section");
                  requestAnimationFrame(() => {
                    const slot = pane?.querySelector<HTMLElement>("[data-terminal]");
                    if (slot?.dataset.terminal === id && pane?.dataset.focused === "true")
                      slot.querySelector<HTMLElement>(".xterm-helper-textarea")?.focus();
                  });
                }}
                onKeyDown={event => tabKey(event, tab, node)}>
                <span className="tab-mark">{agent ? <ProviderMark agent={agent.agent} />
                  : <Icon name={tab.kind === "file" ? "file" : tab.kind === "diff" ? "diff" : "terminal"} size={14} />}</span>
                <span className="tab-label">{title}</span>
                {showState && <span className="tab-state" data-state={state} role="img" aria-label={t("state." + state)} />}
              </button>
              </Tooltip>
              {tab.pinned ? <span className="tab-action tab-pin"><Icon name="pin" size={12} /></span>
                : <button className="tab-action tab-close" title={t("next.pane.close", { title })}
                onClick={() => close(tab)}><Icon name="x" size={12} /></button>}
            </div>;
          })}
        </div>
        <NewTabTrigger key={workspace?.key} actions={() => tabActions(session ?? workspaceSession, targetFor(node, session))}
          open={newMenu === node.key} setOpen={open => setNewMenu(open ? node.key : undefined)}
          focusLeaf={() => activate(node)} />
        <div className="strip-drag-space" data-tauri-drag-region={top || undefined} />
        <Tooltip content={menuOpen ? null : paneMenuLabel} side="bottom"><button type="button" className="strip-pane-actions" aria-label={paneMenuLabel}
          aria-haspopup="menu" aria-expanded={menuOpen}
          onClick={event => setPaneMenu(menuOpen ? undefined : { key: node.key, anchor: event.currentTarget })}
          onKeyDown={event => {
            if (composing(event)) {
              if (event.key === "Enter" || event.key === " ") event.preventDefault();
            } else if (event.key === "ArrowDown") {
              event.preventDefault();
              setPaneMenu({ key: node.key, anchor: event.currentTarget });
            }
          }}><Icon name="dots" size={14} /></button></Tooltip>
        {menuOpen && <Menu label={paneMenuLabel} anchor={paneMenu.anchor} onClose={() => setPaneMenu(undefined)}
          className="workspace-session-menu" align="end" returnFocusOnTab showClippedLabels items={[
            ...splits.map(({ id, axis, label }): MenuItem => ({
              kind: "item", id, label, disabled: !active, onSelect: () => splitPane(node, axis),
            })),
            { kind: "sep" },
            { kind: "item", id: "move-pane", label: t("next.actions.move"), icon: "chevr",
              disabled: !active || items.length < 2, onSelect: () => active && transfer(active.id, nextPane(node).key) },
            { kind: "item", id: "close-pane", label: t("next.pane.closePane"), icon: "x",
              disabled: !canClosePane, onSelect: () => closePane(node) },
          ]} />}
      </div>
      <div className="pane-body" hidden={pendingLeaf === node} data-terminal={terminal && pendingLeaf !== node ? active.id : undefined}
        role="tabpanel" aria-label={t("next.pane.activate")} tabIndex={0}
        onPointerDown={() => activate(node)} onFocus={() => activate(node)}>
        {terminal ? null : !active ? <>
          {t(Object.keys(sessions).length ? "next.frame.empty" : "sidebar.noSessions")}
          {!workspace && <button type="button" className="btn" onClick={start.run} disabled={!!start.reason}>
            <Icon name="plus" size={14} />{t("next.create.submit")}
          </button>}
        </> : preview?.kind === "diff" && session ? <DiffPage tabId={active.id} key={active.id} session={session} viewer={preview} />
          : preview?.kind === "file" && session ? <FilePage key={active.id} session={session} viewer={preview} />
          : active.kind !== "session" ? t("next.frame.unavailable") : session?.mode === "chat" && session.host_id === "local" ? (
          <Chat key={session.id} session={session} active={node === focused && node !== pendingLeaf}
            finding={finding === session.id} closeFind={closeFind} />
        ) : session ? <>
          <div className="summary"><ProviderMark agent={session.agent} /><span title={session.title}>{session.title}</span></div>
          <span>{t("state." + session.state)}</span>
          {session.worktree && <code title={session.worktree.branch}>{session.worktree.branch}</code>}
        </> : t("next.frame.loading")}
      </div>
      {pendingLeaf === node && pendingCreation && <div className="pane-body pending-pane" role="tabpanel"
        aria-label={t("next.pane.activate")} tabIndex={0}>
        <strong title={pendingCreation.title}>{pendingCreation.title}</strong>
        <div role="status"><StateGlyph visual="work" size={12} />{t("next.create.creating")}</div>
      </div>}
    </section>;
  }
  return <div className="tree" ref={root}>{renderNode(layout.tree)}
    <TerminalTabs root={root} visible={items.filter(item => item !== pendingLeaf).map(item => item.active)}
      focused={selected?.id} />
    <Actions items={frame.concat(paneActions)} closeActions={closeActions} active={selected} workspace={workspace} anchor={anchor} closeMenu={() => setAnchor(undefined)} />
  </div>;
}

function NewTabTrigger({ actions, focusLeaf, open, setOpen }: {
  actions: () => [Action, Action, Action];
  focusLeaf: () => void;
  open: boolean;
  setOpen: (open: boolean) => void;
}) {
  const t = useT();
  const label = t("settings.shortcut.new-tab");
  const anchor = useRef<HTMLButtonElement>(null);
  const [prepared, prepare] = useState(false);
  const rows: MenuItem[] = [];
  if (prepared || open) {
    const [terminal, ...agents] = actions();
    const row = (action: Action, onSelect = action.run): MenuItem => ({
      kind: "item", id: action.id, label: action.label, icon: action.icon,
      disabled: !!action.reason, description: action.reason, onSelect,
    });
    rows.push(row(terminal, () => { focusLeaf(); terminal.run(); }), { kind: "sep" },
      { kind: "head", label: t("next.pane.agents") }, ...agents.map(action => row(action)));
  }
  return <>
    <Tooltip content={open ? null : label} side="bottom"><button ref={anchor} type="button" className="strip-new-tab" aria-label={label}
      aria-haspopup="menu" aria-expanded={open} onFocus={() => prepare(true)} onPointerEnter={() => prepare(true)}
      onClick={() => setOpen(!open)} onKeyDown={event => {
        if (composing(event)) {
          if (event.key === "Enter" || event.key === " ") event.preventDefault();
        } else if (event.key === "ArrowDown") {
          event.preventDefault();
          setOpen(true);
        }
      }}><Icon name="plus" size={14} /></button></Tooltip>
    {open && <Menu label={label} anchor={anchor.current ?? undefined} items={rows}
      className="strip-new-tab-menu" gap={6} returnFocusOnTab onClose={() => setOpen(false)} />}
  </>;
}

function Seam({ node, change }: { node: Branch; change: (fraction: number) => void }) {
  const t = useT();
  const horizontal = node.axis === "down";
  const pointer = useRef<number | null>(null);
  function release(event: React.PointerEvent<HTMLDivElement>) {
    if (pointer.current !== event.pointerId) return;
    pointer.current = null;
    event.currentTarget.releasePointerCapture(event.pointerId);
  }
  return <div className="seam" role="separator" tabIndex={0} aria-label={t("next.pane.resize")}
    aria-orientation={horizontal ? "horizontal" : "vertical"} aria-valuenow={Math.round(node.fraction * 100)}
    aria-valuemin={15} aria-valuemax={85} onKeyDown={event => {
      if (composing(event)) return;
      const step = event.key === (horizontal ? "ArrowUp" : "ArrowLeft") ? -1
        : event.key === (horizontal ? "ArrowDown" : "ArrowRight") ? 1 : 0;
      if (!step) return;
      event.preventDefault();
      change(node.fraction + step * (event.shiftKey ? .1 : .02));
    }} onPointerDown={event => {
      pointer.current = event.pointerId;
      event.currentTarget.setPointerCapture(event.pointerId);
    }} onPointerMove={event => {
      if (pointer.current !== event.pointerId) return;
      const rect = event.currentTarget.parentElement!.getBoundingClientRect();
      if (horizontal ? rect.height : rect.width)
        change(horizontal ? (event.clientY - rect.top) / rect.height : (event.clientX - rect.left) / rect.width);
    }} onPointerUp={release} onPointerCancel={release} onLostPointerCapture={() => { pointer.current = null; }} />;
}
