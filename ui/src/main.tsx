import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { installGlobalErrorHandlers } from "./app/globalErrors";

const removeGlobalErrorHandlers = installGlobalErrorHandlers();
import.meta.hot?.dispose(removeGlobalErrorHandlers);

async function currentApp() {
  await import("./styles/tokens.css");
  await import("./styles/base.css");
  await import("./ui/primitives.css");
  return import("./app/App");
}

const next = import.meta.env.VITE_INTERNAL_BUILD === "1"
  ? localStorage.getItem("termplex.internal.ui") !== "current"
  : import.meta.env.DEV && (
      new URLSearchParams(location.search).get("ui") === "next" || import.meta.env.VITE_UI === "next"
    );
void (next ? import("./next/App") : currentApp()).then(({ default: App }) => {
  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
});
