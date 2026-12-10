import type { SessionState } from "../../bindings/SessionState";
import { useT } from "../../i18n";
import { Icon } from "../../ui/Icon";
import { Modal } from "../../ui/Modal";

/** A turn is in flight: sleeping now stops it. */
export const BUSY: SessionState[] = ["starting", "working", "needs_permission"];

// S-SE-10: every Sleep entry point shares the same safe confirmation pattern; `text` replaces its sentence (M31-T10).
export function SleepConfirm({ runningCount, text, onConfirm, onClose }: { runningCount?: number; text?: string; onConfirm(): void; onClose(): void }) {
  const t = useT();
  return <Modal title={t("session.sleepRunningTitle")} description={text ?? (runningCount === undefined ? t("session.sleepRunningText") : t("sidebar.selection.sleepRunningText", { n: runningCount }))}
    onClose={onClose} size="confirm" closeLabel={t("common.close")} footer={<>
      <button type="button" className="btn btn-outline" autoFocus onClick={onClose}>{t("common.cancel")}</button>
      <button type="button" className="btn btn-destructive" onClick={() => { onConfirm(); onClose(); }}><Icon name="moon" size={14} />{t("session.sleepRunningConfirm")}</button>
    </>}>{null}</Modal>;
}
