// Keep the store, flash() and Flash in one file: Windows treats flash.ts and Flash.tsx as the same path.
import { useLayoutEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { create } from "zustand";
import { useT } from "../i18n";
import type { DescribedError } from "../ipc/errorText";
import { resetters } from "../state/registry";
import { Icon } from "./Icon";
import { Tooltip } from "./Tooltip";
import { CopyErrorDetails, ErrorDetails } from "./ErrorState";
import { leaveClosingCopy } from "./overlay";
import "./flash.css";

type FlashOptions = {
  key?: string;
  kind?: "info" | "success" | "warning" | "error";
  body?: string;
  persistent?: boolean;
  action?: { label: string; onClick(): void };
};
type Message = FlashOptions & { id: number; text: string; detail?: string; code?: DescribedError["code"] };
/** text remains the latest message for existing callers inspecting feedback. */
export const useFlash = create<{ text: string | null; messages: Message[] }>()(() => ({ text: null, messages: [] }));
const MAX_VISIBLE = 3;
type Countdown = {
  remaining: number | null;
  startedAt: number;
  paused: boolean;
  timeout?: ReturnType<typeof setTimeout>;
};
const timers = new Map<number, Countdown>();
let nextId = 0;

function dismiss(id: number) {
  clearTimeout(timers.get(id)?.timeout);
  timers.delete(id);
  useFlash.setState(state => {
    const messages = state.messages.filter(message => message.id !== id);
    return { messages, text: messages.at(-1)?.text ?? null };
  });
}

function pause(id: number): void {
  const timer = timers.get(id);
  if (!timer || timer.paused) return;
  timer.paused = true;
  if (timer.timeout === undefined || timer.remaining === null) return;
  clearTimeout(timer.timeout);
  timer.timeout = undefined;
  timer.remaining = Math.max(0, timer.remaining - (Date.now() - timer.startedAt));
}

function resume(id: number): void {
  const timer = timers.get(id);
  if (!timer) return;
  timer.paused = false;
  if (timer.timeout !== undefined || timer.remaining === null) return;
  timer.startedAt = Date.now();
  timer.timeout = setTimeout(() => dismiss(id), timer.remaining);
}

/** Feedback lasts 5s, or 8s with an action. Blocking errors can explicitly persist. */
export function flash(value: string | DescribedError, options: FlashOptions = {}): void {
  const text = typeof value === "string" ? value : value.title;
  const diagnostics = typeof value === "string" ? {} : { detail: value.detail, code: value.code };
  const previous = options.key === undefined ? undefined : useFlash.getState().messages.find(m => m.key === options.key);
  const message = { ...options, id: previous?.id ?? ++nextId, text, ...diagnostics };
  const timer = timers.get(message.id);
  clearTimeout(timer?.timeout);
  const paused = timer?.paused ?? false;
  timers.set(message.id, { remaining: options.persistent ? null : options.action ? 8000 : 5000, startedAt: 0, paused });
  if (!paused) resume(message.id);
  useFlash.setState(state => ({ text, messages: previous
    ? state.messages.map(m => m.id === previous.id ? message : m)
    : [...state.messages, message] }));
}

resetters.push(() => {
  for (const timer of timers.values()) clearTimeout(timer.timeout);
  timers.clear();
  useFlash.setState({ text: null, messages: [] });
});

function Toast({ message }: { message: Message }) {
  const t = useT();
  const { id, action } = message;
  const root = useRef<HTMLDivElement>(null);
  const holds = useRef(new Set<"pointer" | "focus" | "details">());
  const kind = message.kind ?? "info";

  function hold(reason: "pointer" | "focus" | "details", active: boolean) {
    if (active) holds.current.add(reason);
    else holds.current.delete(reason);
    if (holds.current.size) pause(id);
    else resume(id);
  }

  useLayoutEffect(() => {
    // A keyed update can remove an open disclosure or a focused button without firing toggle or blur.
    if (!message.detail) holds.current.delete("details");
    if (!root.current?.contains(document.activeElement)) holds.current.delete("focus");
    if (!holds.current.size) resume(message.id);
  }, [message]);

  useLayoutEffect(() => {
    const element = root.current;
    return () => {
      if (timers.has(id)) {
        // A toast folded into the overflow row no longer has anything to hover or focus.
        resume(id);
        return;
      }
      if (!element) return;
      const { left, top, width } = element.getBoundingClientRect();
      if (width === 0) return;
      // The visual copy lives outside the stack, so retain the toast's position as the stack reflows.
      element.style.setProperty("--flash-exit-left", `${left}px`);
      element.style.setProperty("--flash-exit-top", `${top}px`);
      element.style.setProperty("--flash-exit-width", `${width}px`);
      leaveClosingCopy(element);
    };
  }, [id]);

  return <div
    ref={root}
    className={`flash flash-${kind}`}
    role={kind === "error" ? "alert" : "status"}
    aria-live={kind === "error" ? "assertive" : "polite"}
    onPointerEnter={() => hold("pointer", true)}
    onPointerLeave={() => hold("pointer", false)}
    onFocus={() => hold("focus", true)}
    onBlur={event => {
      if (!event.currentTarget.contains(event.relatedTarget)) hold("focus", false);
    }}
  >
    <Icon name={kind === "success" ? "check" : kind === "info" ? "info" : "alert"} />
    <div className="flash-content">
      <div className="flash-title">{message.text}</div>
      {message.body && <div className="flash-body">{message.body}</div>}
      {message.detail && <ErrorDetails detail={message.detail} onToggle={event => hold("details", event.currentTarget.open)} />}
      {message.code !== undefined && <CopyErrorDetails error={{ code: message.code, title: message.text, detail: message.detail ?? "" }} />}
    </div>
    {action && <button type="button" className="btn btn-ghost btn-sm" onClick={() => { action.onClick(); dismiss(id); }}>{action.label}</button>}
    <Tooltip content={t("flash.close")}>
      <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("flash.close")} onClick={() => dismiss(id)}><Icon name="x" size={12} /></button>
    </Tooltip>
  </div>;
}

/**
 * Mount once. The stack is on the page from the start, empty: a polite live region only speaks what is added to it after
 * it exists, so a region born with its first toast is often not read (UI_AUDIT_3 finding 4). An error is also an alert.
 */
export function Flash() {
  const t = useT();
  const messages = useFlash(state => state.messages);
  const hidden = messages.length - MAX_VISIBLE;
  return createPortal(
    <div className="flash-stack" aria-live="polite" aria-relevant="additions text">
      {hidden > 0 && <div className="flash-more">{t("flash.more", { n: hidden })}</div>}
      {messages.slice(-MAX_VISIBLE).map(message => <Toast key={message.id} message={message} />)}
    </div>, document.body,
  );
}
