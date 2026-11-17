import type { ReactNode } from "react";
import { Icon } from "./Icon";
import "./viewer.css";

/**
 * The bar of a viewer that takes the main area from the chat or the terminal (user decision 17/11/2026): "← Back to chat"
 * on the left, what is being looked at beside it. The back button is the way out; keyboard users Tab to it like any button.
 */
export function ViewerBar(props: { backLabel: string; onBack(): void; children: ReactNode }) {
  return (
    <header className="vw-bar">
      <button type="button" className="btn btn-ghost btn-sm vw-back" onClick={props.onBack}>
        <Icon name="chevl" size={16} />
        {props.backLabel}
      </button>
      <div className="vw-title">{props.children}</div>
    </header>
  );
}
