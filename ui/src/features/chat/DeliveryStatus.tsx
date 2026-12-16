import { onWindowResync } from "../../state/wire";
import { useEffect, useRef, useState } from "react";
import type { DeliveryRow } from "../../bindings/DeliveryRow";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { flash } from "../../ui/flash";
import { Modal } from "../../ui/Modal";

export function useDeliveries(sessionId?: string) {
  const api = useApi();
  const [rows, setRows] = useState<DeliveryRow[]>([]);
  useEffect(() => {
    if (!sessionId) return;
    let revision = 0;
    const refresh = () => {
      const current = ++revision;
      void api.deliveryList(sessionId).then(items => {
        if (current === revision) setRows(items);
      }, error => {
        if (current === revision) flash(describeError(error));
      });
    };
    const off = api.on("delivery-changed", e => { if (e.session_id === sessionId) refresh(); });
    const resync = onWindowResync(api, refresh);
    refresh();
    return () => { revision++; off(); resync(); };
  }, [api, sessionId]);
  return rows.filter(row => row.item.session_id === sessionId);
}

export function SendAgainButton({ disabled, onSend }: { disabled?: boolean; onSend: () => void }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const close = () => setOpen(false);
  return <>
    <button type="button" className="btn btn-default btn-xs" disabled={disabled} onClick={() => setOpen(true)}>{t("m33.sendAgain")}</button>
    {open && <Modal title={t("m33.sendAgain")} role="alertdialog" size="confirm" onClose={close}
      footer={<>
        <button type="button" className="btn btn-outline" onClick={close}>{t("common.cancel")}</button>
        <button type="button" className="btn btn-default" disabled={disabled} onClick={() => { close(); onSend(); }}>{t("m33.sendAgain")}</button>
      </>}>
      {t("m33.resendWarning")}
    </Modal>}
  </>;
}

export function DeliveryStatus({ row, blocked }: { row: DeliveryRow; blocked?: boolean }) {
  const api = useApi();
  const t = useT();
  const busy = useRef(false);
  const [working, setWorking] = useState(false);
  const { item, retry } = row;
  async function perform(resend: boolean) {
    if (busy.current || (resend && (blocked || retry !== "retry"))) return;
    busy.current = true;
    setWorking(true);
    try {
      if (resend) await api.deliveryRetry(item.id);
      else await api.deliveryDiscard(item.id);
    } catch (error) {
      busy.current = false;
      setWorking(false);
      flash(describeError(error));
    }
  }
  if (item.state === "delivered") return null;
  return <div className="pending-send-status">
    <span role="status">{t(item.state === "failed" ? "m33.deliveryFailed" : "m33.deliveryAttempted")}</span>
    {retry === "retry"
      ? <SendAgainButton disabled={working || blocked} onSend={() => void perform(true)} />
      : <span>{t(retry === "reenter" ? "m33.reenter" : "m33.ended")}</span>}
    <button type="button" className="btn btn-outline btn-xs" disabled={working} onClick={() => void perform(false)}>{t("m33.discard")}</button>
  </div>;
}
