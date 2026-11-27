import { useState } from "react";
import type { Session } from "../../bindings/Session";
import { locales, useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";

/**
 * S-RS-7, above a chat's message box. A working session whose agent has said nothing for 5 minutes (the core's
 * `stalled_since`) says since when, with Dừng and Khởi động lại; nothing happens by itself. A session whose processes
 * the host's watchdog froze says so, as its terminal does. Each sits in a polite live region that is there before it
 * comes, so a screen reader reads it once, when it comes; it goes when the core clears the mark.
 */
export function StallNotice(props: { session: Session }) {
  const t = useT();
  const api = useApi();
  const language = useUi(s => s.language);
  const [busy, setBusy] = useState(false);
  const { id, stalled_since: since, watchdog_frozen: frozen } = props.session;
  const time = since !== undefined && !Number.isNaN(Date.parse(since))
    ? new Intl.DateTimeFormat(locales[language], { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }).format(new Date(since))
    : null;
  const act = (button: HTMLButtonElement, call: () => Promise<unknown>) => {
    if (busy) return;
    setBusy(true);
    const body = button.closest(".chat-body");
    call()
      // the notice goes when the core clears the mark: a focus it held goes on to the message box, not to the page
      .then(() => {
        if (document.activeElement === button || document.activeElement === document.body) body?.querySelector<HTMLTextAreaElement>(".composer textarea")?.focus();
      })
      .catch(error => flash(describeError(error)))
      .finally(() => setBusy(false));
  };
  return (
    <>
      <div role="status">{frozen ? <div className="chat-notice">{t("ub23.frozenBanner")}</div> : null}</div>
      <div role="status">
        {time !== null ? (
          // a new stall is a new notice, read again; the same one stays as it is through other changes of the session
          <div key={since} className="chat-notice">
            <span>{t("rs.stall.since", { time })}</span>
            <button type="button" className="btn btn-outline btn-xs" aria-disabled={busy || undefined} onClick={e => act(e.currentTarget, () => api.sessionStop(id))}>
              {t("rs.stall.stop")}
            </button>
            <button type="button" className="btn btn-outline btn-xs" aria-disabled={busy || undefined} onClick={e => act(e.currentTarget, () => api.sessionAgentRestart(id))}>
              {t("rs.stall.restart")}
            </button>
          </div>
        ) : null}
      </div>
    </>
  );
}
