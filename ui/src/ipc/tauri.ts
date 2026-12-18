import type { SshDraft } from "../bindings/SshDraft";
import type { SshAction } from "../bindings/SshAction";
import type { SshCheck } from "../bindings/SshCheck";
import type { SshProblem } from "../bindings/SshProblem";
import type { DeliveryRow } from "../bindings/DeliveryRow";
import type { DeliveryItem } from "../bindings/DeliveryItem";
import type { ComposerDraft } from "../bindings/ComposerDraft";
import type { DraftKind } from "../bindings/DraftKind";
import type { WindowEvent } from "../bindings/WindowEvent";
import type { ChatImage } from "../bindings/ChatImage";
import type { StorageInfo } from "../bindings/StorageInfo";
import type { CompactResult } from "../bindings/CompactResult";
import type { KeybindingsReload } from "../bindings/KeybindingsReload";
import type { TeamView } from "../bindings/TeamView";
import type { SpawnRequest } from "../bindings/SpawnRequest";
// The only file that imports @tauri-apps/* (AGENTS.md). Tauri command *argument* keys are camelCase
// here; the payload field names inside them stay snake_case (ARCHITECTURE §9).
import { Channel, convertFileSrc, invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { t } from "../i18n";
import type { HostSignIn } from "../bindings/HostSignIn";
import type { ScannedSignIn } from "../bindings/ScannedSignIn";
import type { SshConfigHost } from "../bindings/SshConfigHost";
import type { Account } from "../bindings/Account";
import type { AvailableShells } from "../bindings/AvailableShells";
import type { FontInfo } from "../bindings/FontInfo";
import type { OrcaImportStatus } from "../bindings/OrcaImportStatus";
import type { AddProjectInput } from "../bindings/AddProjectInput";
import type { AddRemoteProjectInput } from "../bindings/AddRemoteProjectInput";
import type { AttachRepoInput } from "../bindings/AttachRepoInput";
import type { AppInfo } from "../bindings/AppInfo";
import type { RunningWork } from "../bindings/RunningWork";
import type { BranchPlan } from "../bindings/BranchPlan";
import type { DeletePreview } from "../bindings/DeletePreview";
import type { BranchMergeProof } from "../bindings/BranchMergeProof";
import type { SessionDeleteResult } from "../bindings/SessionDeleteResult";
import type { LocalOnlyFiles } from "../bindings/LocalOnlyFiles";
import type { CreateSessionInput } from "../bindings/CreateSessionInput";
import type { GitStatus } from "../bindings/GitStatus";
import type { CommitReview } from "../bindings/CommitReview";
import type { CommitResult } from "../bindings/CommitResult";
import type { Host } from "../bindings/Host";
import type { HostPatch } from "../bindings/HostPatch";
import type { HostSnapshot } from "../bindings/HostSnapshot";
import type { Sample } from "../bindings/Sample";
import type { SessionUsage } from "../bindings/SessionUsage";
import type { HostInfo } from "../bindings/HostInfo";
import type { ListeningPort } from "../bindings/ListeningPort";
import type { PermissionDecision } from "../bindings/PermissionDecision";
import type { Preflight } from "../bindings/Preflight";
import type { Project } from "../bindings/Project";
import type { ProjectRemovalPreview } from "../bindings/ProjectRemovalPreview";
import type { ProjectRemovalResult } from "../bindings/ProjectRemovalResult";
import type { ProjectPatch } from "../bindings/ProjectPatch";
import type { Provider } from "../bindings/Provider";
import type { PtyChunk } from "../bindings/PtyChunk";
import type { PtyAttach } from "../bindings/PtyAttach";
import type { PtyInfo } from "../bindings/PtyInfo";
import type { HostViewAttach } from "../bindings/HostViewAttach";
import type { HostViewEvent } from "../bindings/HostViewEvent";
import type { QueuedMessage } from "../bindings/QueuedMessage";
import type { ScanResult } from "../bindings/ScanResult";
import type { SendOutcome } from "../bindings/SendOutcome";
import type { Session } from "../bindings/Session";
import type { SessionPatch } from "../bindings/SessionPatch";
import type { SessionPeek } from "../bindings/SessionPeek";
import type { TabsState } from "../bindings/TabsState";
import type { TabTarget } from "../bindings/TabTarget";
import type { WorkspaceTabs } from "../bindings/WorkspaceTabs";
import type { Settings } from "../bindings/Settings";
import type { SettingsPatch } from "../bindings/SettingsPatch";
import type { TranscriptPage } from "../bindings/TranscriptPage";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import type { UsageSnapshot } from "../bindings/UsageSnapshot";
import type { UsageStats } from "../bindings/UsageStats";
import type { SessionSearchStatus } from "../bindings/SessionSearchStatus";
import type { UsageRange } from "../bindings/UsageRange";
import type { Hit } from "../bindings/Hit";
import type { DraftResult } from "../bindings/DraftResult";
import type { PriorAttempts } from "../bindings/PriorAttempts";
import type { LedgerBadge } from "../bindings/LedgerBadge";
import type { LedgerDraft } from "../bindings/LedgerDraft";
import type { HealthReport } from "../bindings/HealthReport";
import type { AgentCommand } from "../bindings/AgentCommand";
import type { AgentModel } from "../bindings/AgentModel";
import type { AgentKind } from "../bindings/AgentKind";
import type { FileEntry } from "../bindings/FileEntry";
import type { FileMatches } from "../bindings/FileMatches";
import type { FileRead } from "../bindings/FileRead";
import type { AuthStatus } from "../bindings/AuthStatus";
import type { CleanupPreview } from "../bindings/CleanupPreview";
import type { CleanupRun } from "../bindings/CleanupRun";
import type { DbConnection } from "../bindings/DbConnection";
import type { DbConnectionInput } from "../bindings/DbConnectionInput";
import type { DbSaveOutcome } from "../bindings/DbSaveOutcome";
import type { DbConnectionState } from "../bindings/DbConnectionState";
import type { DbObject } from "../bindings/DbObject";
import type { DbObjectKind } from "../bindings/DbObjectKind";
import type { DbSchema } from "../bindings/DbSchema";
import type { DbCatalog } from "../bindings/DbCatalog";
import type { DbServerInfo } from "../bindings/DbServerInfo";
import type { DbTableInfo } from "../bindings/DbTableInfo";
import type { DbExplain } from "../bindings/DbExplain";
import type { DbExportDone } from "../bindings/DbExportDone";
import type { DbExportFormat } from "../bindings/DbExportFormat";
import type { DbHistoryEntry } from "../bindings/DbHistoryEntry";
import type { DbPage } from "../bindings/DbPage";
import type { DbRun } from "../bindings/DbRun";
import type { DbStatement } from "../bindings/DbStatement";
import type { HandoffLabels } from "../bindings/HandoffLabels";
import type { HandoffPreview } from "../bindings/HandoffPreview";
import type { SwitchAgentInput } from "../bindings/SwitchAgentInput";
import type { SwitchResult } from "../bindings/SwitchResult";
import type { SwitchTarget } from "../bindings/SwitchTarget";
import type { Api, EventName, EventPayload, SavePathFilter } from "./api";

export const DIRECT_EVENTS = ["window-resync", "ui-ping", "window-visible", "pty-lost", "app://quit-requested", "app://draft-flush-requested", "open-session"] as const;

export class TauriApi implements Api {
  // M13-T16: kept apart from the SSH-key commands.
  sessionSetLimits(id: string, limits: import("../bindings/SessionLimits").SessionLimits): Promise<Session> {
    return invoke("session_set_limits", { id, limits });
  }
  teamSetLimits(leadId: string, limits: import("../bindings/SessionLimits").SessionLimits): Promise<Session> {
    return invoke("team_set_limits", { leadId, limits });
  }
  watchdogReport(hostId: string): Promise<import("../bindings/WatchdogReport").WatchdogReport> {
    return invoke("watchdog_report", { hostId });
  }

  watchdogAct(hostId: string, target: import("../bindings/WatchTarget").WatchTarget, action: import("../bindings/WatchAction").WatchAction): Promise<import("../bindings/ActReport").ActReport> {
    return invoke("watchdog_act", { hostId, target, action });
  }
  wslDistros(): Promise<import("../bindings/Distro").Distro[]> { return invoke("wsl_distros"); }
  wslExport(name: string, folder: string | null): Promise<import("../bindings/OpJob").OpJob> { return invoke("wsl_export", { name, folder }); }
  wslImport(name: string, tarPath: string, folder: string | null): Promise<import("../bindings/OpJob").OpJob> { return invoke("wsl_import", { name, tarPath, folder }); }
  wslClone(source: string, name: string): Promise<import("../bindings/OpJob").OpJob> { return invoke("wsl_clone", { source, name }); }
  wslStart(name: string): Promise<void> { return invoke("wsl_start", { name }); }
  wslStop(name: string, confirmedSessions: number, backupId: string | null): Promise<void> { return invoke("wsl_stop", { name, confirmedSessions, backupId }); }
  provisionCheck(hostId: string): Promise<import("../bindings/ProvisionReport").ProvisionReport> { return invoke("provision_check", { hostId }); }
  provisionTerminal(hostId: string, items: import("../bindings/ProvisionKey").ProvisionKey[], cols: number, rows: number, onData: (data: string) => void): Promise<string> {
    const channel = new Channel<PtyChunk>();
    channel.onmessage = chunk => onData(chunk.data);
    return invoke("provision_terminal", { hostId, items, cols, rows, onData: channel });
  }
  opsJobs(): Promise<import("../bindings/OpJob").OpJob[]> { return invoke("ops_jobs"); }
  opsJobCancel(id: string): Promise<void> { return invoke("ops_job_cancel", { id }); }
  diskScan(hostId: string): Promise<import("../bindings/OpJob").OpJob> { return invoke("disk_scan", { hostId }); }
  diskReport(hostId: string): Promise<import("../bindings/DiskReport").DiskReport | null> { return invoke("disk_report", { hostId }); }
  diskCleanup(hostId: string, items: import("../bindings/CleanupItem").CleanupItem[], confirmedKb: number, backupId: string | null): Promise<import("../bindings/CleanupReport").CleanupReport> { return invoke("disk_cleanup", { hostId, items, confirmedKb, backupId }); }
  devServers(hostId: string): Promise<import("../bindings/DevServer").DevServer[]> { return invoke("dev_servers", { hostId }); }
  placementSuggest(agent: import("../bindings/AgentKind").AgentKind, repoId: string): Promise<import("../bindings/HostChoice").HostChoice[]> { return invoke("placement_suggest", { agent, repoId }); }
  backupNeed(hostId: string, action: import("../bindings/OpKind").OpKind): Promise<import("../bindings/BackupNeed").BackupNeed> { return invoke("backup_need", { hostId, action }); }
  backupCreate(hostId: string, reason: import("../bindings/BackupReason").BackupReason): Promise<import("../bindings/OpJob").OpJob> { return invoke("backup_create", { hostId, reason }); }
  backupList(): Promise<import("../bindings/Backup").Backup[]> { return invoke("backup_list"); }
  backupDelete(id: string): Promise<void> { return invoke("backup_delete", { id }); }
  rebootCheck(hostId: string): Promise<import("../bindings/RebootCheck").RebootCheck> {
    return invoke("reboot_check", { hostId });
  }
  rebootStart(hostId: string, typedName: string, mode: import("../bindings/WaitMode").WaitMode): Promise<import("../bindings/Maintenance").Maintenance> {
    return invoke("reboot_start", { hostId, typedName, mode });
  }
  rebootCancel(hostId: string): Promise<void> { return invoke("reboot_cancel", { hostId }); }
  rebootStatus(hostId: string): Promise<import("../bindings/Maintenance").Maintenance | null> {
    return invoke("reboot_status", { hostId });
  }
  lostList(includeDismissed = false): Promise<import("../bindings/LostEntry").LostEntry[]> {
    return invoke("lost_list", { includeDismissed });
  }
  lostRestore(sessionIds: string[], freshAgent: boolean): Promise<import("../bindings/RestoreResult").RestoreResult[]> {
    return invoke("lost_restore", { sessionIds, freshAgent });
  }
  lostDismiss(sessionIds: string[]): Promise<void> {
    return invoke("lost_dismiss", { sessionIds });
  }
  teamView(leadId: string): Promise<TeamView> {
    return invoke<TeamView>("team_view", { leadId });
  }

  teamBudgetSet(leadId: string, budget: number | null): Promise<TeamView> {
    return invoke<TeamView>("team_budget_set", { leadId, budget });
  }

  teamRestore(leadId: string): Promise<import("../bindings/TeamRestoreReport").TeamRestoreReport> {
    return invoke("team_restore", { leadId });
  }

  teamPendingCount(leadId: string): Promise<import("../bindings/PendingCount").PendingCount> {
    return invoke("team_pending_count", { leadId });
  }

  teamPendingDiscard(leadId: string, expected: import("../bindings/PendingCount").PendingCount): Promise<void> {
    return invoke("team_pending_discard", { leadId, expected });
  }

  teamRequests(): Promise<SpawnRequest[]> {
    return invoke<SpawnRequest[]>("team_requests");
  }

  teamSpawnAnswer(requestId: string, allow: boolean): Promise<void> {
    return invoke<void>("team_spawn_answer", { requestId, allow });
  }

  teamStopAll(leadId: string): Promise<number> {
    return invoke<number>("team_stop_all", { leadId });
  }

  teamWorkerRetry(workerId: string, agent: AgentKind | null): Promise<Session> {
    return invoke<Session>("team_worker_retry", { workerId, agent });
  }

  setZoom(factor: number): Promise<void> {
    return getCurrentWebview().setZoom(factor);
  }

  appInfo(): Promise<AppInfo> {
    return invoke<AppInfo>("app_info");
  }

  uiPong(seq: number): Promise<void> {
    return invoke("ui_pong", { seq });
  }

  appRestart(): Promise<void> {
    return invoke("app_restart");
  }

  appQuit(force: boolean): Promise<void> {
    return invoke("app_quit", { force });
  }

  appQuitPending(): Promise<RunningWork | null> {
    return invoke("app_quit_pending");
  }

  appQuitCancel(): Promise<void> {
    return invoke("app_quit_cancel");
  }

  settingsGet(): Promise<Settings> {
    return invoke<Settings>("settings_get");
  }

  keybindingsPath(): Promise<string> {
    return invoke<string>("keybindings_path");
  }

  keybindingsReload(): Promise<KeybindingsReload> {
    return invoke<KeybindingsReload>("keybindings_reload");
  }

  // S-BG-1 S-BG-2 S-BG-3
  pickImage(): Promise<string | null> {
    return open({ multiple: false, directory: false, filters: [{ name: t("settings.bg.imageFilter"), extensions: ["png", "jpg", "jpeg", "webp", "avif", "gif", "apng"] }] });
  }

  backgroundImport(path: string): Promise<Settings> {
    return invoke<Settings>("background_import", { path });
  }

  backgroundClear(): Promise<Settings> {
    return invoke<Settings>("background_clear");
  }

  backgroundUrl(file: string): string {
    return convertFileSrc(file, "acbg");
  }

  settingsSet(patch: SettingsPatch): Promise<Settings> {
    return invoke<Settings>("settings_set", { patch });
  }

  cleanupPreview(): Promise<CleanupPreview> {
    return invoke<CleanupPreview>("cleanup_preview");
  }

  cleanupRun(ids: string[]): Promise<CleanupRun> {
    return invoke<CleanupRun>("cleanup_run", { ids });
  }

  cleanupConfirmRules(): Promise<void> {
    return invoke<void>("cleanup_confirm_rules");
  }

  branchPrefixCheck(prefix: string): Promise<string | null> {
    return invoke<string | null>("branch_prefix_check", { prefix });
  }

  branchNamePreview(projectId: string | null): Promise<string> {
    return invoke<string>("branch_name_preview", { projectId });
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
  projectAddRemote(input: AddRemoteProjectInput): Promise<Project> {
    return invoke<Project>("project_add_remote", { input });
  }
  projectAttachRepo(input: AttachRepoInput): Promise<Project> {
    return invoke<Project>("project_attach_repo", { input });
  }
  projectDetachRepo(projectId: string, repoId: string): Promise<Project> {
    return invoke<Project>("project_detach_repo", { projectId, repoId });
  }
  projectSetLocalRepoPath(projectId: string, repoId: string, path: string | null): Promise<Project> {
    return invoke<Project>("project_set_local_repo_path", { projectId, repoId, path });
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

  projectRemovePreview(id: string): Promise<ProjectRemovalPreview> {
    return invoke<ProjectRemovalPreview>("project_remove_preview", { id });
  }
  projectRemove(id: string, token: string): Promise<ProjectRemovalResult> {
    return invoke<ProjectRemovalResult>("project_remove", { id, token });
  }

  hostsList(): Promise<Host[]> {
    return invoke<Host[]>("hosts_list");
  }

  monitorSnapshot(): Promise<HostSnapshot[]> {
    return invoke<HostSnapshot[]>("monitor_snapshot");
  }

  monitorHistory(hostId: string): Promise<Sample[]> {
    return invoke<Sample[]>("monitor_history", { hostId });
  }

  monitorSessions(): Promise<SessionUsage[]> {
    return invoke<SessionUsage[]>("monitor_sessions");
  }

  hostInfo(hostId: string): Promise<HostInfo> {
    return invoke<HostInfo>("host_info", { hostId });
  }

  monitorWatch(hostId: string): Promise<void> {
    return invoke<void>("monitor_watch", { hostId });
  }

  sshCheckStart(draft: SshDraft): Promise<SshCheck> {
    return invoke("ssh_check_start", { draft });
  }
  sshCheckStep(id: string, action: SshAction, remember: boolean): Promise<SshCheck> {
    return invoke("ssh_check_step", { id, action, remember });
  }
  sshCheckCancel(id: string): Promise<void> {
    return invoke("ssh_check_cancel", { id });
  }
  sshHostLoadKey(hostId: string, remember: boolean): Promise<SshProblem | null> {
    return invoke("ssh_host_load_key", { hostId, remember });
  }

  hostsDetect(): Promise<Host[]> {
    return invoke<Host[]>("hosts_detect");
  }

  hostsAddSsh(alias: string): Promise<Host> {
    return invoke<Host>("hosts_add_ssh", { alias });
  }

  hostsAddDocker(container: string): Promise<Host> {
    return invoke<Host>("hosts_add_docker", { container });
  }

  hostUpdate(id: string, patch: HostPatch): Promise<Host> {
    return invoke<Host>("host_update", { id, patch });
  }

  hostRemove(id: string): Promise<void> {
    return invoke<void>("host_remove", { id });
  }

  hostRepoPath(id: string, repoId: string): Promise<string | null> {
    return invoke<string | null>("host_repo_path", { id, repoId });
  }

  hostSetRepoPath(id: string, repoId: string, path: string | null): Promise<void> {
    return invoke<void>("host_set_repo_path", { id, repoId, path });
  }

  hostPreflight(id: string): Promise<Preflight> {
    return invoke<Preflight>("host_preflight", { id });
  }

  hostPorts(id: string): Promise<ListeningPort[]> {
    return invoke<ListeningPort[]>("host_ports", { id });
  }

  portForward(id: string, port: number): Promise<number> {
    return invoke<number>("port_forward", { id, port });
  }

  portForwardStop(id: string, port: number): Promise<void> {
    return invoke<void>("port_forward_stop", { id, port });
  }

  hostOpenVscode(id: string, path: string): Promise<void> {
    return invoke<void>("host_open_vscode", { id, path });
  }

  sshAliases(): Promise<string[]> {
    return invoke<string[]>("ssh_aliases");
  }

  sshKeyCreate(name: string, alias: string, hostName: string, user: string): Promise<import("../bindings/SshKey").SshKey> {
    return invoke("ssh_key_create", { name, alias, hostName, user });
  }
  sshKeyList(): Promise<import("../bindings/SshKey").SshKey[]> {
    return invoke("ssh_key_list");
  }
  sshKeyDelete(name: string): Promise<void> {
    return invoke("ssh_key_delete", { name });
  }
  sshKeyInstallTerminal(target: string, name: string, cols: number, rows: number, onData: (data: string) => void): Promise<string> {
    const channel = new Channel<PtyChunk>();
    channel.onmessage = chunk => onData(chunk.data);
    return invoke("ssh_key_install_terminal", { target, name, cols, rows, onData: channel });
  }

  sessionsList(): Promise<Session[]> {
    return invoke<Session[]>("sessions_list");
  }

  sessionCreate(input: CreateSessionInput): Promise<Session> {
    return invoke<Session>("session_create", { input: { ...input, run_setup: input.run_setup ?? null } });
  }

  sessionUpdate(id: string, patch: SessionPatch): Promise<Session> {
    return invoke<Session>("session_update", { id, patch });
  }

  async sessionDelete(id: string, deleteBranch: boolean, localFiles?: LocalOnlyFiles): Promise<boolean> {
    return (await this.sessionDeleteReviewed(id, deleteBranch, localFiles)).branch_deleted;
  }

  sessionDeleteReviewed(id: string, deleteBranch: boolean, localFiles?: LocalOnlyFiles, expectedProof?: BranchMergeProof): Promise<SessionDeleteResult> {
    return invoke<SessionDeleteResult>("session_delete", { id, deleteBranch, localFiles: localFiles ?? null, expectedProof: expectedProof ?? null });
  }

  sessionDeletePreview(id: string): Promise<DeletePreview> {
    return invoke<DeletePreview>("session_delete_preview", { id });
  }

  deletionWaiveArchive(jobId: string, attempt: number): Promise<SessionDeleteResult> {
    return invoke<SessionDeleteResult>("deletion_waive_archive", { jobId, attempt });
  }

  sessionOpen(id: string, limit?: number): Promise<TranscriptPage> {
    return invoke<TranscriptPage>("session_open", { id, limit });
  }

  sessionTranscriptPage(id: string, beforeSeq: number | null, limit?: number): Promise<TranscriptPage> {
    return invoke<TranscriptPage>("session_transcript_page", { id, beforeSeq, limit });
  }

  sessionTaskTranscript(id: string): Promise<TranscriptItem[]> {
    return invoke<TranscriptItem[]>("session_task_transcript", { id });
  }

  sessionTranscriptItem(id: string, seq: number): Promise<TranscriptItem> {
    return invoke<TranscriptItem>("session_transcript_item", { id, seq });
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

  tabsGet(): Promise<TabsState> {
    return invoke<TabsState>("tabs_get");
  }

  tabsOpen(target: TabTarget): Promise<WorkspaceTabs> {
    return invoke<WorkspaceTabs>("tabs_open", { target });
  }

  tabsActivate(id: string | null): Promise<WorkspaceTabs | null> {
    return invoke<WorkspaceTabs | null>("tabs_activate", { id });
  }

  tabsClose(ids: string[]): Promise<void> {
    return invoke<void>("tabs_close", { ids });
  }

  tabsPin(id: string, pinned: boolean): Promise<WorkspaceTabs> {
    return invoke<WorkspaceTabs>("tabs_pin", { id, pinned });
  }

  tabsMove(id: string, to: number): Promise<WorkspaceTabs> {
    return invoke<WorkspaceTabs>("tabs_move", { id, to });
  }

  sessionSleep(id: string): Promise<Session> {
    return invoke<Session>("session_sleep", { id });
  }

  sessionWake(id: string): Promise<Session> {
    return invoke<Session>("session_wake", { id });
  }

  sessionReconnect(id: string): Promise<void> {
    return invoke<void>("session_reconnect", { id });
  }

  sessionReconnectStop(id: string): Promise<void> {
    return invoke<void>("session_reconnect_stop", { id });
  }

  monitorReopen(hostId: string): Promise<void> {
    return invoke<void>("monitor_reopen", { hostId });
  }

  sessionScroll(id: string, op: import("../bindings/ScrollOp").ScrollOp, lines: number): Promise<import("../bindings/ScrollState").ScrollState> {
    return invoke("session_scroll", { id, op, lines });
  }

  sessionClearHistory(id: string): Promise<void> {
    return invoke("session_clear_history", { id });
  }

  hostQuickTerminal(id: string, cols: number, rows: number, onData: (data: string) => void): Promise<string> {
    const channel = new Channel<PtyChunk>();
    channel.onmessage = chunk => onData(chunk.data);
    return invoke<string>("host_quick_terminal", { id, cols, rows, onData: channel });
  }

  repoBranches(repoId: string, hostId?: string): Promise<string[]> {
    return invoke<string[]>("repo_branches", { repoId, hostId });
  }

  sessionBranchPlan(input: CreateSessionInput): Promise<BranchPlan | null> {
    return invoke<BranchPlan | null>("session_branch_plan", { input });
  }

  openIn(id: string, path: string): Promise<void> {
    return invoke<void>("open_in", { id, path });
  }

  openInEditor(path: string): Promise<void> {
    return invoke<void>("open_in_editor", { path });
  }

  openInEditorAt(hostId: string, path: string, line: number, column?: number): Promise<void> {
    return invoke<void>("open_in_editor_at", { hostId, path, line, column });
  }

  openUrl(url: string): Promise<void> {
    return invoke<void>("open_url", { url });
  }

  fontsInstalled(): Promise<FontInfo[]> { return invoke<FontInfo[]>("fonts_installed"); }

  terminalAvailableShells(): Promise<AvailableShells> {
    return invoke<AvailableShells>("terminal_available_shells");
  }

  ptyOpen(sessionId: string, cols: number, rows: number, onData: (data: string) => void, restart = false): Promise<PtyAttach> {
    const channel = new Channel<PtyChunk>();
    channel.onmessage = chunk => onData(chunk.data);
    return invoke<PtyAttach>("pty_open", { sessionId, cols, rows, onData: channel, restart });
  }

  hostViewOpen(key: string, fromSeq: string, cols: number, rows: number, onData: (event: HostViewEvent) => void): Promise<HostViewAttach> {
    const channel = new Channel<HostViewEvent>();
    channel.onmessage = onData;
    return invoke<HostViewAttach>("host_view_open", { key, fromSeq, cols, rows, onData: channel });
  }

  hostViewAck(key: string, subscription: string, seq: string): Promise<void> {
    return invoke<void>("host_view_ack", { key, subscription, seq });
  }

  hostViewDetach(key: string, subscription: string): Promise<void> {
    return invoke<void>("host_view_detach", { key, subscription });
  }

  ptyDetach(sessionId: string, subscription: number): Promise<void> {
    return invoke<void>("pty_detach", { sessionId, subscription });
  }

  ptyAck(sessionId: string, subscription: number, units: number): Promise<void> {
    return invoke<void>("pty_ack", { sessionId, subscription, units });
  }

  deliveryList(sessionId: string): Promise<DeliveryRow[]> {
    return invoke<DeliveryRow[]>("delivery_list", { sessionId });
  }
  deliveryRetry(id: string): Promise<DeliveryItem> {
    return invoke<DeliveryItem>("delivery_retry", { id });
  }
  deliveryDiscard(id: string): Promise<void> {
    return invoke<void>("delivery_discard", { id });
  }
  draftGet(kind: DraftKind, sessionId: string): Promise<ComposerDraft | null> {
    return invoke("draft_get", { kind, sessionId });
  }
  draftPut(draft: ComposerDraft): Promise<ComposerDraft> {
    return invoke("draft_put", { draft });
  }
  draftRemove(kind: DraftKind, sessionId: string, revision: number): Promise<void> {
    return invoke("draft_remove", { kind, sessionId, revision });
  }
  draftAttachmentsMissing(kind: DraftKind, sessionId: string): Promise<string[]> {
    return invoke("draft_attachments_missing", { kind, sessionId });
  }
  draftFlushComplete(): Promise<void> {
    return emit("app://draft-flush-complete");
  }

  terminalSendText(id: string, text: string): Promise<void> {
    return invoke<void>("terminal_send_text", { id, text });
  }

  ptyWrite(sessionId: string, data: string): Promise<void> {
    return invoke<void>("pty_write", { sessionId, data });
  }

  ptyResize(sessionId: string, cols: number, rows: number): Promise<void> {
    return invoke<void>("pty_resize", { sessionId, cols, rows });
  }

  ptyList(): Promise<PtyInfo[]> {
    return invoke<PtyInfo[]>("pty_list");
  }

  ptyKill(id: string): Promise<void> {
    return invoke<void>("pty_kill", { id });
  }

  ptyKillAll(): Promise<number> {
    return invoke<number>("pty_kill_all");
  }
  hostStopAllLocal(keys: string[]): Promise<number> {
    return invoke<number>("host_stop_all_local", { keys });
  }
  hostSetTrayCountText(text: string): Promise<void> {
    return invoke<void>("host_set_tray_count_text", { text });
  }

  termOpen(tabId: string, cols: number, rows: number, onData: (data: string) => void): Promise<PtyAttach> {
    const channel = new Channel<PtyChunk>();
    channel.onmessage = chunk => onData(chunk.data);
    return invoke<PtyAttach>("term_open", { tabId, cols, rows, onData: channel });
  }

  termWrite(tabId: string, data: string): Promise<void> {
    return invoke<void>("term_write", { tabId, data });
  }

  termResize(tabId: string, cols: number, rows: number): Promise<void> {
    return invoke<void>("term_resize", { tabId, cols, rows });
  }

  termAck(tabId: string, subscription: number, units: number): Promise<void> {
    return invoke<void>("term_ack", { tabId, subscription, units });
  }

  termDetach(tabId: string, subscription: number): Promise<void> {
    return invoke<void>("term_detach", { tabId, subscription });
  }

  termRunningWork(tabId: string): Promise<boolean> {
    return invoke<boolean>("term_running_work", { tabId });
  }

  appCommandCheck(command: string): Promise<boolean> {
    return invoke<boolean>("app_command_check", { command });
  }

  accountsScan(onRow: (row: ScannedSignIn) => void): Promise<ScannedSignIn[]> {
    const channel = new Channel<ScannedSignIn>();
    channel.onmessage = onRow;
    return invoke("accounts_scan", { onRow: channel });
  }

  accountUseScanned(provider: Provider, externalId: string): Promise<Account[]> {
    return invoke("account_use_scanned", { provider, externalId });
  }

  hostSignIns(hostId: string): Promise<HostSignIn[]> {
    return invoke("host_sign_ins", { hostId });
  }

  sshConfigHosts(): Promise<SshConfigHost[]> {
    return invoke("ssh_config_hosts");
  }

  accountsList(): Promise<Account[]> {
    return invoke<Account[]>("accounts_list");
  }

  syncOrcaAccounts(): Promise<OrcaImportStatus> {
    return invoke<OrcaImportStatus>("sync_orca_accounts");
  }

  accountRemove(id: string): Promise<Account[]> {
    return invoke<Account[]>("account_remove", { id });
  }

  accountSelect(provider: Provider, id: string | null): Promise<Account[]> {
    return invoke<Account[]>("account_select", { provider, id });
  }

  accountsEnvWarning(): Promise<string[]> {
    return invoke<string[]>("accounts_env_warning");
  }

  accountSwitchConfirm(askId: string, approve: boolean): Promise<import("../bindings/SwitchAsk").SwitchAsk | null> {
    return invoke("account_switch_confirm", { askId, approve });
  }

  accountSwitchAnswer(askId: string, restart: string[], alwaysRestart: boolean): Promise<void> {
    return invoke<void>("account_switch_answer", { askId, restart, alwaysRestart });
  }

  sessionRestartOnChoice(sessionId: string): Promise<Session> {
    return invoke<Session>("session_restart_on_choice", { sessionId });
  }

  accountLogin(provider: Provider, accountId: string | null, requestId: string, onUrl: (url: string) => void): Promise<Account[]> {
    const channel = new Channel<{ data: string }>();
    channel.onmessage = chunk => onUrl(chunk.data);
    return invoke<Account[]>("account_login", { provider, accountId, requestId, onUrl: channel });
  }

  accountLoginCode(requestId: string, code: string): Promise<void> {
    return invoke<void>("account_login_code", { requestId, code });
  }

  accountLoginCancel(requestId: string): Promise<void> {
    return invoke<void>("account_login_cancel", { requestId });
  }

  openLoginUrl(url: string): Promise<void> {
    return invoke<void>("open_login_url", { url });
  }

  openDocsUrl(url: string): Promise<void> {
    return invoke<void>("open_docs_url", { url });
  }

  accountAddIsolated(provider: Provider, label: string): Promise<Account[]> {
    return invoke<Account[]>("account_add_isolated", { provider, label });
  }

  authStatus(provider: Provider, configDir: string | null): Promise<AuthStatus> {
    return invoke<AuthStatus>("auth_status", { provider, configDir });
  }

  private batchHandlers = new Map<string, Set<(payload: unknown) => void>>();
  private batchListener?: { active: boolean; pending: Promise<() => void> };

  on<E extends EventName>(event: E, handler: (payload: EventPayload[E]) => void): () => void {
    let cancelled = false;
    if (DIRECT_EVENTS.some(direct => direct === event)) {
      const pending = listen<EventPayload[E]>(event, e => {
        if (!cancelled) handler(e.payload);
      });
      return () => {
        if (cancelled) return;
        cancelled = true;
        void pending.then(unlisten => unlisten());
      };
    }
    const receive = (payload: unknown) => {
      if (!cancelled) handler(payload as EventPayload[E]);
    };
    let handlers = this.batchHandlers.get(event);
    if (!handlers) this.batchHandlers.set(event, handlers = new Set());
    handlers.add(receive);
    if (!this.batchListener) {
      const listener = { active: true, pending: Promise.resolve(() => {}) };
      this.batchListener = listener;
      // One shared listener carries every batched event, so a rejected listen is reported and retried (twice at most);
      // after the last failure the next on() registers afresh. Events sent before a retry succeeds are lost.
      const register = (attempt: number): void => {
        listener.pending = listen<WindowEvent[]>("window-events", message => {
          if (!listener.active) return;
          for (const entry of message.payload) {
            for (const subscriber of [...(this.batchHandlers.get(entry.name) ?? [])]) {
              try { subscriber(entry.payload); }
              catch (error) { window.reportError(error); }
            }
          }
        }).catch((error: unknown) => {
          window.reportError(error);
          if (this.batchListener === listener && listener.active) {
            if (attempt < 3) {
              setTimeout(() => {
                if (this.batchListener === listener && listener.active) register(attempt + 1);
              }, [250, 1000][attempt - 1]);
            } else {
              this.batchListener = undefined;
            }
          }
          return () => {};
        });
      };
      register(1);
    }
    return () => {
      if (cancelled) return;
      cancelled = true;
      handlers.delete(receive);
      if (!handlers.size) this.batchHandlers.delete(event);
      if (!this.batchHandlers.size && this.batchListener) {
        const listener = this.batchListener;
        this.batchListener = undefined;
        listener.active = false;
        void listener.pending.then(unlisten => unlisten());
      }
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

  gitCommit(sessionId: string, message: string, review: CommitReview): Promise<CommitResult> {
    return invoke<CommitResult>("git_commit", { sessionId, message, review });
  }
  gitCommitUndo(sessionId: string, commit: string, review: CommitReview): Promise<void> {
    return invoke<void>("git_commit_undo", { sessionId, commit, review });
  }

  commitMessageSuggest(sessionId: string): Promise<string> {
    return invoke<string>("commit_message_suggest", { sessionId });
  }

  usageList(): Promise<UsageSnapshot[]> {
    return invoke<UsageSnapshot[]>("usage_list");
  }

  usageStats(range?: UsageRange): Promise<UsageStats> {
    return invoke<UsageStats>("usage_stats", { range });
  }

  sessionSearch(query: string): Promise<Hit[]> {
    return invoke<Hit[]>("session_search", { query });
  }

  sessionSearchStatus(): Promise<SessionSearchStatus> {
    return invoke<SessionSearchStatus>("session_search_status");
  }

  uiSetOpenSession(id: string | null): Promise<void> {
    return invoke<void>("ui_set_open_session", { sessionId: id });
  }

  notifyTest(): Promise<void> {
    return invoke<void>("notify_test");
  }

  ledgerDraft(sessionId: string, fresh: boolean): Promise<DraftResult> {
    return invoke<DraftResult>("ledger_draft", { sessionId, fresh });
  }

  ledgerPriorForText(projectId: string, text: string): Promise<PriorAttempts | null> {
    return invoke<PriorAttempts | null>("ledger_prior_for_text", { projectId, text });
  }

  ledgerWrite(draftId: string, body: string): Promise<LedgerDraft> {
    return invoke<LedgerDraft>("ledger_write", { draftId, bodyMd: body });
  }

  ledgerDiscard(draftId: string): Promise<void> {
    return invoke<void>("ledger_discard", { draftId });
  }

  ledgerBadges(): Promise<LedgerBadge[]> {
    return invoke<LedgerBadge[]>("ledger_badges");
  }

  healthCheck(): Promise<HealthReport> {
    return invoke<HealthReport>("health_check");
  }

  logsDir(): Promise<string> {
    return invoke<string>("logs_dir");
  }

  storageInfo(): Promise<StorageInfo> {
    return invoke<StorageInfo>("storage_info");
  }

  storageCompact(): Promise<CompactResult> {
    return invoke<CompactResult>("storage_compact");
  }

  openFile(sessionId: string, path: string): Promise<void> {
    return invoke<void>("open_file", { sessionId, path });
  }

  revealFile(sessionId: string, path: string): Promise<void> {
    return invoke<void>("reveal_file", { sessionId, path });
  }

  openFolder(path: string): Promise<void> {
    return invoke<void>("open_folder", { path });
  }

  // ---- M4 chat: send, queue, stop, permission ----
  sessionSend(id: string, text: string, attachments: string[], steer: boolean, clientId?: string): Promise<SendOutcome> {
    return invoke<SendOutcome>("session_send", { id, text, attachments, steer, clientId: clientId ?? null });
  }

  sessionStop(id: string): Promise<void> {
    return invoke<void>("session_stop", { id });
  }

  sessionAgentRestart(id: string): Promise<Session> {
    return invoke<Session>("session_agent_restart", { id });
  }

  sessionQueueList(id: string): Promise<QueuedMessage[]> {
    return invoke<QueuedMessage[]>("session_queue_list", { id });
  }

  sessionQueueRemove(id: string, queuedId: string): Promise<QueuedMessage[]> {
    return invoke<QueuedMessage[]>("session_queue_remove", { id, queuedId });
  }

  sessionQueueSendNow(id: string, queuedId: string): Promise<QueuedMessage[]> {
    return invoke<QueuedMessage[]>("session_queue_send_now", { id, queuedId });
  }

  sessionQueueClear(id: string): Promise<QueuedMessage[]> {
    return invoke<QueuedMessage[]>("session_queue_clear", { id });
  }

  sessionQueueResume(id: string): Promise<QueuedMessage[]> {
    return invoke<QueuedMessage[]>("session_queue_resume", { id });
  }

  sessionPermission(id: string, requestId: string, decision: PermissionDecision): Promise<void> {
    return invoke<void>("session_permission", { id, requestId, decision });
  }

  // ---- M4 composer: files ----
  async pickFiles(): Promise<string[]> {
    return (await open({ multiple: true, directory: false })) ?? [];
  }

  pickSavePath(defaultName: string, filters: SavePathFilter[]): Promise<string | null> {
    return save({ defaultPath: defaultName, filters });
  }

  handoffPreview(id: string, target: SwitchTarget, labels: HandoffLabels): Promise<HandoffPreview> {
    return invoke("handoff_preview", { id, target, labels });
  }

  sessionSwitchAgent(id: string, input: SwitchAgentInput): Promise<SwitchResult> {
    return invoke("session_switch_agent", { id, input });
  }

  chatImage(sessionId: string, path: string): Promise<ChatImage> {
    return invoke<ChatImage>("chat_image", { sessionId, path });
  }

  attachmentsFromClipboard(): Promise<string[]> {
    return invoke("attachments_from_clipboard");
  }

  onFileDrop(handler: (paths: string[]) => void): () => void {
    let cancelled = false;
    // `onDragDropEvent` is async but callers need a synchronous unsubscribe, as in `on`
    const pending = getCurrentWebview().onDragDropEvent(e => {
      if (!cancelled && e.payload.type === "drop") handler(e.payload.paths);
    });
    return () => {
      cancelled = true;
      void pending.then(unlisten => unlisten());
    };
  }

  // ---- M7 split view: peek ----
  sessionPeek(id: string, lines?: number): Promise<SessionPeek> {
    return invoke<SessionPeek>("session_peek", { sessionId: id, lines });
  }

  // ---- slash commands (S-CH-10) ----
  sessionCommands(id: string): Promise<AgentCommand[]> {
    return invoke<AgentCommand[]>("session_commands", { id });
  }

  // ---- agent questions (S-CH-11) ----
  sessionAnswerQuestion(id: string, requestId: string, answers: string[][] | null): Promise<void> {
    return invoke<void>("session_answer_question", { id, requestId, answers });
  }

  sessionSetPermissionMode(id: string, mode: Session["permission_mode"]): Promise<Session> {
    return invoke<Session>("session_set_permission_mode", { id, mode });
  }

  sessionModels(id: string): Promise<AgentModel[]> {
    return invoke<AgentModel[]>("session_models", { id });
  }
  agentModels(agent: AgentKind): Promise<AgentModel[]> {
    return invoke<AgentModel[]>("agent_models", { agent });
  }
  sessionSetModelSettings(id: string, model: string | null, effort: string | null): Promise<Session> {
    return invoke<Session>("session_set_model_settings", { id, model, effort });
  }
  sessionSetFast(id: string, fast: boolean): Promise<Session> {
    return invoke<Session>("session_set_fast", { id, fast });
  }
  sessionCompact(id: string): Promise<void> {
    return invoke<void>("session_compact", { id });
  }

  // ---- Files tab (S-DT-4..7) ----
  filesList(sessionId: string, dir: string): Promise<FileEntry[]> {
    return invoke<FileEntry[]>("files_list", { sessionId, dir });
  }
  filesRead(sessionId: string, path: string): Promise<FileRead> {
    return invoke<FileRead>("files_read", { sessionId, path });
  }
  filesFind(sessionId: string, query: string): Promise<FileMatches> {
    return invoke<FileMatches>("files_find", { sessionId, query });
  }

  dbConnectionsList(): Promise<DbConnection[]> {
    return invoke<DbConnection[]>("db_connections_list");
  }
  dbConnectionSave(input: DbConnectionInput, acceptUnsafeRole = false): Promise<DbSaveOutcome> {
    return invoke<DbSaveOutcome>("db_connection_save", { input, acceptUnsafeRole });
  }
  dbConnectionDuplicate(id: string, name: string): Promise<DbConnection> {
    return invoke<DbConnection>("db_connection_duplicate", { id, name });
  }
  dbConnectionStatus(): Promise<DbConnectionState[]> {
    return invoke<DbConnectionState[]>("db_connection_status");
  }
  dbConnectionDelete(id: string): Promise<null> {
    return invoke<null>("db_connection_delete", { id });
  }
  dbConnectionTest(input: DbConnectionInput): Promise<DbServerInfo> {
    return invoke<DbServerInfo>("db_connection_test", { input });
  }
  dbParseUri(uri: string): Promise<DbConnectionInput> {
    return invoke<DbConnectionInput>("db_parse_uri", { uri });
  }
  dbDisconnect(id: string): Promise<null> {
    return invoke<null>("db_disconnect", { id });
  }
  dbDatabases(connectionId: string): Promise<string[]> {
    return invoke<string[]>("db_databases", { connectionId });
  }
  dbSchemas(connectionId: string, database: string): Promise<DbSchema[]> {
    return invoke<DbSchema[]>("db_schemas", { connectionId, database });
  }
  dbCatalog(connectionId: string, database: string): Promise<DbCatalog> {
    return invoke<DbCatalog>("db_catalog", { connectionId, database });
  }
  dbObjects(connectionId: string, database: string, schema: string): Promise<DbObject[]> {
    return invoke<DbObject[]>("db_objects", { connectionId, database, schema });
  }
  dbTableInfo(connectionId: string, database: string, schema: string, name: string): Promise<DbTableInfo> {
    return invoke<DbTableInfo>("db_table_info", { connectionId, database, schema, name });
  }
  dbObjectDdl(connectionId: string, database: string, schema: string, name: string, kind: DbObjectKind, signature: string | null): Promise<string> {
    return invoke<string>("db_object_ddl", { connectionId, database, schema, name, kind, signature });
  }

  dbSplit(sql: string): Promise<DbStatement[]> {
    return invoke("db_split", { sql });
  }

  dbRun(tabId: string, connectionId: string, database: string, sql: string, explain: DbExplain | null, prodConfirm: string | null = null): Promise<DbRun> {
    return invoke("db_run", { tabId, connectionId, database, sql, explain, prodConfirm });
  }

  dbFetch(tabId: string): Promise<DbPage> {
    return invoke("db_fetch", { tabId });
  }

  dbCancel(tabId: string): Promise<null> {
    return invoke("db_cancel", { tabId });
  }

  dbCloseTab(tabId: string): Promise<null> {
    return invoke("db_close_tab", { tabId });
  }

  dbHistory(connectionId: string, limit: number, before: string | null): Promise<DbHistoryEntry[]> {
    return invoke("db_history", { connectionId, limit, before });
  }

  dbExport(tabId: string, connectionId: string, database: string, sql: string, format: DbExportFormat, path: string): Promise<DbExportDone> {
    return invoke("db_export", { tabId, connectionId, database, sql, format, path });
  }
}
