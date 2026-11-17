import { useEffect, useId, useLayoutEffect, useRef, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Icon } from "./Icon";
import { isTopOverlay, useOverlayStore } from "./overlay";
import "./modal.css";

const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"]), [contenteditable]:not([contenteditable="false"])';

/**
 * A modal dialog: backdrop (a press on it closes), focus goes in and stays in, Esc closes, and it
 * registers as an overlay so shortcuts stay silent behind it. Focus returns to where it was.
 * `headerStart` (a Back button) sits before the title and `closeLabel` adds a round ✕ button after it.
 */
export function Modal(props: {
  title: string;
  onClose: () => void;
  width?: number;
  children: ReactNode;
  footer?: ReactNode;
  headerStart?: ReactNode;
  closeLabel?: string;
}) {
  const { title, width = 512, children, footer, headerStart, closeLabel } = props;
  const id = useId();
  const dialog = useRef<HTMLDivElement>(null);
  const onClose = useRef(props.onClose);
  useLayoutEffect(() => {
    onClose.current = props.onClose;
  });

  useEffect(() => {
    useOverlayStore.getState().openOverlay(id);
    return () => useOverlayStore.getState().closeOverlay(id);
  }, [id]);

  useEffect(() => {
    const el = dialog.current!;
    const before = document.activeElement as HTMLElement | null;
    // keep focus a child already took (autoFocus); otherwise the first focusable, or the dialog itself
    if (!el.contains(document.activeElement)) (el.querySelector<HTMLElement>(FOCUSABLE) ?? el).focus();
    return () => {
      if (before?.isConnected) before.focus();
    };
  }, []);

  // Esc and Tab are handled here, not by useHotkey: they must work while this overlay is open, and only
  // for the top one when overlays are stacked (a menu opened from the dialog gets them first).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.isComposing || !isTopOverlay(id)) return;
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        onClose.current();
      } else if (e.key === "Tab") {
        const el = dialog.current!;
        const items = [...el.querySelectorAll<HTMLElement>(FOCUSABLE)];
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
  }, [id]);

  const heading = (
    <h2 id={`${id}-title`} className="modal-title">
      {title}
    </h2>
  );

  return createPortal(
    <div
      className="modal-backdrop"
      onMouseDown={e => {
        if (e.target === e.currentTarget) onClose.current();
      }}
    >
      <div ref={dialog} className="modal" role="dialog" aria-modal="true" aria-labelledby={`${id}-title`} tabIndex={-1} style={{ width }}>
        {headerStart || closeLabel ? (
          <div className="modal-head">
            {headerStart}
            {heading}
            {closeLabel ? (
              <button type="button" className="modal-x" aria-label={closeLabel} title={closeLabel} onClick={() => onClose.current()}>
                <Icon name="x" size={20} />
              </button>
            ) : null}
          </div>
        ) : (
          heading
        )}
        <div className="modal-body">{children}</div>
        {footer ? <div className="modal-footer">{footer}</div> : null}
      </div>
    </div>,
    document.body,
  );
}
