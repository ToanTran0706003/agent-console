// The only file that imports @tauri-apps/* (AGENTS.md). Tauri command *argument* keys are camelCase
// here; the payload field names inside them stay snake_case (ARCHITECTURE §9).
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import type { Account } from "../bindings/Account";
import type { AddProjectInput } from "../bindings/AddProjectInput";
import type { AppInfo } from "../bindings/AppInfo";
import type { CreateSessionInput } from "../bindings/CreateSessionInput";
import type { GitStatus } from "../bindings/GitStatus";
import type { Host } from "../bindings/Host";
import type { Project } from "../bindings/Project";
import type { ProjectPatch } from "../bindings/ProjectPatch";
import type { Provider } from "../bindings/Provider";
import type { PtyChunk } from "../bindings/PtyChunk";
import type { ScanResult } from "../bindings/ScanResult";
import type { Session } from "../bindings/Session";
import type { SessionPatch } from "../bindings/SessionPatch";
import type { Settings } from "../bindings/Settings";
import type { SettingsPatch } from "../bindings/SettingsPatch";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import type { UsageSnapshot } from "../bindings/UsageSnapshot";
import type { Api, EventName, EventPayload } from "./api";

export class TauriApi implements Api {
  appInfo(): Promise<AppInfo> {
    return invoke<AppInfo>("app_info");
  }

  settingsGet(): Promise<Settings> {
    return invoke<Settings>("settings_get");
  }

  settingsSet(patch: SettingsPatch): Promise<Settings> {
    return invoke<Settings>("settings_set", { patch });
  }

  pickFolder(): Promise<string | null> {
    return open({ directory: true });
  }

  windowMinimize(): Promise<void> {
    return getCurrentWindow().minimize();
  }

  windowToggleMaximize(): Promise<void> {
    return getCurrentWindow().toggleMaximize();
  }

  windowClose(): Promise<void> {
    return getCurrentWindow().close();
  }

  projectsList(): Promise<Project[]> {
    return invoke<Project[]>("projects_list");
  }

  projectScanFolder(path: string): Promise<ScanResult> {
    return invoke<ScanResult>("project_scan_folder", { path });
  }

  projectAdd(input: AddProjectInput): Promise<Project[]> {
    return invoke<Project[]>("project_add", { input });
  }

  projectClone(url: string, destDir: string): Promise<Project> {
    return invoke<Project>("project_clone", { url, destDir });
  }

  projectCreate(name: string, parentDir: string): Promise<Project> {
    return invoke<Project>("project_create", { name, parentDir });
  }

  projectUpdate(id: string, patch: ProjectPatch): Promise<Project> {
    return invoke<Project>("project_update", { id, patch });
  }

  projectRemove(id: string): Promise<void> {
    return invoke<void>("project_remove", { id });
  }

  hostsList(): Promise<Host[]> {
    return invoke<Host[]>("hosts_list");
  }

  hostsDetect(): Promise<Host[]> {
    return invoke<Host[]>("hosts_detect");
  }

  sessionsList(): Promise<Session[]> {
    return invoke<Session[]>("sessions_list");
  }

  sessionCreate(input: CreateSessionInput): Promise<Session> {
    return invoke<Session>("session_create", { input });
  }

  sessionUpdate(id: string, patch: SessionPatch): Promise<Session> {
    return invoke<Session>("session_update", { id, patch });
  }

  sessionDelete(id: string, deleteBranch: boolean): Promise<boolean> {
    return invoke<boolean>("session_delete", { id, deleteBranch });
  }

  sessionOpen(id: string): Promise<TranscriptItem[]> {
    return invoke<TranscriptItem[]>("session_open", { id });
  }

  sessionMarkRead(id: string): Promise<void> {
    return invoke<void>("session_mark_read", { id });
  }

  sessionMarkUnread(id: string): Promise<void> {
    return invoke<void>("session_mark_unread", { id });
  }

  sessionFocus(id: string | null): Promise<void> {
    return invoke<void>("session_focus", { id });
  }

  sessionSleep(id: string): Promise<Session> {
    return invoke<Session>("session_sleep", { id });
  }

  sessionWake(id: string): Promise<Session> {
    return invoke<Session>("session_wake", { id });
  }

  repoBranches(repoId: string): Promise<string[]> {
    return invoke<string[]>("repo_branches", { repoId });
  }

  openInEditor(path: string): Promise<void> {
    return invoke<void>("open_in_editor", { path });
  }

  ptyOpen(sessionId: string, cols: number, rows: number, onData: (data: string) => void): Promise<void> {
    const channel = new Channel<PtyChunk>();
    channel.onmessage = chunk => onData(chunk.data);
    return invoke<void>("pty_open", { sessionId, cols, rows, onData: channel });
  }

  ptyWrite(sessionId: string, data: string): Promise<void> {
    return invoke<void>("pty_write", { sessionId, data });
  }

  ptyResize(sessionId: string, cols: number, rows: number): Promise<void> {
    return invoke<void>("pty_resize", { sessionId, cols, rows });
  }

  accountsList(): Promise<Account[]> {
    return invoke<Account[]>("accounts_list");
  }

  accountAdd(provider: Provider, label: string, configDir: string | null): Promise<Account[]> {
    return invoke<Account[]>("account_add", { provider, label, configDir });
  }

  accountRemove(id: string): Promise<Account[]> {
    return invoke<Account[]>("account_remove", { id });
  }

  accountSetDefault(id: string): Promise<Account[]> {
    return invoke<Account[]>("account_set_default", { id });
  }

  on<E extends EventName>(event: E, handler: (payload: EventPayload[E]) => void): () => void {
    let cancelled = false;
    const pending = listen<EventPayload[E]>(event, e => {
      if (!cancelled) handler(e.payload);
    });
    // `listen` is async but callers need a synchronous unsubscribe: flag now, unlisten once ready.
    return () => {
      cancelled = true;
      void pending.then(unlisten => unlisten());
    };
  }

  // ---- M6 / M7 (changes, status bar, notifications, details) ----
  gitStatus(sessionId: string): Promise<GitStatus> {
    return invoke<GitStatus>("git_status", { sessionId });
  }

  gitDiff(sessionId: string, path: string, staged: boolean): Promise<string> {
    return invoke<string>("git_diff", { sessionId, path, staged });
  }

  gitStage(sessionId: string, paths: string[]): Promise<GitStatus> {
    return invoke<GitStatus>("git_stage", { sessionId, paths });
  }

  gitUnstage(sessionId: string, paths: string[]): Promise<GitStatus> {
    return invoke<GitStatus>("git_unstage", { sessionId, paths });
  }

  gitDiscard(sessionId: string, paths: string[]): Promise<GitStatus> {
    return invoke<GitStatus>("git_discard", { sessionId, paths });
  }

  gitCommit(sessionId: string, message: string): Promise<GitStatus> {
    return invoke<GitStatus>("git_commit", { sessionId, message });
  }

  usageList(): Promise<UsageSnapshot[]> {
    return invoke<UsageSnapshot[]>("usage_list");
  }

  uiSetOpenSession(id: string | null): Promise<void> {
    return invoke<void>("ui_set_open_session", { sessionId: id });
  }

  notifyTest(): Promise<void> {
    return invoke<void>("notify_test");
  }

  openFolder(path: string): Promise<void> {
    return invoke<void>("open_folder", { path });
  }
}
