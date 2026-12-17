import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { useT } from "../i18n";
import { composing, isLocalEscape } from "../ui/hotkeys";

export type RailMessage = { id: string; prompt: string; reply: string };

const MAX_TICKS = 20;

export function MessageRail({ messages, onJump }: {
  messages: RailMessage[];
  onJump: (id: string) => void;
}) {
  const t = useT();
  const rail = useRef<HTMLDivElement>(null);
  const focusRequest = useRef<string>(null);
  const description = useId();
  const [focusId, setFocusId] = useState<string | null>(null);
  const [previewId, setPreviewId] = useState<string | null>(null);
  const tabId = messages.find(message => message.id === focusId)?.id ?? messages[0]?.id;
  const preview = messages.find(message => message.id === previewId);

  useEffect(() => {
    if (previewId !== null && !preview) setPreviewId(null);
    if (focusId !== null && tabId !== focusId) setFocusId(null);
  }, [focusId, preview, previewId, tabId]);

  useEffect(() => {
    if (!preview) return;
    // A pointer preview can be open while focus is still in the transcript or composer.
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented || composing(event) || isLocalEscape(event)) return;
      event.preventDefault();
      event.stopPropagation();
      setPreviewId(null);
    };
    document.addEventListener("keydown", escape, true);
    return () => document.removeEventListener("keydown", escape, true);
  }, [preview]);

  useLayoutEffect(() => {
    const id = focusRequest.current;
    if (id === null) return;
    focusRequest.current = null;
    rail.current?.querySelector<HTMLButtonElement>(`[data-rail-id="${id}"]`)?.focus({ preventScroll: true });
  }, [focusId]);

  if (!messages.length) return null;
  const sampled = new Set<number>();
  if (messages.length > MAX_TICKS) {
    const samples = MAX_TICKS - 2;
    for (let i = 0; i < samples; i++) sampled.add(Math.round(i * (messages.length - 1) / (samples - 1)));
  }

  return <div ref={rail} className="message-rail" role="toolbar" aria-label={t("next.chat.rail")} aria-orientation="vertical"
    onPointerLeave={() => setPreviewId(null)}
    onBlur={event => { if (!event.currentTarget.contains(event.relatedTarget)) setPreviewId(null); }}
    onKeyDown={event => {
      if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || composing(event.nativeEvent)) return;
      const index = messages.findIndex(message => message.id === tabId);
      const next = { ArrowUp: index - 1, ArrowDown: index + 1, Home: 0, End: messages.length - 1 }[event.key];
      if (next === undefined) return;
      event.preventDefault();
      const id = messages[next]?.id;
      if (id === undefined || id === tabId) return;
      focusRequest.current = id;
      setFocusId(id);
    }}>
    {messages.map(({ id, prompt, reply }, index) => {
      if (messages.length > MAX_TICKS && !sampled.has(index) && id !== tabId && id !== previewId) return null;
      const showing = preview?.id === id;
      return <div className="message-rail-slot" key={id}>
        <button type="button" data-rail-id={id} tabIndex={id === tabId ? 0 : -1}
          aria-label={t("next.chat.railMessage", { index: index + 1, count: messages.length, text: prompt })}
          aria-describedby={showing ? description : undefined}
          onPointerEnter={event => { if (event.pointerType !== "touch") setPreviewId(id); }}
          onFocus={event => {
            setFocusId(id);
            if (event.currentTarget.matches(":focus-visible")) setPreviewId(id);
          }}
          onClick={() => {
            setPreviewId(null);
            onJump(id);
          }}>
          <span aria-hidden="true" />
        </button>
        {showing ? <div className="message-rail-preview" id={description} role="tooltip">
          <p>{prompt}</p>
          {reply ? <p>{reply}</p> : null}
        </div> : null}
      </div>;
    })}
  </div>;
}
