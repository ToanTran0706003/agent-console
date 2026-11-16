import type { Api } from "./api";
import { FakeApi } from "./fake";
import { TauriApi } from "./tauri";

/** The real backend inside the Tauri window, the in-memory fake in a plain browser and in tests. */
export const api: Api = "__TAURI_INTERNALS__" in window ? new TauriApi() : new FakeApi();
