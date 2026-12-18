import { ErrorMessage } from "../ui/ErrorState";
import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState, type ClipboardEvent, type KeyboardEvent } from "react";
import type { AgentCommand } from "../bindings/AgentCommand";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError, type DescribedError } from "../ipc/errorText";
import { SETTINGS_BLOCK_DEFAULTS } from "../ipc/seed";
import { useCommands } from "../state/commands";
import { useTranscript } from "../state/transcript";
import { useSessions } from "../state/sessions";
import { useSettings } from "../state/settings";
import { useUi } from "../state/ui";
import { flushDrafts, hydrateDraft, useUnsent, type Unsent } from "../state/unsent";
import { flash } from "../ui/flash";
import { composing, nativeComposing, useHotkey } from "../ui/hotkeys";
import { Icon } from "../ui/Icon";
import { Tooltip } from "../ui/Tooltip";
import { PromptLine, usePromptLocation } from "../ui/PromptLine";
import { dismissDetailsOnEscape } from "../features/details/DetailsPane";
import { ComposerToolbar } from "../features/chat/ComposerToolbar";
import { HintLine, LiveActivity } from "../features/chat/HintLine";
import { baseName } from "../features/chat/MessageBubble";
import { ImageTile } from "../features/chat/images/ImageTile";
import { useChatImage } from "../features/chat/images/useChatImage";
import { useImageViewer } from "../features/chat/images/viewer";
import { Queue } from "./Queue";
import type { useDeliveries } from "./Delivery";
import { useQueue } from "../state/queue";
import { PendingSend, PendingSendStatus } from "./PendingSend";
import { deliver } from "../state/send";
import { filterCommands, isExact, slashQuery } from "../features/chat/slash";
import { commandRow, ComposerMenu, fileRow } from "../features/chat/SlashMenu";
import "../features/chat/composer.css";

const NOTHING: Unsent = { text: "", attachments: [] };
const NO_COMMANDS: AgentCommand[] = [];
const NO_PATHS: string[] = [];
const FIND_AFTER_MS = 100;
// ponytail: one clipboard read at a time for the whole app; it outlives a composer remounted while it is pending
let pastePending = false;

function mentionAt(text: string, caret: number | null) {
  if (caret === null) return null;
  const match = /(?:^|\s)@([^\s"]*)$/.exec(text.slice(0, caret));
  const query = match?.[1];
  return query === undefined ? null : { query, start: caret - query.length - 1, end: caret };
}

const caretOf = (box: HTMLTextAreaElement) => box.selectionStart === box.selectionEnd ? box.selectionStart : null;

function caretOnVisualEdge(box: HTMLTextAreaElement, caret: number, up: boolean) {
  const value = box.value;
  const edge = up ? 0 : value.length;
  if (caret === edge) return true;
  const between = up ? value.slice(0, caret) : value.slice(caret);
  if (between.includes("\n")) return false;
  if (!box.clientWidth) return true;

  // A textarea exposes offsets, so mirror its text layout to locate soft wraps.
  const mirror = document.createElement("div");
  const layout = getComputedStyle(box);
  Object.assign(mirror.style, {
    position: "fixed", visibility: "hidden", width: `${box.clientWidth}px`, boxSizing: "border-box",
    padding: layout.padding, font: layout.font, letterSpacing: layout.letterSpacing, tabSize: layout.tabSize,
    direction: layout.direction, whiteSpace: "pre-wrap", overflowWrap: "break-word",
  });
  const content = document.createTextNode(value.endsWith("\n") ? `${value}\u200b` : value);
  mirror.append(content);
  document.body.append(mirror);
  try {
    const range = document.createRange();
    const topAt = (offset: number) => {
      range.setStart(content, offset);
      range.collapse(true);
      return range.getBoundingClientRect().top;
    };
    return topAt(caret) === topAt(edge);
  } finally {
    mirror.remove();
  }
}

/** `files` added to `have`, each path once. */
const withFiles = (have: string[], files: string[]) => [...have, ...files.filter((path, i) => !have.includes(path) && files.indexOf(path) === i)];

/**
 * The message box of a chat session (S-CH-4…8): one surface with attachments, text and a toolbar with Send, or Stop
 * while the agent works and there is nothing to send. Enter sends (while the agent works, it queues the message); Ctrl or
 * Meta+Enter steers it into the running turn; Shift+Enter is a new line; Esc stops the agent while the box is empty.
 * A message that is one slash word (`/com`) opens the list of the agent's commands above the box (S-CH-10): ↑ ↓ move, Tab
 * (or Enter, unless the word is a whole command) completes, Esc closes the list and nothing else. The text is sent as typed.
 */
export function Composer(props: {
  active?: boolean;
  sessionId: string;
  onSend?: () => void;
  label?: string;
  deliveries?: ReturnType<typeof useDeliveries>;
}) {
  const { sessionId: id } = props;
  const t = useT();
  const api = useApi();
  const session = useSessions(s => s.byId[id]);
  const location = usePromptLocation(id);
  const enterQueues = useSettings(s => s.settings?.chat.enter_queues) ?? SETTINGS_BLOCK_DEFAULTS.chat.enter_queues;
  const draft = useUnsent(s => s.bySession[id]) ?? NOTHING;
  const { text, attachments } = draft;
  const loadFailed = useUnsent(s => s.loadErrors[id]);
  const saveFailed = useUnsent(s => s.saveErrors[id]);
  const unavailable = useUnsent(s => s.missingAttachments[id]) ?? NO_PATHS;
  const sending = useUnsent(s => !!s.sendingBySession[id]);
  const queueSending = useUnsent(s => s.sendingBySession[id]?.expect === "queue");
  const uncertain = useUnsent(s => s.sendingBySession[id]?.uncertain === true);
  const recovering = useQueue(s => Boolean(s.mutating[id]));
  const [busyHint, setBusyHint] = useState(false);
  const [stopStatus, setStopStatus] = useState<{ id: string; pending: boolean }>();
  const input = useRef<HTMLTextAreaElement>(null);
  const insertedCaret = useRef<number | null>(null);
  const recall = useRef<{ id: string; seq: number; draft: Unsent } | null>(null);
  const running = session?.state === "working" || session?.state === "needs_permission";
  const empty = text.trim() === "" && attachments.length === 0;
  const disconnected = session?.state === "disconnected";
  const settled = session !== undefined && ["waiting_input", "sleeping", "exited", "error", "done"].includes(session.state);
  const stopPending = stopStatus?.id === id && stopStatus.pending;
  const stopUnknown = stopStatus?.id === id && (!stopStatus.pending || disconnected) && !settled;
  useEffect(() => {
    if (settled && stopStatus?.id === id && !stopStatus.pending) {
      setStopStatus(current => current === stopStatus ? undefined : current);
    }
  }, [id, settled, stopStatus]);
  const sendBlocked = disconnected || stopPending || stopUnknown;
  const stop = !disconnected && (stopPending || stopUnknown || (running && empty));
  const change = (patch: Partial<Unsent>) => useUnsent.getState().set(id, patch);

  // The focused box offers either a file mention (S-CH-4) or a whole-message slash word (S-CH-10).
  const commands = useCommands(s => s.bySession[id]) ?? NO_COMMANDS;
  const listId = useId();
  const [focused, setFocused] = useState(false);
  const [closed, setClosed] = useState(false); // Esc closed the list; the next key typed opens it again
  const [active, setActive] = useState(0);
  const [caret, setCaret] = useState<number | null>(null);
  const [found, setFound] = useState<{ sessionId: string; query: string; paths: string[]; error?: DescribedError } | null>(null);
  useEffect(() => {
    void hydrateDraft(api, id);
    void useCommands.getState().load(api, id).catch(() => {}); // no list is no list: the hint says so
  }, [api, id]);
  const retryDraft = async () => {
    if (loadFailed) await hydrateDraft(api, id, true);
    await flushDrafts(id);
  };
  const mention = focused && !closed ? mentionAt(text, caret) : null;
  const query = mention?.query;
  useEffect(() => {
    setFound(null);
    if (!query) return;
    let live = true;
    const timer = setTimeout(() => {
      void api.filesFind(id, query).then(
        ({ paths }) => { if (live) setFound({ sessionId: id, query, paths }); },
        error => { if (live) setFound({ sessionId: id, query, paths: NO_PATHS, error: describeError(error) }); },
      );
    }, FIND_AFTER_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [api, id, query]);

  const result = found?.sessionId === id && found.query === query ? found : null;
  const paths = result?.paths ?? NO_PATHS;
  const mentionStatus = query === "" ? t("composer.mention.prompt")
    : result && paths.length === 0 && !result.error ? t("composer.mention.none") : undefined;
  const word = focused && !closed && !mention ? slashQuery(text) : null;
  const matches = word === null ? [] : filterCommands(commands, word);
  const count = mention ? paths.length : matches.length;
  const index = Math.min(active, Math.max(0, count - 1));
  const hint = word !== null && commands.length === 0;
  const complete = (command: AgentCommand) => {
    change({ text: `/${command.name} ` });
    input.current?.focus();
  };
  const insertPath = (path: string) => {
    if (!mention) return;
    const token = /\s/.test(path) ? `@"${path}" ` : `@${path} `;
    const nextCaret = mention.start + token.length;
    insertedCaret.current = nextCaret;
    change({ text: text.slice(0, mention.start) + token + text.slice(mention.end) });
    setCaret(nextCaret);
  };
  useLayoutEffect(() => {
    if (insertedCaret.current === null) return;
    input.current?.setSelectionRange(insertedCaret.current, insertedCaret.current);
    insertedCaret.current = null;
  }, [text]);
  const current = () => useUnsent.getState().bySession[id] ?? NOTHING;
  const stopAgent = () => {
    if (stopPending || useSessions.getState().byId[id]?.state === "disconnected") return;
    const attempt = { id, pending: true };
    setStopStatus(attempt);
    void api.sessionStop(id).then(
      () => setStopStatus(current => current === attempt ? undefined : current),
      error => {
        setStopStatus(current => current === attempt ? { id, pending: false } : current);
        flash(describeError(error));
      },
    );
  };

  const attach = useCallback((files: string[]) => useUnsent.getState().set(id, { attachments: withFiles((useUnsent.getState().bySession[id] ?? NOTHING).attachments, files) }), [id]);
  // files dropped on the window join the message of the session on screen
  useEffect(() => props.active === false ? undefined : api.onFileDrop(attach), [api, attach, props.active]);

  const onPaste = async (e: ClipboardEvent<HTMLTextAreaElement>) => {
    if (e.currentTarget.dataset.imeGesture === "active") return;
    const { files, items } = e.clipboardData;
    // Excel and Word put a picture of the selection next to its text: text wins unless real (non-image) files
    // were copied. Decided before preventDefault, so an empty answer never swallows a text paste.
    const realFiles = Array.from(files ?? []).some(file => !file.type.startsWith("image/"));
    const image = Boolean(files?.length) || Array.from(items ?? []).some(item => item.type.startsWith("image/"));
    if (!realFiles && (!image || e.clipboardData.getData?.("text/plain"))) return;
    e.preventDefault();
    if (pastePending) return;

    pastePending = true;
    try {
      const paths = await api.attachmentsFromClipboard();
      if (paths.length > 0) attach(paths);
    } catch (error) {
      flash(describeError(error));
    } finally {
      pastePending = false;
    }
  };

  // Esc stops the agent while the box is empty. In another field (the reason of a permission card) it is that field's.
  useHotkey(
    "escape",
    e => {
      // The hotkey listener can run before the Details pane's own listener.
      if (dismissDetailsOnEscape(e)) return;
      if (e.target instanceof Element && e.target !== input.current && e.target.closest("input, textarea, select")) return;
      if (e.key === "Escape" && useUi.getState().selectedSessions.size) return; // the sidebar owns Esc while a selection exists
      if (e.repeat) return; // a held Esc that closed something else (the budget editor) is not a stop
      stopAgent();
    },
    { allowInInput: true, enabled: props.active !== false && stop },
  );

  const submit = (steer: boolean) => {
    if (sendBlocked || useSessions.getState().byId[id]?.state === "disconnected" || useQueue.getState().mutating[id]) return;
    const draft = current();
    const body = draft.text.trim();
    if (body === "" && draft.attachments.length === 0) return;
    const afterSeq = useTranscript.getState().bySession[id]?.at(-1)?.seq ?? null;
    if (!useUnsent.getState().beginSend(id, draft, steer, afterSeq, running && !steer ? "queue" : "transcript")) {
      setBusyHint(true);
      return;
    }
    setBusyHint(false);
    props.onSend?.();
    void deliver(api, id);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    // a key that belongs to an IME composition (Telex, VNI) is the IME's: an Enter that confirms one is not a send
    const box = e.currentTarget;
    if (composing(e)) {
      if (box.dataset.imeGesture !== "active") {
        // The held key can repeat after compositionend without the native IME flags.
        if (e.key === "Enter" && e.repeat && !nativeComposing(e.nativeEvent)) e.preventDefault();
        box.dataset.imeGesture = "held";
      }
      return;
    }
    delete box.dataset.imeGesture;
    if (e.key === "Enter" && e.repeat && !e.shiftKey) {
      e.preventDefault();
      return;
    }
    if ((e.key === "ArrowDown" || e.key === "ArrowUp") && !e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey) {
      const up = e.key === "ArrowUp";
      if (count > 0) {
        e.preventDefault();
        setActive((index + (up ? count - 1 : 1)) % count);
        return;
      }
      const position = recall.current?.id === id && recall.current.draft === draft ? recall.current.seq : undefined;
      const offset = caretOf(box);
      if (mention || hint || attachments.length || offset === null ||
          (position === undefined && (!up || text !== "")) || !caretOnVisualEdge(box, offset, up)) return;

      const next = useTranscript.getState().bySession[id]?.filter(({ seq, event }) =>
        event.type === "user_message" && event.text !== "" &&
        (position === undefined || (up ? seq < position : seq > position)),
      ).at(up ? -1 : 0);
      if (up && !next) return;
      const recalled = next?.event.type === "user_message" ? next.event.text.replace(/\r\n?/g, "\n") : "";
      e.preventDefault();
      if (recalled !== text) {
        insertedCaret.current = recalled.length;
        change({ text: recalled });
      } else {
        box.setSelectionRange(recalled.length, recalled.length);
      }
      setCaret(recalled.length);
      recall.current = next ? { id, seq: next.seq, draft: current() } : null;
      return;
    }
    const tab = e.key === "Tab" && !e.shiftKey;
    const enter = e.key === "Enter" && !e.shiftKey && !e.ctrlKey && !e.metaKey;
    if (mention && ((tab && count > 0) || (e.key === "Enter" && !e.shiftKey))) {
      e.preventDefault();
      const path = paths[index];
      if (path !== undefined && (tab || enter)) insertPath(path);
      return;
    }
    const picked = matches[index];
    // Tab always completes; Enter does unless the word is a whole command, which it sends (Ctrl+Enter steers what is typed)
    if (picked && (tab || (enter && !isExact(picked, word ?? "")))) {
      e.preventDefault();
      complete(picked);
      return;
    }
    if (e.key === "Escape" && (mention || picked || hint)) {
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
  const label = props.label ?? t("composer.placeholder", { agent }); // a team worker's box says whose it is (M10-T17)
  return (
    <div className="composer">
      <Queue key={id} sessionId={id} onEdit={edit} deliveries={props.deliveries} composer={input}
        sendBlocked={sendBlocked}
        pending={queueSending ? <PendingSend sessionId={id} placement="queue" /> : undefined}
        uncertainty={uncertain ? <PendingSendStatus sessionId={id} busy={busyHint} blocked={sendBlocked} /> : undefined} />
      <div className="compose" data-agent={session?.agent}>
        {mention ? (
          <><ComposerMenu id={listId} label={t("composer.mention.label")} items={paths} active={index}
            onActive={setActive} onPick={insertPath} itemKey={path => path} renderItem={fileRow} status={mentionStatus} files />{result?.error && <div role="alert"><ErrorMessage error={result.error} /></div>}</>
        ) : matches.length > 0 ? (
          <ComposerMenu id={listId} label={t("composer.commands.label")} items={matches} active={index}
            onActive={setActive} onPick={complete} itemKey={command => command.name} renderItem={commandRow} />
        ) : hint ? (
          <div className="slash slash-none" role="status">
            {t("composer.commands.none")}
          </div>
        ) : null}
        {(stopUnknown || disconnected) && <div className="composer-status composer-notice" role="status">
          {t(stopUnknown ? "m39b.chat.stopUnknown" : "state.disconnected")}
        </div>}
        {!uncertain && (sending || session?.state === "needs_permission" || session?.state === "error" || session?.state === "working") ? (
          <div className="composer-status composer-notice">{sending
            ? <PendingSendStatus sessionId={id} busy={busyHint} blocked={sendBlocked} />
            : session?.state === "needs_permission" || session?.state === "error" ? <HintLine sessionId={id} kind="state" />
            : <LiveActivity sessionId={id} />}</div>
        ) : null}
        {(loadFailed || saveFailed) && (
          <div className="catts composer-status" role="alert">
            <Icon name="alert" size={14} />
            <span>{t(loadFailed ? "m33.loadBeforeSave" : "m33.draftSaveFailed")}</span>
            <button type="button" className="btn btn-outline btn-sm" onClick={() => void retryDraft()}>
              {t(loadFailed ? "m33.retryLoad" : "m33.retrySave")}
            </button>
          </div>
        )}
        {unavailable.filter(path => attachments.includes(path)).map(path => (
          <div className="catts composer-status" key={path} role="alert">{t("m33.attachmentMissing", { path })}</div>
        ))}
        {attachments.length > 0 ? (
          <div className="catts">
            {attachments.map(path => (
              <AttachmentChip key={path} sessionId={id} path={path} missing={unavailable.includes(path)}
                onRemove={() => change({ attachments: attachments.filter(p => p !== path) })} />
            ))}
          </div>
        ) : null}
        <div className="compose-input"><textarea
          ref={input}
          data-queue-session={id}
          rows={1}
          value={text}
          aria-label={label}
          placeholder={label}
          aria-autocomplete="list"
          aria-controls={mention || count > 0 ? listId : undefined}
          aria-activedescendant={count > 0 ? `${listId}-${index}` : undefined}
          onChange={e => {
            setCaret(caretOf(e.currentTarget));
            change({ text: e.target.value });
            setActive(0);
            setClosed(false);
          }}
          onKeyDown={onKeyDown}
          onPaste={onPaste}
          onCompositionStart={e => { e.currentTarget.dataset.imeGesture = "active"; }}
          onCompositionEnd={e => { e.currentTarget.dataset.imeGesture = "held"; }}
          onKeyUp={e => {
            if (e.currentTarget.dataset.imeGesture === "held" && (e.key === "Enter" || e.key === "Escape" || e.code === "Enter" || e.code === "NumpadEnter")) {
              delete e.currentTarget.dataset.imeGesture;
            }
          }}
          onFocus={e => {
            setCaret(caretOf(e.currentTarget));
            setFocused(true);
          }}
          onSelect={e => {
            const next = caretOf(e.currentTarget);
            if (next !== caret) {
              setCaret(next);
              if (mentionAt(text, next)?.query !== query) setActive(0);
            }
          }}
          onBlur={e => {
            delete e.currentTarget.dataset.imeGesture;
            setFocused(false);
          }}
        /></div>
        <ComposerToolbar sessionId={id} attach={
          <Tooltip content={t("composer.attach")}>
            <button type="button" className="btn btn-ghost btn-icon-sm" aria-label={t("composer.attach")}
              onClick={() => void api.pickFiles().then(files => files.length > 0 && attach(files), e => flash(describeError(e)))}>
              <Icon name="plus" size={16} />
            </button>
          </Tooltip>
        } send={
          <Tooltip content={stop ? t("composer.stop") : t("composer.send")}>
            <button type="button" className={`btn btn-default btn-icon-sm send${stop ? " stop" : ""}`} aria-label={stop ? t("composer.stop") : t("composer.send")} aria-busy={stopPending || undefined} disabled={stopPending || (!stop && (sendBlocked || recovering || empty))} onClick={() => (stop ? stopAgent() : void submit(false))}>
              <Icon name={stop ? "stop" : "send"} size={16} />
            </button>
          </Tooltip>
        } />
      </div>
      <div className="composer-location"><PromptLine host={location.host} branch={location.branch} remote={location.remote} /></div>
      {text.trim() && running ? <HintLine sessionId={id} kind="keys" /> : null}
    </div>
  );
}

/** S-IMG-1: an attachment the core shows as a picture is a 56 px tile; anything else (or while unknown) is the file chip. */
function AttachmentChip({ sessionId, path, missing, onRemove }: {
  sessionId: string; path: string; missing: boolean; onRemove(): void;
}) {
  const t = useT();
  const preview = !missing && !/^[\\/]{2}/.test(path);
  const { state } = useChatImage(sessionId, path, preview);
  if (preview && state === "ready") return <ImageTile sessionId={sessionId} path={path} size={56} onOpen={() => useImageViewer.getState().show(sessionId, path)} onRemove={onRemove} />;
  return (
    <span className="fchip">
      <Tooltip content={path}><span className="fchip-name">
      <Icon name={missing ? "alert" : "file"} size={14} />
      {baseName(path)}
      </span></Tooltip>
      <Tooltip content={t("composer.remove_attachment", { name: baseName(path) })}>
      <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("composer.remove_attachment", { name: baseName(path) })} onClick={onRemove}>
        <Icon name="x" size={14} />
      </button>
      </Tooltip>
    </span>
  );
}
