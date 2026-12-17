import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Icon, type IconName } from "./Icon";
import { isTopOverlay, leaveClosingCopy, useOverlayStore } from "./overlay";
import { composing } from "./hotkeys";
import "./primitives.css";
import "./menu.css";

export type MenuItem =
  | {
      kind: "item";
      /** Stable identity for an action in a menu whose rows can change while open. */
      id?: string;
      label: string;
      icon?: IconName;
      onSelect: () => void;
      danger?: boolean;
      /** Two-step: the first activation shows this text, the second runs `onSelect`. */
      confirmLabel?: string;
      kbd?: string;
      keyShortcuts?: string;
      /** Present (true or false) makes this a radio item with a check mark. */
      checked?: boolean;
      disabled?: boolean;
      description?: string;
      /** Stay open after `onSelect`. */
      keepOpen?: boolean;
    }
  | { kind: "sep" }
  | { kind: "head"; label: string }
  | { kind: "custom"; node: ReactNode };

const MARGIN = 8;
const ITEMS = '[role^="menuitem"]:not(:disabled)';

/**
 * A popup menu at a point (right click) or under an anchor (a ⋯ button): clamped inside the window,
 * arrow keys move, Enter or Space activates, Esc and a press outside close it, and focus goes back to
 * the anchor. It is an overlay: shortcuts stay silent while it is open.
 */
export function Menu(props: {
  items: MenuItem[];
  onClose: () => void;
  anchor?: HTMLElement;
  /** Under the anchor (the default) or over it, for a button at the bottom of the window such as the status bar's. */
  placement?: "below" | "above";
  align?: "start" | "end";
  point?: { x: number; y: number };
  label: string;
  /** A custom surface with form controls uses a dialog instead of menu-item semantics. */
  role?: "menu" | "dialog";
  /** Close on Tab and return to the trigger when the popup sits outside its tab order. */
  returnFocusOnTab?: boolean;
  /** Component-specific surface, e.g. the status bar's usage popover. */
  className?: string;
  /** Show the full text on hover when a width-constrained menu clips a label. */
  showClippedLabels?: boolean;
  /** Pixels between the anchor and the menu (M27-T03: the "+" menu's 6). */
  gap?: number;
  /** A CSS length that caps an anchored menu's available height. */
  heightLimit?: string;
}) {
  const { label } = props;
  const danger = props.items.filter(item => item.kind === "item" && item.danger);
  const regular = props.items.filter(item => item.kind !== "item" || !item.danger);
  const items: MenuItem[] = danger.length ? [
    ...regular,
    ...(regular.length && regular.at(-1)?.kind !== "sep" ? [{ kind: "sep" } as const] : []),
    ...danger,
  ] : regular;
  const id = useId();
  const root = useRef<HTMLDivElement>(null);
  const focusedItem = useRef<HTMLElement | null>(null);
  const [confirming, setConfirming] = useState<string | null>(null);
  // the newest props for the document listeners below
  const latest = useRef(props);
  useLayoutEffect(() => {
    latest.current = props;
    // A removed button loses focus. Park it on the menu so Enter cannot run another action.
    if (focusedItem.current && !focusedItem.current.isConnected && document.activeElement === document.body) {
      root.current?.focus({ preventScroll: true });
    }
  });

  // Placed under the anchor or at the point, then pulled back inside the window. Runs after every
  // render: the confirm text can make the menu wider.
  useLayoutEffect(() => {
    function position() {
      const el = root.current!;
      const rect = props.anchor?.getBoundingClientRect();
      const anchored = rect && (!props.point || rect.height > 0);
      const gap = props.gap ?? 4;
      const below = rect ? window.innerHeight - rect.bottom - gap - MARGIN : 0;
      const aboveSpace = rect ? rect.top - gap - MARGIN : 0;
      const desiredHeight = Math.max(el.scrollHeight, el.offsetHeight);
      const above = props.placement === "above" || (below < desiredHeight && aboveSpace > below);
      if (anchored) {
        const available = `${Math.max(0, above ? aboveSpace : below)}px`;
        el.style.maxHeight = props.heightLimit ? `min(${available}, ${props.heightLimit})` : available;
      }
      const at = anchored
        ? { x: props.align === "end" ? rect.right - el.offsetWidth : rect.left, y: above ? rect.top - el.offsetHeight - gap : rect.bottom + gap }
        : props.point ?? { x: MARGIN, y: MARGIN };
      el.style.left = `${Math.max(MARGIN, Math.min(at.x, window.innerWidth - el.offsetWidth - MARGIN))}px`;
      el.style.top = `${Math.max(MARGIN, Math.min(at.y, window.innerHeight - el.offsetHeight - MARGIN))}px`;
      el.dataset.side = anchored && above ? "top" : "bottom"; // the enter slide moves away from the anchor
      if (props.showClippedLabels) {
        for (const label of el.querySelectorAll<HTMLSpanElement>(".menu-label")) {
          if (label.scrollWidth > label.clientWidth) label.title = label.textContent ?? "";
          else label.removeAttribute("title");
        }
      }
    }
    position();
    window.addEventListener("resize", position);
    window.addEventListener("scroll", position, true);
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(position);
    observer?.observe(root.current!);
    return () => {
      window.removeEventListener("resize", position);
      window.removeEventListener("scroll", position, true);
      observer?.disconnect();
    };
  });

  useLayoutEffect(() => {
    const el = root.current;
    return () => leaveClosingCopy(el);
  }, []);

  useEffect(() => {
    useOverlayStore.getState().openOverlay(id);
    return () => useOverlayStore.getState().closeOverlay(id);
  }, [id]);

  useEffect(() => {
    const el = root.current!;
    const target = el.querySelector<HTMLElement>(ITEMS) ?? el.querySelector<HTMLElement>("select, input, button:not(:disabled)") ?? el;
    target.focus({ preventScroll: true });
    // Reveal focus inside a tall menu without allowing the browser to scroll the document.
    const itemBox = target.getBoundingClientRect();
    const menuBox = el.getBoundingClientRect();
    if (itemBox.bottom > menuBox.bottom) el.scrollTop += itemBox.bottom - menuBox.bottom;
    else if (itemBox.top < menuBox.top) el.scrollTop += itemBox.top - menuBox.top;
  }, []);

  function close(giveFocusBack = true) {
    latest.current.onClose();
    const anchor = latest.current.anchor;
    if (giveFocusBack && anchor?.isConnected) anchor.focus({ preventScroll: true });
  }

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || composing(e) || !isTopOverlay(id)) return;
      e.preventDefault();
      e.stopPropagation();
      close();
    };
    // A press on the anchor is left to the anchor's own click handler, so the same button can open and close the menu.
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node;
      if (root.current?.contains(target) || latest.current.anchor?.contains(target)) return;
      close(false);
    };
    document.addEventListener("keydown", onKey, true);
    document.addEventListener("pointerdown", onPointerDown, true);
    return () => {
      document.removeEventListener("keydown", onKey, true);
      document.removeEventListener("pointerdown", onPointerDown, true);
    };
  }, [id]);

  function onKeyDown(e: ReactKeyboardEvent<HTMLDivElement>) {
    if (e.target !== e.currentTarget && !(e.target instanceof Element && e.target.closest(ITEMS))) return;
    if (props.returnFocusOnTab && props.anchor?.isConnected && e.key === "Tab" && !e.ctrlKey && !e.altKey && !e.metaKey
        && !composing(e) && isTopOverlay(id)) {
      e.preventDefault();
      e.stopPropagation();
      close();
      return;
    }
    const all = [...root.current!.querySelectorAll<HTMLElement>(ITEMS)];
    if (all.length === 0) return;
    const at = all.indexOf(document.activeElement as HTMLElement);
    let next: number | null = null;
    if (e.key === "ArrowDown") next = (at + 1) % all.length;
    else if (e.key === "ArrowUp") next = at < 0 ? all.length - 1 : (at - 1 + all.length) % all.length;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = all.length - 1;
    if (next === null) return;
    e.preventDefault();
    all[next]!.focus();
  }

  function activate(key: string, item: Extract<MenuItem, { kind: "item" }>) {
    if (item.confirmLabel && confirming !== key) {
      setConfirming(key);
      return;
    }
    item.onSelect();
    if (!item.keepOpen) close();
  }

  return createPortal(
    <div
      ref={root}
      className={`menu menu-surface${props.className ? ` ${props.className}` : ""}`}
      role={props.role ?? "menu"}
      aria-label={label}
      tabIndex={-1}
      onKeyDown={onKeyDown}
      onFocus={e => { focusedItem.current = e.target.closest<HTMLElement>(ITEMS); }}
      // Focus leaving the menu closes it. The anchor can still toggle it when clicked.
      onBlur={e => {
        const to = e.relatedTarget as Node | null;
        if (to && !root.current?.contains(to)) focusedItem.current = null;
        if (!root.current?.contains(to) && !latest.current.anchor?.contains(to)) close(false);
      }}
    >
      {items.map((item, i) => {
        if (item.kind === "sep") return <div key={i} className="menu-sep" role="separator" />;
        if (item.kind === "head") return <div key={i} className="menu-head">{item.label}</div>;
        if (item.kind === "custom") return <div key={i} className="menu-custom">{item.node}</div>;
        const key = item.id === undefined ? String(i) : `item:${item.id}`;
        const radio = item.checked !== undefined;
        const asking = confirming === key && item.confirmLabel !== undefined;
        return (
          <button
            key={key}
            type="button"
            role={radio ? "menuitemradio" : "menuitem"}
            aria-checked={radio ? item.checked : undefined}
            aria-keyshortcuts={item.keyShortcuts}
            disabled={item.disabled}
            tabIndex={-1}
            className={`menu-item${item.danger ? " danger" : ""}${asking ? " confirm" : ""}`}
            onClick={() => activate(key, item)}
          >
            {radio ? <span className="ck">{item.checked ? <Icon name="check" size={15} strokeWidth={1.5} /> : null}</span> : null}
            {item.icon ? <Icon name={item.icon} size={15} strokeWidth={1.5} /> : null}
            <span className="menu-label">{asking ? item.confirmLabel : item.label}{item.description ? <small>{item.description}</small> : null}</span>
            {item.kbd ? <kbd className="menu-kbd" aria-hidden="true">{item.kbd}</kbd> : null}
          </button>
        );
      })}
    </div>,
    document.body,
  );
}
