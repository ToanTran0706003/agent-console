import { useEffect, useState } from "react";
import type { Account } from "../../../bindings/Account";
import type { Provider } from "../../../bindings/Provider";
import { useT } from "../../../i18n";
import { useApi } from "../../../ipc/context";
import { errorText } from "../../../ipc/errorText";
import { statusKey, useAccounts } from "../../../state/accounts";
import { AccountStatus } from "../../accounts/AccountStatus";
import { Field } from "../Field";
import type { SectionProps } from "../controls";

/** Reads the tools and who is logged in under each account (S-AC-10): when the page opens and on "Check again". */
async function refresh() {
  const store = useAccounts.getState();
  await store.load();
  await Promise.all([store.refreshHealth(), store.checkAccounts()]);
}

export function AccountsSection({ visible, searching = false }: SectionProps & { searching?: boolean }) {
  const api = useApi();
  const t = useT();
  const accounts = useAccounts(s => s.list);
  const health = useAccounts(s => s.health);
  const status = useAccounts(s => s.status);
  const [adding, setAdding] = useState(false);
  const [provider, setProvider] = useState<Provider>("claude");
  const [label, setLabel] = useState("");
  const [folder, setFolder] = useState("");
  const [confirm, setConfirm] = useState<string | null>(null);
  const [renaming, setRenaming] = useState<{ id: string; draft: string } | null>(null);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [pending, setPending] = useState(false);
  useEffect(() => {
    refresh().catch(e => setErrors({ list: errorText(e) }));
  }, [api]);
  const run = async (id: string, action: () => Promise<unknown>) => {
    if (pending) return;
    setPending(true);
    try { await action(); setErrors(e => ({ ...e, [id]: "" })); setConfirm(null); }
    catch (e) { setErrors(old => ({ ...old, [id]: errorText(e) })); }
    finally { setPending(false); }
  };
  const open = useAccounts.getState().openDialog;
  const row = (a: Account) => {
    const entry = status[statusKey(a.provider, a.config_dir)];
    const installed = health === null || health[a.provider] !== null;
    const loggedIn = typeof entry === "object" && entry.state === "logged_in";
    return <div className="settings-account" key={a.id} data-testid={`account-${a.id}`} role="group" aria-label={a.label}>
      {renaming?.id === a.id
        ? <form onSubmit={e => { e.preventDefault(); void run(a.id, async () => { useAccounts.getState().set(await api.accountRename(a.id, renaming.draft)); setRenaming(null); }); }}>
          <input aria-label={t("settings.accounts.renameLabel")} autoFocus value={renaming.draft}
            onChange={e => setRenaming({ id: a.id, draft: e.target.value })}
            onKeyDown={e => { if (e.key === "Escape") { e.stopPropagation(); setRenaming(null); } }} />
          <button type="submit" disabled={pending || !renaming.draft.trim()}>{t("common.save")}</button>
          <button type="button" onClick={() => setRenaming(null)}>{t("common.cancel")}</button>
        </form>
        : <strong>{a.label}</strong>}
      <span>{a.config_dir ?? t("settings.accounts.signIn")}</span>
      <AccountStatus provider={a.provider} configDir={a.config_dir} />
      {installed && <button type="button" onClick={() => open({ kind: "login", provider: a.provider, configDir: a.config_dir, label: a.label })}>{t(loggedIn ? "settings.accounts.logInAgain" : "settings.accounts.logIn")}</button>}
      {a.is_default ? <span className="settings-badge">{t("settings.accounts.default")}</span> : <button type="button" disabled={pending} onClick={() => void run(a.id, () => useAccounts.getState().setDefault(a.id))}>{t("settings.accounts.setDefault")}</button>}
      {renaming?.id !== a.id && <button type="button" disabled={pending} onClick={() => setRenaming({ id: a.id, draft: a.label })}>{t("settings.accounts.rename")}</button>}
      <button type="button" disabled={pending} onBlur={() => setConfirm(null)} onClick={() => { if (confirm !== a.id) setConfirm(a.id); else void run(a.id, () => useAccounts.getState().remove(a.id)); }}>{t(confirm === a.id ? "settings.accounts.removeConfirm" : "settings.accounts.remove")}</button>
      {errors[a.id] && <p role="alert" className="settings-error">{errors[a.id]}</p>}
    </div>;
  };
  return <>
    {visible("accounts.list") && <Field id="accounts.list" label={t("settings.accounts.list")} error={errors.list}>
      {(["claude", "codex"] as const).map(p => <div key={p}><h3>{t(`agent.${p}`)}</h3>{accounts.filter(a => a.provider === p).map(row)}</div>)}
      <button type="button" onClick={() => void refresh().catch(e => setErrors(old => ({ ...old, list: errorText(e) })))}>{t("settings.accounts.refresh")}</button>
    </Field>}
    {visible("accounts.login") && <Field id="accounts.login" label={t("settings.accounts.signInOther")} description={t("settings.accounts.signInOtherHelp")}>
      <button id="accounts.login" type="button" onClick={() => open({ kind: "add" })}>{t("settings.accounts.signInOther")}</button>
    </Field>}
    {visible("accounts.add") && <Field id="accounts.add" label={t("settings.accounts.add")}>
      <button id="accounts.add" type="button" onClick={() => setAdding(!adding)}>{t("settings.accounts.add")}</button>
    </Field>}
      {(adding || searching) && <form onSubmit={e => {
        e.preventDefault();
        void run("add", async () => { useAccounts.getState().set(await api.accountAdd(provider, label.trim(), folder.trim() || null)); setAdding(false); setLabel(""); setFolder(""); });
      }}>
        {visible("accounts.provider") && <Field id="accounts.provider" label={t("settings.accounts.provider")}><select id="accounts.provider" value={provider} onChange={e => setProvider(e.target.value as Provider)}><option value="claude">{t("agent.claude")}</option><option value="codex">{t("agent.codex")}</option></select></Field>}
        {visible("accounts.label") && <Field id="accounts.label" label={t("settings.accounts.label")}><input id="accounts.label" required value={label} onChange={e => setLabel(e.target.value)} /></Field>}
        {visible("accounts.folder") && <Field id="accounts.folder" label={t("settings.accounts.folder")} description={t("settings.accounts.folderHelp")} error={errors.folder}><input id="accounts.folder" value={folder} onChange={e => setFolder(e.target.value)} /><button type="button" onClick={async () => { try { const path = await api.pickFolder(); if (path !== null) setFolder(path); setErrors(e => ({ ...e, folder: "" })); } catch (e) { setErrors(old => ({ ...old, folder: errorText(e) })); } }}>{t("settings.browse")}</button></Field>}
        {errors.add && <p role="alert" className="settings-error">{errors.add}</p>}
        {visible("accounts.save") && <Field id="accounts.save" label={t("settings.accounts.save")}><button id="accounts.save" type="submit" disabled={pending || !label.trim()}>{t("settings.accounts.save")}</button></Field>}
      </form>}
    {visible("accounts.setup") && <Field id="accounts.setup" label={t("settings.accounts.setup")} description={t("settings.accounts.setupHelp")}>
      <button id="accounts.setup" type="button" onClick={() => useAccounts.getState().openSetup()}>{t("settings.accounts.setup")}</button>
    </Field>}
  </>;
}
