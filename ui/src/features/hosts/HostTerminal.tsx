import { fontStack } from "../fonts/fontStack";
import { useEffect, useRef, useState } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useSettings } from "../../state/settings";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { terminalTheme } from "../terminal/theme";
import { flash } from "../../ui/flash";
import { FOCUSABLE } from "../../ui/Modal";

/** An ephemeral PTY belongs to this mount, including an open that finishes after close. */
export function HostTerminal({ hostId, open, onEnd, onError }: {
  hostId: string;
  open?: (cols: number, rows: number, onData: (data: string) => void) => Promise<string>;
  onEnd?: () => void;
  onError?: (error: unknown) => void;
}) {
  const api = useApi();
  const t = useT();
  const container = useRef<HTMLDivElement>(null);
  const settings = useSettings(s => s.settings?.terminal ?? SETTINGS_BLOCK_DEFAULTS.terminal);
  const [opening, setOpening] = useState(true);
  const [failed, setFailed] = useState(false);
  const [retry, setRetry] = useState(0);
  const initialSettings = useRef(settings);
  const terminal = useRef<Terminal | null>(null);
  const close = useRef<() => void>(() => {});
  useEffect(() => { terminal.current?.textarea?.setAttribute("aria-label", t("terminal.inputLabel")); }, [t]);
  useEffect(() => {
    if (!container.current) return;
    let live = true;
    let key: string | null = null;
    let killed = false;
    let pollTimer: ReturnType<typeof setTimeout> | undefined;
    setOpening(true); setFailed(false);
    const options = initialSettings.current;
    Terminal.strings.promptLabel = t("terminal.inputLabel");
    const term = new Terminal({ fontSize: options.font_size, fontFamily: fontStack(options.font_family, "terminal"), lineHeight: options.line_height, cursorBlink: options.cursor_blink, scrollback: options.scrollback, theme: terminalTheme(options) });
    terminal.current = term;
    const fit = new FitAddon();
    term.loadAddon(fit); term.open(container.current); fit.fit();
    term.textarea?.setAttribute("aria-label", t("terminal.inputLabel"));
    const el = container.current;
    term.attachCustomKeyEventHandler(e => {
      if (e.ctrlKey && e.key === "Tab") {
        if (e.type === "keydown") {
          e.preventDefault();
          const items = [...(el.closest('[role="dialog"]') ?? document).querySelectorAll<HTMLElement>(FOCUSABLE)].filter(item => item.tabIndex >= 0 && !el.contains(item) && !item.closest("[hidden], [inert]"));
          const after = (item: HTMLElement) => (el.compareDocumentPosition(item) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
          (e.shiftKey ? items.filter(item => !after(item)).at(-1) ?? items.at(-1) : items.find(after) ?? items[0])?.focus();
        }
        return false;
      }
      return true;
    });
    const kill = async () => {
      if (!key || killed) return;
      killed = true;
      try { await api.ptyKill(key); }
      catch (e) { killed = false; throw e; }
    };
    close.current = () => { void kill().then(() => { if (live) onEnd?.(); }, e => { if (live) onError?.(e); }); };
    let resizeFrame: number | undefined;
    let resizeTimer: number | undefined;
    let ptySize = { cols: term.cols, rows: term.rows };
    const resize = () => {
      if (!live || resizeFrame !== undefined) return;
      resizeFrame = window.requestAnimationFrame(() => {
        resizeFrame = undefined;
        if (!live) return;
        fit.fit();
        window.clearTimeout(resizeTimer);
        resizeTimer = window.setTimeout(() => {
          if (!key || !live || (ptySize.cols === term.cols && ptySize.rows === term.rows)) return;
          ptySize = { cols: term.cols, rows: term.rows };
          void api.ptyResize(key, ptySize.cols, ptySize.rows).catch(() => {});
        }, 100);
      });
    };
    const observer = new ResizeObserver(resize);
    observer.observe(container.current);
    const input = term.onData(data => { if (key && live) void api.ptyWrite(key, data).catch(e => { if (onError) onError(e); else flash(describeError(e)); }); });
    async function poll() {
      if (!live || !key) return;
      try {
        const rows = await api.ptyList();
        if (!live) return;
        if (!rows.some(row => row.id === key)) { killed = true; onEnd?.(); return; }
      } catch (e) { if (live) onError?.(e); }
      if (live) pollTimer = setTimeout(() => void poll(), 1000);
    }
    queueMicrotask(() => {
      if (!live) return;
      ptySize = { cols: term.cols, rows: term.rows };
      const write = (data: string) => { if (live) term.write(data); };
      void (open ? open(ptySize.cols, ptySize.rows, write) : api.hostQuickTerminal(hostId, ptySize.cols, ptySize.rows, write)).then(id => {
        key = id;
        if (!live) void kill().catch(e => flash(describeError(e)));
        else { setOpening(false); resize(); term.focus(); if (onEnd) void poll(); }
      }, e => { if (live) { setOpening(false); setFailed(true); if (onError) onError(e); else flash(describeError(e)); } });
    });
    return () => {
      live = false; observer.disconnect();
      if (resizeFrame !== undefined) window.cancelAnimationFrame(resizeFrame);
      window.clearTimeout(resizeTimer);
      clearTimeout(pollTimer);
      input?.dispose(); void kill().catch(e => flash(describeError(e))); term.dispose(); terminal.current = null;
    };
  }, [api, hostId, retry, open, onEnd, onError]);
  return <section>
    {opening && !open && <p role="status">{t("vm22.opening")}</p>}
    {failed && <button type="button" className="btn btn-ghost btn-sm" onClick={() => setRetry(n => n + 1)}>{t("vm22.retry")}</button>}
    <div ref={container} data-modal-terminal style={{ height: 220, minWidth: 0 }} />
    {open && <button type="button" className="btn btn-outline btn-sm" disabled={opening} onClick={() => close.current()}>{t("op14.closeTerminal")}</button>}
  </section>;
}

