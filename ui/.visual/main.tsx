import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "../src/app/App";
import "../src/styles/tokens.css";
import "../src/styles/base.css";
import { api } from "../src/ipc";
import type { FakeApi } from "../src/ipc/fake";
import { useAccounts } from "../src/state/accounts";
import { useUi } from "../src/state/ui";

const q = new URLSearchParams(location.search);
const fake = api as FakeApi;
const scenario = q.get("s") ?? "";
fake.seed.settings.theme = (q.get("theme") as "light" | "dark") ?? "light";
fake.seed.settings.language = (q.get("lang") as "vi" | "en") ?? "en";

const newInstall = () => {
  fake.seed.settings.onboarding_done = false;
  fake.seed.accounts.splice(0);
  fake.health = { git: "git version 2.54.0.windows.1", claude: "2.1.326 (Claude Code)", codex: null, webview: "157.0" };
};
const twoClaudes = () => {
  fake.seed.accounts.push({ id: "acc-work", provider: "claude", label: "Work", config_dir: "C:\Users\demo\AppData\Roaming\app\accounts\claude-2", is_default: false });
  fake.seed.auth["claude|C:\Users\demo\AppData\Roaming\app\accounts\claude-2"] = { state: "logged_in", method: "account", email: "grace@example.com", plan: "pro" };
  fake.seed.accounts.push({ id: "acc-home", provider: "claude", label: "Home", config_dir: "C:\Users\demo\AppData\Roaming\app\accounts\claude-3", is_default: false });
};
if (scenario === "welcome") newInstall();
if (scenario === "welcome-codex") { newInstall(); fake.health = { ...fake.health, codex: "codex-cli 0.166.0" }; delete fake.seed.auth["codex|"]; }
if (["settings", "status", "pick", "pick-session"].includes(scenario)) twoClaudes();

createRoot(document.getElementById("root")!).render(<StrictMode><App /></StrictMode>);

setTimeout(() => {
  const acc = useAccounts.getState();
  if (scenario === "login") acc.openDialog({ kind: "login", provider: "codex", configDir: null, label: "Codex" });
  if (scenario === "welcome-codex") acc.openDialog({ kind: "login", provider: "codex", configDir: null, label: "Codex" });
  if (scenario === "add") acc.openDialog({ kind: "add" });
  if (scenario === "pick") acc.openDialog({ kind: "pick", provider: "claude" });
  if (scenario === "pick-session") acc.openDialog({ kind: "pick", provider: "claude", sessionId: "s-run" });
  if (scenario === "settings") useUi.getState().openSettings("accounts");
  if (scenario === "status") (document.querySelector(".statusbar .sbi") as HTMLElement | null)?.click();
}, 700);
