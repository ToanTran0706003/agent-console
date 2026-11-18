import { useEffect, useRef, type ReactNode } from "react";
import type { AgentCommand } from "../../bindings/AgentCommand";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { baseName } from "./MessageBubble";

/**
 * The list of commands or files above the message box. The box keeps the cursor and the keys (it names the active
 * option with `aria-activedescendant`), so nothing in here takes the focus: a press on the list is not let through to
 * the page, only the click that follows it picks.
 */
export function ComposerMenu<T>({ id, label, items, active, onActive, onPick, itemKey, renderItem, status, files }: {
  id: string;
  label: string;
  items: readonly T[];
  active: number;
  onActive: (index: number) => void;
  onPick: (item: T) => void;
  itemKey: (item: T) => string;
  renderItem: (item: T) => ReactNode;
  status?: string;
  files?: boolean;
}) {
  const row = useRef<HTMLDivElement>(null);
  // a block body: Chromium answers scrollIntoView() with a Promise, and an effect must return a clean-up function or nothing
  useEffect(() => {
    row.current?.scrollIntoView?.({ block: "nearest" });
  }, [active, items]);
  const busy = files && items.length === 0 && status === undefined;
  return (
    <div className={files ? "slash slash-files" : "slash"} onMouseDown={e => e.preventDefault()}>
      <div id={id} role="listbox" aria-label={label} aria-busy={busy || undefined}>
        {items.map((item, i) => (
          <div
            key={itemKey(item)}
            id={`${id}-${i}`}
            role="option"
            aria-selected={i === active}
            ref={i === active ? row : undefined}
            className={`slash-item${i === active ? " on" : ""}`}
            onMouseMove={() => i !== active && onActive(i)}
            onClick={() => onPick(item)}
          >
            {renderItem(item)}
          </div>
        ))}
      </div>
      {status !== undefined ? <div className="slash-none" role="status">{status}</div> : null}
    </div>
  );
}

export function commandRow(command: AgentCommand) {
  return (
    <>
      <span className="slash-name">/{command.name}</span>
      {command.argument_hint ? <span className="slash-arg">{command.argument_hint}</span> : null}
      <Tooltip content={command.description}><span className="slash-desc">{command.description}</span></Tooltip>
    </>
  );
}

export function fileRow(path: string) {
  const name = baseName(path);
  const folder = path.slice(0, -(name.length + 1));
  return (
    <>
      <Icon name="file" size={14} />
      <span className="slash-name">{name}</span>
      {folder ? <span className="slash-desc">{folder}</span> : null}
    </>
  );
}
