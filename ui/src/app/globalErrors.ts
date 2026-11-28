import { t } from "../i18n";
import { flash } from "../ui/flash";
import { reloadWindow } from "./reload";

export const UI_ERROR_TOAST_EVERY_MS = 10_000;

export function installGlobalErrorHandlers(target: Window = window): () => void {
  let lastToast = -Infinity;
  const report = (error: unknown) => {
    const message = error instanceof Error ? error.message : String(error);
    if (/^ResizeObserver loop (limit exceeded|completed with undelivered notifications\.)$/.test(message)) return;
    console.error("Unhandled UI error", error);
    const now = performance.now();
    if (now - lastToast < UI_ERROR_TOAST_EVERY_MS) return;
    lastToast = now;
    flash({ code: null, title: t("rs.uiError"), detail: error instanceof Error ? error.stack ?? message : message }, {
      key: "ui-error", kind: "error", body: t("rs.reload.hint"),
      action: { label: t("rs.reload"), onClick: () => reloadWindow() },
    });
  };
  const onError = (event: ErrorEvent) => report(event.error ?? event.message);
  const onRejection = (event: PromiseRejectionEvent) => report(event.reason);
  target.addEventListener("error", onError);
  target.addEventListener("unhandledrejection", onRejection);
  return () => {
    target.removeEventListener("error", onError);
    target.removeEventListener("unhandledrejection", onRejection);
  };
}
