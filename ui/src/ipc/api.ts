import type { SshDraft } from "../bindings/SshDraft";
import type { SshAction } from "../bindings/SshAction";
import type { SshCheck } from "../bindings/SshCheck";
import type { SshProblem } from "../bindings/SshProblem";
import type { DeliveryRow } from "../bindings/DeliveryRow";
import type { DeliveryItem } from "../bindings/DeliveryItem";
import type { ComposerDraft } from "../bindings/ComposerDraft";
import type { DraftKind } from "../bindings/DraftKind";
import type { ChatImage } from "../bindings/ChatImage";
import type { TabsState } from "../bindings/TabsState";
import type { TabTarget } from "../bindings/TabTarget";
import type { WorkspaceTabs } from "../bindings/WorkspaceTabs";
import type { StorageInfo } from "../bindings/StorageInfo";
import type { CompactResult } from "../bindings/CompactResult";
import type { HostSignIn } from "../bindings/HostSignIn";
import type { ScannedSignIn } from "../bindings/ScannedSignIn";
import type { SshConfigHost } from "../bindings/SshConfigHost";
import type { Account } from "../bindings/Account";
import type { TeamView } from "../bindings/TeamView";
import type { SpawnRequest } from "../bindings/SpawnRequest";
import type { KeybindingsReload } from "../bindings/KeybindingsReload";
import type { AvailableShells } from "../bindings/AvailableShells";
import type { FontInfo } from "../bindings/FontInfo";
import type { PtyAttach } from "../bindings/PtyAttach";
import type { PtyInfo } from "../bindings/PtyInfo";
import type { HostViewAttach } from "../bindings/HostViewAttach";
import type { HostViewEvent } from "../bindings/HostViewEvent";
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
import type { QueuedMessage } from "../bindings/QueuedMessage";
import type { ScanResult } from "../bindings/ScanResult";
import type { SendOutcome } from "../bindings/SendOutcome";
import type { Session } from "../bindings/Session";
import type { SessionPatch } from "../bindings/SessionPatch";
import type { SessionPeek } from "../bindings/SessionPeek";
import type { Settings } from "../bindings/Settings";
import type { SettingsPatch } from "../bindings/SettingsPatch";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import type { TranscriptPage } from "../bindings/TranscriptPage";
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
import type { SwitchReview } from "../bindings/SwitchReview";
import type { SwitchAsk } from "../bindings/SwitchAsk";

export type SavePathFilter = { name: string; extensions: string[] };

/** Events the core pushes to the UI (ARCHITECTURE §6.2). Later milestones add keys. */
export type EventPayload = {
  "app://quit-requested": RunningWork;
  "app://draft-flush-requested": null;
  "team-changed": TeamView;
  "lost-changed": null;
  /** S-RS-1: events were dropped on their way to the window; it reads again what it shows. */
  "window-resync": null;
  /** S-RS-4: a terminal view missed a chunk of its output, so its subscription ended; the view opens again. */
  "pty-lost": { subscription: number } | (HostViewAttach & { key: string });
  /** S-BG-8: on screen and not minimised; emitted when visibility changes. */
  "window-visible": boolean;
  "ui-ping": number;
  "settings-changed": Settings;
  "projects-changed": Project[];
  "session-changed": Session;
  "session-removed": { id: string };
  "transcript-appended": { session_id: string; item: TranscriptItem };
  "usage-changed": UsageSnapshot;
  /** The window got the focus soon after a toast: the session the toast was about (Windows does not report the click itself). */
  "open-session": { id: string };
  "ledger-changed": LedgerBadge;
  // M4 chat
  "delivery-changed": { session_id: string };
  "queue-changed": { session_id: string; items: QueuedMessage[] };
  "assistant-delta": { session_id: string; id: string; delta: string };
  // slash commands (S-CH-10)
  /** The agent of a session reported the commands it offers: sent each time its process starts. */
  "commands-changed": { session_id: string; commands: AgentCommand[] };
  "term-ended": { tab_id: string; code: number | null };
  "models-changed": { session_id: string; models: AgentModel[] };
  /** Review before changing the account. Only the latest request can be confirmed. */
  "account-switch-review": SwitchReview;
  "account-switch-ask": SwitchAsk;
};
export type EventName = keyof EventPayload;

/** Everything the UI can ask of the backend. Components reach it through `useApi()`. */
export interface Api {
  // M13-T16: read-only watchdog reports.
  sessionSetLimits(id: string, limits: import("../bindings/SessionLimits").SessionLimits): Promise<Session>;
  teamSetLimits(leadId: string, limits: import("../bindings/SessionLimits").SessionLimits): Promise<Session>;
  watchdogReport(hostId: string): Promise<import("../bindings/WatchdogReport").WatchdogReport>;
  watchdogAct(hostId: string, target: import("../bindings/WatchTarget").WatchTarget, action: import("../bindings/WatchAction").WatchAction): Promise<import("../bindings/ActReport").ActReport>;
  wslDistros(): Promise<import("../bindings/Distro").Distro[]>;
  wslExport(name: string, folder: string | null): Promise<import("../bindings/OpJob").OpJob>;
  wslImport(name: string, tarPath: string, folder: string | null): Promise<import("../bindings/OpJob").OpJob>;
  wslClone(source: string, name: string): Promise<import("../bindings/OpJob").OpJob>;
  wslStart(name: string): Promise<void>;
  wslStop(name: string, confirmedSessions: number, backupId: string | null): Promise<void>;
  provisionCheck(hostId: string): Promise<import("../bindings/ProvisionReport").ProvisionReport>;
  provisionTerminal(hostId: string, items: import("../bindings/ProvisionKey").ProvisionKey[], cols: number, rows: number, onData: (data: string) => void): Promise<string>;
  opsJobs(): Promise<import("../bindings/OpJob").OpJob[]>;
  opsJobCancel(id: string): Promise<void>;
  diskScan(hostId: string): Promise<import("../bindings/OpJob").OpJob>;
  diskReport(hostId: string): Promise<import("../bindings/DiskReport").DiskReport | null>;
  diskCleanup(hostId: string, items: import("../bindings/CleanupItem").CleanupItem[], confirmedKb: number, backupId: string | null): Promise<import("../bindings/CleanupReport").CleanupReport>;
  devServers(hostId: string): Promise<import("../bindings/DevServer").DevServer[]>;
  placementSuggest(agent: import("../bindings/AgentKind").AgentKind, repoId: string): Promise<import("../bindings/HostChoice").HostChoice[]>;
  backupNeed(hostId: string, action: import("../bindings/OpKind").OpKind): Promise<import("../bindings/BackupNeed").BackupNeed>;
  backupCreate(hostId: string, reason: import("../bindings/BackupReason").BackupReason): Promise<import("../bindings/OpJob").OpJob>;
  backupList(): Promise<import("../bindings/Backup").Backup[]>;
  backupDelete(id: string): Promise<void>;
  rebootCheck(hostId: string): Promise<import("../bindings/RebootCheck").RebootCheck>;
  rebootStart(hostId: string, typedName: string, mode: import("../bindings/WaitMode").WaitMode): Promise<import("../bindings/Maintenance").Maintenance>;
  rebootCancel(hostId: string): Promise<void>;
  rebootStatus(hostId: string): Promise<import("../bindings/Maintenance").Maintenance | null>;
  sessionScroll(id: string, op: import("../bindings/ScrollOp").ScrollOp, lines: number): Promise<import("../bindings/ScrollState").ScrollState>;
  sessionClearHistory(id: string): Promise<void>;
  /** `includeDismissed`: also the entries Bỏ qua hid (the session card keeps Khôi phục, S-UB-2). */
  lostList(includeDismissed?: boolean): Promise<import("../bindings/LostEntry").LostEntry[]>;
  lostRestore(sessionIds: string[], freshAgent: boolean): Promise<import("../bindings/RestoreResult").RestoreResult[]>;
  lostDismiss(sessionIds: string[]): Promise<void>;
  teamRestore(leadId: string): Promise<import("../bindings/TeamRestoreReport").TeamRestoreReport>;
  teamPendingCount(leadId: string): Promise<import("../bindings/PendingCount").PendingCount>;
  /** Rejects with `pending_changed` and deletes nothing when the rows no longer match `expected`. */
  teamPendingDiscard(leadId: string, expected: import("../bindings/PendingCount").PendingCount): Promise<void>;
  teamView(leadId: string): Promise<TeamView>;
  teamBudgetSet(leadId: string, budget: number | null): Promise<TeamView>;
  teamRequests(): Promise<SpawnRequest[]>;
  teamSpawnAnswer(requestId: string, allow: boolean): Promise<void>;
  teamStopAll(leadId: string): Promise<number>;
  teamWorkerRetry(workerId: string, agent: AgentKind | null): Promise<Session>;
  appInfo(): Promise<AppInfo>;
  uiPong(seq: number): Promise<void>;
  appRestart(): Promise<void>;
  appQuit(force: boolean): Promise<void>;
  appQuitPending(): Promise<RunningWork | null>;
  appQuitCancel(): Promise<void>;
  settingsGet(): Promise<Settings>;
  keybindingsPath(): Promise<string>;
  keybindingsReload(): Promise<KeybindingsReload>;
  settingsSet(patch: SettingsPatch): Promise<Settings>;
  /** S-BG-1 S-BG-3: native image picker; null when cancelled. */
  pickImage(): Promise<string | null>;
  backgroundImport(path: string): Promise<Settings>;
  backgroundClear(): Promise<Settings>;
  /** S-BG-2: synchronous URL for the current stored filename. */
  backgroundUrl(file: string): string;
  /** S-SE-13: review candidates, remove only the shown ids that still qualify, or confirm automatic rules. */
  cleanupPreview(): Promise<CleanupPreview>;
  cleanupRun(ids: string[]): Promise<CleanupRun>;
  cleanupConfirmRules(): Promise<void>;
  branchPrefixCheck(prefix: string): Promise<string | null>;
  branchNamePreview(projectId: string | null): Promise<string>;
  setZoom(factor: number): Promise<void>;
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
  projectAddRemote(input: AddRemoteProjectInput): Promise<Project>;
  projectAttachRepo(input: AttachRepoInput): Promise<Project>;
  projectDetachRepo(projectId: string, repoId: string): Promise<Project>;
  projectSetLocalRepoPath(projectId: string, repoId: string, path: string | null): Promise<Project>;
  /** `git clone`s `url` into `destDir/<repo name>` and adds it. Rejects with git's message when the clone fails. */
  projectClone(url: string, destDir: string): Promise<Project>;
  /** Makes `parentDir/<name>` a Git repository (branch main, one empty commit) and adds it. */
  projectCreate(name: string, parentDir: string): Promise<Project>;
  /** Rename, recolour, hide or change the settings of a project. Rejects (nothing applied) on a taken name or an unknown colour. */
  projectUpdate(id: string, patch: ProjectPatch): Promise<Project>;
  /** Removes the project from the app, with its sessions. The folders stay on disk. */
  projectRemovePreview(id: string): Promise<ProjectRemovalPreview>;
  projectRemove(id: string, token: string): Promise<ProjectRemovalResult>;
  monitorSnapshot(): Promise<HostSnapshot[]>;
  monitorHistory(hostId: string): Promise<Sample[]>;
  /** What each running session's whole process tree uses now (S-VM-4). A session with no process in a job is not listed. */
  monitorSessions(): Promise<SessionUsage[]>;
  hostInfo(hostId: string): Promise<HostInfo>;
  /** Renews a 30 second watch lease. */
  monitorWatch(hostId: string): Promise<void>;
  monitorReopen(hostId: string): Promise<void>;
  sessionReconnectStop(id: string): Promise<void>;
  /** The machines sessions can run on: this computer first, then WSL distros (disabled until set up). */
  hostsList(): Promise<Host[]>;
  /** Looks for WSL distros and adds the new ones as disabled hosts; resolves with the whole list. */
  sshCheckStart(draft: SshDraft): Promise<SshCheck>;
  sshCheckStep(id: string, action: SshAction, remember: boolean): Promise<SshCheck>;
  sshCheckCancel(id: string): Promise<void>;
  sshHostLoadKey(hostId: string, remember: boolean): Promise<SshProblem | null>;

  hostsDetect(): Promise<Host[]>;
  /** Adds an SSH host (`ssh:<alias>`, enabled, no work folder). Rejects an alias that is not `^[A-Za-z0-9][A-Za-z0-9._@-]{0,63}$` or is already a host (S-VM-8). */
  hostsAddSsh(alias: string): Promise<Host>;
  /** Adds a Docker container as a host (`docker:<name>`); the same rules as the alias. */
  hostsAddDocker(container: string): Promise<Host>;
  /** Enables or disables a host, sets (`work_root: "/abs/path"`) or clears (`null`) its work folder; a key left out stays. Rejects a work folder that is not an absolute POSIX path, any folder for this computer, and switching this computer off (it is always on). */
  hostUpdate(id: string, patch: HostPatch): Promise<Host>;
  /** Removes a configured host with no sessions or project mappings. */
  hostRemove(id: string): Promise<void>;
  /** The path of a repository on a particular remote host. */
  hostRepoPath(id: string, repoId: string): Promise<string | null>;
  hostSetRepoPath(id: string, repoId: string, path: string | null): Promise<void>;
  /**
   * What a host has to offer a session (S-VM-9): reachable, git, claude, codex, tmux and the free room of the work folder; `reason` is a stable code, never text
   * (`local_host`, `no_work_root`, `timeout`, `unreachable`, `bad_output`, `work_missing`, `no_git`, `no_tmux`). User action only: a stopped WSL distro is started by it.
   * Rejects for an unknown host. A failed check is an answer (`ok: false`), not a rejection.
   */
  hostPreflight(id: string): Promise<Preflight>;
  /**
   * The TCP ports a remote host listens on (S-VM-12), sorted by port, one row per port: for WSL and SSH what `ss -ltnH` shows (the system's own port 53 resolvers left out),
   * for Docker the published ports (the HOST side). `process` is always null. A stopped WSL distro is started by it: ask for a running host only.
   * Rejects for an unknown host, for this computer, and when the host does not answer.
   */
  hostPorts(id: string): Promise<ListeningPort[]>;
  /**
   * The local port to open at `http://localhost:<port>` for port `port` of a host (S-VM-12). WSL: `port` itself, directly (no process). Docker: `port` itself, which must be
   * one the container publishes. SSH: a free port on 127.0.0.1 that an `ssh -L` process (loopback only, never the network) carries to `port`; the same forward is handed out
   * for the same `port` until it is stopped or ends, and none outlives the app. Rejects for an unknown host, this computer, port 0, an unpublished Docker port and an ssh that ends at once.
   */
  portForward(id: string, port: number): Promise<number>;
  /** Ends the forward of `port` on a host. Resolves when there is none (and for an unknown host). */
  portForwardStop(id: string, port: number): Promise<void>;
  /**
   * Opens `path` of a remote host in VS Code Remote (S-VM-13): WSL (`wsl+`), SSH (`ssh-remote+`) or, best effort (VS Code does not officially support it), an attached
   * container. `path` is an absolute path on the host that is the host's work folder or under it. Resolves once the `code` command has started: it cannot tell whether VS Code
   * then connects, and VS Code (not this app) starts a stopped WSL distro, so offer it for a running host only. Rejects for an unknown host, this computer, a host that is
   * switched off, a host with no work folder, a path outside the work folder, and when `code` is not on the PATH.
   */
  hostOpenVscode(id: string, path: string): Promise<void>;
  /** The `Host` aliases of `~/.ssh/config` (no wildcards, no `Include`); `[]` when there is no such file. */
  sshAliases(): Promise<string[]>;
  sshKeyCreate(name: string, alias: string, hostName: string, user: string): Promise<import("../bindings/SshKey").SshKey>;
  sshKeyList(): Promise<import("../bindings/SshKey").SshKey[]>;
  sshKeyDelete(name: string): Promise<void>;
  sshKeyInstallTerminal(target: string, name: string, cols: number, rows: number, onData: (data: string) => void): Promise<string>;
  /** Every session with its worktree; `unread` is already worked out. */
  sessionsList(): Promise<Session[]>;
  /** Makes a session in a new worktree or joins the supplied worktree_id. Git errors from new worktree creation are returned to the caller. */
  sessionCreate(input: CreateSessionInput): Promise<Session>;
  /** Rename, re-note, pin or change the work status. A new title also stops the automatic rename from the first message. */
  sessionUpdate(id: string, patch: SessionPatch): Promise<Session>;
  /**
   * Removes the session. The final reference also removes the worktree and can delete a merged branch when asked. Git refusal leaves that session in place.
   * S-SB-7: a worktree with local-only files is refused (`worktree_has_local_files`) unless `localFiles` is the list the user saw and ticked, and it is unchanged.
   */
  sessionDelete(id: string, deleteBranch: boolean, localFiles?: LocalOnlyFiles): Promise<boolean>;
  sessionDeleteReviewed(id: string, deleteBranch: boolean, localFiles?: LocalOnlyFiles, expectedProof?: BranchMergeProof): Promise<SessionDeleteResult>;
  /** S-SB-7: what the delete dialog shows before the user confirms: the worktree's local-only files. Empty when the worktree stays or is remote. */
  sessionDeletePreview(id: string): Promise<DeletePreview>;
  deletionWaiveArchive(jobId: string, attempt: number): Promise<SessionDeleteResult>;
  /** The newest transcript page, extended to include unresolved requests. Marks the session read and focuses it. */
  sessionOpen(id: string, limit?: number): Promise<TranscriptPage>;
  /** Transcript rows strictly before the cursor, or the newest page when the cursor is null. */
  sessionTranscriptPage(id: string, beforeSeq: number | null, limit?: number): Promise<TranscriptPage>;
  sessionTaskTranscript(id: string): Promise<TranscriptItem[]>;
  /** One row as stored (S-RS-2): pages and appended rows carry heads of large tool inputs and diffs. */
  sessionTranscriptItem(id: string, seq: number): Promise<TranscriptItem>;
  sessionMarkRead(id: string): Promise<void>;
  sessionMarkUnread(id: string): Promise<void>;
  /** The session whose chat is on screen, or `null`: what arrives for it does not make it unread. */
  sessionFocus(id: string | null): Promise<void>;
  /** S-SH-4 (M28-T06): every workspace that has tabs, with its tabs in order (pinned first), and the open one, as the last run left them. */
  tabsGet(): Promise<TabsState>;
  /**
   * Opens a session, a file or a diff as a tab of its session's workspace (added at the end, once), and makes it that workspace's active tab and that workspace the open one. Resolves with the workspace. Rejects an unknown session (`not_found`), a target that does not fit the kind, or one tab too many (`invalid`).
   * M27-T01: `kind: "terminal"` (no target) always adds a new terminal tab, numbered with the lowest number free in the workspace (`target` "1", "2", …), keeping the `shell` it names (`pwsh`, `powershell`, `cmd`, `git-bash`, `wsl`; none: the default shell). Rejects a target, an unknown or missing shell (`invalid`), and a session on another host (`local_host_required`). Its shell starts on `termOpen`.
   */
  tabsOpen(target: TabTarget): Promise<WorkspaceTabs>;
  /** Makes the tab the active one of its workspace and that workspace the open one; `null` leaves no workspace open. */
  tabsActivate(id: string | null): Promise<WorkspaceTabs | null>;
  /** Removes the tabs; an id that is not a tab is skipped. A workspace left with no tab is no longer open. A terminal tab's shell ends with it. */
  tabsClose(ids: string[]): Promise<void>;
  /** Pins the tab at the end of its workspace's pinned tabs, or unpins it to the start of the others. */
  tabsPin(id: string, pinned: boolean): Promise<WorkspaceTabs>;
  /** Moves the tab to index `to` of its workspace, kept inside its group (pinned or not). */
  tabsMove(id: string, to: number): Promise<WorkspaceTabs>;
  /** Ends the session's process (the agent, or the terminal's shell) and keeps its worktree and transcript. Resolves with the session, now `sleeping`. */
  sessionSleep(id: string): Promise<Session>;
  /** Starts the session again (a chat session resumes its conversation) and resolves with it, now `starting`. Rejects, leaving it as it was, when the process cannot start. */
  sessionWake(id: string): Promise<Session>;
  sessionReconnect(id: string): Promise<void>;
  hostQuickTerminal(id: string, cols: number, rows: number, onData: (data: string) => void): Promise<string>;
  /** Branches of one repo for the Create dialog: the default branch first, then local, then remote-only. */
  repoBranches(repoId: string, hostId?: string): Promise<string[]>;
  /**
   * What `sessionCreate` would do about the branch of this input (only `project_id`, `repo_id`, `name` and `branch` count):
   * the branch it uses, whether that exists, where it is checked out, and the first free name beside it. `null` when there is
   * nothing to decide (a folder project, or neither a name nor a branch). The Create dialog asks while the user types.
   */
  sessionBranchPlan(input: CreateSessionInput): Promise<BranchPlan | null>;
  /** Opens a folder in VS Code (`code <path>`). Rejects with the way to put `code` on the PATH when it is not there, and with "Path does not exist" for a folder that is gone. */
  openInEditor(path: string): Promise<void>;
  openInEditorAt(hostId: string, path: string, line: number, column?: number): Promise<void>;
  /** S-SE-10: open a folder with one of the Settings › General "Open in" apps (program found on PATH, no shell). */
  openIn(id: string, path: string): Promise<void>;
  /** Opens an HTTP or HTTPS URL in the default browser. The core rejects other schemes. */
  openUrl(url: string): Promise<void>;
  fontsInstalled(): Promise<FontInfo[]>;
  terminalAvailableShells(): Promise<AvailableShells>;
  /**
   * Attaches the Terminal tab to the session's PTY and fits it to `cols` × `rows`. The PTY is started when none runs
   * (a terminal session after its exit, a chat session's shell on first use), so calling it again is also "Restart".
   * `onData` gets the output so far, then everything the PTY prints, until the next `ptyOpen` of the session replaces it.
   * The answer names the view's subscription (S-RS-4): `pty-lost` names it when the view missed a chunk, and
   * `ptyDetach` ends it. `subscription: null`: there is nothing to attach to (an owned remote session not running).
   */
  ptyOpen(sessionId: string, cols: number, rows: number, onData: (data: string) => void, restart?: boolean): Promise<PtyAttach>;
  hostViewOpen(key: string, fromSeq: string, cols: number, rows: number, onData: (event: HostViewEvent) => void): Promise<HostViewAttach>;
  hostViewAck(key: string, subscription: string, seq: string): Promise<void>;
  hostViewDetach(key: string, subscription: string): Promise<void>;
  /** S-RS-4: the view went; its subscription ends, never a newer view's of the same session. */
  ptyDetach(sessionId: string, subscription: number): Promise<void>;
  /**
   * S-RS-5: xterm parsed `units` more of this subscription's output (UTF-16 code units, a string's length). A view that
   * owes too much holds the program back until it acknowledges; one silent for 5 s is lost, as with `pty-lost`.
   */
  ptyAck(sessionId: string, subscription: number, units: number): Promise<void>;
  /** Keystrokes and pastes. Rejects when the PTY has exited. */
  deliveryList(sessionId: string): Promise<DeliveryRow[]>;
  deliveryRetry(id: string): Promise<DeliveryItem>;
  deliveryDiscard(id: string): Promise<void>;
  draftGet(kind: DraftKind, sessionId: string): Promise<ComposerDraft | null>;
  draftPut(draft: ComposerDraft): Promise<ComposerDraft>;
  draftRemove(kind: DraftKind, sessionId: string, revision: number): Promise<void>;
  draftAttachmentsMissing(kind: DraftKind, sessionId: string): Promise<string[]>;
  draftFlushComplete(): Promise<void>;
  terminalSendText(id: string, text: string): Promise<void>;
  ptyWrite(sessionId: string, data: string): Promise<void>;
  ptyResize(sessionId: string, cols: number, rows: number): Promise<void>;
  ptyList(): Promise<PtyInfo[]>;
  ptyKill(id: string): Promise<void>;
  ptyKillAll(): Promise<number>;
  hostStopAllLocal(keys: string[]): Promise<number>;
  hostSetTrayCountText(text: string): Promise<void>;
  /**
   * M27-T01: attaches a terminal tab's view to its shell (PTY id `tab:<tab id>`), starting the shell in the session's folder
   * when none runs: the tab's first view since the launch, or after the shell exited. Output, subscription and `pty-lost` as
   * for `ptyOpen`. Rejects a tab that is not there (`not_found`) or not a terminal (`invalid`), and a session on another host.
   */
  termOpen(tabId: string, cols: number, rows: number, onData: (data: string) => void): Promise<PtyAttach>;
  /** Keystrokes and pastes for the tab's shell. Rejects when no view of it is open. */
  termWrite(tabId: string, data: string): Promise<void>;
  termResize(tabId: string, cols: number, rows: number): Promise<void>;
  /** S-RS-5, as `ptyAck`. */
  termAck(tabId: string, subscription: number, units: number): Promise<void>;
  /** S-RS-4, as `ptyDetach`: the view went; the shell runs on until its tab is closed. */
  termDetach(tabId: string, subscription: number): Promise<void>;
  /**
   * M27-T02: whether the tab's shell runs a command now (a process in its job beside the shell), asked before the tab closes.
   * False when no shell runs; true when the core cannot tell.
   */
  termRunningWork(tabId: string): Promise<boolean>;
  appCommandCheck(command: string): Promise<boolean>;
  /** The accounts agents run under: a Claude or a Codex login, each with its own config folder or the provider's own. */
  accountsScan(onRow: (row: ScannedSignIn) => void): Promise<ScannedSignIn[]>;
  accountUseScanned(provider: Provider, externalId: string): Promise<Account[]>;
  hostSignIns(hostId: string): Promise<HostSignIn[]>;
  sshConfigHosts(): Promise<SshConfigHost[]>;
  accountsList(): Promise<Account[]>;
  syncOrcaAccounts(): Promise<OrcaImportStatus>;
  /** Removes an account and resolves with the list. Removing the selection falls back to System default. */
  accountRemove(id: string): Promise<Account[]>;
  /** Global provider selection, null means the virtual System default. A signed-out account rejects with `account_signed_out` (S-AC-17). */
  accountSelect(provider: Provider, id: string | null): Promise<Account[]>;
  /** S-AC-17: the names (never the values) of the Claude auth variables in the app's own environment. */
  accountsEnvWarning(): Promise<string[]>;
  /** Cancel or verify stops and commit the reviewed choice. Refresh accounts after approval. */
  accountSwitchConfirm(askId: string, approve: boolean): Promise<SwitchAsk | null>;
  /** Resume checked stopped sessions only. The legacy preference no longer skips review. */
  accountSwitchAnswer(askId: string, restart: string[], alwaysRestart: boolean): Promise<void>;
  /**
   * S-AC-16: a running local Codex terminal still on its earlier Codex account restarts on the current choice, continuing
   * its Codex conversation (`codex resume <thread>`), or with a new one and a notice when its thread is not found. Resolves
   * with the session.
   */
  sessionRestartOnChoice(sessionId: string): Promise<Session>;
  /**
   * Hidden CLI login, the only sign-in: a new account's folder is made by the core, and "Sign in again" runs only in a folder
   * the core made (S-AC-14). New accounts are committed only after a successful identity read.
   */
  accountLogin(provider: Provider, accountId: string | null, requestId: string, onUrl: (url: string) => void): Promise<Account[]>;
  /**
   * S-AC-7: the code Claude's sign-in page shows when the browser cannot come back, written to the running Claude sign-in
   * of `requestId` (trimmed; one line of at most 512 characters). `not_found` when none is waiting. Never logged or kept.
   */
  accountLoginCode(requestId: string, code: string): Promise<void>;
  accountLoginCancel(requestId: string): Promise<void>;
  openLoginUrl(url: string): Promise<void>;
  /** S-SE-4: only the two allow-listed install-docs URLs; anything else is rejected by the backend. */
  openDocsUrl(url: string): Promise<void>;
  /** A second login of a provider on a login folder of its own, made under the app data (S-AC-3); resolves with the list, the new account being the provider's one with this label. */
  accountAddIsolated(provider: Provider, label: string): Promise<Account[]>;
  /**
   * Who is logged in under System default (`null`) or a listed account's folder of `provider`, without calling a model. Any
   * other folder rejects with `not_found` (S-AC-14). The CLI is started, so it takes up to a couple of seconds (S-AC-5).
   */
  authStatus(provider: Provider, configDir: string | null): Promise<AuthStatus>;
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
  gitCommit(sessionId: string, message: string, review: CommitReview): Promise<CommitResult>;
  gitCommitUndo(sessionId: string, commit: string, review: CommitReview): Promise<void>;
  /** S-SE-12: generate a message from staged changes; errors reject and may take about a minute. */
  commitMessageSuggest(sessionId: string): Promise<string>;
  /** The latest rate-limit reading of every account and window (the status bar). `usage-changed` brings the next ones. */
  usageList(): Promise<UsageSnapshot[]>;
  /** S-SE-14: local token analytics, empty until a provider is opted in. */
  usageStats(range?: UsageRange): Promise<UsageStats>;
  sessionSearchStatus(): Promise<SessionSearchStatus>;
  /** S-SE-14: at most 50 transcript hits; empty when search is disabled. */
  sessionSearch(query: string): Promise<Hit[]>;
  /** The session whose chat is on screen (`null`: none, or another view). A session open in the focused window gets no toast. */
  uiSetOpenSession(id: string | null): Promise<void>;
  /** Shows a test toast in the current language. Rejects with the reason when Windows refuses it. */
  notifyTest(): Promise<void>;
  /** Opens a folder in Explorer. Rejects with "Path does not exist" for a folder that is gone. */
  openFolder(path: string): Promise<void>;
  /** S-IMG-4: a chat picture in its default app / selected in its folder, after the S-IMG-3 checks. */
  openFile(sessionId: string, path: string): Promise<void>;
  revealFile(sessionId: string, path: string): Promise<void>;
  ledgerDraft(sessionId: string, fresh: boolean): Promise<DraftResult>;
  ledgerPriorForText(projectId: string, text: string): Promise<PriorAttempts | null>;
  ledgerWrite(draftId: string, body: string): Promise<LedgerDraft>;
  ledgerDiscard(draftId: string): Promise<void>;
  ledgerBadges(): Promise<LedgerBadge[]>;
  healthCheck(): Promise<HealthReport>;
  logsDir(): Promise<string>;
  /** S-HD-5 */
  storageInfo(): Promise<StorageInfo>;
  storageCompact(): Promise<CompactResult>;

  // ---- M4 chat: send, queue, stop, permission ----
  /**
   * Gives the session's agent a message. `sent`: it went out now (a sleeping session is woken first). `queued`: the agent was
   * busy and `steer` was off, so it waits and is sent when the turn ends. `steer` injects it into the running turn instead.
   * Rejects, sending nothing, on an empty message, an attachment that is not a file, or a session without an agent.
   * `clientId`: one per press of Send (S-RS-13); a repeat of an id the core has answered resolves with that answer and
   * sends nothing, so a retry never reaches the agent twice.
   */
  sessionSend(id: string, text: string, attachments: string[], steer: boolean, clientId?: string): Promise<SendOutcome>;
  /**
   * Stops the running turn; the agent process stays and the session waits for input. Whatever is queued goes out next.
   * A turn that has not ended 10 s later ends with its agent, and the session sleeps (S-RS-6).
   */
  sessionStop(id: string): Promise<void>;
  /** Ends the agent at once and starts it again on the same conversation (S-RS-6); resolves with the session, now `starting`. */
  sessionAgentRestart(id: string): Promise<Session>;
  /** The messages waiting for the turn to end, oldest first. */
  sessionQueueList(id: string): Promise<QueuedMessage[]>;
  /** Deletes one queued message. Every queue command resolves with the queue as it is now. */
  sessionQueueRemove(id: string, queuedId: string): Promise<QueuedMessage[]>;
  /** Sends a queued message at once, into the running turn, and leaves the others queued. */
  sessionQueueSendNow(id: string, queuedId: string): Promise<QueuedMessage[]>;
  sessionQueueClear(id: string): Promise<QueuedMessage[]>;
  /** S-CH-20: Resume on a held queue. Ends the hold and sends the first queued message now, as Steer now does. */
  sessionQueueResume(id: string): Promise<QueuedMessage[]>;
  /** The user's answer to a permission request. Rejects with "This request was already answered" when it is gone: answered, or auto-denied at its deadline. */
  sessionPermission(id: string, requestId: string, decision: PermissionDecision): Promise<void>;

  // ---- M4 composer: files ----
  /** The native file picker, several files at once. Resolves with their paths, `[]` when the user cancels. */
  pickFiles(): Promise<string[]>;
  /** Opens the native save dialog with a suggested filename. Resolves with null on cancellation. */
  pickSavePath(defaultName: string, filters: SavePathFilter[]): Promise<string | null>;
  /**
   * Reads clipboard file and folder paths in clipboard order, or saves a clipboard image as a PNG and returns its path.
   * Returns `[]` if neither is present. Leaves the clipboard untouched.
   */
  attachmentsFromClipboard(): Promise<string[]>;
  /** S-IMG-3: a picture the session may show; refused with `image_refused`, gone with `image_missing`. */
  chatImage(sessionId: string, path: string): Promise<ChatImage>;
  /** `handler` gets the paths of the files dropped on the window; the returned function stops listening. */
  onFileDrop(handler: (paths: string[]) => void): () => void;

  // ---- M7 split view: peek ----
  /** What a pane shows of a session without opening it: the permission it waits for, its last words, its last error. Marks nothing read. */
  sessionPeek(id: string, lines?: number): Promise<SessionPeek>;

  // ---- slash commands (S-CH-10) ----
  /** The commands the session's agent offers, in its order: `[]` for an agent that has none (Codex) and until its process has told the app. `commands-changed` brings every later list. */
  sessionCommands(id: string): Promise<AgentCommand[]>;

  // ---- agent questions (S-CH-11) ----
  /** The user's answer to a question of the agent: per question what was picked or typed, `null` to skip. Rejects with "This request was already answered" when it is gone, and with "every question needs an answer" when one has none. */
  sessionAnswerQuestion(id: string, requestId: string, answers: string[][] | null): Promise<void>;

  // ---- permission mode (S-PM-1) ----
  /** Puts the session's agent in a permission mode; `bypass` never asks. A running Claude is asked and the session changes when it confirms (`session-changed`). Rejects for a mode the agent lacks (Codex has no `plan`). */
  sessionSetPermissionMode(id: string, mode: Session["permission_mode"]): Promise<Session>;
  /** S-MD-1: catalog reported by the agent, empty before startup. */
  sessionModels(id: string): Promise<AgentModel[]>;
  /** S-SE-5: offline fallbacks plus models reported by this agent during this run. */
  agentModels(agent: AgentKind): Promise<AgentModel[]>;
  sessionSetModelSettings(id: string, model: string | null, effort: string | null): Promise<Session>;
  /** S-MD-1: Fast on or off, where the session's model offers it. */
  sessionSetFast(id: string, fast: boolean): Promise<Session>;
  /** S-CX-2: compact an idle running chat using its native protocol. */
  sessionCompact(id: string): Promise<void>;

  // ---- switch agent in a session (S-SW-*) ----
  /**
   * What switching the session to `target` would do (S-SW-4): the brief built from its transcript and git, under `labels`
   * as headings (S-SW-6, or S-SW-7 when the target resumes its own conversation), the permission mode line (S-SW-10), and
   * `blocked` when it cannot happen now (S-SW-3). Changes nothing and starts no agent: only the target agent's CLI is asked
   * who is logged in.
   */
  handoffPreview(id: string, target: SwitchTarget, labels: HandoffLabels): Promise<HandoffPreview>;
  /**
   * Switches the session to the agent or account the user confirmed, sending `input.brief` as it stands ("" sends
   * nothing, at most 64 KiB): the same session, worktree and transcript, one divider row (S-SW-1, S-SW-4, S-SW-5).
   * `refused` when it cannot happen now, with nothing changed (S-SW-3); `resume_failed` when the CLI could not resume the
   * stored conversation: nothing was sent and the reference is dropped, so the next preview offers a new conversation.
   */
  sessionSwitchAgent(id: string, input: SwitchAgentInput): Promise<SwitchResult>;

  // ---- Files tab (S-DT-4..7) ----
  /**
   * What is directly inside `dir` of the session's folder (its worktree, or the project's folder for a folder session; `""` is the
   * folder itself): folders first, then files, each in name order, without `.git` and what git ignores. `path` is from the root,
   * with `/`. Rejects "Path must stay inside the worktree" for a path that leaves the folder.
   */
  filesList(sessionId: string, dir: string): Promise<FileEntry[]>;
  /** One file for the viewer: its text, `image` (a picture, base64: S-DT-9), `binary`, or `too_large` (over 1 MB; a picture, over 20 MB) with its size. Rejects as `filesList` does, and for a folder or a file that is not there. */
  filesRead(sessionId: string, path: string): Promise<FileRead>;
  /** The files whose path contains `query` (ignoring case, at most 300, in path order); nothing for a blank query. */
  filesFind(sessionId: string, query: string): Promise<FileMatches>;

  // ---- database client (S-DB-1, S-DB-2) ----
  /** The saved PostgreSQL connections, sorted by name. Every `db*` command rejects with a `DbError` object (see `dbError.ts`), never a string. */
  dbConnectionsList(): Promise<DbConnection[]>;
  /** Creates (`input.id` null) or edits a connection. `input.password`: `null` keeps the saved one, `""` removes it, other text replaces it. Rejects `invalid` (empty name, host, database or user, port 0, a colour that is not one of the six) and `not_found` (an unknown id). */
  dbConnectionSave(input: DbConnectionInput, acceptUnsafeRole?: boolean): Promise<DbSaveOutcome>;
  /** Copies the connection and its secret inside the core, with writing and agent access off. */
  dbConnectionDuplicate(id: string, name: string): Promise<DbConnection>;
  /** Cached status of every saved connection; never connects to a server. */
  dbConnectionStatus(): Promise<DbConnectionState[]>;
  /** Removes the connection and its saved password. Rejects `not_found` for an unknown id. */
  dbConnectionDelete(id: string): Promise<null>;
  /** "Kiểm tra kết nối": connects with `input` (the saved password when `input.password` is `null` and `input.id` is set) and says who the server sees. Saves nothing. */
  dbConnectionTest(input: DbConnectionInput): Promise<DbServerInfo>;
  /** Fills a connection from a pasted `postgres://` or `postgresql://` URI, its password included. Rejects `invalid` for anything else. Saves nothing. */
  dbParseUri(uri: string): Promise<DbConnectionInput>;
  /** Closes the server connections the app holds open for this connection; not an error when there are none. */
  dbDisconnect(id: string): Promise<null>;
  /** The databases the role may connect to, by name. Connecting sets the connection's `last_used_at`. */
  dbDatabases(connectionId: string): Promise<string[]>;
  /** The schemas of a database: the user's first, then the system ones. */
  dbSchemas(connectionId: string, database: string): Promise<DbSchema[]>;
  dbCatalog(connectionId: string, database: string): Promise<DbCatalog>;
  /** What a schema holds, sorted by name: relations, sequences and routines (overloads share a name; `signature` tells them apart). Rejects `not_found` for a schema that is not there. */
  dbObjects(connectionId: string, database: string, schema: string): Promise<DbObject[]>;
  /** The structure of a table, partitioned table, view, materialized view or foreign table: columns, indexes, constraints, triggers, estimate and size. Any other kind rejects `invalid`. */
  dbTableInfo(connectionId: string, database: string, schema: string, name: string): Promise<DbTableInfo>;
  /** The SQL that recreates an object. `signature` picks one overload of a routine; `null` is fine when there is only one. */
  dbObjectDdl(connectionId: string, database: string, schema: string, name: string, kind: DbObjectKind, signature: string | null): Promise<string>;

  /** Splits SQL into statements with UTF-16 ranges without contacting a database. */
  dbSplit(sql: string): Promise<DbStatement[]>;
  /** Runs a guarded script or returns an EXPLAIN JSON plan. One run may be active per tab. */
  dbRun(tabId: string, connectionId: string, database: string, sql: string, explain: DbExplain | null, prodConfirm?: string | null): Promise<DbRun>;
  /** Fetches up to 1,000 more rows from the last result. Rejects with expired after five idle minutes. */
  dbFetch(tabId: string): Promise<DbPage>;
  /** Cancels the active run, which rejects with cancelled. */
  dbCancel(tabId: string): Promise<null>;
  /** Closes the tab and releases its active run and cursor. */
  dbCloseTab(tabId: string): Promise<null>;
  /** Returns up to 500 history entries, newest first, optionally older than the given entry ID. */
  dbHistory(connectionId: string, limit: number, before: string | null): Promise<DbHistoryEntry[]>;
  /** Reruns one read query as CSV, JSON or Markdown; dbCancel(tabId) stops the export. */
  dbExport(tabId: string, connectionId: string, database: string, sql: string, format: DbExportFormat, path: string): Promise<DbExportDone>;
}
