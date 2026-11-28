import { Component, useEffect, useRef, type ErrorInfo, type ReactNode } from "react";
import { useT } from "../i18n";
import { ErrorState } from "../ui/ErrorState";
import { reloadWindow } from "./reload";

export class ErrorBoundary extends Component<{ children: ReactNode; onError?: () => void; showFallback?: boolean; resetKey?: unknown; fallback?: "page" | "inline" | "row"; fallbackClassName?: string }, { error: Error | null; componentStack: string }> {
  state = { error: null as Error | null, componentStack: "" };

  static getDerivedStateFromError(error: unknown) {
    return { error: error instanceof Error ? error : new Error(String(error)) };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("App render failed", error, info);
    this.setState({ componentStack: info.componentStack ?? "" });
    this.props.onError?.();
  }

  componentDidUpdate(previous: Readonly<{ showFallback?: boolean; resetKey?: unknown }>) {
    // Reset only a failed subtree; healthy terminal hosts survive navigation.
    if (this.state.error && (!Object.is(previous.resetKey, this.props.resetKey)
      || previous.showFallback !== false && this.props.showFallback === false)) {
      this.setState({ error: null, componentStack: "" });
    }
  }

  render() {
    const { error, componentStack } = this.state;
    if (!error) return this.props.children;
    if (this.props.showFallback === false) return null;
    return <ErrorPanel error={error} componentStack={componentStack} fallback={this.props.fallback ?? "page"}
      className={this.props.fallbackClassName}
      retry={() => this.setState({ error: null, componentStack: "" })} />;
  }
}

function ErrorPanel({ error, componentStack, fallback, retry, className }: {
  error: Error; componentStack: string; fallback: "page" | "inline" | "row"; retry: () => void; className?: string;
}) {
  const t = useT();
  const retryRef = useRef<HTMLButtonElement>(null);
  const inline = fallback !== "page";
  useEffect(() => {
    if (inline && document.activeElement === document.body && !retryRef.current?.closest("[hidden], [inert]")) {
      retryRef.current?.focus();
    }
  }, [inline]);
  return <ErrorState
    className={className}
    size={inline ? "inline" : "page"}
    error={{ code: null, title: t(fallback === "row" ? "rs.crash.row" : inline ? "rs.crash.part" : "error.title"), detail: `${error.stack ?? error.toString()}\n${componentStack}` }}
    onRetry={inline ? retry : () => reloadWindow()}
    retryLabel={t(inline ? "error.retry" : "rs.reload")}
    retryRef={retryRef}
  />;
}
