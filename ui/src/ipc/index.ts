import type { Api } from "./api";
import { FakeApi } from "./fake";
import { TauriApi } from "./tauri";

/** The real backend inside the Tauri window, the in-memory fake in a plain browser and in tests. */
export const api: Api = "__TAURI_INTERNALS__" in window ? new TauriApi() : previewFake();

/** The plain-browser preview: the fake plus one account found already signed in elsewhere, so the linked state shows. */
function previewFake(): FakeApi {
  const fake = new FakeApi();
  fake.orcaImport = { detected: true, claude: 1, codex: 0 };
  fake.seed.accounts.push({ id: "linked-claude", provider: "claude", label: "lin@example.com", config_dir: "C:\\Users\\you\\.claude-work", is_default: false, source: "orca" });
  fake.seed.auth["claude|C:\\Users\\you\\.claude-work"] = { state: "logged_in", method: "account", email: "lin@example.com", plan: "pro" };
  return fake;
}
