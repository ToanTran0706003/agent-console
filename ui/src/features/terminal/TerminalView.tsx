import { fontStack, preloadBundledFonts } from "../fonts/fontStack";
import { FitAddon } from "@xterm/addon-fit";
import { RebootBanner, terminalInputBlocked } from "../hosts/RebootDialog";
import { SearchAddon, type ISearchResultChangeEvent } from "@xterm/addon-search";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { Terminal, type ITerminalOptions } from "@xterm/xterm";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { create } from "zustand";
import type { Account } from "../../bindings/Account";
import type { Gpu } from "../../bindings/Gpu";
import type { HostViewAttach } from "../../bindings/HostViewAttach";
import type { HostViewEvent } from "../../bindings/HostViewEvent";
import type { Session } from "../../bindings/Session";
import type { TabRef } from "../../bindings/TabRef";
import type { TerminalSettings } from "../../bindings/TerminalSettings";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { useT } from "../../i18n";
import type { Api } from "../../ipc/api";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { useSettingsBlock } from "../../next/settings/useSettingsBlock";
import { resetters } from "../../state/registry";
import { accountDisplayLabel, signInAgainFor, useAccounts } from "../../state/accounts";
import { useHosts } from "../../state/hosts";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTranscript } from "../../state/transcript";
import { useUi } from "../../state/ui";
import { shellGeneration, shellRestarted, shellTyped, useShellExits } from "../tabs/terminalShells";
import { flash } from "../../ui/flash";
import { composing, useHotkey } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { Menu } from "../../ui/Menu";
import { PromptLine, usePromptLocation } from "../../ui/PromptLine";
import { StateGlyph } from "../../ui/StateGlyph";
import { FOCUSABLE } from "../../ui/Modal";
import { Tooltip } from "../../ui/Tooltip";
import { terminalSearchDecorations, terminalTheme } from "./theme";
import { clearRequests, isTmuxTerminal } from "./tmux";
import { fileLinks } from "./links";


type LineNotice =
  | { kind: "clear" }
  | { kind: "exit"; code: number | null; error: boolean }
  | { kind: "asleep" }
  | { kind: "reconnect" }
  | { kind: "open"; problem: "not_running" | { title: string } }
  | { kind: "input"; error: unknown }
  | { kind: "frozen" };

const FIND_LIMIT = 1000;
let lastInput: "key" | "pointer" = "pointer";
window.addEventListener("keydown", () => { lastInput = "key"; }, true);
window.addEventListener("pointerdown", () => { lastInput = "pointer"; }, true);
resetters.push(() => { lastInput = "pointer"; });

function minimumContrast(s: TerminalSettings) {
  return s.min_contrast ?? 4.5;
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
  return { fontSize: s.font_size, fontFamily: fontStack(s.font_family, "terminal"), fontWeight: s.font_weight, fontWeightBold: s.font_weight_bold,
    lineHeight: s.line_height, cursorStyle: s.cursor_style, cursorBlink: s.cursor_blink && !matchMedia("(prefers-reduced-motion: reduce)").matches, scrollback: s.scrollback,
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

/** The `restartedOver` of an ended session with no `exited` item (S-TM-3): no item has this seq. */
const NO_EXIT = -1;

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
 * gets the backlog. With `tab` (M27-T02) it is a terminal tab's view: the same terminal on the tab's own shell (`api.term*`, PTY
 * `tab:<tab id>`), which knows nothing of the session's state; a shell that ended untouched shows "Terminal exited".
 */
/** xterm's mouse-reporting modes (S-UB-12): what "Chọn chữ không cần Shift" refuses for a remote tmux terminal. */
const MOUSE_MODES = new Set([1000, 1002, 1003, 1005, 1006, 1015]);
const CLEAR_ARM_MS = 4000;
/**
 * S-RS-5: the view tells the core what xterm has parsed (UTF-16 units, a string's length) once 64 Ki is owed, or 1 s
 * after the last parse that left some untold, never before xterm parsed it. A program that prints faster than the
 * window can draw waits for that.
 */
const ACK_UNITS = 64 * 1024;
const ACK_IDLE_MS = 1000;
const HOST_CREDIT = 512 * 1024;
const HOST_SEQ_MAX = (1n << 64n) - 1n;
function hostSeq(value: string): bigint {
  if (!/^(0|[1-9]\d{0,19})$/.test(value)) throw new Error("Invalid terminal sequence");
  const seq = BigInt(value);
  if (seq > HOST_SEQ_MAX) throw new Error("Invalid terminal sequence");
  return seq;
}
const SHELL_NON_INPUT_KEYS = new Set([
  "Alt", "AltGraph", "CapsLock", "Control", "Meta", "NumLock", "ScrollLock", "Shift",
  "ArrowDown", "ArrowLeft", "ArrowRight", "ArrowUp", "End", "Home", "PageDown", "PageUp", "Tab",
]);
/** The session's PTY runs or is starting: an open attaches to it, where in any other state it only replays the last screen. */
function runs(state: Session["state"]) {
  return state === "starting" || state === "waiting_input" || state === "working" || state === "needs_permission";
}

/** A remote terminal that lost its host and has no automatic reconnect planned: only the user reconnects it (S-VM-11). */
const manualReconnect = (session: Session) =>
  session.state === "disconnected" && session.mode === "terminal" && session.host_id !== "local" && !session.reconnect;

/** The sessions whose manual reconnect is under way, so a repeat click waits for the answer (kept across remounts). */
const useReconnectsUnderWay = create<ReadonlySet<string>>(() => new Set());
resetters.push(() => useReconnectsUnderWay.setState(new Set(), true));

/**
 * S-UB-13: the countdown to the next automatic reconnect, with Thử ngay and Dừng tự nối. Without a plan (S-VM-11; moved
 * from the session header by M22-T01n) the card says the connection is lost and offers Kết nối lại, enabled while the host is.
 */
function ReconnectNotice({ session }: { session: Session }) {
  const t = useT();
  const api = useApi();
  const plan = session.reconnect;
  const [left, setLeft] = useState(plan?.next_in_s ?? 0);
  const hostEnabled = useHosts(x => x.hosts.find(h => h.id === session.host_id)?.enabled ?? false);
  const pending = useReconnectsUnderWay(ids => ids.has(session.id));
  useEffect(() => {
    if (!plan) return;
    const start = Date.now();
    setLeft(plan.next_in_s);
    const timer = setInterval(() => setLeft(Math.max(0, plan.next_in_s - Math.floor((Date.now() - start) / 1000))), 1000);
    return () => clearInterval(timer);
  }, [plan]);
  const fail = (e: unknown) => flash(describeError(e));
  if (manualReconnect(session)) {
    const id = session.id;
    const label = t(pending ? "vm22.reconnecting" : "vm22.reconnect");
    return <div className="term-line-note" role="status">
      <StateGlyph visual="idle" size={12} />
      <span>{t("state.disconnected")}</span>
      <button type="button" className="btn btn-default btn-sm" disabled={pending || !hostEnabled} aria-busy={pending} onClick={() => {
        const ids = useReconnectsUnderWay.getState();
        if (ids.has(id)) return;
        useReconnectsUnderWay.setState(new Set(ids).add(id), true);
        void api.sessionReconnect(id).catch(fail).finally(() => {
          const remaining = new Set(useReconnectsUnderWay.getState());
          remaining.delete(id);
          useReconnectsUnderWay.setState(remaining, true);
        });
      }}><Icon name="refresh" size={12} />{label}</button>
    </div>;
  }
  if (session.state !== "disconnected" || !plan) return null;
  return <div className="term-line-note" role="status">
    <StateGlyph visual="idle" size={12} />
    <span>{left > 0 ? t("ub24.reconnectIn", { n: left }) : t("ub24.reconnecting")}</span>
    <button type="button" className="btn btn-default btn-sm" onClick={() => void api.sessionReconnect(session.id).catch(fail)}>{t("ub24.retryNow")}</button>
    <button type="button" className="btn btn-ghost btn-sm" onClick={() => void api.sessionReconnectStop(session.id).catch(fail)}>{t("ub24.stopRetry")}</button>
  </div>;
}

/** S-AC-16: the Codex terminals kept on their account ("Keep old account"), each for the Codex choice it was kept against. */
const useKeptCodex = create<ReadonlySet<string>>(() => new Set());
resetters.push(() => useKeptCodex.setState(new Set(), true));
const keptKey = (id: string, choice: string | null) => `${id}|${choice ?? ""}`;

/** The selected Codex account's id, `null` for System default. */
const codexChoice = (accounts: Account[]) => accounts.find(a => a.provider === "codex" && a.is_default)?.id ?? null;

/**
 * S-AC-16: a running local Codex terminal whose last launch was not on the Codex choice; it keeps that account until it
 * restarts. Team members are left out, as they are for a Claude switch.
 */
function staleCodex(session: Session, choice: string | null): boolean {
  return session.agent === "codex" && session.mode === "terminal" && session.host_id === "local" && !session.team
    && runs(session.state) && session.account_id !== choice;
}

function codexLabel(id: string | null, accounts: Account[], t: ReturnType<typeof useT>): string {
  const account = id === null ? undefined : accounts.find(a => a.id === id);
  return account ? accountDisplayLabel(account, accounts) : t("accounts.system");
}

/**
 * Restarts each on the Codex choice, one after another so that two never claim one thread, and keeps the session it
 * answers; a failure is shown and the rest go on.
 */
export async function restartOnChoice(api: Api, ids: string[]): Promise<void> {
  for (const id of ids) {
    await api.sessionRestartOnChoice(id).then(session => useSessions.getState().upsert(session), e => {
      const said = describeError(e);
      flash(said, signInAgainFor(said, "codex"));
    });
  }
}

/** The stale Codex terminals the status bar counts: those not kept on their account. */
export function useStaleCodex(): Session[] {
  const byId = useSessions(s => s.byId);
  const accounts = useAccounts(s => s.list);
  const loaded = useAccounts(s => s.loaded);
  const kept = useKeptCodex();
  return useMemo(() => {
    const choice = codexChoice(accounts);
    return loaded ? Object.values(byId).filter(s => staleCodex(s, choice) && !kept.has(keptKey(s.id, choice))) : [];
  }, [byId, accounts, loaded, kept]);
}

/**
 * "On <old account>" in the line of a stale Codex terminal (S-AC-16). It opens the reference app's restart notice
 * (CodexRestartChip.tsx): Keep old account takes it out of the status bar's count, Restart moves it to the choice.
 */
export function CodexRestartChip({ session }: { session: Session }) {
  const t = useT();
  const api = useApi();
  const accounts = useAccounts(s => s.list);
  const loaded = useAccounts(s => s.loaded);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const choice = codexChoice(accounts);
  if (!loaded || !staleCodex(session, choice)) return null;
  const previous = codexLabel(session.account_id, accounts, t);
  const close = () => setAnchor(null);
  return <>
    <button type="button" className="btn btn-ghost btn-xs" aria-haspopup="dialog" aria-expanded={!!anchor}
      onClick={e => { const target = e.currentTarget; setAnchor(open => (open ? null : target)); }}>
      <Icon name="codex" size={12} />{t("accounts.codexRestart.chip", { account: previous })}<Icon name="chevd" size={12} />
    </button>
    {anchor && <Menu role="dialog" className="term-account-menu" anchor={anchor} placement="above" align="end"
      label={t("accounts.codexRestart.title", { account: previous })} onClose={close} items={[{ kind: "custom", node: <>
        <div className="term-exit-text">
          <div className="term-exit-title">{t("accounts.codexRestart.title", { account: previous })}</div>
          <div className="term-exit-body">{t("accounts.codexRestart.body", { account: codexLabel(choice, accounts, t) })}</div>
        </div>
        <div className="term-exit-actions">
          <button type="button" className="btn btn-outline btn-sm" onClick={() => {
            useKeptCodex.setState(new Set(useKeptCodex.getState()).add(keptKey(session.id, choice)), true);
            close();
          }}>{t("accounts.codexRestart.keep")}</button>
          <button type="button" className="btn btn-default btn-sm" onClick={() => { close(); void restartOnChoice(api, [session.id]); }}>
            <Icon name="refresh" size={12} />{t("accounts.codexRestart.restart")}
          </button>
        </div>
      </> }]} />}
  </>;
}

export type TerminalControls = {
  notice: LineNotice | null;
  shellExit: number | null | undefined;
  stoppedDistro: string | null;
  startingDistro: boolean;
  startDistro(): void;
  openFind(): void;
  retryOpen(): void;
  restart(): void;
  restartShell(): void;
  wake(): void;
  pressClear(): void;
  cancelClear(): void;
};

export function TerminalView({ session, tab, hidden = false, active, renderControls, surface }: {
  session: Session; tab?: TabRef; hidden?: boolean; active?: boolean;
  surface?: () => string;
  renderControls?: (controls: TerminalControls) => React.ReactNode;
}) {
  const id = session.id;
  const tabId = tab?.id;
  const location = usePromptLocation(id);
  const tmux = !tab && isTmuxTerminal(session);
  const tmuxRef = useRef(tmux);
  tmuxRef.current = tmux;
  const [focused, setFocused] = useState(false);
  const [keyboardFocus, setKeyboardFocus] = useState(false);
  const [clearArmed, setClearArmed] = useState(false);
  /** Why the last key write failed (S-RS-3), until a write succeeds; worded at render, in the current language. */
  const [inputError, setInputError] = useState<{ error: unknown } | null>(null);
  const [hostReady, setHostReady] = useState(false);
  const t = useT();
  const api = useApi();
  const [block] = useSettingsBlock("terminal");
  const settings = useMemo(() => {
    const value = { ...SETTINGS_BLOCK_DEFAULTS.terminal, ...block };
    if (!surface) return value;
    const background = surface();
    return { ...value, padding_x: null, padding_y: null, color_overrides: { ...value.color_overrides, background } };
  }, [block, surface]);
  const current = useRef(settings);
  const applied = useRef(settings);
  current.current = settings;
  const translate = useRef(t);
  translate.current = t;
  const host = useRef<HTMLDivElement>(null);
  const pane = useRef<HTMLDivElement>(null);
  const isHidden = useRef(hidden);
  const wasHidden = useRef(hidden);
  const acceptsInput = useRef(active);
  useLayoutEffect(() => { acceptsInput.current = active; }, [active]);
  const attached = useRef<{
    term: Terminal;
    fit(): void;
    open(restart?: boolean): Promise<void>;
    reopen(): void;
    visibility(hidden: boolean): void;
    hosted(): boolean;
    find(query: string, previous?: boolean, incremental?: boolean): void;
    clearFind(): void;
    refreshFindTheme(): void;
    setGpu(gpu: Gpu): Promise<void>;
  } | null>(null);
  const findInput = useRef<HTMLInputElement>(null);
  const [findOpen, setFindOpen] = useState(false);
  const [matches, setMatches] = useState<ISearchResultChangeEvent | null>(null);
  // the exit the user restarted over: a later exit is another item, so the banner can come back
  const [restartedOver, setRestartedOver] = useState<number | null>(null);
  // S-RS-4: why the view shows no terminal: nothing to attach to, or the words of an open that failed or timed out
  const [openProblem, setOpenProblem] = useState<"not_running" | { title: string } | null>(null);
  // M27-T08b: the distro of a WSL terminal tab whose shell the core did not start because the distro is stopped, and its start
  const [stoppedDistro, setStoppedDistro] = useState<string | null>(null);
  const [startingDistro, setStartingDistro] = useState(false);
  const exit = lastExit(useTranscript(s => s.bySession[id]));
  // M27-T02: the code of a terminal tab's shell that ended untouched (null: none was given); undefined while it runs
  const shellExit = useShellExits(s => (tabId !== undefined && Object.hasOwn(s, tabId) ? s[tabId] : undefined));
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
    // M27-T02: a terminal tab's view talks to the tab's shell, every other view to the session's PTY. A tab's shell that ended
    // starts afresh on its next open, so its open needs no restart flag.
    const pty = tabId === undefined ? {
      open: (cols: number, rows: number, onData: (data: string) => void, restart: boolean) => api.ptyOpen(id, cols, rows, onData, restart),
      write: (data: string) => api.ptyWrite(id, data),
      resize: (cols: number, rows: number) => api.ptyResize(id, cols, rows),
      ack: (subscription: number, units: number) => api.ptyAck(id, subscription, units),
      detach: (subscription: number) => api.ptyDetach(id, subscription),
    } : {
      open: (cols: number, rows: number, onData: (data: string) => void) => api.termOpen(tabId, cols, rows, onData),
      write: (data: string) => api.termWrite(tabId, data),
      resize: (cols: number, rows: number) => api.termResize(tabId, cols, rows),
      ack: (subscription: number, units: number) => api.termAck(tabId, subscription, units),
      detach: (subscription: number) => api.termDetach(tabId, subscription),
    };
    const hostKey = tabId !== undefined ? `tab:${tabId}` : session.mode === "chat" ? `${id}:shell` : id;
    /** A terminal tab's shell ended untouched and the tab stays, with "Terminal exited". */
    const ended = () => tabId !== undefined && Object.hasOwn(useShellExits.getState(), tabId);
    /** The distro of a terminal tab of a WSL session (M27-T08b), whose refused open means the distro is not running. */
    const wslDistro = () => tabId === undefined || !session.host_id.startsWith("wsl:") ? null
      : useHosts.getState().hosts.find(h => h.id === session.host_id)?.distro ?? session.host_id.slice("wsl:".length);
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
    const posix = session.host_id !== "local";
    const files = term.registerLinkProvider({
      provideLinks(y, callback) {
        const buffer = term.buffer.active;
        let first = y - 1;
        let last = first;
        while (first > 0 && buffer.getLine(first)?.isWrapped) first--;
        while (last + 1 < buffer.length && buffer.getLine(last + 1)?.isWrapped) last++;
        let text = "";
        const cells: { x: number; y: number; width: number }[] = [];
        for (let row = first; row <= last; row++) {
          const line = buffer.getLine(row);
          if (!line) continue;
          for (let x = 0; x < line.length; x++) {
            const cell = line.getCell(x);
            const width = cell?.getWidth() ?? 0;
            if (!width) continue;
            const chars = cell!.getChars() || " ";
            text += chars;
            for (let i = 0; i < chars.length; i++) cells.push({ x: x + 1, y: row + 1, width });
          }
        }
        callback(fileLinks(text, posix).map(link => {
          const start = cells[link.start]!;
          const end = cells[link.end - 1]!;
          return {
            text: text.slice(link.start, link.end),
            range: { start: { x: start.x, y: start.y }, end: { x: end.x + end.width - 1, y: end.y } },
            activate(event: MouseEvent) {
              if (!event.ctrlKey) return;
              try {
                let path = link.path;
                if (!(posix ? path.startsWith("/") : /^(?:[A-Za-z]:[\\/]|\\\\)/.test(path))) {
                  const parts: string[] = [];
                  for (const part of path.split(posix ? /\// : /[\\/]/)) {
                    if (!part || part === ".") continue;
                    if (part === "..") {
                      if (!parts.length) throw new Error("[path_outside_worktree] Path must stay inside the worktree");
                      parts.pop();
                    } else parts.push(part);
                  }
                  const separator = posix ? "/" : "\\";
                  path = (session.worktree?.path ?? session.cwd).replace(/[\\/]+$/, "") + separator + parts.join(separator);
                }
                void api.openInEditorAt(session.host_id, path, link.line, link.column).catch(e => flash(describeError(e)));
              } catch (e) { flash(describeError(e)); }
            },
          };
        }));
      },
    });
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
    void preloadBundledFonts().then(() => { if (live) term.clearTextureAtlas(); });
    let resizeTimer: number | undefined;
    let lastOpen: { generation: number; result: Promise<void> } | undefined;
    // The core keeps one data subscriber per PTY and sets it when an open ends, so opens of this view run one after another:
    // a slower older open ending last would leave the old callback, whose data the token check drops. An open the core
    // never answers gives up after its deadline (S-RS-4), so it holds the next one back for that long at most.
    let openChain: Promise<unknown> = Promise.resolve();
    let firstSuccessfulOpen = Infinity;
    // S-RS-4: the subscription this view's last open got, and the ones the window heard `pty-lost` for that this view did
    // not know yet: the loss of an open's own backlog can come before the open's answer.
    let subscription: number | null = null;
    const lostBefore = new Set<number>();
    type HostScreen = { terminal: string; parsed: bigint; queued: bigint; complete: boolean };
    let screen: HostScreen | undefined;
    let usingHost = false;
    let hostCanWrite = false;
    let hostEnded = false;
    let closeHosted: (() => void) | undefined;
    let hostLost: ((view: HostViewAttach) => void) | undefined;
    let retriedStream = false;
    let queuedWrites = 0;
    let drained = Promise.resolve();
    let finishWrites: () => void;
    const readyHost = (ready: boolean) => {
      hostCanWrite = ready;
      if (live) setHostReady(ready);
    };
    readyHost(false);

    const hostWrite = (data: string | Uint8Array, after: () => void) => {
      if (queuedWrites++ === 0) drained = new Promise<void>(resolve => { finishWrites = resolve; });
      term.write(data, () => {
        if (live) after();
        if (--queuedWrites === 0) finishWrites();
      });
    };

    const openHosted = async (token: number, cols: number, rows: number) => {
      usingHost = true;
      hostEnded = false;
      if (subscription !== null) {
        void pty.detach(subscription).catch(() => {});
        subscription = null;
      }
      const currentView = () => live && !isHidden.current && token === openToken.current;
      await drained;
      if (!currentView()) return;
      const retained = screen?.complete && screen.parsed < HOST_SEQ_MAX ? screen : undefined;

      const subscribe = async (from: bigint, previous?: HostScreen): Promise<void> => {
        let closed = false;
        let identity: HostViewAttach | undefined;
        let gapTimer: number | undefined;
        let needSnapshot = from === 0n;
        let snapshot: { end: bigint; bytes: number; received: number } | undefined;
        let early: HostViewEvent[] = [];
        let earlyBytes = 0;
        let overflow = false;
        let earlyLoss: HostViewAttach | undefined;
        const current = () => currentView() && !closed;
        const detach = () => {
          if (closed) return;
          closed = true;
          readyHost(false);
          early = [];
          window.clearTimeout(gapTimer);
          if (identity) void api.hostViewDetach(hostKey, identity.subscription).catch(() => {});
          if (!screen?.complete) screen = undefined;
        };
        closeHosted = detach;
        const recover = () => {
          if (!current()) return;
          detach();
          if (retriedStream) {
            lastOpen = undefined;
            setOpenProblem({ title: translate.current("m34.hostUnavailable") });
          } else {
            retriedStream = true;
            reopen();
          }
        };
        hostLost = lost => {
          if (!identity) earlyLoss = lost;
          else if (identity.terminal === lost.terminal && identity.subscription === lost.subscription) recover();
        };

        const consume = (event: HostViewEvent) => {
          if (!current() || hostEnded || !identity
              || event.terminal !== identity.terminal || event.subscription !== identity.subscription) return;
          try {
            switch (event.type) {
              case "data_gap":
                if (hostSeq(event.from_seq) > hostSeq(event.to_seq)) throw new Error();
                if (screen) screen.complete = false;
                readyHost(false);
                snapshot = undefined;
                needSnapshot = true;
                flash(translate.current("m34.historyGap"));
                window.clearTimeout(gapTimer);
                // An expired view sends a final gap without a snapshot.
                gapTimer = window.setTimeout(recover, ACK_IDLE_MS);
                break;
              case "snapshot_begin": {
                const start = hostSeq(event.from_seq);
                const end = hostSeq(event.to_seq);
                if (!needSnapshot || snapshot || start === 0n || BigInt(event.bytes) !== end - start + 1n) throw new Error();
                window.clearTimeout(gapTimer);
                const target = { terminal: event.terminal, parsed: start - 1n, queued: start - 1n, complete: false };
                screen = target;
                snapshot = { end, bytes: event.bytes, received: 0 };
                hostWrite("", () => { if (target === screen) term.reset(); });
                break;
              }
              case "snapshot_end": {
                const target = screen;
                if (!target || !snapshot || snapshot.end !== hostSeq(event.to_seq)
                    || target.queued !== snapshot.end || snapshot.received !== snapshot.bytes) throw new Error();
                snapshot = undefined;
                needSnapshot = false;
                hostWrite("", () => {
                  if (target === screen && current()) {
                    target.complete = true;
                    retriedStream = false;
                    readyHost(!hostEnded);
                  }
                });
                break;
              }
              case "snapshot_chunk":
              case "output": {
                const target = screen;
                const end = hostSeq(event.seq);
                const start = end - BigInt(event.bytes.length) + 1n;
                if (!target || start < 1n || !event.bytes.length || event.bytes.length > 65536) throw new Error();
                if (event.type === "snapshot_chunk") {
                  if (!snapshot || start !== target.queued + 1n || end > snapshot.end) throw new Error();
                  snapshot.received += event.bytes.length;
                } else {
                  if (needSnapshot || start > target.queued + 1n) throw new Error();
                  if (end <= target.queued) break;
                }
                const overlap = start <= target.queued ? Number(target.queued - start + 1n) : 0;
                target.queued = end;
                hostWrite(Uint8Array.from(event.bytes.slice(overlap)), () => {
                  if (target !== screen) return;
                  target.parsed = end;
                  if (!current() || !identity || hostEnded) return;
                  void api.hostViewAck(hostKey, identity.subscription, event.seq).catch(() => {
                    if (!hostEnded && target === screen) recover();
                  });
                });
                break;
              }
              case "exit":
                hostEnded = true;
                readyHost(false);
                window.clearTimeout(gapTimer);
                hostWrite("", detach);
                break;
            }
          } catch {
            if (screen) screen.complete = false;
            recover();
          }
        };
        try {
          const attach = await api.hostViewOpen(hostKey, from.toString(), cols, rows, event => {
            if (!current()) return;
            if (identity) consume(event);
            else if (!overflow) {
              if (event.type === "snapshot_chunk" || event.type === "output") earlyBytes += event.bytes.length;
              overflow = earlyBytes > HOST_CREDIT || early.length >= 64;
              if (!overflow) early.push(event);
            }
          });
          if (!current()) {
            void api.hostViewDetach(hostKey, attach.subscription).catch(() => {});
            return;
          }
          identity = attach;
          if (previous && previous.terminal !== attach.terminal) {
            screen = undefined;
            detach();
            return subscribe(0n);
          }
          if (previous) readyHost(true);
          if (overflow) {
            if (screen) screen.complete = false;
            recover();
          } else {
            for (const event of early) consume(event);
          }
          early = [];
          if (earlyLoss) hostLost?.(earlyLoss);
        } catch (error) {
          const retryFresh = current() && from !== 0n;
          if (retryFresh) screen = undefined;
          detach();
          if (retryFresh) return subscribe(0n);
          throw error;
        }
      };
      if (retained) await subscribe(retained.parsed + 1n, retained);
      else await subscribe(0n);
    };
    // What the last tmux scroll reported (S-UB-12): copy mode is left before a key goes in; on the alternate screen the
    // wheel goes to the program. ponytail: learnt from the scroll reply only; a key resets it, so the next wheel asks again.
    let inCopy = false;
    let alternate = false;
    // onData also carries xterm's replies and focus reports. Capture intent only for the current input event.
    let pendingIntent: { generation: symbol | undefined; pasteEvent?: ClipboardEvent } | undefined;
    const noteShellIntent = (pasteEvent?: ClipboardEvent) => {
      if (tabId === undefined || !live || ended() || isHidden.current || acceptsInput.current === false) return;
      const intent = { generation: shellGeneration(tabId), pasteEvent };
      pendingIntent = intent;
      const expire = () => { if (pendingIntent === intent) pendingIntent = undefined; };
      // Native paste crosses DOM listeners before xterm emits onData.
      if (pasteEvent) window.setTimeout(expire, 0);
      else queueMicrotask(expire);
    };
    // S-RS-3: one ptyWrite at a time. Keys typed while one is in flight wait, and go together and in order when it
    // settles; leaving copy mode goes first in the same chain. A failed write is said in place until one succeeds, except
    // a write to a PTY that has exited: the banner already says so.
    let writing = false;
    type Input = { data: string; generation: symbol | undefined; userInput: boolean };
    let waiting: Input | undefined;
    const send = ({ data, generation, userInput }: Input) => {
      const sameShell = () => tabId === undefined || (!ended() && shellGeneration(tabId) === generation);
      if (!live || !sameShell()) return;
      writing = true;
      const leave = inCopy ? api.sessionScroll(id, "exit", 1).catch(() => {}) : null;
      inCopy = false;
      void (leave ? leave.then(() => pty.write(data)) : pty.write(data))
        .then(
          () => {
            if (!sameShell()) return;
            if (tabId !== undefined && userInput) shellTyped(tabId);
            if (live) setInputError(null);
          },
          error => { if (live && sameShell() && describeError(error).code !== "pty_exited") setInputError({ error }); },
        )
        .finally(() => {
          writing = false;
          const next = waiting;
          waiting = undefined;
          if (next) send(next);
        });
    };
    const write = (data: string) => {
      const intent = pendingIntent;
      pendingIntent = undefined;
      if (!data || !live || ended() || acceptsInput.current === false
          || (usingHost && !hostCanWrite) || terminalInputBlocked(session.host_id)) return;
      alternate = false;
      const generation = tabId === undefined ? undefined : shellGeneration(tabId);
      const userInput = intent !== undefined && intent.generation === generation
        && (intent.pasteEvent === undefined || intent.pasteEvent.eventPhase !== Event.NONE);
      if (!writing) send({ data, generation, userInput });
      else if (waiting && waiting.generation === generation) {
        waiting.data += data;
        waiting.userInput ||= userInput;
      } else waiting = { data, generation, userInput };
    };
    const open = (restart = false) => {
      const generation = attachGeneration.current;
      // Share an in-flight or successful open for this generation. A failed open can be retried.
      if (!restart && lastOpen?.generation === generation) return lastOpen.result;
      const token = ++openToken.current;
      closeHosted?.();
      if (restart) screen = undefined;
      let firstChunk = true;
      let cols = term.cols;
      let rows = term.rows;
      // S-RS-5: what xterm parsed of this open's output and the core has not been told, which goes with this open's
      // subscription once its answer names it (the backlog can be parsed before that)
      let parsed = 0;
      let ackTimer: number | undefined;
      let acking: number | null = null;
      const ack = () => {
        window.clearTimeout(ackTimer);
        ackTimer = undefined;
        if (acking === null || !parsed || !live || token !== openToken.current) return;
        const units = parsed;
        parsed = 0;
        void pty.ack(acking, units).catch(() => {});
      };
      const onParsed = (units: number) => {
        if (!live || token !== openToken.current) return;
        parsed += units;
        if (parsed >= ACK_UNITS) ack();
        else {
          window.clearTimeout(ackTimer);
          ackTimer = window.setTimeout(ack, ACK_IDLE_MS);
        }
      };
      const result = openChain
        .then(async () => {
          if (!live) return;
          ({ cols, rows } = term);
          const listedPty = async () => (await api.ptyList().catch(() => [])).find(info => info.id === hostKey);
          const listed = session.host_id === "local" && !restart ? await listedPty() : undefined;
          if (!restart && (listed?.hosted || (!listed && usingHost))) {
            await openHosted(token, cols, rows);
            return { hosted: true as const };
          }
          const compat = session.host_id === "local" && (current.current.keep_terminals_running || usingHost);
          let choosing = compat;
          let rawView = false;
          const backlog: string[] = [];
          const writeChunk = (data: string) => {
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
            term.write(data, () => onParsed(data.length));
          };
          const attach = await pty.open(cols, rows, data => {
            if (rawView) return;
            if (choosing) backlog.push(data);
            else writeChunk(data);
          }, restart);
          if (compat && attach.subscription !== null && (await listedPty())?.hosted) {
            rawView = true;
            await pty.detach(attach.subscription).catch(() => {});
            await openHosted(token, cols, rows);
            return { hosted: true as const };
          }
          usingHost = false;
          choosing = false;
          for (const data of backlog) writeChunk(data);
          return attach;
        })
        .then(
          attach => {
            firstSuccessfulOpen = Math.min(firstSuccessfulOpen, token);
            // The core gives the pty the size it was opened with when the open ends, and a resize sent before then finds no pty:
            // a fit that changed the grid meanwhile (a renderer swap, a resized window) is told again now, once.
            if (live && (term.cols !== cols || term.rows !== rows)) void pty.resize(term.cols, term.rows).catch(() => {});
            if (attach && "hosted" in attach) {
              if (live && token === openToken.current) {
                setOpenProblem(null);
                setStoppedDistro(null);
              }
              return;
            }
            const got = attach?.subscription ?? null;
            // S-RS-4: an answer for a view that went, or that a newer open of this view replaced, ends its subscription
            // (the core ends it only if no newer view's replaced it)
            if (!live || token !== openToken.current) {
              if (got !== null && got !== subscription) void pty.detach(got).catch(() => {});
              return;
            }
            subscription = got;
            acking = got;
            if (parsed) ack();
            setOpenProblem(attach && got === null ? "not_running" : null);
            setStoppedDistro(null);
            const lostAlready = got !== null && lostBefore.has(got);
            lostBefore.clear();
            if (lostAlready) reopen();
          },
          e => {
            if (lastOpen?.result === result) lastOpen = undefined;
            // S-TM-3: a Restart that failed gives its line back, since only Restart starts the terminal again
            if (restart && live && token === openToken.current) setRestartedOver(null);
            // The core words its errors in English; the cap is the one a user meets by design, so it is said in their language.
            const error = describeError(e);
            // M27-T08b: the core never boots a stopped distro for a terminal tab; the panel says so and offers the start
            const distro = error.code === "remote_terminal_refused" ? wslDistro() : null;
            if (distro !== null) {
              if (live && token === openToken.current) setStoppedDistro(distro);
              return;
            }
            const limit = /^Too many terminals open \(limit (\d+)\)/.exec(error.detail)?.[1];
            const said = limit ? { ...error, title: translate.current("terminal.tooMany", { n: limit }) } : error;
            // S-AC-17: a start refused for a signed-out account offers its Sign in again
            flash(said, signInAgainFor(said, session.agent));
            // S-RS-4: and in place, with a way to try again, as the toast goes after a few seconds
            if (live && token === openToken.current) setOpenProblem({ title: said.title });
          },
        );
      lastOpen = { generation, result };
      openChain = result.catch(() => {});
      return result;
    };
    /** A new open of this view, not the one before it shared. */
    const reopen = () => {
      if (!live) return;
      attachGeneration.current++;
      void open();
    };
    const refit = () => {
      if (isHidden.current) return;
      window.clearTimeout(resizeTimer);
      fitAddon.fit();
      void pty.resize(term.cols, term.rows).catch(() => {});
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
    const visibility = (hidden: boolean) => {
      if (!usingHost || hostEnded) return;
      if (hidden) {
        ++openToken.current;
        closeHosted?.();
        lastOpen = undefined;
      } else {
        reopen();
      }
    };
    attached.current = { term, open, reopen, visibility, hosted: () => usingHost, find, clearFind, refreshFindTheme, setGpu, fit: refit };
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
      if (current.current.bell_notify && typeof Notification !== "undefined" && Notification.permission === "granted") {
        new Notification(translate.current("settings.t.bellTitle"), { body: session.title });
      }
    });
    // S-RS-4: the view opens again when it missed output: the core ended its subscription after a chunk did not reach it,
    // or events were dropped on their way to the window (S-RS-1). The backlog then replaces the screen. Only while the
    // session runs (`previousState` holds the state last rendered): a stopped session's screen is its last one, which a
    // resync has no reason to draw again (S-TM-3: an open never starts it; its line has Wake or Restart for that).
    // A terminal tab's shell runs until its end is told (M27-T02): one kept after its end waits for Restart.
    const reopenRunning = () => { if (tabId !== undefined ? !ended() : runs(previousState.current)) reopen(); };
    const offLost = api.on("pty-lost", event => {
      if ("key" in event) {
        if (event.key === hostKey) hostLost?.(event);
        return;
      }
      const lost = event.subscription;
      if (lost === subscription) reopenRunning();
      else lostBefore.add(lost);
    });
    const offResync = api.on("window-resync", () => {
      if (usingHost) {
        if (!hostEnded && !isHidden.current) reopen();
      } else {
        reopenRunning();
      }
    });
    const pasteText = (text: string) => {
      if (text) noteShellIntent();
      term.paste(text);
      term.focus();
    };
    const paste = (e: MouseEvent) => {
      if (isHidden.current) return;
      if (e.type === "contextmenu" && e.ctrlKey) return;
      const enabled = e.type === "contextmenu" ? current.current.right_click_paste : e.button === 1 && current.current.middle_click_paste;
      if (!enabled) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.type === "auxclick") {
        if (selectionBuffer) pasteText(selectionBuffer);
      } else {
        void navigator.clipboard?.readText().then(text => { if (live && !isHidden.current && acceptsInput.current !== false) pasteText(text); }).catch(() => {});
      }
    };
    const noteNativePaste = (e: ClipboardEvent) => {
      if (e.clipboardData?.getData("text/plain")) noteShellIntent(e);
    };
    el.addEventListener("paste", noteNativePaste, true);
    el.addEventListener("contextmenu", paste, true);
    el.addEventListener("auxclick", paste, true);
    // S-UB-12: with "Chọn chữ không cần Shift" a remote tmux terminal never turns mouse reporting on, so a drag selects.
    // ponytail: a request mixing mouse and other modes in one sequence passes whole; tmux sends them one by one.
    const mouseModes = term.parser.registerCsiHandler({ prefix: "?", final: "h" }, params =>
      tmuxRef.current && current.current.select_without_shift && params.length > 0 && params.every(p => typeof p === "number" && MOUSE_MODES.has(p)));
    // The wheel scrolls tmux's history (copy mode), one call per animation frame with the lines summed.
    let wheelLines = 0;
    let wheelFrame = 0;
    const wheel = (e: WheelEvent) => {
      if (!tmuxRef.current || isHidden.current || alternate || e.deltaY === 0) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      wheelLines += Math.sign(e.deltaY) * (e.deltaMode === 1 ? Math.ceil(Math.abs(e.deltaY)) : Math.max(1, Math.round(Math.abs(e.deltaY) / 33)));
      if (wheelFrame) return;
      wheelFrame = requestAnimationFrame(() => {
        wheelFrame = 0;
        const lines = wheelLines;
        wheelLines = 0;
        if (!lines || !live) return;
        void api.sessionScroll(id, lines < 0 ? "up" : "down", Math.abs(lines)).then(state => {
          inCopy = state.in_copy_mode;
          alternate = state.alternate;
        }, () => {});
      });
    };
    el.addEventListener("wheel", wheel, { capture: true, passive: false });
    const themeObserver = new MutationObserver(() => {
      const theme = terminalTheme(current.current);
      const applied = term.options.theme;
      if (Object.keys({ ...applied, ...theme }).some(key =>
        theme[key as keyof typeof theme] !== applied?.[key as keyof typeof theme])) term.options.theme = theme;
      const contrast = minimumContrast(current.current);
      if (term.options.minimumContrastRatio !== contrast) term.options.minimumContrastRatio = contrast;
      refreshFindTheme();
    });
    themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "style", "class"] });
    // Ctrl+V pastes: xterm must not take the key (it would send ^V), so the browser's own paste event runs and xterm
    // turns it into input, brackets included. `navigator.clipboard.readText()` would wait for a permission prompt in WebView2.
    // Tab and Esc belong to the shell (completion, vim), so Ctrl+Tab and Ctrl+Shift+Tab take the focus to the next and the
    // previous control outside the terminal: no keyboard trap (WCAG 2.1.2, UI_AUDIT_3 finding 2).
    const leave = (back: boolean) => {
      const items = [...document.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(item => item.tabIndex >= 0 && !pane.current?.contains(item) && !item.closest("[hidden], [inert]"));
      const after = (item: HTMLElement) => (el.compareDocumentPosition(item) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
      (back ? (items.filter(item => !after(item)).at(-1) ?? items.at(-1)) : (items.find(after) ?? items[0]))?.focus();
    };
    term.attachCustomKeyEventHandler(e => {
      if (isHidden.current || acceptsInput.current === false) return false;
      if (composing(e)) return true;
      if (e.type === "keydown" && isFindShortcut(e)) {
        e.preventDefault();
        openFind();
        return false;
      }
      if (e.ctrlKey && e.key === "Tab") {
        if (e.type === "keydown") {
          e.preventDefault();
          leave(e.shiftKey);
        }
        return false;
      }
      if (e.type === "keydown" && e.ctrlKey && e.key.toLowerCase() === "v") return false;
      if ((e.type === "keydown" || e.type === "keypress") && !SHELL_NON_INPUT_KEYS.has(e.key)) noteShellIntent();
      return true;
    });

    // The fit follows the container at once; the PTY hears about the final size once.
    const observer = new ResizeObserver(() => {
      if (isHidden.current) return;
      fitAddon.fit();
      window.clearTimeout(resizeTimer);
      resizeTimer = window.setTimeout(() => {
        if (!isHidden.current) void pty.resize(term.cols, term.rows).catch(() => {});
      }, 100);
    });
    observer.observe(el);

    // After the microtask, so React's dev-mode remount (mount, unmount, mount) attaches once, not twice.
    // A terminal tab kept after its shell ended untouched waits for Restart: an open would start a new shell (M27-T02).
    queueMicrotask(() => {
      if (live && !ended()) void open();
    });
    if (!isHidden.current && acceptsInput.current !== false) term.focus();

    return () => {
      live = false;
      closeHosted?.();
      files.dispose();
      attached.current = null;
      offLost();
      offResync();
      // S-RS-4: the view went, and so does its subscription: dead views stop costing window messages. An open still on
      // its way ends its own when it answers.
      if (subscription !== null) void pty.detach(subscription).catch(() => {});
      window.clearTimeout(resizeTimer);
      observer.disconnect();
      themeObserver.disconnect();
      contrast.removeEventListener("change", contrastChanged);
      el.removeEventListener("mousedown", startSelection, true);
      window.removeEventListener("mouseup", finishSelection, true);
      el.removeEventListener("copy", copy, true);
      el.removeEventListener("paste", noteNativePaste, true);
      el.removeEventListener("contextmenu", paste, true);
      el.removeEventListener("auxclick", paste, true);
      el.removeEventListener("wheel", wheel, true);
      if (wheelFrame) cancelAnimationFrame(wheelFrame);
      mouseModes.dispose();
      osc.dispose();
      bell.dispose();
      search.results.dispose();
      term.dispose();
    };
  }, [api, id, tabId]);

  useEffect(() => {
    if (hidden !== wasHidden.current) attached.current?.visibility(hidden);
    if (!hidden && wasHidden.current) {
      attached.current?.fit();
      if (acceptsInput.current !== false) attached.current?.term.focus();
    }
    wasHidden.current = hidden;
  }, [hidden]);

  useEffect(() => {
    const before = previousState.current;
    if (before === session.state) return;
    previousState.current = session.state;
    const starting = session.state === "starting" || session.state === "waiting_input";
    const running = runs(session.state);
    const replaced = before === "sleeping" || before === "exited" || before === "disconnected" || (before === "error" && starting);
    // a terminal tab's shell is not the session's: the agent waking starts nothing in it
    if (running && replaced && !tab) {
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

  useEffect(() => {
    const term = attached.current?.term;
    if (!term) return;
    // a terminal tab's shell is not the session's: only its own end stops the keys (M27-T02)
    const offline = !tab && session.state === "disconnected" && !hostReady;
    term.options.disableStdin = offline || shellExit !== undefined;
    if (offline && !attached.current?.hosted()) term.write("\x1b[?25l");
  }, [id, session.state, tab, shellExit, hostReady]);

  useLayoutEffect(() => {
    if (findOpen && !isHidden.current) findInput.current?.focus();
  }, [findOpen]);

  // S-UB-12: Xoá lịch sử cuộn takes two presses (Ctrl K in the terminal, the session menu, or the bar's button).
  function pressClear() {
    if (!clearArmed) { setClearArmed(true); return; }
    setClearArmed(false);
    attached.current?.term.clear();
    void api.sessionClearHistory(id).catch(e => flash(describeError(e)));
    attached.current?.term.focus();
  }
  const pressRef = useRef(pressClear);
  pressRef.current = pressClear;
  useEffect(() => {
    if (!tmux) return;
    const press = () => pressRef.current();
    clearRequests.set(id, press);
    return () => { if (clearRequests.get(id) === press) clearRequests.delete(id); };
  }, [id, tmux]);
  useEffect(() => {
    if (!clearArmed) return;
    const timer = setTimeout(() => setClearArmed(false), CLEAR_ARM_MS);
    return () => clearTimeout(timer);
  }, [clearArmed]);
  useHotkey("mod+k", () => pressClear(), { priority: true, allowInInput: true, enabled: tmux && focused && !hidden });
  // Esc only takes the arming back while it is armed; otherwise it stays the shell's key.
  useHotkey("escape", () => { setClearArmed(false); attached.current?.term.focus(); }, { priority: true, allowInInput: true, inTerminal: true, enabled: clearArmed && !hidden && active !== false });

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

  // the session's state and its exit are the agent's, never a terminal tab's shell's (M27-T02). S-TM-3: an ended session
  // says so with or without an exit item (after the app restarted there is none), and a sleeping one says it sleeps.
  const showExit = !tab && session.mode === "terminal" && (session.state === "exited" || session.state === "error") && (exit?.seq ?? NO_EXIT) !== restartedOver;
  const asleep = !tab && session.mode === "terminal" && session.state === "sleeping";

  // S-RS-4: the exit banner says it already, with its own Restart, when the program that ran there ended; so does the
  // reconnect card while it counts down to its next try, or offers Kết nối lại when there is none (M22-T01n)
  const reconnecting = !tab && ((session.state === "disconnected" && !!session.reconnect) || manualReconnect(session));
  const shownProblem = openProblem === "not_running" && (showExit || asleep || reconnecting) ? null : openProblem;

  const notice: LineNotice | null = clearArmed ? { kind: "clear" }
    : showExit ? { kind: "exit", code: exit?.code ?? null, error: session.state === "error" }
    : asleep ? { kind: "asleep" }
    : reconnecting ? { kind: "reconnect" }
    : shownProblem !== null ? { kind: "open", problem: shownProblem }
    : inputError ? { kind: "input", error: inputError.error }
    : !tab && session.watchdog_frozen ? { kind: "frozen" } : null;

  function openFind() {
    if (findInput.current) {
      findInput.current.focus();
      findInput.current.select();
    } else setFindOpen(true);
  }

  function retryOpen() {
    setOpenProblem(null);
    attached.current?.reopen();
    // the click left the focus on the button, which has gone
    attached.current?.term.focus();
  }

  function restart() {
    setRestartedOver(exit?.seq ?? NO_EXIT);
    // a clean screen, and no mode (mouse, alternate screen) left on by the program that died
    attached.current?.term.reset();
    void attached.current?.open(true);
    // the click left the focus on the button, and the next thing to do is type into the new shell
    attached.current?.term.focus();
  }

  /** S-TM-3: Wake, as in the session menu; the new state opens the view again on the new process. */
  function wake() {
    void api.sessionWake(id).catch(e => {
      const said = describeError(e);
      flash(said, signInAgainFor(said, session.agent));
    });
    // the click left the focus on the button, which goes with the line
    attached.current?.term.focus();
  }

  /** M27-T08b: one click boots the stopped distro (the app never does it unasked), then the view attaches again. */
  function startDistro() {
    if (stoppedDistro === null || startingDistro) return;
    setStartingDistro(true);
    void api.wslStart(stoppedDistro).catch(e => flash(describeError(e))).finally(() => {
      setStartingDistro(false);
      retryOpen();
    });
  }

  /** M27-T02: a fresh shell in the terminal tab whose shell ended untouched. */
  function restartShell() {
    if (tabId === undefined) return;
    shellRestarted(tabId);
    attached.current?.term.reset();
    void attached.current?.open(true);
    attached.current?.term.focus();
  }

  return (
    <div ref={pane} className="term" data-offline={!tab && session.state === "disconnected" ? "" : undefined}
      data-kbd-focus={focused && keyboardFocus ? "" : undefined}
      onFocusCapture={() => { setFocused(true); setKeyboardFocus(lastInput === "key"); }}
      onBlurCapture={e => { if (!pane.current?.contains(e.relatedTarget as Node | null)) setFocused(false); }}>
      <div className="term-host" ref={host} style={settings.padding_x !== null || settings.padding_y !== null ? { margin: `${settings.padding_y ?? 12}px ${settings.padding_x ?? 8}px ${settings.padding_y ?? 4}px ${settings.padding_x ?? 20}px` } : undefined} />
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
      {renderControls ? renderControls({
        notice, shellExit, stoppedDistro, startingDistro, startDistro, openFind, retryOpen, restart, restartShell, wake,
        pressClear, cancelClear: () => { setClearArmed(false); attached.current?.term.focus(); },
      }) : <>
      {/* M27-T02: as the reference app's exit card (TerminalProcessExitOverlay.tsx:33-53): at the foot of the terminal, over it */}
      {shellExit !== undefined && <div className="term-exit">
        <div className="term-exit-card" role="alert">
          <div className="term-exit-text">
            <div className="term-exit-title">{t("term.exited")}</div>
            {shellExit !== null && <div className="term-exit-body">{t("term.exited.body", { code: String(shellExit) })}</div>}
          </div>
          <div className="term-exit-actions">
            <button type="button" className="btn btn-ghost btn-sm" onClick={() => useUi.getState().closeFileTabs([tabId!])}><Icon name="x" size={12} />{t("term.close")}</button>
            <button type="button" className="btn btn-default btn-sm" onClick={restartShell}><Icon name="refresh" size={12} />{t("term.restart")}</button>
          </div>
        </div>
      </div>}
      {/* M27-T08b: no shell, because its distro is stopped; the same card, in place of the terminal's output */}
      {stoppedDistro !== null && <div className="term-exit">
        <div className="term-exit-card" role="status">
          <div className="term-exit-text"><div className="term-exit-title">{t("wsl27.stopped", { name: stoppedDistro })}</div></div>
          <div className="term-exit-actions">
            <button type="button" className="btn btn-default btn-sm" disabled={startingDistro} aria-busy={startingDistro} onClick={startDistro}>
              <Icon name="play" size={12} />{t("wsl27.start")}
            </button>
          </div>
        </div>
      </div>}
      <RebootBanner hostId={session.host_id} />
      <div className="term-line">
        <PromptLine {...location} right={notice?.kind === "reconnect" ? <ReconnectNotice session={session} />
          : notice ? <div className={`term-line-note${(notice.kind === "exit" && notice.error) || (notice.kind === "open" && notice.problem !== "not_running") || notice.kind === "input" ? " bad" : ""}`} role="status">
            {notice.kind === "exit" || notice.kind === "asleep" ? <StateGlyph visual={notice.kind === "exit" && notice.error ? "fail" : "idle"} size={12} /> : null}
            <span>{notice.kind === "clear" ? t("ub24.clearArmed")
              : notice.kind === "exit" ? notice.code === null ? t("look10.exited") : t("look10.exitedCode", { code: String(notice.code) })
              : notice.kind === "asleep" ? t("m31t09.asleep")
              : notice.kind === "open" ? notice.problem === "not_running" ? t("rs04.notRunning") : t("rs04.openFailed", { title: notice.problem.title })
              : notice.kind === "input" ? t("rs03.inputFailed", { title: describeError(notice.error).title })
              : t("ub23.frozenBanner")}</span>
            {notice.kind === "clear" ? <>
              <button type="button" className="btn btn-destructive btn-sm" onClick={pressClear}>{t("ub24.clear")}</button>
              <button type="button" className="btn btn-ghost btn-sm" onClick={() => { setClearArmed(false); attached.current?.term.focus(); }}>{t("ub24.cancel")}</button>
            </> : notice.kind === "exit" ? <button type="button" className="btn btn-default btn-sm" onClick={restart}>{t("terminal.restart")}</button>
              : notice.kind === "asleep" ? <button type="button" className="btn btn-default btn-sm" onClick={wake}>{t("menu.wake")}</button>
              : notice.kind === "open" ? <button type="button" className="btn btn-default btn-sm" onClick={retryOpen}>{t("error.retry")}</button> : null}
          </div>
            : <>{!tab && <CodexRestartChip session={session} />}<button type="button" className="term-line-find btn btn-ghost btn-sm" aria-label={t("terminal.findLabel")} onClick={openFind}>
              <Icon name="search" size={12} /><span>{t("look10.find")}</span><kbd className="kbd">Ctrl+F</kbd>
            </button></>} />
      </div>
      </>}
    </div>
  );
}
