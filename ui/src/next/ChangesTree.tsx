import { useState, type ReactNode } from "react";
import type { GitFileStatus } from "../bindings/GitFileStatus";
import type { GroupOrder } from "../bindings/GroupOrder";
import { type Group, type Selection } from "../features/changes/diff";
import { FileTree } from "../features/files/FileTree";
import { rowsOfPaths, type EntryRow } from "../features/files/tree";
import { useT } from "../i18n";
import { Menu, type MenuItem } from "../ui/Menu";
import "../features/files/files.css";

export function ChangesTree(props: {
  groups: Record<Group, GitFileStatus[]>;
  groupOrder: GroupOrder;
  selected: Selection | null;
  busy: boolean;
  filtering: boolean;
  discardReason?: string;
  headerActions(group: Group): ReactNode;
  onSelect(selection: Selection): void;
  onStage(path: string): void;
  onUnstage(path: string): void;
  onDiscard(group: Exclude<Group, "staged">, path: string): void;
}) {
  const t = useT();
  const [closed, setClosed] = useState<ReadonlySet<string>>(new Set());
  const [menu, setMenu] = useState<{ group: Group; row: EntryRow; x: number; y: number; anchor?: HTMLElement }>();
  const order: Group[] = props.groupOrder === "changes_first"
    ? ["changes", "staged", "untracked"] : ["staged", "changes", "untracked"];
  const folderId = (group: Group, path: string) => `${group}:${path}`;
  function toggle(group: Group, path: string) {
    if (props.filtering) return;
    const id = folderId(group, path);
    setClosed(previous => {
      const next = new Set(previous);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  }
  function rowItems(group: Group, path: string): MenuItem[] {
    if (group === "staged") return [{
      kind: "item", label: t("changes.unstageAria", { path }), icon: "min", disabled: props.busy,
      onSelect: () => props.onUnstage(path),
    }];
    return [
      { kind: "item", label: t("changes.stageAria", { path }), icon: "plus", disabled: props.busy,
        onSelect: () => props.onStage(path) },
      { kind: "item", label: t(group === "untracked" ? "changes.deleteAria" : "changes.discardAria", { path }),
        icon: group === "untracked" ? "trash" : "undo", description: props.discardReason,
        disabled: props.busy || props.discardReason !== undefined, onSelect: () => props.onDiscard(group, path) },
    ];
  }
  return <>
    {order.map(group => {
      const files = props.groups[group];
      if (!files.length) return null;
      const label = t(`changes.group.${group}`);
      let collapsedDepth = Infinity;
      const rows = rowsOfPaths(files.map(file => file.path)).flatMap(row => {
        if (row.depth > collapsedDepth) return [];
        const shut = row.kind === "dir" && !props.filtering && closed.has(folderId(group, row.path));
        collapsedDepth = shut ? row.depth : Infinity;
        return [{ ...row, open: row.open && !shut }];
      });
      return <section key={group} className="chg-group" role="group" aria-label={label}>
        <h3 className="chg-gh">
          <span>{label}</span>
          <span className="chip-count chg-count" aria-label={String(files.length)}>{files.length}</span>
          {props.headerActions(group)}
        </h3>
        <FileTree rows={rows} label={label} openPath={props.selected?.group === group ? props.selected.path : null}
          marks={{ files: new Map(files.map(file => [file.path, group === "staged" ? file.index : file.worktree])), dirs: new Set() }}
          onActivate={row => row.kind === "dir" ? toggle(group, row.path) : props.onSelect({ group, path: row.path })}
          onMore={() => { /* Changes uses the full Git status snapshot. */ }}
          onMenu={(row, at, anchor) => { if (row.kind === "file") setMenu({ group, row, ...at, anchor }); }} />
      </section>;
    })}
    {menu && <Menu items={rowItems(menu.group, menu.row.path)} label={t("files.menu")} point={menu} anchor={menu.anchor}
      className="workspace-session-menu" returnFocusOnTab showClippedLabels onClose={() => setMenu(undefined)} />}
  </>;
}
