import type { Session } from "../../bindings/Session";
import { useT } from "../../i18n";
import { useSettings } from "../../state/settings";
import { useUi, type ChatTab } from "../../state/ui";
import { Icon, type IconName } from "../../ui/Icon";
import { stateKey, statusVisual } from "../sidebar/status";
import "./chat.css";

/** The last folder of a path, for a session that has no branch to show. */
const folderName = (path: string) => path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;

/**
 * The top of the chat view (S-CH-1): avatar, title, the state with its colour and its word, the branch (the tooltip
 * names the worktree folder and where it was branched from), the agent when it is not the default, the Chat · Terminal ·
 * Changes tabs and the Details toggle. Stop and Sleep come with the chat runtime (M4).
 */
export function ChatHeader(props: { session: Session }) {
  const { session: s } = props;
  const t = useT();
  const tab = useUi(u => u.chatTab);
  const setChatTab = useUi(u => u.setChatTab);
  const detailsOpen = useUi(u => u.detailsOpen);
  const setDetailsOpen = useUi(u => u.setDetailsOpen);
  const defaultAgent = useSettings(x => x.settings?.default_agent) ?? "claude";
  const worktree = s.worktree;
  const tabs: { key: ChatTab; icon: IconName; label: string }[] = [
    { key: "chat", icon: "chat", label: t("chat.tabChat") },
    { key: "terminal", icon: "terminal", label: t("chat.tabTerminal") },
    { key: "changes", icon: "diff", label: t("chat.tabChanges") },
  ];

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
          <span className={`cchip ${statusVisual(s)}`}>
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
      <div className="ch-tabs" role="tablist" aria-label={t("chat.tabs")}>
        {tabs.map(x => (
          <button
            key={x.key}
            type="button"
            role="tab"
            id={`tab-${s.id}-${x.key}`}
            aria-selected={tab === x.key}
            aria-controls={`panel-${s.id}`}
            className={tab === x.key ? "on" : ""}
            onClick={() => setChatTab(x.key)}
          >
            <Icon name={x.icon} size={16} />
            {x.label}
          </button>
        ))}
      </div>
      <button type="button" className={`ch-details${detailsOpen ? " on" : ""}`} aria-pressed={detailsOpen} onClick={() => setDetailsOpen(!detailsOpen)}>
        <Icon name="info" size={16} />
        {t("chat.details")}
      </button>
    </header>
  );
}
