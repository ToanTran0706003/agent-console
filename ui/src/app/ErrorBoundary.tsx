import { Component, type ErrorInfo, type ReactNode } from "react";
import { useT } from "../i18n";
import { ErrorState } from "../ui/ErrorState";

export class ErrorBoundary extends Component<{ children: ReactNode; onError?: () => void; showFallback?: boolean }, { error: Error | null; componentStack: string }> {
  state = { error: null as Error | null, componentStack: "" };

  static getDerivedStateFromError(error: unknown) {
    return { error: error instanceof Error ? error : new Error(String(error)) };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("App render failed", error, info);
    this.setState({ componentStack: info.componentStack ?? "" });
    this.props.onError?.();
  }

  componentDidUpdate(previous: Readonly<{ showFallback?: boolean }>) {
    // Leaving Chat clears its error while keeping healthy children mounted across navigation.
    if (this.state.error && previous.showFallback !== false && this.props.showFallback === false) {
      this.setState({ error: null, componentStack: "" });
    }
  }

  render() {
    const { error, componentStack } = this.state;
    if (!error) return this.props.children;
    if (this.props.showFallback === false) return null;
    return <ErrorPanel error={error} componentStack={componentStack} />;
  }
}

function ErrorPanel({ error, componentStack }: { error: Error; componentStack: string }) {
  const t = useT();
  return <ErrorState
    size="page"
    error={{ code: null, title: t("error.title"), detail: `${error.stack ?? error.toString()}\n${componentStack}` }}
    onRetry={() => location.reload()}
    retryLabel={t("error.reload")}
  />;
}
