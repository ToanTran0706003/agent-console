import { useId, useState } from "react";
import type { Session } from "../../bindings/Session";
import type { SessionPatch } from "../../bindings/SessionPatch";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { flash } from "../../ui/flash";
import { Modal } from "../../ui/Modal";
import { composing } from "../../ui/hotkeys";

/**
 * "Edit details…": the display name and the note of a session. It sends only what changed: a new title ends the
 * automatic rename from the first message, and a note alone must not do that. An empty name keeps the old one.
 */
export function EditDetails(props: { session: Session; onClose(): void }) {
  const { session, onClose } = props;
  const t = useT();
  const api = useApi();
  const uid = useId();
  const [title, setTitle] = useState(session.title);
  const [note, setNote] = useState(session.note);
  const [busy, setBusy] = useState(false);

  async function save() {
    if (busy) return;
    const patch: SessionPatch = {};
    const nextTitle = title.trim();
    const nextNote = note.trim();
    if (nextTitle !== "" && nextTitle !== session.title) patch.title = nextTitle;
    if (nextNote !== session.note) patch.note = nextNote;
    if (Object.keys(patch).length === 0) {
      onClose();
      return;
    }
    setBusy(true);
    try {
      await api.sessionUpdate(session.id, patch);
      onClose();
    } catch (e) {
      flash(describeError(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal
      title={t("session.editTitle")}
      onClose={onClose}
      width={400}
      footer={
        <>
          <button type="button" className="btn btn-outline btn-sm" onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button type="button" className="btn btn-default btn-sm" disabled={busy} onClick={() => void save()}>
            {t("common.save")}
          </button>
        </>
      }
    >
      <div className="sd-fields">
        <div className="sd-field">
          <label htmlFor={`${uid}-name`}>{t("session.displayName")}</label>
          <input
            id={`${uid}-name`}
            className="input sd-input"
            value={title}
            autoFocus
            autoComplete="off"
            spellCheck={false}
            onFocus={e => e.currentTarget.select()}
            onChange={e => setTitle(e.target.value)}
            onKeyDown={e => {
              if (e.key === "Enter" && !composing(e)) {
                e.preventDefault();
                void save();
              }
            }}
          />
        </div>
        <div className="sd-field">
          <label htmlFor={`${uid}-note`}>{t("session.notes")}</label>
          <textarea id={`${uid}-note`} className="textarea sd-input sd-ta" rows={3} value={note} placeholder={t("session.notesPh")} onChange={e => setNote(e.target.value)} />
        </div>
      </div>
    </Modal>
  );
}
