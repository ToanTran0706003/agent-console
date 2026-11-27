import { useRef, type PointerEvent } from "react";
import { useT } from "../../i18n";
import { SIDEBAR_WIDTH, useUi } from "../../state/ui";
import { composing } from "../../ui/hotkeys";

/**
 * S-SB-12: the sidebar's drag handle. Drag, or press Left and Right (16 px), to resize the open sidebar within 220-480 px;
 * a double click puts the default back. The width itself lives in the store (state/ui.ts), which also saves it.
 */
export function SidebarResizeHandle() {
  const t = useT();
  const width = useUi(s => s.sidebarWidth);
  const setWidth = useUi(s => s.setSidebarWidth);
  const drag = useRef<{ pointer: number; x: number; width: number } | undefined>(undefined);
  const end = (event: PointerEvent) => {
    if (drag.current?.pointer !== event.pointerId) return;
    drag.current = undefined;
    setWidth(useUi.getState().sidebarWidth);
  };
  return <div className="sidebar-resize" role="separator" tabIndex={0} aria-label={t("sidebar.resize")}
    aria-orientation="vertical" aria-valuemin={SIDEBAR_WIDTH.min} aria-valuemax={SIDEBAR_WIDTH.max} aria-valuenow={width}
    onKeyDown={event => {
      if (composing(event) || (event.key !== "ArrowLeft" && event.key !== "ArrowRight")) return;
      event.preventDefault();
      setWidth(width + (event.key === "ArrowLeft" ? -SIDEBAR_WIDTH.step : SIDEBAR_WIDTH.step));
    }}
    onPointerDown={event => {
      if (event.button !== 0 || drag.current) return;
      event.preventDefault(); // no text selection while dragging
      event.currentTarget.setPointerCapture?.(event.pointerId); // jsdom has none
      drag.current = { pointer: event.pointerId, x: event.clientX, width };
    }}
    onPointerMove={event => {
      const start = drag.current;
      if (start?.pointer === event.pointerId) setWidth(start.width + event.clientX - start.x, false);
    }}
    onPointerUp={end} onPointerCancel={end} onLostPointerCapture={end}
    onDoubleClick={() => setWidth(SIDEBAR_WIDTH.default)} />;
}
