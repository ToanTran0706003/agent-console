import type { ReactNode } from "react";
import "./viewer.css";

/**
 * The bar of a file or diff tab's view, which takes the main area from the chat or the terminal (S-DT-3, S-DT-7): what is
 * being looked at. It has no way back (M28-T08): the session's own tab in the strip is the way back to its chat or terminal.
 */
export function ViewerBar(props: { children: ReactNode; actions?: ReactNode }) {
  return (
    <header className="vw-bar">
      <div className="vw-title">{props.children}</div>
      {props.actions && <div className="vw-actions">{props.actions}</div>}
    </header>
  );
}
