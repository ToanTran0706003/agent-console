import type { AddProjectInput } from "../bindings/AddProjectInput";
import type { AppInfo } from "../bindings/AppInfo";
import type { Project } from "../bindings/Project";
import type { ScanResult } from "../bindings/ScanResult";
import type { Settings } from "../bindings/Settings";
import type { SettingsPatch } from "../bindings/SettingsPatch";

/** Events the core pushes to the UI (ARCHITECTURE §6.2). Later milestones add keys. */
export type EventPayload = { "settings-changed": Settings; "projects-changed": Project[] };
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
  /** Every project, hidden ones included, in sidebar order. */
  projectsList(): Promise<Project[]>;
  /** What a folder holds: itself a repo, several repos, or no Git at all. Rejects when it does not exist. */
  projectScanFolder(path: string): Promise<ScanResult>;
  /** Creates the project(s) `input.mode` asks for; resolves with the new ones. */
  projectAdd(input: AddProjectInput): Promise<Project[]>;
  /** Subscribe to a core event; the returned function unsubscribes. */
  on<E extends EventName>(event: E, handler: (payload: EventPayload[E]) => void): () => void;
}
