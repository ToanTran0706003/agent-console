import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles/tokens.css";
import "./styles/base.css";
import "./ui/primitives.css";
import App from "./app/App";
import { installGlobalErrorHandlers } from "./app/globalErrors";

const removeGlobalErrorHandlers = installGlobalErrorHandlers();
import.meta.hot?.dispose(removeGlobalErrorHandlers);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
