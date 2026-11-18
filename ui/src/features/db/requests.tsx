import { useEffect, useRef, useState } from "react";
import { useT } from "../../i18n";
import { dbErrorTitleKey, isDbError } from "../../ipc/dbError";
import { errorText } from "../../ipc/errorText";
import { ErrorState } from "../../ui/ErrorState";
import { DbSkeleton } from "./DbSkeleton";

export type Load<T> = { status: "loading" } | { status: "ready"; data: T } | { status: "error"; error: unknown };

export function useDbRequest<T>(load: () => Promise<T>, enabled = true) {
  const [state, setState] = useState<Load<T>>({ status: "loading" });
  const [attempt, setAttempt] = useState(0);
  const ready = useRef<{ load: typeof load; attempt: number } | null>(null);
  useEffect(() => {
    if (!enabled || (ready.current?.load === load && ready.current.attempt === attempt)) return;
    let live = true;
    // Let Strict Mode finish its synchronous setup/cleanup before starting I/O.
    queueMicrotask(async () => {
      if (!live) return;
      try {
        const data = await load();
        if (live) {
          ready.current = { load, attempt };
          setState({ status: "ready", data });
        }
      } catch (error) {
        if (live) setState({ status: "error", error });
      }
    });
    return () => { live = false; };
  }, [load, attempt, enabled]);
  return {
    state,
    retry({ keepReady = false }: { keepReady?: boolean } = {}) {
      if (!enabled) return;
      setState(current => keepReady && current.status === "ready" ? current : { status: "loading" });
      setAttempt(n => n + 1);
    },
  };
}

export function DbReconnect({ pending, onConnect }: { pending: boolean; onConnect(): void }) {
  const t = useT();
  return <div className="db-reconnect">
    <p>{t("db.disconnected")}</p>
    <button className="btn btn-outline btn-sm" type="button" disabled={pending} onClick={onConnect}>{t("db.connect")}</button>
  </div>;
}

export function DbLoading({ region }: { region: "view" | "tree" | "tab" }) {
  const [visible, setVisible] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setVisible(true), 150);
    return () => clearTimeout(timer);
  }, []);
  return visible ? <DbSkeleton region={region} /> : null;
}

export function DbFailure({ error, retry, page }: { error: unknown; retry(): void; page?: boolean }) {
  const t = useT();
  return <ErrorState size={page ? "page" : "inline"}
    title={t(isDbError(error) ? dbErrorTitleKey(error.kind) : "db.error.internal")}
    detail={isDbError(error) ? error.message : errorText(error)} onRetry={retry} />;
}
