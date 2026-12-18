import { useEffect, useRef, useState } from "react";
import type { RunningWork } from "../bindings/RunningWork";
import { useT } from "../i18n";
import type { Api } from "../ipc/api";
import { useApi } from "../ipc/context";
import { describeError, withErrorTitle, type DescribedError } from "../ipc/errorText";
import { flushDrafts } from "../state/unsent";
import { useUi } from "../state/ui";
import { ErrorState } from "../ui/ErrorState";
import { flash } from "../ui/flash";
import { Icon } from "../ui/Icon";
import { composing } from "../ui/hotkeys";
import { Modal } from "../ui/Modal";

function describeStoppingWork(t: ReturnType<typeof useT>, sessions: number, terminals: number) {
  if (!sessions && !terminals) return "";
  if (!terminals) return t("quit.sessionsOnly", { n: sessions });
  if (!sessions) return t("quit.terminalsOnly", { n: terminals });
  return t("quit.body", {
    sessions: t("quit.sessions", { n: sessions }),
    terminals: t("quit.terminals", { n: terminals }),
  });
}

function describeWork(t: ReturnType<typeof useT>, { sessions, terminals, kept_local_terminals, kept_remote_terminals, uncounted }: RunningWork) {
  const stopping = uncounted ? "" : describeStoppingWork(t, sessions, terminals);
  const kept = kept_local_terminals ? t("m34.quitKept", { n: kept_local_terminals }) : "";
  const remote = kept_remote_terminals ? t("m34.quitRemoteKept", { n: kept_remote_terminals }) : "";
  const unknown = uncounted ? t("m34.quitUnknown") : "";
  return [stopping, kept, remote, unknown].filter(Boolean).join(" ") || t("quit.uncounted");
}

export function QuitConfirm() {
  const api = useApi();
  const t = useT();
  const language = useUi(s => s.language);
  const [work, setWork] = useState<RunningWork | null>(null);
  // the request on screen, so an answer to an older one cannot touch a newer one
  const shown = useRef<RunningWork | null>(null);
  shown.current = work;
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<{ quit: boolean; error: DescribedError } | null>(null);
  const stayButton = useRef<HTMLButtonElement>(null);
  const inFlight = useRef(false);
  const pending = useRef<{ api: Api; read: Promise<RunningWork | null> } | null>(null);
  const hidden = useRef(false);
  useEffect(() => {
    let live = true;
    let generation = 0;
    let timer: ReturnType<typeof setInterval> | undefined;
    const refresh = async () => {
      if (!hidden.current) return;
      const current = ++generation;
      const text = await api.ptyList().then(
        list => t("m34.trayCount", { n: list.filter(info => info.hosted).length }),
        () => t("m34.trayUnknown"),
      );
      if (live && hidden.current && current === generation) await api.hostSetTrayCountText(text).catch(() => undefined);
    };
    const update = (visible: boolean) => {
      hidden.current = !visible;
      clearInterval(timer);
      generation++;
      if (!visible) {
        void refresh();
        timer = setInterval(() => void refresh(), 2000);
      }
    };
    const off = [api.on("window-visible", update), api.on("term-ended", () => void refresh()), api.on("session-changed", () => void refresh())];
    if (hidden.current) update(false);
    return () => { live = false; clearInterval(timer); off.forEach(remove => remove()); };
  }, [api, t, language]);

  useEffect(() => {
    let live = true;
    let receivedEvent = false;
    const off = api.on("app://quit-requested", value => {
      receivedEvent = true;
      setFailure(null);
      setWork(value);
    });
    if (pending.current?.api !== api) pending.current = { api, read: api.appQuitPending() };
    void pending.current.read.then(value => {
      // An event supersedes the mount snapshot, even if the user has since dismissed it.
      if (live && !receivedEvent) setWork(value);
    }, error => {
      if (live && !receivedEvent) flash(withErrorTitle(describeError(error), t("quit.pendingFailed")));
    });
    return () => { live = false; off(); };
  }, [api, t]);

  useEffect(() => {
    if (failure && !busy) stayButton.current?.focus();
  }, [busy, failure]);

  async function answer(quit: boolean) {
    if (inFlight.current) return;
    inFlight.current = true;
    setBusy(true);
    setFailure(null);
    const answered = work;
    try {
      // The native quit worker waits for the renderer's flush acknowledgment.
      if (quit) await Promise.all([flushDrafts(), api.appQuit(true)]);
      else await api.appQuitCancel();
      setWork(current => current === answered ? null : current);
    } catch (error) {
      if (shown.current === answered) setFailure({ quit, error: describeError(error) });
    } finally {
      inFlight.current = false;
      setBusy(false);
    }
  }

  if (!work) return null;
  return <Modal title={t("quit.title")} description={describeWork(t, work)} size="confirm"
    closeLabel={t("common.close")} closeDisabled={busy} onClose={() => void answer(false)}
    footer={<>
      <button ref={stayButton} type="button" className="btn btn-outline" autoFocus disabled={busy} aria-busy={busy} onClick={() => void answer(false)}>{t("quit.stay")}</button>
      <button type="button" className="btn btn-destructive" disabled={busy} aria-busy={busy}
        // Enter always means stay (S-SE-10); Space or a click on this button quits
        onKeyDown={event => { if (event.key === "Enter" && !composing(event)) { event.preventDefault(); void answer(false); } }}
        onClick={() => void answer(true)}><Icon name="stop" size={14} />{t("quit.quit")}</button>
    </>}>
    <p className="modal-description"><small>{t("quit.hint")}</small></p>
    {failure && <ErrorState title={t(failure.quit ? "quit.failed" : "quit.cancelFailed")} error={failure.error} />}
  </Modal>;
}
