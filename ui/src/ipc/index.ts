import type { Api } from "./api";
import { previewFake } from "./preview";
import { TauriApi } from "./tauri";
import { withDeadlines } from "./deadline";

/** The real backend inside the Tauri window, the in-memory fake in a plain browser and in tests. */
export const api: Api = withDeadlines("__TAURI_INTERNALS__" in window ? new TauriApi() : previewFake());
