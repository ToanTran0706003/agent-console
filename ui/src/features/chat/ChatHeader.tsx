import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { errorText } from "../../ipc/errorText";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { stateKey, statusVisual } from "../sidebar/status";
import "./chat.css";

/** The last folder of a path, for a session that has no branch to show. */
const folderName = (path: string) => path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;

/**
 * The top of the chat view (S-CH-1): avatar, title, the state with its colour and its word, the branch (the tooltip
 * names the worktree folder and where it was branched from), the agent when it is not the default, Sleep or Wake and the
 * Details toggle. No tabs: a session shows what it was created as (user decision 17/11/2026). Stopping the running turn is
 * the message box's (S-CH-5).
 */
export function ChatHeader(props: { session: Session }) {
  const { session: s } = props;
  const t = useT();
  const api = useApi();
  const detailsOpen = useUi(u => u.detailsOpen);
  const setDetailsOpen = useUi(u => u.setDetailsOpen);
  const defaultAgent = useSettings(x => x.settings?.default_agent) ?? "claude";
  const worktree = s.worktree;
  // a running agent can be put to sleep; one that is not running (asleep, exited, failed) can be woken. Starting and done offer neither.
  const sleeps = s.state === "working" || s.state === "needs_permission" || s.state === "waiting_input";
  const wakes = s.state === "sleeping" || s.state === "exited" || s.state === "error";
  const rest = () =>
    (sleeps ? api.sessionSleep(s.id) : api.sessionWake(s.id)).then(
      session => useSessions.getState().upsert(session),
      e => flash(errorText(e)),
    );

  return (
    <header className="ch">
      <span className="cav" aria-hidden="true">
        <Icon name={s.mode === "terminal" ? "terminal" : "chat"} size={20} />
      </span>
      <div className="chi">
        <div className="ct">
          <h1 className="th" title={s.title}>
            {s.title}
          </h1>
          <span className={`ch-state ${statusVisual(s)}`}>
            <span className={`wst ${statusVisual(s)}`} aria-hidden="true" />
            {t(stateKey(s.state))}
          </span>
        </div>
        <div className="cst">
          {worktree ? (
            <span className="brpill" title={`${s.cwd} · ${t("chat.from", { base: worktree.base_ref })}`}>
              <Icon name="branch" size={12} />
              {worktree.branch}
            </span>
          ) : (
            <span className="brpill" title={s.cwd}>
              <Icon name="folder" size={12} />
              {folderName(s.cwd)}
            </span>
          )}
          {s.agent !== defaultAgent ? <span className="agpill">{t(`agent.${s.agent}`)}</span> : null}
        </div>
      </div>
      {sleeps || wakes ? (
        <button type="button" className="ch-details" onClick={() => void rest()}>
          <Icon name={sleeps ? "moon" : "play"} size={16} />
          {t(sleeps ? "header.sleep" : "header.wake")}
        </button>
      ) : null}
      <button type="button" className={`ch-details${detailsOpen ? " on" : ""}`} aria-pressed={detailsOpen} onClick={() => setDetailsOpen(!detailsOpen)}>
        <Icon name="info" size={16} />
        {t("chat.details")}
      </button>
    </header>
  );
}
