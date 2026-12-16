import { useChanges } from "../state/changes";
import { reconcile as reconcileDiff } from "../features/changes/diff";
import { DiffPage } from "./DiffPage";
import { FilePage } from "../features/files/FilePage";
import { Chat } from "./Chat";
import { useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import type { TabRef } from "../bindings/TabRef";
import { useT } from "../i18n";
import { useSessions } from "../state/sessions";
import { useTabs, type Workspace } from "../state/tabs";
import { tabPath, useUi, viewerOf } from "../state/ui";
import { composing } from "../ui/hotkeys";
import { Icon } from "../ui/Icon";
import { leaves, move, reconcile, resize, split, type Branch, type Layout, type Leaf, type Node } from "./panes";
import { closeTerminals } from "../features/tabs/CloseTerminal";
import { TerminalTabs } from "./TerminalTabs";
import { Actions } from "./Actions";
import type { Action } from "./shortcuts";
import { ProviderMark } from "./ProviderMark";

const empty = reconcile(undefined, [], null);

export function Pane({ frame, finding, closeFind }: { frame: Action[]; finding?: string; closeFind: () => void }) {
  const t = useT();
  const workspace = useTabs(s => s.workspaces.find(w => w.key === s.current));
  const changes = useChanges(s => s.bySession);
  const sessions = useSessions(s => s.byId);
  const [saved, setSaved] = useState<{ workspace?: Workspace; layouts: Map<string, Layout> }>({ layouts: new Map() });
  const drag = useRef<{ id: string; workspace: string } | null>(null);
  const [anchor, setAnchor] = useState<HTMLButtonElement>();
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
    if (workspace) layouts.set(workspace.key, reconcile(layouts.get(workspace.key), ids, workspace.active));
    for (const key of layouts.keys()) if (!useTabs.getState().workspaces.some(w => w.key === key)) layouts.delete(key);
    setSaved({ workspace, layouts });
  }
  const items = leaves(layout.tree);
  const restoreFocus = useRef(false);
  const root = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (restoreFocus.current) {
      restoreFocus.current = false;
      const focused = root.current?.querySelector<HTMLElement>('[data-focused="true"]');
      (focused?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]') ??
        focused?.querySelector<HTMLElement>('[role="tabpanel"]'))?.focus();
    }
    root.current?.querySelectorAll<HTMLElement>('[role="tab"][aria-selected="true"]').forEach(tab =>
      tab.scrollIntoView?.({ block: "nearest", inline: "nearest" }));
  }, [layout, workspace]);
  useLayoutEffect(() => {
    drag.current = null;
    setOver(null);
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
  function close(tab: TabRef) {
    if (tab.pinned) return;
    restoreFocus.current = true;
    if (tab.kind === "session") useUi.getState().closeTab(tab.session_id);
    else if (tab.kind === "terminal") closeTerminals([tab.id]);
    else useUi.getState().closeFileTabs([tab.id]);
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
  const focused = items.find(item => item.key === layout.focus)!;
  const selected = tabs.find(tab => tab.id === focused.active);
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

  function renderNode(node: Node): React.ReactNode {
    if ("first" in node) {
      const remainder = 1 - node.fraction;
      return <div className="split" data-axis={node.axis} key={node.key}>
        <div style={{ flexGrow: node.fraction }}>{renderNode(node.first)}</div>
        <Seam node={node} change={fraction => commit(resize(layout, node.key, fraction))} />
        <div style={{ flexGrow: remainder }}>{renderNode(node.second)}</div>
      </div>;
    }
    const active = tabs.find(tab => tab.id === node.active);
    const preview = active && active.kind !== "session" ? viewerOf(active) : null;
    const session = active && sessions[active.session_id];
    const next = nextPane(node);
    const terminal = active && (active.kind === "terminal" || (active.kind === "session" && session?.mode === "terminal"));
    const extra = frame.find(a => a.id === "new-terminal");
    return <section className="pane" key={node.key} data-focused={layout.focus === node.key}
      data-over={over === node.key} onDragOver={event => {
        if (drag.current?.workspace !== workspace?.key || !drag.current) return;
        event.preventDefault();
        setOver(node.key);
      }} onDragLeave={event => { if (!(event.relatedTarget instanceof Element) || !event.currentTarget.contains(event.relatedTarget)) setOver(null); }}
      onDrop={event => {
        event.preventDefault();
        const source = drag.current;
        drag.current = null;
        setOver(null);
        if (source && source.workspace === workspace?.key)
          transfer(source.id, node.key, (event.target as HTMLElement).closest<HTMLElement>("[data-tab]")?.dataset.tab);
      }}>
      <div className="strip">
        <div role="tablist" aria-label={t("next.pane.tabs")}>
          {node.ids.map(id => {
            const tab = tabs.find(tab => tab.id === id);
            if (!tab) return null;
            const owner = sessions[tab.session_id];
            const title = tab.kind === "session" ? owner?.title ?? t("next.frame.loading")
              : tab.kind === "terminal" ? t("create.modeTerminal") + " " + tab.target : tab.kind === "diff" ? diffTitle(tab) : tab.target ?? t("next.frame.unavailable");
            const pin = t(tab.pinned ? "session.unpin" : "session.pin") + " " + title;
            return <div key={id} className="tab" data-tab={id} data-active={id === node.active}>
              <button role="tab" aria-selected={id === node.active} aria-label={title} title={tab.kind === "diff" ? title + "\n" + tabPath(tab) : title}
                tabIndex={id === node.active ? 0 : -1} draggable aria-keyshortcuts="Control+Shift+ArrowLeft Control+Shift+ArrowRight Delete"
                onDragStart={() => { if (workspace) drag.current = { id, workspace: workspace.key }; }}
                onDragEnd={() => { drag.current = null; setOver(null); }}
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
                {owner && <ProviderMark agent={owner.agent} />}<span>{title}</span>
              </button>
              <button className="tab-action" title={pin} aria-pressed={tab.pinned}
                onClick={() => pinTab(tab)}><Icon name="pin" size={12} /></button>
              {items.length > 1 && <button className="tab-action" title={t("next.pane.move", { title })}
                onClick={() => transfer(id, next.key)}><Icon name="chevr" size={12} /></button>}
              {!tab.pinned && <button className="tab-action tab-close" title={t("next.pane.close", { title })}
                onClick={() => close(tab)}><Icon name="x" size={12} /></button>}
            </div>;
          })}
        </div>
        {extra && node === focused && <button title={extra.reason ?? extra.label} aria-label={extra.label}
          disabled={!!extra.reason} onClick={extra.run}><Icon name="terminal" size={14} /></button>}
        {splits.map(({ axis, label, run }) => <button key={axis} disabled={!active}
          title={label} onClick={node === focused ? run : () => splitPane(node, axis)}>
          <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" aria-hidden="true">
            <rect x="1.5" y="1.5" width="13" height="13" rx="1" />
            <path d={axis === "right" ? "M8 2v12" : "M2 8h12"} />
          </svg>
        </button>)}
      </div>
      <div className="pane-body" data-terminal={terminal ? active.id : undefined} role="tabpanel" aria-label={t("next.pane.activate")} tabIndex={0}
        onPointerDown={() => activate(node)} onFocus={() => activate(node)}>
        {terminal ? null : !active ? t(Object.keys(sessions).length ? "next.frame.empty" : "sidebar.noSessions") : preview?.kind === "diff" && session ? <DiffPage tabId={active.id} key={active.id} session={session} viewer={preview} />
          : preview?.kind === "file" && session ? <FilePage key={active.id} session={session} viewer={preview} />
          : active.kind !== "session" ? t("next.frame.unavailable") : session?.mode === "chat" && session.host_id === "local" ? (
          <Chat key={session.id} session={session} active={node === focused} finding={finding === session.id} closeFind={closeFind} />
        ) : session ? <>
          <div className="summary"><ProviderMark agent={session.agent} /><span title={session.title}>{session.title}</span></div>
          <span>{t("state." + session.state)}</span>
          {session.worktree && <code title={session.worktree.branch}>{session.worktree.branch}</code>}
        </> : t("next.frame.loading")}
      </div>
    </section>;
  }
  return <div className="tree" ref={root}>{renderNode(layout.tree)}
    <TerminalTabs root={root} visible={items.map(i => i.active)} focused={selected?.id} />
    <Actions items={frame.concat(paneActions)} active={selected} workspace={workspace} anchor={anchor} closeMenu={() => setAnchor(undefined)} />
  </div>;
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
