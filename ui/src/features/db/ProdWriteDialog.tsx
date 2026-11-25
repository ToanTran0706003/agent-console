import { useId, useState } from "react";
import type { DbConnection } from "../../bindings/DbConnection";
import { useT } from "../../i18n";
import { Icon } from "../../ui/Icon";
import { Modal } from "../../ui/Modal";
import { EnvironmentTag } from "./ConnectionList";

export function ProdWriteDialog({ connection, database, kinds, onClose, onConfirm }: {
  connection: DbConnection; database: string; kinds: [string, number][]; onClose(): void; onConfirm(name: string): void;
}) {
  const t = useT(); const id = useId(); const [name, setName] = useState("");
  return <Modal role="alertdialog" size="confirm" title={t("db.prod.title", { name: connection.name })} onClose={onClose} footer={<>
    <button type="button" className="btn btn-outline" onClick={onClose}>{t("common.cancel")}</button>
    <button type="submit" form={id} className="btn btn-destructive" disabled={name !== database}><Icon name="alert" />{t("db.prod.write")}</button>
  </>}>
    <form id={id} className="db-prod-confirm" onSubmit={event => { event.preventDefault(); if (name === database) onConfirm(name); }}>
      <p className="db-query-warning"><EnvironmentTag environment="prod" />{connection.name} · {database}</p>
      <p>{kinds.map(([keyword, count]) => t("db.query.kindCount", { keyword, count })).join(", ")}</p>
      <label htmlFor={`${id}-name`}>{t("db.prod.typeName", { database })}</label>
      <input id={`${id}-name`} className="input" autoFocus autoComplete="off" spellCheck={false} value={name} onChange={event => setName(event.target.value)} />
    </form>
  </Modal>;
}
