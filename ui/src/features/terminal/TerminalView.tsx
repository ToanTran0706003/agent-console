import { FitAddon } from "@xterm/addon-fit";
import { Terminal, type ITerminalOptions } from "@xterm/xterm";
import { useEffect, useMemo, useRef, useState } from "react";
import type { Session } from "../../bindings/Session";
import type { TerminalSettings } from "../../bindings/TerminalSettings";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { useSettingsBlock } from "../settings/useSettingsBlock";
import { useTranscript } from "../../state/transcript";
import { flash } from "../../ui/flash";
import { FOCUSABLE } from "../../ui/Modal";
import { terminalTheme } from "./theme";
import "./terminal.css";

function xtermOptions(s: TerminalSettings): ITerminalOptions {
  return { fontSize: s.font_size, fontFamily: s.font_family, fontWeight: s.font_weight, fontWeightBold: s.font_weight_bold,
    lineHeight: s.line_height, cursorStyle: s.cursor_style, cursorBlink: s.cursor_blink, scrollback: s.scrollback,
    scrollSensitivity: s.scroll_sensitivity, fastScrollSensitivity: s.fast_scroll_sensitivity, scrollOnUserInput: s.scroll_on_input,
    wordSeparator: s.word_separator ?? ' ()[]{}\',"`', minimumContrastRatio: s.min_contrast ?? 1, theme: terminalTheme(s) };
}

/** The newest `exited` item of a transcript, or `null`. */
function lastExit(items: TranscriptItem[] | undefined): { seq: number; code: number | null } | null {
  for (let i = (items?.length ?? 0) - 1; i >= 0; i--) {
    const { seq, event } = items![i]!;
    if (event.type === "exited") return { seq, code: event.code };
  }
  return null;
}

/**
 * The body of a terminal session (S-TM-1): xterm.js on the session's PTY. That PTY is the session itself, so when it has
 * exited a banner offers Restart. A chat session's plain shell (the core still opens one for `pty_open` on a chat session,
 * key `<id>:shell`) has no UI since 17/11/2026, when the tabs went (S-TM-2); if one is ever shown its end is not reported,
 * because the session's state must stay the agent's. Unmounting leaves the PTY running: the next mount attaches again and
 * gets the backlog.
 */
export function TerminalView(props: { session: Session }) {
  const { session } = props;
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
  const attached = useRef<{ term: Terminal; fit(): void; open(): Promise<void> } | null>(null);
  const [attention, setAttention] = useState(false);
  // the exit the user restarted over: a later exit is another item, so the banner can come back
  const [restartedOver, setRestartedOver] = useState<number | null>(null);
  const exit = lastExit(useTranscript(s => s.bySession[id]));

  useEffect(() => {
    const el = host.current!;
    // xterm names its input from these at `open`: in the interface language, saying how the keyboard gets out (S-GL-6)
    Terminal.strings.promptLabel = translate.current("terminal.inputLabel");
    Terminal.strings.tooMuchOutput = translate.current("terminal.tooMuchOutput");
    const term = new Terminal(xtermOptions(current.current));
    const fitAddon = new FitAddon();
    term.loadAddon(fitAddon);
    term.open(el);
    fitAddon.fit();
    let live = true;
    let resizeTimer: number | undefined;
    // A write or resize to a PTY that has exited rejects: the banner already says so.
    const write = (data: string) => void api.ptyWrite(id, data).catch(() => {});
    const open = () =>
      api
        .ptyOpen(id, term.cols, term.rows, data => {
          if (live) term.write(data);
        })
        .catch(e => {
          // The core words its errors in English; the cap is the one a user meets by design, so it is said in their language.
          const limit = /^Too many terminals open \(limit (\d+)\)/.exec(errorText(e))?.[1];
          flash(limit ? translate.current("terminal.tooMany", { n: limit }) : errorText(e));
        });
    attached.current = { term, open, fit: () => {
      fitAddon.fit();
      void api.ptyResize(id, term.cols, term.rows).catch(() => {});
    } };

    term.onData(write);
    term.onSelectionChange(() => {
      if (!current.current.copy_on_select) return;
      const selected = term.getSelection();
      const text = current.current.copy_trims_gutter ? selected.replace(/[ \t]+$/gm, "") : selected;
      if (text) void navigator.clipboard?.writeText(text).catch(() => {});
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
      const enabled = e.type === "contextmenu" ? current.current.right_click_paste : e.button === 1 && current.current.middle_click_paste;
      if (!enabled) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      void navigator.clipboard?.readText().then(text => { if (live) { term.paste(text); term.focus(); } }).catch(() => {});
    };
    el.addEventListener("contextmenu", paste, true);
    el.addEventListener("auxclick", paste, true);
    const themeObserver = new MutationObserver(() => { term.options.theme = terminalTheme(current.current); });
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
      fitAddon.fit();
      window.clearTimeout(resizeTimer);
      resizeTimer = window.setTimeout(() => void api.ptyResize(id, term.cols, term.rows).catch(() => {}), 100);
    });
    observer.observe(el);

    // After the microtask, so React's dev-mode remount (mount, unmount, mount) attaches once, not twice.
    queueMicrotask(() => {
      if (live) void open();
    });
    term.focus();

    return () => {
      live = false;
      attached.current = null;
      window.clearTimeout(resizeTimer);
      observer.disconnect();
      themeObserver.disconnect();
      el.removeEventListener("contextmenu", paste, true);
      el.removeEventListener("auxclick", paste, true);
      osc.dispose();
      bell.dispose();
      offCompletion();
      term.dispose();
    };
  }, [api, id]);

  useEffect(() => {
    const instance = attached.current;
    if (!instance || applied.current === settings) return;
    applied.current = settings;
    Object.assign(instance.term.options, xtermOptions(settings));
    instance.fit();
  }, [settings]);

  const showExit = session.mode === "terminal" && (session.state === "exited" || session.state === "error") && exit !== null && exit.seq !== restartedOver;

  function restart() {
    if (!exit) return;
    setRestartedOver(exit.seq);
    // a clean screen, and no mode (mouse, alternate screen) left on by the program that died
    attached.current?.term.reset();
    void attached.current?.open();
    // the click left the focus on the button, and the next thing to do is type into the new shell
    attached.current?.term.focus();
  }

  return (
    <div ref={pane} className={`term${attention && settings.attention_highlight ? " term-attention" : ""}`} onFocusCapture={() => setAttention(false)}>
      <div className="term-host" ref={host} style={settings.padding_x !== null || settings.padding_y !== null ? { margin: `${settings.padding_y ?? 12}px ${settings.padding_x ?? 0}px ${settings.padding_y ?? 0}px ${settings.padding_x ?? 16}px` } : undefined} />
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
