import { useEffect, useState } from "react";
import type { Session } from "../bindings/Session";
import type { TabRef } from "../bindings/TabRef";
import { CodexRestartChip, TerminalView, type TerminalControls } from "../features/terminal/TerminalView";
import { useT } from "../i18n";
import { useApi } from "../ipc/context";
import { describeError } from "../ipc/errorText";
import { useHosts } from "../state/hosts";
import { useUi } from "../state/ui";
import { Modal } from "../ui/Modal";
import { Icon } from "../ui/Icon";
import "@xterm/xterm/css/xterm.css";

const paneColor = () => getComputedStyle(document.body).getPropertyValue("--pane").trim();

export function TerminalPane({ session, tab, hidden, active }: {
  session: Session; tab?: TabRef; hidden: boolean; active: boolean;
}) {
  return <TerminalView surface={paneColor} session={session} tab={tab} hidden={hidden} active={active}
    renderControls={controls => <Controls key={tab?.id ?? session.state} session={session} tab={tab} controls={controls} />} />;
}

function Controls({ session, tab, controls: c }: { session: Session; tab?: TabRef; controls: TerminalControls }) {
  const api = useApi();
  const t = useT();
  const host = useHosts(s => s.hosts.find(h => h.id === session.host_id));
  const [pending, lock] = useState(false);
  const [error, fail] = useState("");
  const [confirm, ask] = useState(false);
  const plan = session.reconnect;
  const [left, count] = useState(plan?.next_in_s ?? 0);
  const n = c.notice;
  useEffect(() => {
    if (!plan || tab) return;
    const start = Date.now();
    count(plan.next_in_s);
    const timer = setInterval(() => count(Math.max(0, plan.next_in_s - Math.floor((Date.now() - start) / 1000))), 1000);
    return () => clearInterval(timer);
  }, [plan, tab]);

  async function perform(action: "sessionReconnect" | "sessionReconnectStop" | "sessionSleep") {
    if (pending) return;
    lock(true);
    fail("");
    try { await api[action](session.id); }
    catch (e) {
      const reason = describeError(e);
      fail(reason.code === "remote_tmux_terminal_missing" ? t("next.terminal.lost") :
        reason.code === "host_unreachable" ? t("next.projects.hostUnavailable") : reason.title);
    } finally { lock(false); }
  }
  const location = [host?.name, session.worktree?.branch].filter(Boolean).join(" · ");
  return <>
    {error && <div role="alert" className="terminal-error">{error}</div>}
    <div className="terminal-line" role="status">
      {c.stoppedDistro ? <><span>{t("wsl27.stopped", { name: c.stoppedDistro })}</span>
        <button disabled={c.startingDistro} onClick={c.startDistro}>{t("wsl27.start")}</button></> :
        tab && c.shellExit !== undefined ? <>
          <span>{c.shellExit === null ? t("next.terminal.exited") : t("look10.exitedCode", { code: String(c.shellExit) })}</span>
          <button onClick={() => useUi.getState().closeFileTabs([tab.id])}>{t("term.close")}</button>
          <button onClick={c.restartShell}>{t("term.restart")}</button></> :
        n?.kind === "reconnect" ? <>
          <span>{!host?.enabled ? t("next.projects.hostUnavailable") :
            plan ? left ? t("ub24.reconnectIn", { n: left }) : t("ub24.reconnecting") : t("state.disconnected")}</span>
          <button disabled={pending || !host?.enabled} aria-busy={pending} onClick={() => void perform("sessionReconnect")}>{t("next.terminal.retry")}</button>
          {plan && <button disabled={pending} onClick={() => void perform("sessionReconnectStop")}>{t("next.terminal.stopRetry")}</button>}
        </> : n?.kind === "exit" ? <>
          <span>{n.code === null ? t("next.terminal.exited") : t("look10.exitedCode", { code: String(n.code) })}</span>
          <button onClick={() => ask(true)}>{t("next.terminal.fresh")}</button>
        </> : n?.kind === "asleep" ? <button onClick={c.wake}>{t("menu.wake")}</button> :
        n?.kind === "open" ? <><span>{n.problem === "not_running" ? t("rs04.notRunning") : n.problem.title}</span>
          <button onClick={c.retryOpen}>{t("next.terminal.attach")}</button></> :
        n?.kind === "clear" ? <><span>{t("ub24.clearArmed")}</span>
          <button onClick={c.cancelClear}>{t("common.cancel")}</button><button className="danger" onClick={c.pressClear}>{t("ub24.clear")}</button></> :
        <><span className="terminal-origin" title={location}>{location}</span>
          <code title={session.cwd}><bdi dir="ltr">{session.cwd}</bdi></code>
          {n?.kind === "input" && <span role="alert">{describeError(n.error).title}</span>}
          {n?.kind === "frozen" && <span>{t("ub23.frozenBanner")}</span>}
          {!tab && session.agent === "codex" && <CodexRestartChip session={session} />}
          {!tab && <button disabled={pending} onClick={() => void perform("sessionSleep")}>{t("menu.sleep")}</button>}
        </>}
      <button title={t("next.terminal.find")} onClick={c.openFind}><Icon name="search" size={14} /></button>
    </div>
    {confirm && n?.kind === "exit" && <Modal variant="palette" role="alertdialog" title={t("next.terminal.fresh")} onClose={() => ask(false)}>
      <div className="session-create">
        <h2>{t("next.terminal.fresh")}</h2>
        <span>{t("next.terminal.warning", { name: session.title })}</span>
        <div className="create-row create-end">
          <button autoFocus onClick={() => ask(false)}>{t("common.cancel")}</button>
          <button className="danger" onClick={() => { ask(false); c.restart(); }}>{t("next.terminal.confirm")}</button>
        </div>
      </div>
    </Modal>}
  </>;
}
