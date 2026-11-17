import { useCallback, useEffect, useRef, type KeyboardEvent } from "react";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useQueue } from "../../state/queue";
import { useSessions } from "../../state/sessions";
import { useUnsent, type Unsent } from "../../state/unsent";
import { flash } from "../../ui/flash";
import { useHotkey } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { HintLine } from "./HintLine";
import { baseName } from "./MessageBubble";
import { QueueCards } from "./QueueCards";
import "./composer.css";

const NOTHING: Unsent = { text: "", attachments: [] };

/** `files` added to `have`, each path once. */
const withFiles = (have: string[], files: string[]) => [...have, ...files.filter((path, i) => !have.includes(path) && files.indexOf(path) === i)];

/**
 * The message box of a chat session (S-CH-4…8): the files to attach, the text, and one round button that is Send, or Stop
 * while the agent works and there is nothing to send. Enter sends (while the agent works, it queues the message); Ctrl or
 * Meta+Enter steers it into the running turn; Shift+Enter is a new line; Esc stops the agent while the box is empty.
 */
export function Composer(props: { sessionId: string }) {
  const { sessionId: id } = props;
  const t = useT();
  const api = useApi();
  const session = useSessions(s => s.byId[id]);
  const { text, attachments } = useUnsent(s => s.bySession[id]) ?? NOTHING;
  const input = useRef<HTMLTextAreaElement>(null);
  const sending = useRef(false);
  const running = session?.state === "working" || session?.state === "needs_permission";
  const empty = text.trim() === "" && attachments.length === 0;
  const stop = running && empty;
  const change = (patch: Partial<Unsent>) => useUnsent.getState().set(id, patch);
  const current = () => useUnsent.getState().bySession[id] ?? NOTHING;
  const stopAgent = () => void api.sessionStop(id).catch(e => flash(errorText(e)));

  const attach = useCallback((files: string[]) => useUnsent.getState().set(id, { attachments: withFiles((useUnsent.getState().bySession[id] ?? NOTHING).attachments, files) }), [id]);
  // files dropped on the window join the message of the session on screen
  useEffect(() => api.onFileDrop(attach), [api, attach]);

  // Esc stops the agent while the box is empty. In another field (the reason of a permission card) it is that field's.
  useHotkey(
    "escape",
    e => {
      if (e.target instanceof Element && e.target !== input.current && e.target.closest("input, textarea, select")) return;
      stopAgent();
    },
    { allowInInput: true, enabled: stop },
  );

  const submit = async (steer: boolean) => {
    const body = text.trim();
    if (sending.current || (body === "" && attachments.length === 0)) return;
    sending.current = true;
    change({ text: "", attachments: [] });
    try {
      const outcome = await api.sessionSend(id, body, attachments, steer);
      if (outcome.type === "queued") {
        // the core announces the queue too (`queue-changed`); the answer alone is enough where nothing listens to it
        const queue = useQueue.getState().bySession[id] ?? [];
        if (!queue.some(m => m.id === outcome.queued.id)) useQueue.getState().set(id, [...queue, outcome.queued]);
      }
    } catch (e) {
      // nothing was sent: the message comes back, in front of whatever was typed meanwhile
      const now = current();
      change({ text: now.text === "" ? body : `${body}\n${now.text}`, attachments: withFiles(attachments, now.attachments) });
      flash(errorText(e));
    } finally {
      sending.current = false;
    }
  };

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    // an Enter that confirms an IME composition (Telex, VNI) is not a send
    if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return;
    e.preventDefault();
    void submit(e.ctrlKey || e.metaKey);
  };

  const edit = (queuedText: string, files: string[]) => {
    const now = current();
    change({ text: now.text.trim() === "" ? queuedText : `${now.text}\n${queuedText}`, attachments: withFiles(now.attachments, files) });
    input.current?.focus();
  };

  const agent = t(`agent.${session?.agent ?? "claude"}`);
  const label = t("composer.placeholder", { agent });
  return (
    <div className="composer">
      <QueueCards sessionId={id} onEdit={edit} />
      {attachments.length > 0 ? (
        <div className="catts">
          {attachments.map(path => (
            <span key={path} className="fchip" title={path}>
              <Icon name="file" size={14} />
              {baseName(path)}
              <button type="button" aria-label={t("composer.remove_attachment", { name: baseName(path) })} onClick={() => change({ attachments: attachments.filter(p => p !== path) })}>
                <Icon name="x" size={14} />
              </button>
            </span>
          ))}
        </div>
      ) : null}
      <HintLine sessionId={id} />
      <div className="compose">
        <button
          type="button"
          className="ib"
          aria-label={t("composer.attach")}
          onClick={() =>
            void api.pickFiles().then(
              files => files.length > 0 && attach(files),
              e => flash(errorText(e)),
            )
          }
        >
          <Icon name="clip" size={20} />
        </button>
        <textarea ref={input} rows={1} value={text} aria-label={label} placeholder={label} onChange={e => change({ text: e.target.value })} onKeyDown={onKeyDown} />
        <button type="button" className={`ib send${stop ? " stop" : ""}`} aria-label={stop ? t("composer.stop") : t("composer.send")} disabled={!stop && empty} onClick={() => (stop ? stopAgent() : void submit(false))}>
          <Icon name={stop ? "stop" : "send"} size={stop ? 16 : 20} />
        </button>
      </div>
    </div>
  );
}
