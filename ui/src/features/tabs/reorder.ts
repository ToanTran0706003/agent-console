import { useCallback, useEffect, useRef, type MouseEvent, type PointerEvent } from "react";
import type { TabRef } from "../../bindings/TabRef";
import { useTabs } from "../../state/tabs";
import { composing } from "../../ui/hotkeys";

type Rect = { left: number; width: number };
type Group = { start: number; end: number };
const midpoint = (rect: Rect) => rect.left + rect.width / 2;

/** The tab advances past a neighbour when the pointer crosses its midpoint. The group bounds are inclusive. */
export function reorderIndex(rects: Rect[], pointerX: number, from: number, group: Group): number {
  let target = from;
  while (target > group.start && pointerX < midpoint(rects[target - 1]!)) target--;
  while (target < group.end && pointerX > midpoint(rects[target + 1]!)) target++;
  return target;
}

type Drag = {
  strip: HTMLDivElement;
  button: HTMLButtonElement;
  wrappers: HTMLElement[];
  /** The tab ids, of every kind (M28-T08), as drawn. */
  ids: string[];
  order: TabRef[];
  rects: Rect[];
  group: Group;
  from: number;
  to: number;
  pointerId: number;
  startX: number;
  pointerX: number;
  startScroll: number;
  stripRect: DOMRect;
  started: boolean;
  frame?: number;
};

const THRESHOLD = 4;
const EDGE = 24;
const SCROLL_STEP = 12;
const translate = (element: HTMLElement, x: number) => { element.style.transform = x ? `translateX(${x}px)` : ""; };

function paint(drag: Drag) {
  const { rects, from, group, wrappers } = drag;
  // Keep using the measured, untransformed positions even as the viewport scrolls.
  const x = drag.pointerX + drag.strip.scrollLeft - drag.startScroll;
  const to = reorderIndex(rects, x, from, group);
  const source = rects[from]!;
  const first = rects[group.start]!;
  const last = rects[group.end]!;
  const shift = Math.max(first.left - source.left, Math.min(x - drag.startX, last.left + last.width - source.left - source.width));
  translate(wrappers[from]!, shift);
  if (to === drag.to) return;
  drag.to = to;
  const next = rects[from + 1];
  const prev = rects[from - 1];
  const gap = next ? next.left - source.left - source.width : prev ? source.left - prev.left - prev.width : 0;
  const distance = source.width + gap;
  for (let i = group.start; i <= group.end; i++) {
    if (i === from) continue;
    translate(wrappers[i]!, from < i && i <= to ? -distance : to <= i && i < from ? distance : 0);
  }
}

function queueEdgeScroll(drag: Drag) {
  if (drag.frame !== undefined || drag.strip.clientWidth >= drag.strip.scrollWidth) return;
  const { left, right } = drag.stripRect;
  if (drag.pointerX > left + EDGE && drag.pointerX < right - EDGE) return;
  drag.frame = requestAnimationFrame(() => {
    drag.frame = undefined;
    const direction = drag.pointerX <= left + EDGE ? -1 : drag.pointerX >= right - EDGE ? 1 : 0;
    const previous = drag.strip.scrollLeft;
    const max = drag.strip.scrollWidth - drag.strip.clientWidth;
    const offset = Math.max(0, Math.min(max, previous + direction * SCROLL_STEP));
    if (offset === previous) return;
    drag.strip.scrollLeft = offset;
    if (drag.strip.scrollLeft === previous) return;
    paint(drag);
    queueEdgeScroll(drag);
  });
}

/** Keep the pointer gesture and its transforms outside React. Only a successful drop changes the tab store. */
export function useTabDrag() {
  const pending = useRef<Drag | null>(null);
  const suppressClick = useRef(false);

  const finish = useCallback((commit: boolean) => {
    const drag = pending.current;
    if (!drag) return;
    pending.current = null;
    if (drag.frame !== undefined) cancelAnimationFrame(drag.frame);
    if (drag.started) {
      delete drag.strip.dataset.reordering;
      delete drag.wrappers[drag.from]!.dataset.tabDragged;
      for (const wrapper of drag.wrappers) translate(wrapper, 0);
    }
    if (drag.button.hasPointerCapture?.(drag.pointerId)) drag.button.releasePointerCapture(drag.pointerId);
    if (!commit || drag.to === drag.from) return;
    const tabs = useTabs.getState();
    if (tabs.strip !== drag.order) return;
    tabs.move(drag.ids[drag.from]!, tabs.strip.findIndex(tab => tab.id === drag.ids[drag.to]));
  }, []);

  useEffect(() => {
    const escape = (event: KeyboardEvent) => {
      if (!pending.current?.started || event.key !== "Escape" || composing(event)) return;
      event.preventDefault();
      event.stopPropagation();
      finish(false);
    };
    window.addEventListener("keydown", escape, true);
    // A removed tab can lose capture after it leaves the strip, where React's delegated handler cannot hear it.
    const unsubscribe = useTabs.subscribe(state => {
      if (pending.current && pending.current.order !== state.strip) finish(false);
    });
    return () => {
      window.removeEventListener("keydown", escape, true);
      unsubscribe();
      finish(false);
    };
  }, [finish]);

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 || event.isPrimary === false || pending.current) return;
    suppressClick.current = false;
    const origin = event.target;
    if (!(origin instanceof Element) || origin.closest(".session-tab-close")) return;
    const button = origin.closest<HTMLButtonElement>("button[data-tab-id]");
    if (!button) return;
    const strip = event.currentTarget;
    const buttons = [...strip.querySelectorAll<HTMLButtonElement>("button[data-tab-id]")];
    const from = buttons.indexOf(button);
    if (from === -1) return;
    const wrappers = buttons.map(tab => tab.parentElement!);
    const ids = buttons.map(tab => tab.dataset.tabId!);
    const order = useTabs.getState().strip;
    const pinned = new Set(order.filter(tab => tab.pinned).map(tab => tab.id));
    const pinnedCount = ids.filter(id => pinned.has(id)).length;
    const group = from < pinnedCount ? { start: 0, end: pinnedCount - 1 } : { start: pinnedCount, end: ids.length - 1 };
    pending.current = {
      strip, button, wrappers, ids, order, group, from, to: from,
      rects: wrappers.map(wrapper => wrapper.getBoundingClientRect()),
      pointerId: event.pointerId, startX: event.clientX, pointerX: event.clientX,
      startScroll: strip.scrollLeft, stripRect: strip.getBoundingClientRect(), started: false,
    };
    button.setPointerCapture?.(event.pointerId);
  };

  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    const drag = pending.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    drag.pointerX = event.clientX;
    if (!drag.started) {
      if (Math.abs(drag.pointerX - drag.startX) < THRESHOLD) return;
      drag.started = true;
      suppressClick.current = true;
      drag.strip.dataset.reordering = "";
      drag.wrappers[drag.from]!.dataset.tabDragged = "";
    }
    paint(drag);
    queueEdgeScroll(drag);
  };

  const onPointerUp = (event: PointerEvent<HTMLDivElement>) => {
    const drag = pending.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    if (drag.started) {
      drag.pointerX = event.clientX;
      paint(drag);
    }
    finish(true);
  };
  const cancel = (event: PointerEvent<HTMLDivElement>) => {
    if (pending.current?.pointerId === event.pointerId) finish(false);
  };
  const onClickCapture = (event: MouseEvent<HTMLDivElement>) => {
    if (!suppressClick.current || event.detail === 0) return;
    suppressClick.current = false;
    event.preventDefault();
    event.stopPropagation();
  };

  return { onPointerDown, onPointerMove, onPointerUp, onPointerCancel: cancel, onLostPointerCapture: cancel, onClickCapture };
}
