import { useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { useT } from "../../i18n";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { LETTERS } from "../changes/FileList";
import { FOLDER_PAGE, rowKey, type EntryRow, type Marks, type Row } from "./tree";

/**
 * The rows of the Files tab as an ARIA tree (S-DT-6): one stop for Tab (the row that has the focus, the first row until
 * one has), arrows to move, Right and Left to open and shut a folder or to go into and out of it, Enter or Space to open a
 * file or a folder, the menu key (or Shift+F10) for the row's menu. The rows are flat, each with its `aria-level`. What is
 * done with a row is the owner's business; this only draws the rows and reads the keys.
 */
export function FileTree(props: {
  rows: Row[];
  label: string;
  /** The file open in the viewer. */
  openPath: string | null;
  marks: Marks;
  onActivate(row: EntryRow): void;
  onMore(dir: string): void;
  onMenu(row: EntryRow, at: { x: number; y: number }, anchor?: HTMLElement): void;
}) {
  const { rows, marks } = props;
  const t = useT();
  const [active, setActive] = useState<string | null>(null);
  const elements = useRef(new Map<string, HTMLElement>());
  const moreIndex = useRef<number | null>(null);
  useLayoutEffect(() => {
    if (moreIndex.current === null) return;
    const row = rows[moreIndex.current];
    moreIndex.current = null;
    if (row) {
      setActive(rowKey(row));
      elements.current.get(rowKey(row))?.focus();
    }
  }, [rows]);
  const activate = (row: Row, index: number) => {
    if (row.kind === "more") {
      moreIndex.current = index;
      props.onMore(row.dir);
    } else props.onActivate(row);
  };
  // the row Tab lands on: the one last used, or the first when that one is gone (a folder was shut over it)
  const stop = rows.some(r => rowKey(r) === active) ? active : (rows[0] ? rowKey(rows[0]) : null);

  const focusRow = (row: Row | undefined) => {
    if (!row) return;
    setActive(rowKey(row));
    elements.current.get(rowKey(row))?.focus();
  };

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>, row: Row, index: number) {
    if (e.target !== e.currentTarget || e.ctrlKey || e.altKey || e.metaKey) return;
    const handle = (run: () => void) => {
      e.preventDefault();
      run();
    };
    const child = rows[index + 1]?.depth === row.depth + 1 ? rows[index + 1] : undefined;
    const parent = rows.slice(0, index).reverse().find(r => r.depth < row.depth);
    switch (e.key) {
      case "ArrowDown":
        return handle(() => focusRow(rows[index + 1]));
      case "ArrowUp":
        return handle(() => focusRow(rows[index - 1]));
      case "Home":
        return handle(() => focusRow(rows[0]));
      case "End":
        return handle(() => focusRow(rows.at(-1)));
      case "ArrowRight": // a shut folder opens; an open one goes into its first entry
        return handle(() => (row.kind === "dir" && !row.open ? props.onActivate(row) : focusRow(row.kind === "dir" ? child : undefined)));
      case "ArrowLeft": // an open folder shuts; anything else goes out to the folder it is in
        return handle(() => (row.kind === "dir" && row.open ? props.onActivate(row) : focusRow(parent)));
      case "Enter":
      case " ":
        return handle(() => activate(row, index));
      case "ContextMenu":
        return handle(() => openMenu(e.currentTarget, row));
      case "F10":
        if (e.shiftKey) handle(() => openMenu(e.currentTarget, row));
    }
  }

  function openMenu(element: HTMLElement, row: Row) {
    if (row.kind === "more") return;
    const box = element.getBoundingClientRect();
    props.onMenu(row, { x: box.left + 24, y: box.bottom }, element);
  }

  return (
    <div className="fl-tree" role="tree" aria-label={props.label}>
      {rows.map((row, index) => {
        if (row.kind === "more") return (
          <div key={row.path} role="treeitem" className="fl-row more" aria-level={row.depth + 1}
            ref={el => { if (el) elements.current.set(row.path, el); else elements.current.delete(row.path); }}
            tabIndex={row.path === stop ? 0 : -1} style={{ paddingLeft: `min(${8 + row.depth * 12}px, 50%)` }}
            onClick={() => activate(row, index)} onKeyDown={e => onKeyDown(e, row, index)}
            onContextMenu={e => e.preventDefault()}>
            <span className="fl-gap" aria-hidden="true" />{t("files.more", { n: Math.min(FOLDER_PAGE, row.rest) })}
          </div>
        );
        const key = rowKey(row);
        const dir = row.kind === "dir";
        const letter = dir ? undefined : marks.files.get(row.path);
        const look = letter ? (LETTERS[letter] ?? LETTERS.M!) : null;
        const on = !dir && props.openPath === row.path;
        const dirty = dir && marks.dirs.has(row.path);
        const classes = ["fl-row", look?.look, dir ? "dir" : null, dirty ? "dirty" : null, on ? "on" : null, row.ignored ? "ignored" : null].filter(Boolean).join(" ");
        return (
          <Tooltip key={key} content={row.path}>
          <div
            ref={el => {
              if (el) elements.current.set(key, el);
              else elements.current.delete(key);
            }}
            role="treeitem"
            className={classes}
            aria-level={row.depth + 1}
            aria-expanded={dir ? row.open : undefined}
            aria-selected={dir ? undefined : on}
            aria-label={(look ? t("files.named", { name: row.name, status: t(look.word) }) : row.name) + (row.ignored ? t("files.ignored") : "")}
            tabIndex={key === stop ? 0 : -1}
            style={{ paddingLeft: `min(${8 + row.depth * 12}px, 50%)` }}
            onClick={() => {
              setActive(key);
              props.onActivate(row);
            }}
            onContextMenu={e => {
              e.preventDefault();
              setActive(key);
              props.onMenu(row, { x: e.clientX, y: e.clientY });
            }}
            onKeyDown={e => onKeyDown(e, row, index)}
          >
            {dir ? <Icon name={row.open ? "chevd" : "chevr"} size={12} /> : <span className="fl-gap" aria-hidden="true" />}
            <Icon name={dir ? "folder" : "file"} size={14} />
            <span className="fl-name">{row.name}</span>
            {letter && look ? (
              <span className={`fl-st ${look.look}`}>
                <span aria-hidden="true">{letter === "?" ? "U" : letter}</span><span className="sr-only">{t(look.word)}</span>
              </span>
            ) : null}
            {dirty ? <span className="fl-dot" aria-hidden="true" /> : null}
          </div>
          </Tooltip>
        );
      })}
    </div>
  );
}
