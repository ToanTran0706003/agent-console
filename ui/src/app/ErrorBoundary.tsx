import { Component, type ErrorInfo, type ReactNode } from "react";
import { useT } from "../i18n";
import { ErrorState } from "../ui/ErrorState";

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
  return <ErrorState
    size="page"
    title={t("error.title")}
    detail={error.message}
    copyDetail={`${error.stack ?? error.toString()}\n${componentStack}`}
    onRetry={() => location.reload()}
    retryLabel={t("error.reload")}
  />;
}
