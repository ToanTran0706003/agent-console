import type { Account } from "../bindings/Account";
import type { AddProjectInput } from "../bindings/AddProjectInput";
import type { AppInfo } from "../bindings/AppInfo";
import type { CreateSessionInput } from "../bindings/CreateSessionInput";
import type { GitStatus } from "../bindings/GitStatus";
import type { Host } from "../bindings/Host";
import type { Project } from "../bindings/Project";
import type { ProjectPatch } from "../bindings/ProjectPatch";
import type { Provider } from "../bindings/Provider";
import type { ScanResult } from "../bindings/ScanResult";
import type { Session } from "../bindings/Session";
import type { SessionPatch } from "../bindings/SessionPatch";
import type { Settings } from "../bindings/Settings";
import type { SettingsPatch } from "../bindings/SettingsPatch";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import type { UsageSnapshot } from "../bindings/UsageSnapshot";

/** Events the core pushes to the UI (ARCHITECTURE §6.2). Later milestones add keys. */
export type EventPayload = {
  "settings-changed": Settings;
  "projects-changed": Project[];
  "session-changed": Session;
  "session-removed": { id: string };
  "transcript-appended": { session_id: string; item: TranscriptItem };
  "usage-changed": UsageSnapshot;
  /** The window got the focus soon after a toast: the session the toast was about (Windows does not report the click itself). */
  "open-session": { id: string };
};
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
  /** Every session with its worktree; `unread` is already worked out. */
  sessionsList(): Promise<Session[]>;
  /** Makes the worktree and the session. Rejects with git's message, creating nothing, when git refuses (the branch exists, a bad base…). */
  sessionCreate(input: CreateSessionInput): Promise<Session>;
  /** Rename, re-note, pin or change the work status. A new title also stops the automatic rename from the first message. */
  sessionUpdate(id: string, patch: SessionPatch): Promise<Session>;
  /** Removes the worktree and the session; resolves with whether the branch went too (only when asked and fully merged). Rejects, keeping the session, when git refuses (uncommitted changes). */
  sessionDelete(id: string, deleteBranch: boolean): Promise<boolean>;
  /** The saved transcript. Marks the session read and makes it the focused one. */
  sessionOpen(id: string): Promise<TranscriptItem[]>;
  sessionMarkRead(id: string): Promise<void>;
  sessionMarkUnread(id: string): Promise<void>;
  /** The session whose chat is on screen, or `null`: what arrives for it does not make it unread. */
  sessionFocus(id: string | null): Promise<void>;
  /** Ends the session's process (the agent, or the terminal's shell) and keeps its worktree and transcript. Resolves with the session, now `sleeping`. */
  sessionSleep(id: string): Promise<Session>;
  /** Starts the session again (a chat session resumes its conversation) and resolves with it, now `starting`. Rejects, leaving it as it was, when the process cannot start. */
  sessionWake(id: string): Promise<Session>;
  /** Branches of one repo for the Create dialog: the default branch first, then local, then remote-only. */
  repoBranches(repoId: string): Promise<string[]>;
  /** Opens a folder in VS Code (`code <path>`). Rejects with the way to put `code` on the PATH when it is not there, and with "Path does not exist" for a folder that is gone. */
  openInEditor(path: string): Promise<void>;
  /**
   * Attaches the Terminal tab to the session's PTY and fits it to `cols` × `rows`. The PTY is started when none runs
   * (a terminal session after its exit, a chat session's shell on first use), so calling it again is also "Restart".
   * `onData` gets the output so far, then everything the PTY prints, until the next `ptyOpen` of the session replaces it.
   */
  ptyOpen(sessionId: string, cols: number, rows: number, onData: (data: string) => void): Promise<void>;
  /** Keystrokes and pastes. Rejects when the PTY has exited. */
  ptyWrite(sessionId: string, data: string): Promise<void>;
  ptyResize(sessionId: string, cols: number, rows: number): Promise<void>;
  /** The accounts agents run under: a Claude or a Codex login, each with its own config folder or the provider's own. */
  accountsList(): Promise<Account[]>;
  /**
   * Adds an account and resolves with the whole list. The first of a provider becomes its default. Rejects on an empty label,
   * a label that provider already has, or (in the core) a config folder that does not exist.
   */
  accountAdd(provider: Provider, label: string, configDir: string | null): Promise<Account[]>;
  /** Removes an account and resolves with the list. A provider's default passes to another of its accounts; sessions that used it fall back to the default. */
  accountRemove(id: string): Promise<Account[]>;
  /** Makes the account its provider's default (exactly one per provider) and resolves with the list. */
  accountSetDefault(id: string): Promise<Account[]>;
  /** Subscribe to a core event; the returned function unsubscribes. */
  on<E extends EventName>(event: E, handler: (payload: EventPayload[E]) => void): () => void;

  // ---- M6 / M7 (changes, status bar, notifications, details) ----
  /** `git status` of the session's worktree: branch, ahead/behind and every changed file. Rejects for a session without a worktree. */
  gitStatus(sessionId: string): Promise<GitStatus>;
  /** The unified diff of one file of the worktree: the staged side (`staged`) or the unstaged one; an untracked file is all additions. `""` when there is nothing on that side. */
  gitDiff(sessionId: string, path: string, staged: boolean): Promise<string>;
  /** `git add` the paths (relative to the worktree). Resolves with the fresh status, like every git command below. */
  gitStage(sessionId: string, paths: string[]): Promise<GitStatus>;
  /** `git restore --staged` the paths. */
  gitUnstage(sessionId: string, paths: string[]): Promise<GitStatus>;
  /** Throws the changes of the paths away (restores tracked files, deletes untracked ones). Rejects, before touching anything, when a path leaves the worktree. */
  gitDiscard(sessionId: string, paths: string[]): Promise<GitStatus>;
  /** Commits what is staged with `message` (kept as written, newlines and quotes included). Rejects on an empty message or nothing staged. Never pushes. */
  gitCommit(sessionId: string, message: string): Promise<GitStatus>;
  /** The latest rate-limit reading of every account and window (the status bar). `usage-changed` brings the next ones. */
  usageList(): Promise<UsageSnapshot[]>;
  /** The session whose chat is on screen (`null`: none, or another view). A session open in the focused window gets no toast. */
  uiSetOpenSession(id: string | null): Promise<void>;
  /** Shows a test toast in the current language. Rejects with the reason when Windows refuses it. */
  notifyTest(): Promise<void>;
  /** Opens a folder in Explorer. Rejects with "Path does not exist" for a folder that is gone. */
  openFolder(path: string): Promise<void>;
}
