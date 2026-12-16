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

const compare = import.meta.env.DEV && import.meta.env.VITE_INTERNAL_BUILD !== "1" &&
  new URLSearchParams(location.search).get("ui") === "old";
void (compare ? currentApp() : import("./next/App")).then(({ default: App }) => {
  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
});
