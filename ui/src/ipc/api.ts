import type { AppInfo } from "../bindings/AppInfo";
import type { Settings } from "../bindings/Settings";
import type { SettingsPatch } from "../bindings/SettingsPatch";

/** Events the core pushes to the UI (ARCHITECTURE §6.2). Later milestones add keys. */
export type EventPayload = { "settings-changed": Settings };
export type EventName = keyof EventPayload;

/** Everything the UI can ask of the backend. Components reach it through `useApi()`. */
export interface Api {
  appInfo(): Promise<AppInfo>;
  settingsGet(): Promise<Settings>;
  settingsSet(patch: SettingsPatch): Promise<Settings>;
  /** The native folder picker; `null` when the user cancels. */
  pickFolder(): Promise<string | null>;
  /** Title-bar buttons: the window has no native frame. */
  windowMinimize(): Promise<void>;
  windowToggleMaximize(): Promise<void>;
  windowClose(): Promise<void>;
  /** Subscribe to a core event; the returned function unsubscribes. */
  on<E extends EventName>(event: E, handler: (payload: EventPayload[E]) => void): () => void;
}
