import { useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { Icon } from "../../ui/Icon";
import { composing } from "../../ui/hotkeys";
import { ModeChip } from "./ModeChip";
import { ContextRing, ModelChips } from "./AgentControls";
import "./toolbar.css";

/** Attachments and mode lead; model settings and send stay together (S-PM-1). */
export function ComposerToolbar(props: { sessionId: string; attach?: ReactNode; send?: ReactNode }) {
  const session = useSessions(s => s.byId[props.sessionId]);
  if (!session || session.mode !== "chat" || session.agent === "blank") return null;
  return <Toolbar key={session.id} session={session} attach={props.attach} send={props.send} />;
}

function Toolbar({ session, attach, send }: { session: Session; attach?: ReactNode; send?: ReactNode }) {
  const t = useT();
  const id = useId();
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const [overflow, setOverflow] = useState(0);
  const [open, setOpen] = useState(false);
  const hasContext = (session.context_usage?.max_tokens ?? 0) > 0;
  const showMore = overflow > 0;
  const showModelInMore = overflow === 2;
  const label = t("next.composer.moreControls");

  useLayoutEffect(() => {
    const bar = root.current!;
    const leading = bar.querySelector<HTMLElement>(".ctools-leading")!;
    const trailing = bar.querySelector<HTMLElement>(".ctools-trailing")!;
    const options = bar.querySelector<HTMLElement>(".ctools-options")!;
    const items = [...leading.children, ...options.children, trailing.lastElementChild!];
    const width = (element: Element) => element.getBoundingClientRect().width;
    const measure = () => {
      const css = getComputedStyle(bar);
      const available = width(bar) - (parseFloat(css.paddingLeft) || 0) - (parseFloat(css.paddingRight) || 0);
      if (available <= 0) return;
      const gap = parseFloat(css.columnGap) || 4;
      const [attachWidth, modeWidth, moreWidth, modelWidth, ...rest] = items.map(width);
      const [contextWidth, sendWidth] = hasContext ? rest : [0, rest[0]!];
      const pinned = attachWidth! + modeWidth! + sendWidth! + 3 * gap;
      const all = pinned + modelWidth! + contextWidth! + (hasContext ? gap : 0);
      const next = available >= all ? 0
        : hasContext && available >= pinned + modelWidth! + moreWidth! + gap ? 1 : 2;
      setOverflow(previous => open && (hasContext || previous === 2) ? Math.max(previous, next) : next);
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(bar);
    items.forEach(item => observer.observe(item));
    return () => observer.disconnect();
  }, [hasContext, open]);

  useLayoutEffect(() => {
    if (open) root.current?.querySelector<HTMLElement>("[data-toolbar-popup] button")?.focus({ preventScroll: true });
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const outside = (event: PointerEvent) => {
      if (!(event.target instanceof Element) || root.current?.contains(event.target)) return;
      if (event.target.closest(".composer-model-menu") && root.current?.querySelector(".cchip-model[aria-expanded=true]")) return;
      setOpen(false);
    };
    document.addEventListener("pointerdown", outside);
    return () => document.removeEventListener("pointerdown", outside);
  }, [open]);

  return (
    <div ref={root} className="ctools composer-controls" data-local-escape={open || undefined} onKeyDown={event => {
      if (!open || event.key !== "Escape" || composing(event.nativeEvent)) return;
      event.preventDefault();
      event.stopPropagation();
      setOpen(false);
      trigger.current?.focus({ preventScroll: true });
    }}>
      <div className="ctools-leading">
        <div>{attach}</div>
        <div><ModeChip session={session} /></div>
        <div data-toolbar-hidden={!showMore || undefined} inert={!showMore} aria-hidden={!showMore || undefined}>
          <button ref={trigger} type="button" className="btn btn-ghost btn-icon-sm" aria-label={label}
            aria-expanded={open} aria-controls={open ? id : undefined} onClick={() => setOpen(value => !value)}>
            <Icon name="dots" size={16} />
          </button>
        </div>
      </div>
      <div className="ctools-trailing">
        <div className="ctools-options" id={showModelInMore && open ? id : undefined}
          data-toolbar-popup={showModelInMore && open || undefined} data-toolbar-hidden={showModelInMore && !open || undefined}
          inert={showModelInMore && !open} aria-hidden={showModelInMore && !open || undefined}
          role={showModelInMore && open ? "group" : undefined} aria-label={showModelInMore && open ? label : undefined}>
          <div><ModelChips key={session.agent} session={session} /></div>
          {hasContext && <div id={!showModelInMore && open ? id : undefined}
            data-toolbar-popup={overflow === 1 && open || undefined} data-toolbar-hidden={overflow === 1 && !open || undefined}
            inert={overflow === 1 && !open} aria-hidden={overflow === 1 && !open || undefined}
            role={overflow === 1 && open ? "group" : undefined} aria-label={overflow === 1 && open ? label : undefined}>
            <ContextRing usage={session.context_usage} />
          </div>}
        </div>
        <div>{send}</div>
      </div>
    </div>
  );
}
