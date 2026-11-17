import { useCallback, useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import type { AgentCommand } from "../../bindings/AgentCommand";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { useCommands } from "../../state/commands";
import { useQueue } from "../../state/queue";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUnsent, type Unsent } from "../../state/unsent";
import { flash } from "../../ui/flash";
import { useHotkey } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { Tooltip } from "../../ui/Tooltip";
import { ComposerToolbar } from "./ComposerToolbar";
import { HintLine } from "./HintLine";
import { baseName } from "./MessageBubble";
import { QueueCards } from "./QueueCards";
import { filterCommands, isExact, slashQuery } from "./slash";
import { SlashMenu } from "./SlashMenu";
import "./composer.css";

const NOTHING: Unsent = { text: "", attachments: [] };
const NO_COMMANDS: AgentCommand[] = [];

/** `files` added to `have`, each path once. */
const withFiles = (have: string[], files: string[]) => [...have, ...files.filter((path, i) => !have.includes(path) && files.indexOf(path) === i)];

/**
 * The message box of a chat session (S-CH-4…8): one surface with attachments, text and a toolbar with Send, or Stop
 * while the agent works and there is nothing to send. Enter sends (while the agent works, it queues the message); Ctrl or
 * Meta+Enter steers it into the running turn; Shift+Enter is a new line; Esc stops the agent while the box is empty.
 * A message that is one slash word (`/com`) opens the list of the agent's commands above the box (S-CH-10): ↑ ↓ move, Tab
 * (or Enter, unless the word is a whole command) completes, Esc closes the list and nothing else. The text is sent as typed.
 */
export function Composer(props: { sessionId: string; onSend?: () => void }) {
  const { sessionId: id } = props;
  const t = useT();
  const api = useApi();
  const session = useSessions(s => s.byId[id]);
  const enterQueues = useSettings(s => s.settings?.chat.enter_queues) ?? SETTINGS_BLOCK_DEFAULTS.chat.enter_queues;
  const { text, attachments } = useUnsent(s => s.bySession[id]) ?? NOTHING;
  const input = useRef<HTMLTextAreaElement>(null);
  const sending = useRef(false);
  const running = session?.state === "working" || session?.state === "needs_permission";
  const empty = text.trim() === "" && attachments.length === 0;
  const stop = running && empty;
  const change = (patch: Partial<Unsent>) => useUnsent.getState().set(id, patch);

  // S-CH-10: the list is open while the box has the cursor and its whole text is one slash word
  const commands = useCommands(s => s.bySession[id]) ?? NO_COMMANDS;
  const listId = useId();
  const [focused, setFocused] = useState(false);
  const [closed, setClosed] = useState(false); // Esc closed the list; the next key typed opens it again
  const [active, setActive] = useState(0);
  useEffect(() => {
    void useCommands.getState().load(api, id).catch(() => {}); // no list is no list: the hint says so
  }, [api, id]);
  const word = focused && !closed ? slashQuery(text) : null;
  const matches = word === null ? [] : filterCommands(commands, word);
  const index = Math.min(active, Math.max(0, matches.length - 1));
  const hint = word !== null && commands.length === 0;
  const complete = (command: AgentCommand) => {
    change({ text: `/${command.name} ` });
    input.current?.focus();
  };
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
    props.onSend?.();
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
    // a key that belongs to an IME composition (Telex, VNI) is the IME's: an Enter that confirms one is not a send
    if (e.nativeEvent.isComposing) return;
    const picked = matches[index];
    if (picked && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
      e.preventDefault();
      setActive((index + (e.key === "ArrowDown" ? 1 : matches.length - 1)) % matches.length);
      return;
    }
    // Tab always completes; Enter does unless the word is a whole command, which it sends (Ctrl+Enter steers what is typed)
    if (picked && ((e.key === "Tab" && !e.shiftKey) || (e.key === "Enter" && !e.shiftKey && !e.ctrlKey && !e.metaKey && !isExact(picked, word ?? "")))) {
      e.preventDefault();
      complete(picked);
      return;
    }
    if (e.key === "Escape" && (picked || hint)) {
      e.preventDefault();
      e.stopPropagation();
      setClosed(true);
      return;
    }
    if (e.key !== "Enter" || e.shiftKey) return;
    e.preventDefault();
    void submit(enterQueues ? e.ctrlKey || e.metaKey : !(e.ctrlKey || e.metaKey));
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
      <div className="compose">
      {attachments.length > 0 ? (
        <div className="catts">
          {attachments.map(path => (
            <span key={path} className="fchip">
              <Tooltip content={path}><span className="fchip-name">
              <Icon name="file" size={14} />
              {baseName(path)}
              </span></Tooltip>
              <Tooltip content={t("composer.remove_attachment", { name: baseName(path) })}>
              <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("composer.remove_attachment", { name: baseName(path) })} onClick={() => change({ attachments: attachments.filter(p => p !== path) })}>
                <Icon name="x" size={14} />
              </button>
              </Tooltip>
            </span>
          ))}
        </div>
      ) : null}
        {matches.length > 0 ? (
          <SlashMenu id={listId} commands={matches} active={index} onActive={setActive} onPick={complete} />
        ) : hint ? (
          <div className="slash slash-none" role="status">
            {t("composer.commands.none")}
          </div>
        ) : null}
        <textarea
          ref={input}
          rows={2}
          value={text}
          aria-label={label}
          placeholder={label}
          aria-autocomplete={commands.length > 0 ? "list" : undefined}
          aria-controls={matches.length > 0 ? listId : undefined}
          aria-activedescendant={matches.length > 0 ? `${listId}-${index}` : undefined}
          onChange={e => {
            change({ text: e.target.value });
            setActive(0);
            setClosed(false);
          }}
          onKeyDown={onKeyDown}
          onFocus={() => setFocused(true)}
          onBlur={() => setFocused(false)}
        />
        <ComposerToolbar sessionId={id} attach={
          <Tooltip content={t("composer.attach")}>
            <button type="button" className="btn btn-ghost btn-icon-sm" aria-label={t("composer.attach")}
              onClick={() => void api.pickFiles().then(files => files.length > 0 && attach(files), e => flash(errorText(e)))}>
              <Icon name="clip" size={16} />
            </button>
          </Tooltip>
        } send={
          <Tooltip content={stop ? t("composer.stop") : t("composer.send")}>
            <button type="button" className={`btn btn-default btn-icon-sm send${stop ? " stop" : ""}`} aria-label={stop ? t("composer.stop") : t("composer.send")} disabled={!stop && empty} onClick={() => (stop ? stopAgent() : void submit(false))}>
              <Icon name={stop ? "stop" : "send"} size={16} />
            </button>
          </Tooltip>
        } />
      </div>
      <HintLine sessionId={id} />
    </div>
  );
}
