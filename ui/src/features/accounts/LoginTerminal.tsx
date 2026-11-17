import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import { useEffect, useLayoutEffect, useRef } from "react";
import type { Provider } from "../../bindings/Provider";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import "./accounts.css";

/** The terminal's colours from the app's tokens, read when it is made (the same two tokens as the session terminal). */
function theme() {
  const css = getComputedStyle(document.documentElement);
  const token = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback;
  return { background: token("--term", "#0a0e14"), foreground: token("--termtext", "#d4dae3"), cursor: token("--termtext", "#d4dae3") };
}

/**
 * The CLI's own sign-in (`claude auth login`, `codex login`) in xterm.js (S-AC-7). The sign-in starts when this mounts for
 * a login folder and ends, with everything it started, when this unmounts. `onEnded` hears how it ended (`null`: it was
 * cancelled) and `onFailed` why it could not start. Typing and pasting go to the CLI; a selection is copied, so the sign-in
 * link can be taken to another browser when the CLI does not open one.
 */
export function LoginTerminal(props: {
  provider: Provider;
  configDir: string | null;
  onEnded(code: number | null): void;
  onFailed(message: string): void;
}) {
  const { provider, configDir } = props;
  const t = useT();
  const api = useApi();
  const host = useRef<HTMLDivElement>(null);
  const latest = useRef(props);
  useLayoutEffect(() => {
    latest.current = props;
  });

  useEffect(() => {
    const el = host.current!;
    const term = new Terminal({ scrollback: 2000, fontFamily: "Cascadia Mono, Consolas, monospace", fontSize: 13, theme: theme() });
    const fitAddon = new FitAddon();
    term.loadAddon(fitAddon);
    term.open(el);
    fitAddon.fit();
    let live = true;
    let id: string | null = null;
    let over = false;
    let resizeTimer: number | undefined;
    // an end can come before the command that started the sign-in has returned its id
    const early = new Map<string, number | null>();
    const end = (code: number | null) => {
      if (over) return;
      over = true;
      latest.current.onEnded(code);
    };
    const off = api.on("login-ended", e => {
      if (id === null) early.set(e.login_id, e.code);
      else if (e.login_id === id) end(e.code);
    });
    // a write to a sign-in that is over rejects: the dialog already says so
    term.onData(data => {
      if (id !== null && !over) void api.loginWrite(id, data).catch(() => {});
    });
    term.onSelectionChange(() => {
      const selected = term.getSelection();
      if (selected) void navigator.clipboard?.writeText(selected).catch(() => {});
    });
    // Ctrl+V is the browser's paste, which xterm turns into input (as in the session terminal)
    term.attachCustomKeyEventHandler(e => !(e.type === "keydown" && e.ctrlKey && e.key.toLowerCase() === "v"));
    const observer = new ResizeObserver(() => {
      fitAddon.fit();
      window.clearTimeout(resizeTimer);
      resizeTimer = window.setTimeout(() => {
        if (id !== null && !over) void api.loginResize(id, term.cols, term.rows).catch(() => {});
      }, 100);
    });
    observer.observe(el);

    // after the microtask, so React's dev-mode remount (mount, unmount, mount) starts one sign-in, not two
    queueMicrotask(() => {
      if (!live) return;
      api
        .loginOpen(provider, configDir, term.cols, term.rows, data => {
          if (live) term.write(data);
        })
        .then(
          opened => {
            if (!live) return void api.loginClose(opened).catch(() => {});
            id = opened;
            if (early.has(opened)) end(early.get(opened)!);
          },
          e => {
            if (live) latest.current.onFailed(errorText(e));
          },
        );
    });
    term.focus();

    return () => {
      live = false;
      off();
      window.clearTimeout(resizeTimer);
      observer.disconnect();
      if (id !== null && !over) void api.loginClose(id).catch(() => {});
      term.dispose();
    };
  }, [api, provider, configDir]);

  return <div className="login-term" ref={host} role="group" aria-label={t("login.terminal")} />;
}
