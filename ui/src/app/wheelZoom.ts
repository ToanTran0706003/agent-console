import { useEffect, useLayoutEffect, useRef } from "react";
import { UI_SCALES } from "../state/settings";

// M20-T26: Ctrl + mouse wheel steps the interface scale like Ctrl+= and Ctrl+-.

/** One scale step per this many px of summed wheel delta. A wheel that reports lines or pages counts this much for each. */
const STEP_PX = 100;
/** The sum starts again after this long without a wheel event. */
const IDLE_MS = 300;

/**
 * Sums wheel deltas into whole scale steps: positive is larger (wheel up, a negative `deltaY`), negative is smaller. A
 * touchpad pinch sends many small Ctrl + wheel events, so the part of a step not reached yet is kept until the wheel rests.
 */
function createWheelSteps(now: () => number = () => performance.now()): (event: Pick<WheelEvent, "deltaY" | "deltaMode">) => number {
  let sum = 0;
  let last = Number.NEGATIVE_INFINITY;
  return ({ deltaY, deltaMode }) => {
    const at = now();
    if (at - last > IDLE_MS) sum = 0;
    last = at;
    sum += deltaMode === 0 ? deltaY : deltaY * STEP_PX;
    const whole = Math.trunc(sum / STEP_PX);
    sum -= whole * STEP_PX;
    // more steps than the scale list is long cannot change anything
    return whole === 0 ? 0 : Math.max(-UI_SCALES.length, Math.min(UI_SCALES.length, -whole));
  };
}

/**
 * The window listener. Capture phase and not passive, so it runs before the terminal's own wheel handler and can stop the
 * event: over the terminal, Ctrl + wheel changes the scale and never scrolls tmux. The picture viewer keeps its own
 * Ctrl + wheel zoom: its stage carries `data-wheel-zoom`, and the window leaves those events alone.
 */
function installWheelZoom(step: (direction: 1 | -1) => void): () => void {
  const steps = createWheelSteps();
  const onWheel = (event: WheelEvent) => {
    if (!event.ctrlKey) return;
    if (event.target instanceof Element && event.target.closest("[data-wheel-zoom]")) return;
    event.preventDefault();
    event.stopPropagation();
    const count = steps(event);
    for (let i = Math.abs(count); i > 0; i--) step(count > 0 ? 1 : -1);
  };
  window.addEventListener("wheel", onWheel, { capture: true, passive: false });
  return () => window.removeEventListener("wheel", onWheel, { capture: true });
}

/** Ctrl + wheel changes the interface scale while `enabled`. `step` may change on every render: the newest one runs. */
export function useWheelZoom(enabled: boolean, step: (direction: 1 | -1) => void): void {
  const latest = useRef(step);
  useLayoutEffect(() => {
    latest.current = step;
  });
  useEffect(() => (enabled ? installWheelZoom(direction => latest.current(direction)) : undefined), [enabled]);
}
