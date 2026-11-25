import { FitAddon } from "@xterm/addon-fit";
import { RebootBanner, terminalInputBlocked } from "../hosts/RebootDialog";
import { SearchAddon, type ISearchResultChangeEvent } from "@xterm/addon-search";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { Terminal, type ITerminalOptions } from "@xterm/xterm";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import type { Gpu } from "../../bindings/Gpu";
import type { Session } from "../../bindings/Session";
import type { TerminalSettings } from "../../bindings/TerminalSettings";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { useSettingsBlock } from "../settings/useSettingsBlock";
import { resetters } from "../../state/registry";
import { useSettings } from "../../state/settings";
import { useTranscript } from "../../state/transcript";
import { flash } from "../../ui/flash";
import { composing } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { FOCUSABLE } from "../../ui/Modal";
import { Tooltip } from "../../ui/Tooltip";
import { terminalSearchDecorations, terminalTheme } from "./theme";
import "./terminal.css";

const FIND_LIMIT = 1000;

function minimumContrast(s: TerminalSettings) {
  return s.min_contrast ?? (document.documentElement.dataset.theme === "light" ? 4.5 : 3);
}

/** Remove the literal whitespace prefix shared by nonblank lines, preserving relative indent and line endings. */
export function stripCommonIndent(text: string): string {
  const lines = text.split(/\r?\n/).filter(line => /[^ \t]/.test(line));
  if (!lines.length) return text;
  let prefix = /^[ \t]*/.exec(lines[0]!)![0];
  for (const line of lines.slice(1)) {
    let i = 0;
    while (i < prefix.length && line[i] === prefix[i]) i++;
    prefix = prefix.slice(0, i);
  }
  if (!prefix) return text;
  return text.replace(/^[ \t]*/gm, indent => indent.slice(Math.min(indent.length, prefix.length)));
}

// The primary selection belongs to the app, survives terminal switches, and never touches the system clipboard.
let selectionBuffer = "";
resetters.push(() => { selectionBuffer = ""; });

function xtermOptions(s: TerminalSettings): ITerminalOptions {
  return { fontSize: s.font_size, fontFamily: s.font_family, fontWeight: s.font_weight, fontWeightBold: s.font_weight_bold,
    lineHeight: s.line_height, cursorStyle: s.cursor_style, cursorBlink: s.cursor_blink, scrollback: s.scrollback,
    scrollSensitivity: s.scroll_sensitivity, fastScrollSensitivity: s.fast_scroll_sensitivity, scrollOnUserInput: s.scroll_on_input,
    wordSeparator: s.word_separator ?? ' ()[]{}\',"`', minimumContrastRatio: minimumContrast(s), theme: terminalTheme(s) };
}

// GPU rendering (terminal.4): the page is asked once per app run whether it has WebGL2, and a refusal is told once per app
// run, however many terminals open. Tests start each render from scratch through `resetters`.
let webgl2: boolean | undefined;
let told = false;
resetters.push(() => {
  webgl2 = undefined;
  told = false;
});
/** Whether the page has WebGL2. The context that answers is let go at once: a page holds only a handful of them. */
function hasWebgl2() {
  if (webgl2 === undefined) {
    const gl = document.createElement("canvas").getContext("webgl2");
    gl?.getExtension("WEBGL_lose_context")?.loseContext();
    webgl2 = !!gl;
  }
  return webgl2;
}
/** An addon that xterm already took down with its terminal may refuse a second dispose: nothing is left to undo then. */
function drop(addon: { dispose(): void } | undefined) {
  try {
    addon?.dispose();
  } catch {
    /* gone with the terminal */
  }
}

/** The newest `exited` item of a transcript, or `null`. */
function lastExit(items: TranscriptItem[] | undefined): { seq: number; code: number | null } | null {
  for (let i = (items?.length ?? 0) - 1; i >= 0; i--) {
    const { seq, event } = items![i]!;
    if (event.type === "exited") return { seq, code: event.code };
  }
  return null;
}

function isFindShortcut(e: KeyboardEvent) {
  return e.ctrlKey && !e.shiftKey && !e.altKey && !e.metaKey && e.key.toLowerCase() === "f"
    && (useSettings.getState().settings?.shortcuts.terminal_policy ?? "app_first") === "app_first";
}

/**
 * The body of a terminal session (S-TM-1): xterm.js on the session's PTY. That PTY is the session itself, so when it has
 * exited a banner offers Restart. A chat session's plain shell (the core still opens one for `pty_open` on a chat session,
 * key `<id>:shell`) has no UI since 17/11/2026, when the tabs went (S-TM-2); if one is ever shown its end is not reported,
 * because the session's state must stay the agent's. Unmounting leaves the PTY running: the next mount attaches again and
 * gets the backlog.
 */
export function TerminalView({ session, hidden = false }: { session: Session; hidden?: boolean }) {
  const id = session.id;
  const t = useT();
  const api = useApi();
  const [block] = useSettingsBlock("terminal");
  const settings = useMemo(() => ({ ...SETTINGS_BLOCK_DEFAULTS.terminal, ...block }), [block]);
  const current = useRef(settings);
  const applied = useRef(settings);
  current.current = settings;
  const translate = useRef(t);
  translate.current = t;
  const host = useRef<HTMLDivElement>(null);
  const pane = useRef<HTMLDivElement>(null);
  const isHidden = useRef(hidden);
  const wasHidden = useRef(hidden);
  const attached = useRef<{
    term: Terminal;
    fit(): void;
    open(restart?: boolean): Promise<void>;
    find(query: string, previous?: boolean, incremental?: boolean): void;
    clearFind(): void;
    refreshFindTheme(): void;
    setGpu(gpu: Gpu): Promise<void>;
  } | null>(null);
  const findInput = useRef<HTMLInputElement>(null);
  const [findOpen, setFindOpen] = useState(false);
  const [matches, setMatches] = useState<ISearchResultChangeEvent | null>(null);
  const [attention, setAttention] = useState(false);
  // the exit the user restarted over: a later exit is another item, so the banner can come back
  const [restartedOver, setRestartedOver] = useState<number | null>(null);
  const exit = lastExit(useTranscript(s => s.bySession[id]));
  const previousState = useRef(session.state);
  const attachGeneration = useRef(0);
  const openToken = useRef(0);

  useLayoutEffect(() => {
    isHidden.current = hidden;
    if (hidden && document.activeElement instanceof HTMLElement && pane.current?.contains(document.activeElement)) {
      document.activeElement.blur();
    }
  }, [hidden]);

  useEffect(() => {
    const el = host.current!;
    // xterm names its input from these at `open`: in the interface language, saying how the keyboard gets out (S-GL-6)
    Terminal.strings.promptLabel = translate.current("terminal.inputLabel");
    Terminal.strings.tooMuchOutput = translate.current("terminal.tooMuchOutput");
    const options = xtermOptions(current.current);
    const activateLink = (event: MouseEvent, url: string) => {
      if (!event.ctrlKey) return;
      void api.openUrl(url).catch(e => flash(describeError(e)));
    };
    // the find bar's match highlights are xterm decorations, which xterm still ships as a proposed API (S-TM-4)
    const term = new Terminal({ ...options, allowProposedApi: true, linkHandler: { activate: activateLink, allowNonHttpProtocols: false } });
    const fitAddon = new FitAddon();
    term.loadAddon(fitAddon);
    term.loadAddon(new WebLinksAddon(activateLink));
    term.open(el);
    if (!isHidden.current) fitAddon.fit();
    const loadSearch = () => {
      const addon = new SearchAddon({ highlightLimit: FIND_LIMIT });
      term.loadAddon(addon);
      return { addon, results: addon.onDidChangeResults(setMatches) };
    };
    let search = loadSearch();
    let decorations = terminalSearchDecorations(options.theme?.foreground);
    const clearFind = () => {
      // Disposing the addon also cancels any refresh scheduled by terminal output.
      search.results.dispose();
      search.addon.dispose();
      search = loadSearch();
      term.clearSelection();
      setMatches(null);
    };
    const find = (query: string, previous = false, incremental = false) => {
      if (query === "") {
        clearFind();
        return;
      }
      const searchOptions = { decorations, incremental, caseSensitive: false };
      if (previous) search.addon.findPrevious(query, searchOptions);
      else search.addon.findNext(query, searchOptions);
    };
    const refreshFindTheme = () => {
      const next = terminalSearchDecorations(term.options.theme?.foreground);
      if (next.matchBorder === decorations.matchBorder && next.activeMatchBorder === decorations.activeMatchBorder) return;
      decorations = next;
      const query = findInput.current?.value;
      if (query) {
        // The addon caches decorations by query, so changing colours needs to invalidate that cache.
        search.addon.clearDecorations();
        find(query, false, true);
      }
    };
    let live = true;
    let resizeTimer: number | undefined;
    let lastOpen: { generation: number; result: Promise<void> } | undefined;
    // The core keeps one data subscriber per PTY and sets it when an open ends, so opens of this view run one after another:
    // a slower older open ending last would leave the old callback, whose data the token check drops.
    // ponytail: an open the core never answers would hold back later opens of this view; add a timeout if that is ever seen.
    let openChain: Promise<unknown> = Promise.resolve();
    let firstSuccessfulOpen = Infinity;
    // A write or resize to a PTY that has exited rejects: the banner already says so.
    const write = (data: string) => { if (!terminalInputBlocked(session.host_id)) void api.ptyWrite(id, data).catch(() => {}); };
    const open = (restart = false) => {
      const generation = attachGeneration.current;
      // Share an in-flight or successful open for this generation. A failed open can be retried.
      if (!restart && lastOpen?.generation === generation) return lastOpen.result;
      const token = ++openToken.current;
      let firstChunk = true;
      let cols = term.cols;
      let rows = term.rows;
      const result = openChain
        .then(() => {
          if (!live) return;
          ({ cols, rows } = term);
          return api.ptyOpen(id, cols, rows, data => {
            if (!live || token !== openToken.current) return;
            if (firstChunk) {
              firstChunk = false;
              if (firstSuccessfulOpen < token) {
                // ponytail: Rebuild from the 256 KB backlog, dropping older scrollback as on every switch before T16b.
                // Upgrade path: core reports whether attach spawned. Queue the reset after any pending xterm writes.
                term.write("", () => { if (live) term.reset(); });
              }
              // Backlog can arrive before the open reply.
              firstSuccessfulOpen = Math.min(firstSuccessfulOpen, token);
            }
            term.write(data);
          }, restart);
        })
        .then(
          () => {
            firstSuccessfulOpen = Math.min(firstSuccessfulOpen, token);
            // The core gives the pty the size it was opened with when the open ends, and a resize sent before then finds no pty:
            // a fit that changed the grid meanwhile (a renderer swap, a resized window) is told again now, once.
            if (live && (term.cols !== cols || term.rows !== rows)) void api.ptyResize(id, term.cols, term.rows).catch(() => {});
          },
          e => {
            if (lastOpen?.result === result) lastOpen = undefined;
            // The core words its errors in English; the cap is the one a user meets by design, so it is said in their language.
            const error = describeError(e);
            const limit = /^Too many terminals open \(limit (\d+)\)/.exec(error.detail)?.[1];
            flash(limit ? { ...error, title: translate.current("terminal.tooMany", { n: limit }) } : error);
          },
        );
      lastOpen = { generation, result };
      openChain = result.catch(() => {});
      return result;
    };
    const refit = () => {
      if (isHidden.current) return;
      window.clearTimeout(resizeTimer);
      fitAddon.fit();
      void api.ptyResize(id, term.cols, term.rows).catch(() => {});
    };
    // GPU rendering (terminal.4). The WebGL addon is a lazy chunk, fetched only by a terminal that wants it. When it cannot
    // load, or loses its context later, it comes off again: xterm falls back to its DOM renderer, which it never stopped
    // having. A WebGL cell is a whole number of device pixels (width floored, height ceiled), so the grid that fits depends
    // on the renderer: every swap fits it again, and the program in the PTY hears the size that results.
    // Windows high contrast (forced colours) replaces the colours a page draws with by the user's own, which only the DOM
    // renderer follows: Auto stays on it then, and moves when the user turns high contrast on or off. On is the user's word.
    const contrast = window.matchMedia("(forced-colors: active)");
    /** `mode` is the setting; `on` is whether this terminal is to be on the GPU renderer now, which Auto decides by the page. */
    let latest: { mode: Gpu; on: boolean; addon?: { dispose(): void } } | null = null;
    const unavailable = (mode: Gpu) => {
      if (mode !== "on" || told) return;
      told = true;
      flash(translate.current("terminal.gpuUnavailable"));
    };
    const setGpu = async (mode: Gpu) => {
      const on = mode === "on" || (mode === "auto" && !contrast.matches && hasWebgl2());
      if (latest?.mode === mode && latest.on === on) return;
      const old = latest?.addon;
      // an import still on its way for an older request finds itself replaced and builds nothing
      const request: NonNullable<typeof latest> = { mode, on };
      latest = request;
      drop(old);
      if (old) refit();
      if (!on) return;
      try {
        const { WebglAddon } = await import("@xterm/addon-webgl");
        if (!live || latest !== request) return;
        const addon = new WebglAddon();
        request.addon = addon;
        addon.onContextLoss(() => {
          if (request.addon !== addon) return;
          drop(addon);
          request.addon = undefined;
          refit();
          unavailable(mode);
        });
        term.loadAddon(addon);
        refit();
      } catch (e) {
        // there is no row to show the reason on (Auto says nothing): the console keeps it for whoever asks why
        console.warn("the GPU renderer could not start; this terminal keeps the standard renderer", e);
        // a load that threw left the addon registered with the terminal: take it off
        drop(request.addon);
        request.addon = undefined;
        if (live && latest === request) unavailable(mode);
      }
    };
    attached.current = { term, open, find, clearFind, refreshFindTheme, setGpu, fit: refit };
    void setGpu(current.current.gpu);
    const contrastChanged = () => void setGpu(current.current.gpu);
    contrast.addEventListener("change", contrastChanged);

    term.onData(write);
    let mouseDown = false;
    let selectionMouseUp: MouseEvent | null = null;
    const startSelection = (event: MouseEvent) => {
      if (event.button === 0) mouseDown = true;
    };
    const finishSelection = (event: MouseEvent) => {
      if (event.button !== 0) return;
      selectionMouseUp = mouseDown ? event : null;
      mouseDown = false;
    };
    el.addEventListener("mousedown", startSelection, true);
    window.addEventListener("mouseup", finishSelection, true);
    const copy = (event: ClipboardEvent) => {
      if (!current.current.copy_trims_gutter || !event.clipboardData) return;
      const selected = term.getSelection();
      if (!selected) return;
      event.clipboardData.setData("text/plain", stripCommonIndent(selected));
      event.preventDefault();
      // Capture runs before xterm's bubbling copy handler, which would write the raw selection again.
      event.stopImmediatePropagation();
    };
    el.addEventListener("copy", copy, true);
    term.onSelectionChange(() => {
      // xterm emits the completed selection during mouseup. A search refresh can also run mid-drag.
      const selectingWithMouse = selectionMouseUp !== null && selectionMouseUp.eventPhase !== Event.NONE;
      if (findInput.current && !selectingWithMouse) return;
      const selected = term.getSelection();
      const text = current.current.copy_trims_gutter ? stripCommonIndent(selected) : selected;
      if (text) selectionBuffer = text;
      if (text && current.current.copy_on_select) void navigator.clipboard?.writeText(text).catch(() => {});
    });
    // Consume OSC 52 even when disabled: never fall through to another clipboard handler. Read requests are ignored.
    const osc = term.parser.registerOscHandler(52, data => {
      if (!current.current.allow_osc52 || data.length > 1048576) return true;
      const at = data.indexOf(";");
      if (at < 0 || data.slice(at + 1) === "?") return true;
      try {
        const bytes = Uint8Array.from(atob(data.slice(at + 1)), c => c.charCodeAt(0));
        const text = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
        void navigator.clipboard?.writeText(text).catch(() => {});
      } catch { /* Malformed terminal output is ignored. */ }
      return true;
    });
    const bell = term.onBell(() => {
      if (current.current.attention_highlight && !pane.current?.contains(document.activeElement)) setAttention(true);
      if (current.current.bell_notify && typeof Notification !== "undefined" && Notification.permission === "granted") {
        new Notification(translate.current("settings.t.bellTitle"), { body: session.title });
      }
    });
    const offCompletion = api.on("transcript-appended", ({ session_id, item }) => {
      if (session_id === id && item.event.type === "turn_completed" && current.current.attention_highlight && !pane.current?.contains(document.activeElement)) setAttention(true);
    });
    const paste = (e: MouseEvent) => {
      if (isHidden.current) return;
      if (e.type === "contextmenu" && e.ctrlKey) return;
      const enabled = e.type === "contextmenu" ? current.current.right_click_paste : e.button === 1 && current.current.middle_click_paste;
      if (!enabled) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.type === "auxclick") {
        if (selectionBuffer) { term.paste(selectionBuffer); term.focus(); }
      } else {
        void navigator.clipboard?.readText().then(text => { if (live && !isHidden.current) { term.paste(text); term.focus(); } }).catch(() => {});
      }
    };
    el.addEventListener("contextmenu", paste, true);
    el.addEventListener("auxclick", paste, true);
    const themeObserver = new MutationObserver(() => {
      term.options.theme = terminalTheme(current.current);
      term.options.minimumContrastRatio = minimumContrast(current.current);
      refreshFindTheme();
    });
    themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "style", "class"] });
    // Ctrl+V pastes: xterm must not take the key (it would send ^V), so the browser's own paste event runs and xterm
    // turns it into input, brackets included. `navigator.clipboard.readText()` would wait for a permission prompt in WebView2.
    // Tab and Esc belong to the shell (completion, vim), so Ctrl+Tab and Ctrl+Shift+Tab take the focus to the next and the
    // previous control outside the terminal: no keyboard trap (WCAG 2.1.2, UI_AUDIT_3 finding 2).
    const leave = (back: boolean) => {
      const items = [...document.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(item => item.tabIndex >= 0 && !el.contains(item) && !item.closest("[hidden], [inert]"));
      const after = (item: HTMLElement) => (el.compareDocumentPosition(item) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
      (back ? (items.filter(item => !after(item)).at(-1) ?? items.at(-1)) : (items.find(after) ?? items[0]))?.focus();
    };
    term.attachCustomKeyEventHandler(e => {
      if (isHidden.current) return false;
      if (composing(e)) return true;
      if (e.type === "keydown" && isFindShortcut(e)) {
        e.preventDefault();
        if (findInput.current) {
          findInput.current.focus();
          findInput.current.select();
        } else {
          setFindOpen(true);
        }
        return false;
      }
      if (e.ctrlKey && e.key === "Tab") {
        if (e.type === "keydown") {
          e.preventDefault();
          leave(e.shiftKey);
        }
        return false;
      }
      return !(e.type === "keydown" && e.ctrlKey && e.key.toLowerCase() === "v");
    });

    // The fit follows the container at once; the PTY hears about the final size once.
    const observer = new ResizeObserver(() => {
      if (isHidden.current) return;
      fitAddon.fit();
      window.clearTimeout(resizeTimer);
      resizeTimer = window.setTimeout(() => {
        if (!isHidden.current) void api.ptyResize(id, term.cols, term.rows).catch(() => {});
      }, 100);
    });
    observer.observe(el);

    // After the microtask, so React's dev-mode remount (mount, unmount, mount) attaches once, not twice.
    queueMicrotask(() => {
      if (live) void open();
    });
    if (!isHidden.current) term.focus();

    return () => {
      // ponytail: The PTY channel cannot be detached here. Follow-up: cancellable attach per view.
      live = false;
      attached.current = null;
      window.clearTimeout(resizeTimer);
      observer.disconnect();
      themeObserver.disconnect();
      contrast.removeEventListener("change", contrastChanged);
      el.removeEventListener("mousedown", startSelection, true);
      window.removeEventListener("mouseup", finishSelection, true);
      el.removeEventListener("copy", copy, true);
      el.removeEventListener("contextmenu", paste, true);
      el.removeEventListener("auxclick", paste, true);
      osc.dispose();
      bell.dispose();
      offCompletion();
      search.results.dispose();
      term.dispose();
    };
  }, [api, id]);

  useEffect(() => {
    if (!hidden && wasHidden.current) {
      attached.current?.fit();
      attached.current?.term.focus();
    }
    wasHidden.current = hidden;
  }, [hidden]);

  useEffect(() => {
    const before = previousState.current;
    if (before === session.state) return;
    previousState.current = session.state;
    const starting = session.state === "starting" || session.state === "waiting_input";
    const running = starting || session.state === "working" || session.state === "needs_permission";
    const replaced = before === "sleeping" || before === "exited" || before === "disconnected" || (before === "error" && starting);
    if (running && replaced) {
      // Sleep can be reported while the old PTY still accepts attaches. Wake needs a fresh subscription.
      attachGeneration.current++;
      void attached.current?.open();
    }
  }, [session.state]);

  useEffect(() => {
    const instance = attached.current;
    if (!instance || applied.current === settings) return;
    applied.current = settings;
    Object.assign(instance.term.options, xtermOptions(settings));
    instance.refreshFindTheme();
    instance.fit();
    void instance.setGpu(settings.gpu);
  }, [settings]);

  useLayoutEffect(() => {
    if (findOpen && !isHidden.current) findInput.current?.focus();
  }, [findOpen]);

  function closeFind() {
    setFindOpen(false);
    attached.current?.clearFind();
    attached.current?.term.focus();
  }

  function onFindKey(e: ReactKeyboardEvent<HTMLDivElement>) {
    if (composing(e)) return;
    if (e.key === "Escape") {
      e.preventDefault();
      closeFind();
    } else if (isFindShortcut(e.nativeEvent)) {
      e.preventDefault();
      findInput.current?.focus();
      findInput.current?.select();
    } else if (e.key === "Enter" && e.target === findInput.current) {
      e.preventDefault();
      attached.current?.find(findInput.current.value, e.shiftKey);
    }
  }

  const matchCount = matches === null ? "" : matches.resultCount === 0 ? t("terminal.findNone")
    : matches.resultIndex < 0 ? t(matches.resultCount >= FIND_LIMIT ? "terminal.findMore" : "terminal.findTotal", { n: matches.resultCount })
    : t(matches.resultCount >= FIND_LIMIT ? "terminal.findCountMore" : "terminal.findCount", { i: matches.resultIndex + 1, n: matches.resultCount });

  const showExit = session.mode === "terminal" && (session.state === "exited" || session.state === "error") && exit !== null && exit.seq !== restartedOver;

  function restart() {
    if (!exit) return;
    setRestartedOver(exit.seq);
    // a clean screen, and no mode (mouse, alternate screen) left on by the program that died
    attached.current?.term.reset();
    void attached.current?.open(true);
    // the click left the focus on the button, and the next thing to do is type into the new shell
    attached.current?.term.focus();
  }

  return (
    <div ref={pane} className={`term${attention && settings.attention_highlight ? " term-attention" : ""}`} onFocusCapture={() => setAttention(false)}>
      <div className="term-host" ref={host} style={settings.padding_x !== null || settings.padding_y !== null ? { margin: `${settings.padding_y ?? 12}px ${settings.padding_x ?? 0}px ${settings.padding_y ?? 0}px ${settings.padding_x ?? 16}px` } : undefined} />
      {findOpen && (
        <div className="term-find" role="search" aria-label={t("terminal.findLabel")} onKeyDown={onFindKey}>
          <input ref={findInput} className="input input-compact" aria-label={t("terminal.findLabel")} placeholder={t("terminal.findPlaceholder")}
            onChange={e => attached.current?.find(e.target.value, false, true)} />
          <span className="term-find-count" aria-live="polite">{matchCount}</span>
          <Tooltip content={t("terminal.findPrevious")} dismissOnEscape={false}>
            <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("terminal.findPrevious")}
              disabled={!matches?.resultCount} onClick={() => attached.current?.find(findInput.current!.value, true)}>
              <Icon name="chevron-up" size={12} />
            </button>
          </Tooltip>
          <Tooltip content={t("terminal.findNext")} dismissOnEscape={false}>
            <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("terminal.findNext")}
              disabled={!matches?.resultCount} onClick={() => attached.current?.find(findInput.current!.value)}>
              <Icon name="chevd" size={12} />
            </button>
          </Tooltip>
          <Tooltip content={t("terminal.findClose")} dismissOnEscape={false}>
            <button type="button" className="btn btn-ghost btn-icon-xs" aria-label={t("terminal.findClose")} onClick={closeFind}>
              <Icon name="x" size={12} />
            </button>
          </Tooltip>
        </div>
      )}
      <RebootBanner hostId={session.host_id} />
      {session.watchdog_frozen ? <div className="term-exit" role="status">{t("ub23.frozenBanner")}</div> : null}
      {showExit ? (
        <div className={`term-exit${session.state === "error" ? " bad" : ""}`} role="status">
          <span>{exit.code === null ? t("terminal.exited") : t("terminal.exitedCode", { code: String(exit.code) })}</span>
          <button type="button" className="btn btn-default btn-sm" onClick={restart}>
            {t("terminal.restart")}
          </button>
        </div>
      ) : null}
    </div>
  );
}
