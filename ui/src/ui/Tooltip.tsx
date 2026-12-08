import { cloneElement, useEffect, useId, useLayoutEffect, useRef, useState, type ReactElement, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { composing, isLocalEscape } from "./hotkeys";
import { leaveClosingCopy } from "./overlay";
import "./primitives.css";

let lastClosedAt = -Infinity;
let mounted = 0;

type TriggerProps = { "aria-describedby"?: string; "aria-label"?: string; disabled?: boolean };

/** One trigger, with its accessible name still owned by the caller. Never moves focus. */
export function Tooltip({ children, content, side = "top", dismissOnEscape = true }: {
  children: ReactElement<TriggerProps>;
  content: ReactNode;
  side?: "top" | "bottom" | "left" | "right";
  /** Let a parent handle Escape when it also dismisses the trigger. */
  dismissOnEscape?: boolean;
}) {
  const id = useId();
  const anchor = useRef<HTMLSpanElement>(null);
  const tip = useRef<HTMLDivElement>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const isOpen = useRef(false);
  const pointerFocus = useRef(false);
  const [open, setOpen] = useState(false);
  const hasContent = content !== null && content !== undefined && content !== "";
  const visible = open && hasContent;

  function cancelTimer() {
    clearTimeout(timer.current);
    timer.current = undefined;
  }
  function show() {
    cancelTimer();
    if (!hasContent) return;
    isOpen.current = true;
    setOpen(true);
  }
  function close() {
    cancelTimer();
    if (isOpen.current) lastClosedAt = Date.now();
    isOpen.current = false;
    setOpen(false);
  }

  useEffect(() => {
    mounted++;
    return () => {
      cancelTimer();
      if (--mounted === 0) lastClosedAt = -Infinity;
    };
  }, []);

  useEffect(() => {
    if (!hasContent) close();
  }, [hasContent]);

  useEffect(() => {
    if (!visible || !dismissOnEscape) return;
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || composing(event) || isLocalEscape(event)) return;
      event.preventDefault();
      event.stopPropagation();
      close();
    };
    document.addEventListener("keydown", escape, true);
    return () => document.removeEventListener("keydown", escape, true);
  }, [visible, dismissOnEscape]);

  useLayoutEffect(() => {
    if (!visible) return;
    function position() {
      const el = tip.current, trigger = anchor.current;
      if (!el || !trigger) return;
      const rect = trigger.getBoundingClientRect();
      // the layout size: the enter animation scales the box
      const width = el.offsetWidth, height = el.offsetHeight;
      const gap = 8, margin = 8;
      let placement = side;
      if (side === "top" && rect.top < height + gap + margin) placement = "bottom";
      if (side === "bottom" && window.innerHeight - rect.bottom < height + gap + margin) placement = "top";
      if (side === "left" && rect.left < width + gap + margin) placement = "right";
      if (side === "right" && window.innerWidth - rect.right < width + gap + margin) placement = "left";
      const horizontal = placement === "left" || placement === "right";
      const x = horizontal ? placement === "left" ? rect.left - width - gap : rect.right + gap : rect.left + (rect.width - width) / 2;
      const y = horizontal ? rect.top + (rect.height - height) / 2 : placement === "top" ? rect.top - height - gap : rect.bottom + gap;
      const left = Math.max(margin, Math.min(x, window.innerWidth - width - margin));
      const top = Math.max(margin, Math.min(y, window.innerHeight - height - margin));
      el.style.left = `${left}px`;
      el.style.top = `${top}px`;
      el.style.setProperty("--tooltip-arrow-x", `${Math.max(8, Math.min(rect.left + rect.width / 2 - left, width - 8))}px`);
      el.style.setProperty("--tooltip-arrow-y", `${Math.max(8, Math.min(rect.top + rect.height / 2 - top, height - 8))}px`);
      el.dataset.side = placement;
    }
    position();
    window.addEventListener("resize", position);
    window.addEventListener("scroll", position, true);
    return () => {
      window.removeEventListener("resize", position);
      window.removeEventListener("scroll", position, true);
    };
  }, [visible, side, content]);

  useLayoutEffect(() => {
    if (!visible) return;
    const el = tip.current;
    return () => leaveClosingCopy(el);
  }, [visible]);

  const describedBy = [children.props["aria-describedby"], visible ? id : undefined].filter(Boolean).join(" ") || undefined;
  return (
    <>
      <span
        ref={anchor}
        className="tooltip-trigger"
        tabIndex={children.props.disabled ? 0 : undefined}
        aria-label={children.props.disabled ? children.props["aria-label"] : undefined}
        aria-describedby={children.props.disabled ? describedBy : undefined}
        onPointerDown={() => { pointerFocus.current = true; }}
        onPointerUp={() => { pointerFocus.current = false; }}
        onPointerEnter={event => {
          if (!hasContent || event.pointerType === "touch") return;
          cancelTimer();
          timer.current = setTimeout(show, Date.now() - lastClosedAt < 1000 ? 100 : 500);
        }}
        onPointerLeave={() => {
          pointerFocus.current = false;
          close();
        }}
        onFocus={event => {
          if (!pointerFocus.current && event.target.matches(":focus-visible")) show();
        }}
        onBlur={close}
      >
        {cloneElement(children, { "aria-describedby": describedBy })}
      </span>
      {visible ? createPortal(<div ref={tip} id={id} role="tooltip" className="tooltip">{content}</div>, document.body) : null}
    </>
  );
}
