import { useEffect, useState } from "react";
import type { Account } from "../../../bindings/Account";
import type { Provider } from "../../../bindings/Provider";
import { useT } from "../../../i18n";
import { useApi } from "../../../ipc/context";
import { errorText } from "../../../ipc/errorText";
import { Field } from "../Field";
import type { SectionProps } from "../controls";

export function AccountsSection({ visible, searching = false }: SectionProps & { searching?: boolean }) {
  const api = useApi();
  const t = useT();
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [adding, setAdding] = useState(false);
  const [provider, setProvider] = useState<Provider>("claude");
  const [label, setLabel] = useState("");
  const [folder, setFolder] = useState("");
  const [confirm, setConfirm] = useState<string | null>(null);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [pending, setPending] = useState(false);
  useEffect(() => {
    let live = true;
    api.accountsList().then(a => { if (live) setAccounts(a); }, e => { if (live) setErrors({ list: errorText(e) }); });
    return () => { live = false; };
  }, [api]);
  const update = async (id: string, action: () => Promise<Account[]>) => {
    if (pending) return;
    setPending(true);
    try { setAccounts(await action()); setErrors(e => ({ ...e, [id]: "" })); setConfirm(null); }
    catch (e) { setErrors(old => ({ ...old, [id]: errorText(e) })); }
    finally { setPending(false); }
  };
  return <>
    {visible("accounts.list") && <Field id="accounts.list" label={t("settings.accounts.list")} error={errors.list}>
      {(["claude", "codex"] as const).map(p => <div key={p}><h3>{t(`agent.${p}`)}</h3>{accounts.filter(a => a.provider === p).map(a => <div className="settings-account" key={a.id} data-testid={`account-${a.id}`}>
        <strong>{a.label}</strong><span>{a.config_dir ?? t("settings.accounts.signIn")}</span>
        {a.is_default ? <span className="settings-badge">{t("settings.accounts.default")}</span> : <button type="button" disabled={pending} onClick={() => void update(a.id, () => api.accountSetDefault(a.id))}>{t("settings.accounts.setDefault")}</button>}
        <button type="button" disabled={pending} onBlur={() => setConfirm(null)} onClick={() => { if (confirm !== a.id) setConfirm(a.id); else void update(a.id, () => api.accountRemove(a.id)); }}>{t(confirm === a.id ? "settings.accounts.removeConfirm" : "settings.accounts.remove")}</button>
        {errors[a.id] && <p role="alert" className="settings-error">{errors[a.id]}</p>}
      </div>)}</div>)}
    </Field>}
    {visible("accounts.add") && <Field id="accounts.add" label={t("settings.accounts.add")}>
      <button id="accounts.add" type="button" onClick={() => setAdding(!adding)}>{t("settings.accounts.add")}</button>
    </Field>}
      {(adding || searching) && <form onSubmit={e => {
        e.preventDefault();
        void update("add", async () => { const list = await api.accountAdd(provider, label.trim(), folder.trim() || null); setAdding(false); setLabel(""); setFolder(""); return list; });
      }}>
        {visible("accounts.provider") && <Field id="accounts.provider" label={t("settings.accounts.provider")}><select id="accounts.provider" value={provider} onChange={e => setProvider(e.target.value as Provider)}><option value="claude">{t("agent.claude")}</option><option value="codex">{t("agent.codex")}</option></select></Field>}
        {visible("accounts.label") && <Field id="accounts.label" label={t("settings.accounts.label")}><input id="accounts.label" required value={label} onChange={e => setLabel(e.target.value)} /></Field>}
        {visible("accounts.folder") && <Field id="accounts.folder" label={t("settings.accounts.folder")} description={t("settings.accounts.folderHelp")} error={errors.folder}><input id="accounts.folder" value={folder} onChange={e => setFolder(e.target.value)} /><button type="button" onClick={async () => { try { const path = await api.pickFolder(); if (path !== null) setFolder(path); setErrors(e => ({ ...e, folder: "" })); } catch (e) { setErrors(old => ({ ...old, folder: errorText(e) })); } }}>{t("settings.browse")}</button></Field>}
        {errors.add && <p role="alert" className="settings-error">{errors.add}</p>}
        {visible("accounts.save") && <Field id="accounts.save" label={t("settings.accounts.save")}><button id="accounts.save" type="submit" disabled={pending || !label.trim()}>{t("settings.accounts.save")}</button></Field>}
      </form>}
  </>;
}
