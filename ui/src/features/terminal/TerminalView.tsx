import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import { useEffect, useRef, useState } from "react";
import type { Session } from "../../bindings/Session";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useTranscript } from "../../state/transcript";
import { flash } from "../../ui/flash";
import "./terminal.css";

/**
 * The terminal's colours from the app's tokens (`--term`, `--termtext`: a dark pane in both themes, as the mockup's
 * `.term`), read when the terminal is made.
 */
// ponytail: a theme switch shows on the next mount; the two themes' terminal tokens are a shade apart, so following
// it live is not worth an observer.
function xtermTheme() {
  const css = getComputedStyle(document.documentElement);
  const token = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback;
  const accent = token("--acc", "#4c8dff");
  return {
    background: token("--term", "#0a0e14"),
    foreground: token("--termtext", "#d4dae3"),
    cursor: token("--termtext", "#d4dae3"),
    // the accent at 40 % (#rrggbbaa), so the selected text stays readable
    selectionBackground: /^#[0-9a-f]{6}$/i.test(accent) ? `${accent}66` : accent,
  };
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
  const host = useRef<HTMLDivElement>(null);
  const attached = useRef<{ term: Terminal; open(): Promise<void> } | null>(null);
  // the exit the user restarted over: a later exit is another item, so the banner can come back
  const [restartedOver, setRestartedOver] = useState<number | null>(null);
  const exit = lastExit(useTranscript(s => s.bySession[id]));

  useEffect(() => {
    const el = host.current!;
    const term = new Terminal({ scrollback: 10000, fontFamily: "Cascadia Mono, Consolas, monospace", fontSize: 13, theme: xtermTheme() });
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
        .catch(e => flash(errorText(e)));
    attached.current = { term, open };

    term.onData(write);
    term.onSelectionChange(() => {
      const selected = term.getSelection();
      if (selected) void navigator.clipboard?.writeText(selected).catch(() => {});
    });
    // Ctrl+V pastes: xterm must not take the key (it would send ^V), so the browser's own paste event runs and xterm
    // turns it into input, brackets included. `navigator.clipboard.readText()` would wait for a permission prompt in WebView2.
    term.attachCustomKeyEventHandler(e => !(e.type === "keydown" && e.ctrlKey && e.key.toLowerCase() === "v"));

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
      term.dispose();
    };
  }, [api, id]);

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
    <div className="term">
      <div className="term-host" ref={host} />
      {showExit ? (
        <div className={`term-exit${session.state === "error" ? " bad" : ""}`} role="status">
          <span>{exit.code === null ? t("terminal.exited") : t("terminal.exitedCode", { code: exit.code })}</span>
          <button type="button" className="btn btn-default btn-sm" onClick={restart}>
            {t("terminal.restart")}
          </button>
        </div>
      ) : null}
    </div>
  );
}
