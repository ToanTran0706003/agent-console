import { useEffect, useRef } from "react";
import type { AgentCommand } from "../../bindings/AgentCommand";
import { useT } from "../../i18n";
import { Tooltip } from "../../ui/Tooltip";

/**
 * The list of slash commands above the message box (S-CH-10). The box keeps the cursor and the keys (it names the active
 * option with `aria-activedescendant`), so nothing in here takes the focus: a press on the list is not let through to
 * the page, only the click that follows it picks.
 */
export function SlashMenu(props: { id: string; commands: AgentCommand[]; active: number; onActive: (index: number) => void; onPick: (command: AgentCommand) => void }) {
  const t = useT();
  const { id, commands, active } = props;
  const row = useRef<HTMLDivElement>(null);
  // a block body: Chromium answers scrollIntoView() with a Promise, and an effect must return a clean-up function or nothing
  useEffect(() => {
    row.current?.scrollIntoView?.({ block: "nearest" });
  }, [active, commands]);
  return (
    <div className="slash" id={id} role="listbox" aria-label={t("composer.commands.label")} onMouseDown={e => e.preventDefault()}>
      {commands.map((command, i) => (
        <div
          key={command.name}
          id={`${id}-${i}`}
          role="option"
          aria-selected={i === active}
          ref={i === active ? row : undefined}
          className={`slash-item${i === active ? " on" : ""}`}
          onMouseMove={() => i !== active && props.onActive(i)}
          onClick={() => props.onPick(command)}
        >
          <span className="slash-name">/{command.name}</span>
          {command.argument_hint ? <span className="slash-arg">{command.argument_hint}</span> : null}
          <Tooltip content={command.description}><span className="slash-desc">{command.description}</span></Tooltip>
        </div>
      ))}
    </div>
  );
}
