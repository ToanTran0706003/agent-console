import { Component, type ErrorInfo, type ReactNode } from "react";
import { useT } from "../i18n";
import "./app.css";

export class ErrorBoundary extends Component<{ children: ReactNode; onError?: () => void }, { error: Error | null; componentStack: string }> {
  state = { error: null as Error | null, componentStack: "" };

  static getDerivedStateFromError(error: unknown) {
    return { error: error instanceof Error ? error : new Error(String(error)) };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("App render failed", error, info);
    this.setState({ componentStack: info.componentStack ?? "" });
    this.props.onError?.();
  }

  render() {
    const { error, componentStack } = this.state;
    return error ? <ErrorPanel error={error} componentStack={componentStack} /> : this.props.children;
  }
}

function ErrorPanel({ error, componentStack }: { error: Error; componentStack: string }) {
  const t = useT();
  return <section className="error-panel" role="alert">
    <h1>{t("error.title")}</h1>
    <p>{error.message}</p>
    <div>
      <button type="button" className="btn btn-default btn-sm" onClick={() => location.reload()}>{t("error.reload")}</button>
      <button type="button" className="btn btn-outline btn-sm" onClick={() => {
        void navigator.clipboard.writeText(`${error.stack ?? error.toString()}\n${componentStack}`)
          .catch(e => console.error("Could not copy error details", e));
      }}>{t("error.copy")}</button>
    </div>
  </section>;
}
