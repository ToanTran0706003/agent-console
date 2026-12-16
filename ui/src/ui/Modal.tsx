import { useEffect, useId, useLayoutEffect, useRef, type ReactNode, type RefObject } from "react";
import { createPortal } from "react-dom";
import { Icon } from "./Icon";
import { Tooltip } from "./Tooltip";
import { isTopOverlay, leaveClosingCopy, useOverlayStore } from "./overlay";
import { composing } from "./hotkeys";
import "./modal.css";

export const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"]), [contenteditable]:not([contenteditable="false"])';

function focusableIn(dialog: HTMLElement) {
  return [...dialog.querySelectorAll<HTMLElement>(`${FOCUSABLE}, details > summary:first-of-type`)]
    .filter(item => item.tabIndex >= 0 && !item.closest("[hidden], [inert], details:not([open]) > :not(summary)"));
}

/**
 * A modal dialog: backdrop (a press on it closes), focus goes in and stays in, Esc closes, and it
 * registers as an overlay so shortcuts stay silent behind it. Focus returns to where it was.
 * `headerStart` (a Back button) sits before the title; `closeLabel` adds the shared icon close button.
 */
export function Modal(props: {
  title: string;
  onClose: () => void;
  /** Esc runs this instead of closing (an inline confirm cancels in place); the X and the backdrop still close. */
  onDismiss?: () => void;
  width?: number;
  size?: "confirm" | "form" | "list";
  description?: string;
  role?: "dialog" | "alertdialog";
  children: ReactNode;
  footer?: ReactNode;
  headerStart?: ReactNode;
  closeLabel?: string;
  autoFocusClose?: boolean;
  closeDisabled?: boolean;
  /** Where to restore focus when the opener is removed with the dialog. */
  fallbackFocus?: RefObject<HTMLElement | null>;
  /** Shells keep Esc/Tab while their input owns focus; every other modal keeps the default capture. */
  terminalKeys?: boolean;
  /** Palette keeps its specialized list geometry while sharing overlay and focus behavior. */
  variant?: "palette";
  id?: string;
}) {
  const { title, width = props.size ? { confirm: 420, form: 480, list: 520 }[props.size] : 512, children, footer, headerStart, closeLabel, description, role = "dialog" } = props;
  const ownId = useId();
  const id = props.id ?? ownId;
  const palette = props.variant === "palette";
  const backdrop = useRef<HTMLDivElement>(null);
  const dialog = useRef<HTMLDivElement>(null);
  const opener = useRef(document.activeElement as HTMLElement | null);
  // The exit animation is a closing copy (leaveClosingCopy), so every way of closing gets it and the owner is asked at once.
  function close(escape = false) {
    if (props.closeDisabled) return;
    if (escape && props.onDismiss) props.onDismiss();
    else props.onClose();
  }
  const requestClose = useRef(close);
  useLayoutEffect(() => {
    requestClose.current = close;
  });

  useLayoutEffect(() => {
    const el = backdrop.current;
    return () => leaveClosingCopy(el);
  }, []);

  useEffect(() => {
    useOverlayStore.getState().openOverlay(id);
    return () => useOverlayStore.getState().closeOverlay(id);
  }, [id]);

  useEffect(() => {
    const el = dialog.current!;
    const before = opener.current;
    // keep focus a child already took (autoFocus); otherwise the first focusable past the X (its tooltip would open), or the dialog itself
    if (!el.contains(document.activeElement)) (focusableIn(el).find(e => !e.classList.contains("modal-x")) ?? el).focus();
    return () => {
      if (before?.isConnected) before.focus();
      else if (document.activeElement === document.body || el.contains(document.activeElement)) props.fallbackFocus?.current?.focus();
    };
  }, []);

  // Esc and Tab are handled here, not by useHotkey: they must work while this overlay is open, and only
  // for the top one when overlays are stacked (a menu opened from the dialog gets them first).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (composing(e) || !isTopOverlay(id)) return;
      if (props.terminalKeys && (e.key === "Escape" || e.key === "Tab") && e.target instanceof Element && e.target.closest("[data-modal-terminal]")) return;
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        requestClose.current(true);
      } else if (e.key === "Tab") {
        const el = dialog.current!;
        const items = focusableIn(el);
        const first = items[0] ?? el;
        const last = items.at(-1) ?? el;
        const active = document.activeElement;
        if (!el.contains(active) || (e.shiftKey && (active === first || active === el))) {
          e.preventDefault();
          (e.shiftKey ? last : first).focus();
        } else if (!e.shiftKey && active === last) {
          e.preventDefault();
          first.focus();
        }
      }
    };
    document.addEventListener("keydown", onKey, true);
    return () => document.removeEventListener("keydown", onKey, true);
  }, [id, props.terminalKeys]);

  const heading = (
    <h2 id={`${id}-title`} className="modal-title">
      {title}
    </h2>
  );

  return createPortal(
    <div
      ref={backdrop}
      className={palette ? "palette-backdrop" : "modal-backdrop"}
      onMouseDown={e => {
        if (e.target === e.currentTarget) requestClose.current();
      }}
    >
      <div ref={dialog} className={palette ? "palette" : props.size === "confirm" || props.size === "form" ? "modal modal-compact" : "modal"} role={role} aria-modal="true" aria-label={palette ? title : undefined} aria-labelledby={palette ? undefined : `${id}-title`} aria-describedby={description ? `${id}-description` : undefined} tabIndex={-1} style={palette ? undefined : { width }}>
        {palette ? children : <>{headerStart || closeLabel ? (
          <div className="modal-head">
            {headerStart}
            {heading}
            {closeLabel ? (
              <Tooltip content={closeLabel}>
                <button type="button" autoFocus={props.autoFocusClose} className="btn btn-ghost btn-icon-xs modal-x" aria-label={closeLabel} disabled={props.closeDisabled} onClick={() => requestClose.current()}>
                  <Icon name="x" size={16} />
                </button>
              </Tooltip>
            ) : null}
          </div>
        ) : (
          heading
        )}
        {description ? <p id={`${id}-description`} className="modal-description">{description}</p> : null}
        <div className="modal-body">{children}</div>
        {footer ? <div className="modal-footer">{footer}</div> : null}
        </>}
      </div>
    </div>,
    document.body,
  );
}
