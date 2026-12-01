import { useId, useLayoutEffect, useRef, useState, type CSSProperties, type JSX } from "react";
import type { DbConnection } from "../../bindings/DbConnection";
import type { DbConnectionInput } from "../../bindings/DbConnectionInput";
import type { DbEnvironment } from "../../bindings/DbEnvironment";
import type { DbRoleCheck } from "../../bindings/DbRoleCheck";
import type { DbServerInfo } from "../../bindings/DbServerInfo";
import type { DbSslMode } from "../../bindings/DbSslMode";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { isDbError } from "../../ipc/dbError";
import { describeError, withErrorTitle, type DescribedError } from "../../ipc/errorText";
import { ErrorMessage, ErrorState } from "../../ui/ErrorState";
import { flash } from "../../ui/flash";
import { composing } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { Modal } from "../../ui/Modal";
import { Switch } from "../../ui/Switch";
import { Tooltip } from "../../ui/Tooltip";
import { PROJECT_COLORS } from "../sidebar/colors";
import { EnvironmentTag } from "./ConnectionList";
import "./connection-dialog.css";

const fields = ["name", "host", "port", "database", "username"] as const;
const sslModes: DbSslMode[] = ["disable", "prefer", "require", "verify-ca", "verify-full"];
const roleSql = "CREATE ROLE agent_ro LOGIN PASSWORD '…';\nGRANT pg_read_all_data TO agent_ro;";

type Draft = Omit<DbConnectionInput, "id" | "port"> & { port: string };
type Field = typeof fields[number] | "password" | "sslmode" | "color";
type FieldErrors = Partial<Record<Field, string | DescribedError>>;
type Failure = DescribedError & { kind?: string };
type TestResult = { info: DbServerInfo } | { error: Failure };
type Operation = "parse" | "test" | "save" | "delete";

function initialDraft(connection: DbConnection | null): Draft {
  return {
    name: connection?.name ?? "", host: connection?.host ?? "", port: String(connection?.port ?? 5432),
    database: connection?.database ?? "", username: connection?.username ?? "",
    sslmode: connection?.sslmode ?? "prefer", color: connection?.color ?? PROJECT_COLORS[0],
    environment: connection?.environment ?? "none",
    write_enabled: connection?.write_enabled ?? false, agent_access: connection?.agent_access ?? false,
    password: null,
  };
}

function invalidField(error: Failure): Field | undefined {
  if (error.kind !== "invalid") return;
  if (/^(?:unknown|invalid) (?:connection )?colou?r\b/i.test(error.detail)) return "color";
  return ([...fields, "password", "sslmode", "color"] as const).find(field =>
    error.detail.toLowerCase().startsWith(`${field} `),
  );
}

export function ConnectionDialog(props: { connection: DbConnection | null; startWithUri?: boolean; onClose(): void; onSaved(c: DbConnection): void; onDeleted(id: string): void }): JSX.Element | null {
  return <ConnectionForm key={props.connection?.id ?? "new"} {...props} />;
}

function ConnectionForm({ connection: original, startWithUri, onClose, onSaved, onDeleted }: Parameters<typeof ConnectionDialog>[0]) {
  const t = useT();
  const api = useApi();
  const id = useId();
  const deleteButton = useRef<HTMLButtonElement>(null);
  const testFeedback = useRef<HTMLDivElement>(null);
  const mounted = useRef(false);
  const inFlight = useRef<Operation | null>(null);
  const [connection, setConnection] = useState(original);
  const [draft, setDraft] = useState(() => initialDraft(connection));
  const [uri, setUri] = useState("");
  const [showPassword, setShowPassword] = useState(!connection?.has_password);
  const [confirm, setConfirm] = useState<"write" | "delete" | null>(null);
  const [pending, setPending] = useState<Operation | null>(null);
  const [formError, setFormError] = useState<Failure | null>(null);
  const [uriError, setUriError] = useState<Failure | null>(null);
  const [errors, setErrors] = useState<FieldErrors>({});
  const [focusTarget, setFocusTarget] = useState<Field | "uri" | "form-error" | null>(null);
  const [result, setResult] = useState<TestResult | null>(null);
  const [savedRole, setSavedRole] = useState<DbRoleCheck | null>(null);

  useLayoutEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);

  useLayoutEffect(() => {
    if (!focusTarget || pending) return;
    const target = document.getElementById(`${id}-${focusTarget}`);
    (focusTarget === "color" ? target?.querySelector("button") : target)?.focus();
    setFocusTarget(null);
  }, [focusTarget, id, pending]);

  useLayoutEffect(() => {
    if (result || savedRole) testFeedback.current?.scrollIntoView?.({ block: "nearest" });
  }, [result, savedRole]);

  function change<K extends keyof Draft>(field: K, value: Draft[K]) {
    setDraft(current => ({ ...current, [field]: value }));
    setSavedRole(null);
    if (field !== "agent_access" && field !== "write_enabled" && field !== "color") setResult(null);
    if (field !== "agent_access" && field !== "write_enabled") {
      setFormError(null);
      setErrors(current => ({ ...current, [field]: undefined }));
    }
  }

  async function run<T>(operation: Operation, request: () => Promise<T>, success: (data: T) => void, failure: (error: Failure) => void) {
    if (inFlight.current) return;
    inFlight.current = operation;
    setPending(operation);
    try {
      const data = await request();
      if (mounted.current) success(data);
    } catch (error) {
      if (mounted.current) {
        const described = describeError(error);
        failure(isDbError(error) ? { ...described, kind: error.kind } : withErrorTitle(described, t("db.error.internal")));
      }
    } finally {
      inFlight.current = null;
      if (mounted.current) setPending(null);
    }
  }

  function parseUri(value: string) {
    if (!value.trim() || inFlight.current) return;
    setUri(value);
    setUriError(null);
    void run("parse", () => api.dbParseUri(value), ({ id: _id, port, ...parsed }) => {
      setDraft({ ...parsed, port: String(port) });
      setShowPassword(!connection?.has_password || parsed.password !== null);
      setUri("");
      setErrors({});
      setFormError(null);
      setConfirm(null);
      setResult(null);
      setSavedRole(null);
      setFocusTarget("name");
    }, error => {
      setUriError(error);
      setFocusTarget("uri");
    });
  }

  function input(): DbConnectionInput | null {
    const port = Number(draft.port);
    const nextErrors: FieldErrors = {};
    for (const field of fields) {
      if (!draft[field].trim()) nextErrors[field] = t("db.conn.required");
    }
    if (!nextErrors.port && (!Number.isInteger(port) || port < 1 || port > 65535)) nextErrors.port = t("db.conn.portRange");
    setFormError(null);
    setErrors(nextErrors);
    const firstInvalid = fields.find(field => nextErrors[field]);
    if (firstInvalid) {
      setFocusTarget(firstInvalid);
      return null;
    }
    return { ...draft, id: connection?.id ?? null, port };
  }

  function submit(operation: "save" | "test") {
    if (inFlight.current) return;
    const payload = input();
    if (!payload) return;
    if (operation === "test") {
      setResult(null);
      setSavedRole(null);
      void run("test", () => api.dbConnectionTest(payload), info => setResult({ info }), error => setResult({ error }));
    } else {
      void run("save", () => api.dbConnectionSave(payload), ({ connection: saved, role }) => {
        setConnection(saved);
        setSavedRole(role);
        setResult(null);
        setDraft(current => ({ ...current, password: null }));
        setUri("");
        onSaved(saved);
        if (role === "safe") onClose();
      }, error => {
        setFormError(error);
        const field = invalidField(error);
        if (field) {
          if (field === "password") setShowPassword(true);
          setErrors({ [field]: error });
        }
        setFocusTarget(field ?? "form-error");
      });
    }
  }

  function remove() {
    if (!connection || inFlight.current) return;
    setFormError(null);
    void run("delete", () => api.dbConnectionDelete(connection.id), () => onDeleted(connection.id), error => {
      setFormError(error);
      setConfirm(null);
      setFocusTarget("form-error");
    });
  }

  function dismissConfirm() {
    setConfirm(null);
    (confirm === "write" ? document.getElementById(`${id}-write`) : deleteButton.current)?.focus();
  }

  async function copyRole() {
    try {
      await navigator.clipboard.writeText(roleSql);
      flash(t("db.conn.sqlCopied"), { kind: "success" });
    } catch {
      flash(t("error.copyFailed"), { kind: "error" });
    }
  }

  const busy = pending !== null;
  const mutationPending = pending === "save" || pending === "delete";
  const close = () => {
    if (inFlight.current !== "save" && inFlight.current !== "delete") onClose();
  };
  const info = result && "info" in result ? result.info : null;
  const unsafe = typeof savedRole === "object" && savedRole !== null && "unsafe" in savedRole ? savedRole.unsafe : info;
  const ariaError = (field: Field) => ({
    "aria-invalid": errors[field] ? true : undefined,
    "aria-describedby": errors[field] ? `${id}-${field}-error` : undefined,
  });
  const fieldError = (field: Field) => errors[field] && (
    <div id={`${id}-${field}-error`} className="modal-error"><ErrorMessage error={errors[field]} /></div>
  );

  const footer = <div className="db-conn-footer">
    <div className="db-conn-actions">
      <button type="button" className="btn btn-outline" disabled={busy || confirm !== null} aria-busy={pending === "test"} onClick={() => submit("test")}>
        <Icon name="zap" />{t("db.conn.test")}
      </button>
      {connection && <button ref={deleteButton} type="button" className="btn btn-destructive" disabled={busy} aria-expanded={confirm === "delete"} onClick={() => setConfirm("delete")}>
        <Icon name="trash" />{t("db.conn.delete")}
      </button>}
    </div>
    <div className="db-conn-actions">
      <button type="button" className="btn btn-outline" disabled={mutationPending} onClick={close}>{t(savedRole ? "db.connection.savedClose" : "common.cancel")}</button>
      <button type="submit" form={id} className="btn" disabled={busy || confirm !== null} aria-busy={pending === "save"}>
        <Icon name="check" />{t("common.save")}
      </button>
    </div>
  </div>;

  return <Modal size="form" title={t(connection ? "db.conn.editTitle" : "db.conn.newTitle")} closeLabel={t("common.close")} onClose={close} footer={footer}>
    <form id={id} className="db-conn-form" noValidate onSubmit={event => {
      event.preventDefault();
      if (!confirm) submit("save");
    }}>
      {formError && <div id={`${id}-form-error`} tabIndex={-1}><ErrorState error={formError} /></div>}
      <fieldset className="db-conn-fields" disabled={busy}>
        <div className="db-conn-field">
          <label htmlFor={`${id}-uri`}>{t("db.conn.uri")}</label>
          <div className="db-conn-actions">
            <input id={`${id}-uri`} className="input" type="password" autoComplete="off" spellCheck={false} autoFocus={startWithUri} value={uri}
              aria-invalid={uriError ? true : undefined} aria-describedby={uriError ? `${id}-uri-error` : undefined}
              onChange={event => { setUri(event.target.value); setUriError(null); }}
              onPaste={event => { event.preventDefault(); parseUri(event.clipboardData.getData("text/plain")); }}
              onKeyDown={event => {
                if (event.key === "Enter" && !composing(event)) { event.preventDefault(); parseUri(uri); }
              }} />
            <button type="button" className="btn btn-outline btn-sm" disabled={!uri.trim()} aria-busy={pending === "parse"} onClick={() => parseUri(uri)}>
              <Icon name="link" />{t("db.conn.fill")}
            </button>
          </div>
          {uriError && <div id={`${id}-uri-error`} className="modal-error" role="alert">
            <Icon name="alert" />
            <ErrorMessage error={uriError} />
          </div>}
        </div>

        {fields.map(field => <div className="db-conn-field" key={field}>
          <label htmlFor={`${id}-${field}`}>{t(`db.conn.${field}`)}</label>
          <input id={`${id}-${field}`} className="input" value={draft[field]} autoFocus={field === "name" && !startWithUri}
            {...(field === "port" ? { type: "number", min: 1, max: 65535, step: 1 } : { type: "text" })}
            autoComplete="off" required {...ariaError(field)} onChange={event => change(field, event.target.value)} />
          {fieldError(field)}
        </div>)}

        <div className="db-conn-field">
          {showPassword ? <label htmlFor={`${id}-password`}>{t("db.conn.password")}</label> : <span>{t("db.conn.password")}</span>}
          {showPassword ? <input id={`${id}-password`} className="input" type="password" autoComplete="new-password" value={draft.password ?? ""}
            {...ariaError("password")} onChange={event => change("password", event.target.value || null)} /> : null}
          {fieldError("password")}
          {connection?.has_password && <div className="db-conn-actions">
            {!showPassword && <>
              <span className="db-conn-help">{t("db.conn.passwordStored")}</span>
              <button type="button" className="btn btn-outline btn-sm" onClick={() => { setShowPassword(true); setFocusTarget("password"); }}>{t("db.conn.passwordChange")}</button>
            </>}
            {draft.password === "" ? <span className="db-conn-help" role="status">{t("db.conn.passwordRemoved")}</span> :
              <button type="button" className="btn btn-link btn-sm" onClick={() => {
                change("password", ""); setShowPassword(true); setFocusTarget("password");
              }}>{t("db.conn.passwordRemove")}</button>}
          </div>}
        </div>

        <div className="db-conn-field">
          <label htmlFor={`${id}-sslmode`}>{t("db.conn.sslmode")}</label>
          <span className="select-wrap"><select id={`${id}-sslmode`} className="select" value={draft.sslmode}
            {...ariaError("sslmode")} onChange={event => change("sslmode", event.target.value as DbSslMode)}>
            {sslModes.map(mode => <option key={mode} value={mode}>{t(`db.conn.ssl.${mode}`)}</option>)}
          </select></span>
          {fieldError("sslmode")}
        </div>

        <div className="db-conn-field">
          <label htmlFor={`${id}-environment`}>{t("db.connection.environment")}</label>
          <span className="select-wrap"><select id={`${id}-environment`} className="select" value={draft.environment}
            onChange={event => change("environment", event.target.value as DbEnvironment)}>
            {(["none", "dev", "staging", "prod"] as const).map(environment => <option key={environment} value={environment}>{t(`db.connection.environment.${environment}`)}</option>)}
          </select></span>
        </div>
        <div className="db-conn-field">
          <span id={`${id}-color-label`}>{t("db.conn.color")}</span>
          <div id={`${id}-color`} className="db-conn-actions" role="group" aria-labelledby={`${id}-color-label`} {...ariaError("color")}>
            {PROJECT_COLORS.map((color, i) => <Tooltip key={color} content={t("project.color", { n: i + 1 })}>
              <button type="button" className="btn btn-outline btn-icon-xs settings-swatch" style={{ "--db-conn-swatch": color } as CSSProperties}
                aria-label={t("project.color", { n: i + 1 })} aria-pressed={draft.color === color} onClick={() => change("color", color)} />
            </Tooltip>)}
          </div>
          {fieldError("color")}
        </div>

        <div className="db-conn-switch-row">
          <div className="db-conn-actions">
            <label htmlFor={`${id}-write`}>{t("db.conn.write")}</label>
            {draft.write_enabled && <span className="badge badge-destructive"><Icon name="alert" size={12} />{t("db.conn.writeBadge")}</span>}
          </div>
          <Switch id={`${id}-write`} className="db-conn-write" checked={draft.write_enabled}
            aria-describedby={confirm === "write" ? `${id}-write-confirm` : undefined}
            onCheckedChange={checked => checked ? setConfirm("write") : change("write_enabled", false)} />
        </div>
        {confirm === "write" && <div className="db-conn-danger" role="alert">
          <p className="db-conn-notice" id={`${id}-write-confirm`}><Icon name="alert" />{t("db.conn.writeConfirm")}</p>
          <div className="db-conn-actions">
            <button type="button" className="btn btn-destructive btn-sm" onClick={() => { change("write_enabled", true); dismissConfirm(); }}><Icon name="alert" />{t("db.conn.enableWrite")}</button>
            <button type="button" className="btn btn-ghost btn-sm" autoFocus onClick={dismissConfirm}>{t("common.cancel")}</button>
          </div>
        </div>}

        <div className="db-conn-field">
          <div className="db-conn-switch-row">
            <div className="db-conn-actions"><label htmlFor={`${id}-agent`}>{t("db.conn.agentAccess")}</label><span className="badge badge-secondary">{t("db.connection.comingSoon")}</span></div>
            <Switch id={`${id}-agent`} checked={draft.agent_access} disabled={!draft.agent_access} aria-describedby={`${id}-agent-help`} onCheckedChange={() => change("agent_access", false)} />
          </div>
          <p className="db-conn-help" id={`${id}-agent-help`}>{t("db.connection.agentSoon")}</p>
        </div>
      </fieldset>

      {(result || savedRole) && <div className="db-conn-feedback" ref={testFeedback}>
        {result && "error" in result && <ErrorState error={result.error} />}
        {typeof savedRole === "object" && savedRole !== null && "unchecked" in savedRole && <p className="db-conn-notice" role="status"><Icon name="alert" />{t("db.connection.roleUnchecked")}</p>}
        {info && <p className="db-conn-notice db-conn-success" role="status">
          <Icon name="check" />{t("db.conn.connected", { version: info.server_version, user: info.user })}
        </p>}
        {unsafe && (unsafe.superuser || unsafe.can_write) && <div className={`db-conn-danger${draft.agent_access ? "" : " db-conn-quiet"}`} role={draft.agent_access ? "alert" : undefined}>
          <p className="db-conn-notice"><Icon name="alert" />{t(unsafe.superuser ? "db.conn.superuserWarning" : "db.conn.roleWarning")}</p>
          <div className="db-conn-role">
            <code className="raw-detail" translate="no">{roleSql}</code>
            <Tooltip content={t("db.conn.copySql")}>
              <button type="button" className="btn btn-ghost btn-icon-sm" aria-label={t("db.conn.copySql")} onClick={() => void copyRole()}><Icon name="copy" /></button>
            </Tooltip>
          </div>
        </div>}
      </div>}
      {confirm === "delete" && connection && <div className="db-conn-danger" role="alert">
        <p className="db-conn-notice"><EnvironmentTag environment={connection.environment} /><Icon name="alert" />{t("db.conn.deleteConfirm", { name: connection.name })}</p>
        <div className="db-conn-actions">
          <button type="button" className="btn btn-destructive btn-sm" disabled={busy} aria-busy={pending === "delete"} onClick={remove}><Icon name="trash" />{t("db.conn.remove")}</button>
          <button type="button" className="btn btn-ghost btn-sm" autoFocus disabled={busy} onClick={dismissConfirm}>{t("common.cancel")}</button>
        </div>
      </div>}
    </form>
  </Modal>;
}
