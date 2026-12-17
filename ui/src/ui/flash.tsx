// Keep the store, flash() and Flash in one file: Windows treats flash.ts and Flash.tsx as the same path.
import { createPortal } from "react-dom";
import { create } from "zustand";
import { useT } from "../i18n";
import type { DescribedError } from "../ipc/errorText";
import { resetters } from "../state/registry";
import { Icon } from "./Icon";
import { Tooltip } from "./Tooltip";
import { CopyErrorDetails, ErrorDetails } from "./ErrorState";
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
const timers = new Map<number, ReturnType<typeof setTimeout>>();
let nextId = 0;

function dismiss(id: number) {
  clearTimeout(timers.get(id));
  timers.delete(id);
  useFlash.setState(state => {
    const messages = state.messages.filter(message => message.id !== id);
    return { messages, text: messages.at(-1)?.text ?? null };
  });
}
export function clearFlash(key: string): void {
  const message = useFlash.getState().messages.find(item => item.key === key);
  if (message) dismiss(message.id);
}

function startTimer(message: Message) {
  timers.set(message.id, setTimeout(() => dismiss(message.id), message.action ? 8000 : 5000));
}

/** Feedback lasts 5s, or 8s with an action. Blocking errors can explicitly persist. */
export function flash(value: string | DescribedError, options: FlashOptions = {}): void {
  const text = typeof value === "string" ? value : value.title;
  const diagnostics = typeof value === "string" ? {} : { detail: value.detail, code: value.code };
  const previous = options.key === undefined ? undefined : useFlash.getState().messages.find(m => m.key === options.key);
  const message = { ...options, id: previous?.id ?? ++nextId, text, ...diagnostics };
  if (previous) {
    clearTimeout(timers.get(previous.id));
    timers.delete(previous.id);
  }
  useFlash.setState(state => ({ text, messages: previous
    ? state.messages.map(m => m.id === previous.id ? message : m)
    : [...state.messages, message] }));
  if (!options.persistent) startTimer(message);
}

resetters.push(() => {
  for (const timer of timers.values()) clearTimeout(timer);
  timers.clear();
  useFlash.setState({ text: null, messages: [] });
});

/**
 * Mount once. The stack is on the page from the start, empty: a polite live region only speaks what is added to it after
 * it exists, so a region born with its first toast is often not read (UI_AUDIT_3 finding 4). An error is also an alert.
 */
export function Flash() {
  const t = useT();
  const messages = useFlash(state => state.messages);
  return createPortal(
    <div className="flash-stack" aria-live="polite" aria-relevant="additions text">
      {messages.map(message => {
        const kind = message.kind ?? "info";
        return <div key={message.id} data-flash-key={message.key} className={`flash flash-${kind}`} role={kind === "error" ? "alert" : "status"} aria-live={kind === "error" ? "assertive" : "polite"}>
          <Icon name={kind === "success" ? "check" : kind === "info" ? "info" : "alert"} />
          <div className="flash-content"><div className="flash-title">{message.text}</div>{message.body ? <div className="flash-body">{message.body}</div> : null}
            {message.detail && <ErrorDetails detail={message.detail} onToggle={event => {
              if (message.persistent) return;
              clearTimeout(timers.get(message.id));
              if (event.currentTarget.open) timers.delete(message.id);
              else startTimer(message);
            }} />}
            {message.code !== undefined && <CopyErrorDetails error={{ code: message.code, title: message.text, detail: message.detail ?? "" }} />}
          </div>
          {message.action ? <button type="button" className="btn btn-ghost btn-sm" onClick={() => { message.action!.onClick(); dismiss(message.id); }}>{message.action.label}</button> : null}
          {message.persistent ? <Tooltip content={t("common.close")}><button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("common.close")} onClick={() => dismiss(message.id)}><Icon name="x" size={12} /></button></Tooltip> : null}
        </div>;
      })}
    </div>, document.body,
  );
}
