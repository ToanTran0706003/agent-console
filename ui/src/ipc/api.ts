import type { AddProjectInput } from "../bindings/AddProjectInput";
import type { AppInfo } from "../bindings/AppInfo";
import type { Host } from "../bindings/Host";
import type { Project } from "../bindings/Project";
import type { ProjectPatch } from "../bindings/ProjectPatch";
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
  /** `git clone`s `url` into `destDir/<repo name>` and adds it. Rejects with git's message when the clone fails. */
  projectClone(url: string, destDir: string): Promise<Project>;
  /** Makes `parentDir/<name>` a Git repository (branch main, one empty commit) and adds it. */
  projectCreate(name: string, parentDir: string): Promise<Project>;
  /** Rename, recolour, hide or change the settings of a project. Rejects (nothing applied) on a taken name or an unknown colour. */
  projectUpdate(id: string, patch: ProjectPatch): Promise<Project>;
  /** Removes the project from the app, with its sessions. The folders stay on disk. */
  projectRemove(id: string): Promise<void>;
  /** The machines sessions can run on: this computer first, then WSL distros (disabled until set up). */
  hostsList(): Promise<Host[]>;
  /** Looks for WSL distros and adds the new ones as disabled hosts; resolves with the whole list. */
  hostsDetect(): Promise<Host[]>;
  /** Subscribe to a core event; the returned function unsubscribes. */
  on<E extends EventName>(event: E, handler: (payload: EventPayload[E]) => void): () => void;
}
