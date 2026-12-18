import type { SshDraft } from "../bindings/SshDraft";
import type { SshAction } from "../bindings/SshAction";
import type { SshCheck } from "../bindings/SshCheck";
import type { SshProblem } from "../bindings/SshProblem";
import type { DeliveryRow } from "../bindings/DeliveryRow";
import type { DeliveryItem } from "../bindings/DeliveryItem";
import type { ComposerDraft } from "../bindings/ComposerDraft";
import type { DraftKind } from "../bindings/DraftKind";
import type { ChatImage } from "../bindings/ChatImage";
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
import type { BackgroundError } from "../bindings/BackgroundError";
import { BACKGROUND_CHECKER, BACKGROUND_GRADIENT, BACKGROUND_ANIMATED } from "../test/backgroundFixtures";
import type { PtyAttach } from "../bindings/PtyAttach";
import type { PtyInfo } from "../bindings/PtyInfo";
import type { HostViewAttach } from "../bindings/HostViewAttach";
import type { HostViewEvent } from "../bindings/HostViewEvent";
import type { OrcaImportStatus } from "../bindings/OrcaImportStatus";
import type { AddProjectInput } from "../bindings/AddProjectInput";
import type { AddRemoteProjectInput } from "../bindings/AddRemoteProjectInput";
import type { AttachRepoInput } from "../bindings/AttachRepoInput";
import type { AgentEvent } from "../bindings/AgentEvent";
import type { AppInfo } from "../bindings/AppInfo";
import type { RunningWork } from "../bindings/RunningWork";
import type { BranchPlan } from "../bindings/BranchPlan";
import type { DeletePreview } from "../bindings/DeletePreview";
import type { BranchMergeProof } from "../bindings/BranchMergeProof";
import type { SessionDeleteResult } from "../bindings/SessionDeleteResult";
import type { LocalOnlyFiles } from "../bindings/LocalOnlyFiles";
import type { BranchPrefix } from "../bindings/BranchPrefix";
import type { CreateSessionInput } from "../bindings/CreateSessionInput";
import type { GitFileStatus } from "../bindings/GitFileStatus";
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
import type { PermissionMode } from "../bindings/PermissionMode";
import type { Preflight } from "../bindings/Preflight";
import type { Project } from "../bindings/Project";
import type { ProjectRemovalPreview } from "../bindings/ProjectRemovalPreview";
import type { ProjectRemovalResult } from "../bindings/ProjectRemovalResult";
import type { Repo } from "../bindings/Repo";
import type { ProjectKind } from "../bindings/ProjectKind";
import type { ProjectPatch } from "../bindings/ProjectPatch";
import type { Provider } from "../bindings/Provider";
import type { QueuedMessage } from "../bindings/QueuedMessage";
import type { ScanResult } from "../bindings/ScanResult";
import type { ScannedRepo } from "../bindings/ScannedRepo";
import type { SendOutcome } from "../bindings/SendOutcome";
import type { Session } from "../bindings/Session";
import type { SessionPatch } from "../bindings/SessionPatch";
import type { SessionPeek } from "../bindings/SessionPeek";
import type { TabsState } from "../bindings/TabsState";
import type { TabRef } from "../bindings/TabRef";
import type { TabTarget } from "../bindings/TabTarget";
import type { WorkspaceTabs } from "../bindings/WorkspaceTabs";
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
import type { CleanupSettings } from "../bindings/CleanupSettings";
import type { Cause } from "../bindings/Cause";
import type { Reason } from "../bindings/Reason";
import type { DbConnection } from "../bindings/DbConnection";
import type { DbConnectionInput } from "../bindings/DbConnectionInput";
import type { DbSaveOutcome } from "../bindings/DbSaveOutcome";
import type { DbRoleCheck } from "../bindings/DbRoleCheck";
import type { DbConnectionStatus } from "../bindings/DbConnectionStatus";
import type { DbConnectionState } from "../bindings/DbConnectionState";
import type { DbError } from "../bindings/DbError";
import type { DbErrorKind } from "../bindings/DbErrorKind";
import type { DbObject } from "../bindings/DbObject";
import type { DbObjectKind } from "../bindings/DbObjectKind";
import type { DbSchema } from "../bindings/DbSchema";
import type { DbCatalog } from "../bindings/DbCatalog";
import type { DbCatalogRelation } from "../bindings/DbCatalogRelation";
import type { DbServerInfo } from "../bindings/DbServerInfo";
import type { DbSslMode } from "../bindings/DbSslMode";
import type { DbTableInfo } from "../bindings/DbTableInfo";
import type { DbExplain } from "../bindings/DbExplain";
import type { DbExportDone } from "../bindings/DbExportDone";
import type { DbExportFormat } from "../bindings/DbExportFormat";
import type { DbHistoryEntry } from "../bindings/DbHistoryEntry";
import type { DbNotice } from "../bindings/DbNotice";
import type { DbPage } from "../bindings/DbPage";
import type { DbRun } from "../bindings/DbRun";
import type { DbStatement } from "../bindings/DbStatement";
import type { HandoffLabels } from "../bindings/HandoffLabels";
import type { HandoffPreview } from "../bindings/HandoffPreview";
import type { SwitchAgentInput } from "../bindings/SwitchAgentInput";
import type { SwitchBlock } from "../bindings/SwitchBlock";
import type { SwitchResult } from "../bindings/SwitchResult";
import type { SwitchTarget } from "../bindings/SwitchTarget";
import { cleanupEnabled } from "../features/cleanup/enabled";
import { isRemoteWorktree } from "../features/changes/diff";
import { normalizeHexColor, PROJECT_COLORS } from "../features/sidebar/colors";
import { periodDays } from "../features/usage/period";
import { t } from "../i18n";
import type { Api, EventName, EventPayload, SavePathFilter } from "./api";
import { describeError } from "./errorText";
import { FAKE_COMMANDS } from "./fake.commands";
import { defaultProjectWorkflow, defaultSeed, fakeBigSource, noSwitch, statusKey, type FakeDbObject, type FakeDbRows, type Seed } from "./seed";

/** A few of the core's creature names (it has 30): enough for the browser demo, and the same `-2`, `-3` suffix when they run out. */
const FAKE_CREATURES = ["nautilus", "seahorse", "starfish", "coral", "jellyfish", "octopus"];

/** Mirror of `names::slugify`: Vietnamese letters to ASCII, anything else to `-`, at most 40 characters. */
/** S-MD-1, as ChatRuntime: a saved model is a row by its full id or one of its aliases; null is the default row. */
function offeredModel(models: AgentModel[], model: string | null): AgentModel | undefined {
  return models.find(m => model === null ? m.is_default : m.value === model || !!m.aliases?.includes(model));
}

function slugify(text: string): string {
  return text
    .toLowerCase()
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .replace(/đ/g, "d")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 40)
    .replace(/-+$/, "");
}

/** Mirror of `names::branch_name`; the fake has no git user, so `git_username` gives `demo`. */
function branchName(prefix: BranchPrefix, slug: string): string {
  if (prefix === "none") return slug;
  return `${prefix === "git_username" ? "demo" : prefix.custom}/${slug}`;
}

/** Mirror of `repo_name_from_url` in `crates/ac-core/src/projects.rs`: the last segment of a URL or path, without `.git`. */
function repoNameFromUrl(url: string): string | null {
  const last = url.trim().replace(/[/\\]+$/, "").split(/[/:\\]/).pop() ?? "";
  const name = last.endsWith(".git") ? last.slice(0, -4) : last;
  return name === "" ? null : name;
}

/** Mirror of the core's check: not empty, no `<>:"/\|?*` or control characters, not ending in a dot. */
function validProjectName(name: string): boolean {
  return name !== "" && !name.endsWith(".") && !/[<>:"/\\|?*\u0000-\u001f\u007f-\u009f]/.test(name);
}

/** Mirror of `hosts::valid_target` in `crates/ac-core/src/hosts/mod.rs`: `^[A-Za-z0-9][A-Za-z0-9._@-]{0,63}$` for an SSH alias or a container name. */
function validTarget(target: string): boolean {
  return /^[A-Za-z0-9][A-Za-z0-9._@-]{0,63}$/.test(target);
}

/**
 * Mirror of `valid_work_root` in the same file: an absolute POSIX path of at most 4096 bytes, no control character, no
 * `..` segment, and not the root itself (`/`, `//`, `/.`).
 */
function validWorkRoot(folder: string): boolean {
  const segments = folder.split("/");
  return (
    folder.startsWith("/") &&
    new TextEncoder().encode(folder).length <= 4096 &&
    !/[\u0000-\u001f\u007f-\u009f]/.test(folder) &&
    !segments.includes("..") &&
    segments.some(segment => segment !== "" && segment !== ".")
  );
}

/** Mirror of `segments` in `crates/ac-core/src/open.rs`: the segments of an absolute POSIX path as the host reads it; an empty segment (`//`, a trailing `/`) and `.` are nothing. */
function pathSegments(path: string): string[] {
  return path.split("/").filter(segment => segment !== "" && segment !== ".");
}

/** A preflight that ended before it asked the host (`failed` in `hosts/preflight.rs`): nothing was reached, nothing is known. */
function preflightFailed(reason: string): Preflight {
  return {
    ok: false, reachable: false, git: null, claude: null, codex: null,
    signed_in: { claude: null, codex: null }, tmux: null, free_disk_gb: null, reason,
  };
}

/**
 * In-memory `Api`: the browser dev server (`npm --prefix ui run dev`) and every UI test run on it.
 * Each command is appended to `calls`; subscriptions (`on`) and the `emit` helper are not commands, so
 * `calls.at(-1)` always names the last thing a component asked for.
 */
/** Name order of the core's listing (`files.rs`): ignoring case, then as written. */
/** Deep equality of two local-only file lists (S-SB-7), as the core compares the list the user saw with a fresh one. */
/** S-SB-7: what a delete loses when nothing was set: no local-only file, and a worktree Git still reads. */
const emptyDeletePreview = (): DeletePreview => ({ local_files: { paths: [], total: 0, complete: true }, broken: false, uncommitted: [], uncommitted_total: 0 });

function sameLocalFiles(a: LocalOnlyFiles, b: LocalOnlyFiles | undefined): boolean {
  return b !== undefined && a.total === b.total && a.complete === b.complete
    && a.paths.length === b.paths.length && a.paths.every((path, i) => path === b.paths[i]);
}

const byName = (a: string, b: string) => (a.toLowerCase() < b.toLowerCase() ? -1 : a.toLowerCase() > b.toLowerCase() ? 1 : a < b ? -1 : a > b ? 1 : 0);

function dbError(kind: DbErrorKind, message: string): DbError {
  return { kind, message, sqlstate: null, detail: null, hint: null, position: null, rejection: null };
}

const DB_PAGE_SIZE = 1000;
const DB_BUFFER_LIMIT = 10_000;
const DB_PAGE_IDLE_MS = 5 * 60_000;
const DB_TRANSACTION = /^(?:BEGIN|COMMIT|ROLLBACK|SAVEPOINT|RELEASE|START\s+TRANSACTION|SET\s+TRANSACTION|END|ABORT)\b/i;
const DB_READ = /^(?:SELECT|WITH|VALUES|TABLE|SHOW|EXPLAIN|RAISE)$/;
const DB_WITH_WRITE = /^(?:INSERT|UPDATE|DELETE|MERGE)$/i;

type FakeDbCursor = { source: FakeDbRows; offset: number; touchedAt: number };

function splitFakeSql(sql: string): DbStatement[] {
  // ponytail: preview-only splitter. Rust handles the full PostgreSQL grammar and guard.
  const statements: DbStatement[] = [];
  const wordOrDollar = /[a-z_\u0080-\uffff][\w$\u0080-\uffff]*|\$(?:[a-z_\u0080-\uffff][\w\u0080-\uffff]*)?\$/iy;
  let from = -1;
  let to = 0;
  let keyword = "?";
  let withWrite = false;
  let quote = "";
  let escapeString = false;
  const add = () => {
    if (from === -1) return;
    const kind = /^(?:VACUUM|CLUSTER|REINDEX)$/.test(keyword) ? "alone" : DB_READ.test(keyword) && !withWrite ? "read" : "write";
    statements.push({ from, to, keyword, kind });
    from = -1;
    keyword = "?";
    withWrite = false;
  };
  for (let i = 0; i < sql.length; i++) {
    const start = i;
    const char = sql[i]!;
    if (quote) {
      if (escapeString && char === "\\" && i + 1 < sql.length) {
        i++;
      } else if (char === quote) {
        if (sql[i + 1] === quote) i++;
        else {
          quote = "";
          escapeString = false;
        }
      }
    } else if (sql.startsWith("--", i)) {
      const next = sql.slice(i + 2).search(/[\r\n]/); // a line comment ends at CR or LF
      i = next < 0 ? sql.length : i + 2 + next;
      continue;
    } else if (sql.startsWith("/*", i)) {
      // Block comments nest in PostgreSQL.
      let depth = 1;
      for (i += 2; i < sql.length && depth; i++) {
        if (sql.startsWith("/*", i)) { depth++; i++; } else if (sql.startsWith("*/", i)) { depth--; i++; }
      }
      i--;
      continue;
    } else if (char === ";") {
      add();
      continue;
    } else {
      if (/\s/.test(char)) continue;
      wordOrDollar.lastIndex = i;
      const token = wordOrDollar.exec(sql)?.[0];
      if (token?.startsWith("$")) {
        const end = sql.indexOf(token, i + token.length);
        i = end < 0 ? sql.length - 1 : end + token.length - 1;
      } else if (token) {
        if (from === -1) keyword = token.toUpperCase();
        if (keyword === "WITH" && DB_WITH_WRITE.test(token)) withWrite = true;
        i += token.length - 1;
        if (/^e$/i.test(token) && sql[i + 1] === "'") {
          i++;
          quote = "'";
          escapeString = true;
        }
      } else if (char === "'" || char === '"') {
        quote = char;
      }
    }
    if (from === -1) from = start;
    to = i + 1;
  }
  add();
  return statements;
}

function fakeDbRows(source: FakeDbRows, offset: number, limit: number): DbPage["rows"] {
  return Array.from({ length: Math.min(limit, source.count - offset) }, (_, index) => source.row(offset + index));
}

function validatedDbInput(input: DbConnectionInput): DbConnectionInput {
  const clean = { ...input, name: input.name.trim(), host: input.host.trim() };
  for (const field of ["name", "host", "database", "username"] as const) {
    if (!clean[field]) throw dbError("invalid", `${field} must not be empty`);
  }
  if (!Number.isInteger(clean.port) || clean.port < 1 || clean.port > 65535) {
    throw dbError("invalid", "port must be between 1 and 65535");
  }
  if (!PROJECT_COLORS.some(color => color === clean.color)) throw dbError("invalid", "Unknown connection color");
  if (!["none", "dev", "staging", "prod"].includes(clean.environment)) throw dbError("invalid", "Unknown connection environment");
  if (clean.password !== null && Array.from(clean.password).length > 1000) {
    throw dbError("invalid", "password must have at most 1000 characters");
  }
  return clean;
}

const sslModes: ReadonlySet<string> = new Set<DbSslMode>(["disable", "prefer", "require", "verify-ca", "verify-full"]);
const sqlIdentifier = (name: string) => `"${name.replaceAll('"', '""')}"`;

function tableDdl(qualified: string, info: DbTableInfo): string {
  const columns = info.columns.map(col => {
    const value = col.default === null ? "" : col.default.startsWith("GENERATED ") ? ` ${col.default}` : ` DEFAULT ${col.default}`;
    return `${sqlIdentifier(col.name)} ${col.data_type}${value}${col.nullable ? "" : " NOT NULL"}`;
  });
  const constraints = info.constraints.map(c => `CONSTRAINT ${sqlIdentifier(c.name)} ${c.definition}`);
  const create = `CREATE TABLE ${qualified} (\n  ${[...columns, ...constraints].join(",\n  ")}\n);`;
  const indexes = info.indexes.filter(i => !info.constraints.some(c => c.name === i.name));
  return [create, ...indexes.map(i => `${i.definition};`), ...info.triggers.map(t => `${t.definition};`)].join("\n");
}

// Only saved routes and trust survive reopening the same in-memory database.
const sshState = new WeakMap<Seed, { tuples: Map<string, string>; pins: Set<string> }>();

const HOST_HISTORY = 4 * 1024 * 1024;
const HOST_VIEW_CREDIT = 512 * 1024;

interface FakeHostView {
  identity: HostViewAttach;
  send(event: HostViewEvent): void;
  sent: bigint;
  acked: bigint;
  paused: boolean;
  snapshot?: { end: bigint; data: Uint8Array; at: number };
}

interface FakeHostedTerminal {
  terminal: string;
  seq: bigint;
  bytes: Uint8Array;
  views: Map<string, FakeHostView>;
  exit?: { code: number | null };
}

function hostSequence(value: string): bigint {
  if (!/^(0|[1-9]\d{0,19})$/.test(value)) throw new Error("[invalid] Invalid terminal sequence");
  const seq = BigInt(value);
  if (seq >= (1n << 64n)) throw new Error("[invalid] Invalid terminal sequence");
  return seq;
}

export class FakeApi implements Api {
  private newWslDistro(name: string): import("../bindings/Distro").Distro {
    if (!/^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/.test(name) || name.includes("..")) throw new Error("[invalid] distro_name");
    if (this.seed.wslDistros?.some(d => d.name.toLowerCase() === name.toLowerCase())) throw new Error("[conflict] distro_exists");
    return { name, state: "stopped", version: 2, isDefault: false, hostId: null, sessions: 0, working: 0 };
  }
  private wslJob(kind: "distro_export" | "distro_import" | "distro_clone", distro: import("../bindings/Distro").Distro, complete: () => void): import("../bindings/OpJob").OpJob {
    this.wslGuard(distro);
    const job: import("../bindings/OpJob").OpJob = { id: crypto.randomUUID(), kind, hostId: null, distro: distro.name, phase: "running", bytesDone: null, elapsedS: 0, error: null, backupId: null };
    (this.seed.opsJobs ??= []).push(job);
    setTimeout(() => {
      if (job.phase !== "running") return;
      complete();
      job.phase = "done";
    }, 0);
    return job;
  }
  async wslExport(name: string, folder: string | null): Promise<import("../bindings/OpJob").OpJob> {
    this.log("wslExport");
    const distro = this.wslDistro(name);
    const id = crypto.randomUUID();
    const job = this.wslJob("distro_export", distro, () => {
      (this.seed.backups ??= []).unshift({ id, hostId: distro.hostId, hostName: distro.name, kind: "distro", reason: "manual",
        path: `${folder ?? `${this.seed.wslDataDir ?? "C:/demo"}/backups/wsl`}/${distro.name}-${id}.tar`, bytes: 0, complete: true, createdAt: new Date().toISOString(), worktrees: [] });
    });
    job.backupId = id;
    return structuredClone(job);
  }
  async wslImport(name: string, _tarPath: string, _folder: string | null): Promise<import("../bindings/OpJob").OpJob> {
    this.log("wslImport");
    const distro = this.newWslDistro(name);
    return structuredClone(this.wslJob("distro_import", distro, () => { (this.seed.wslDistros ??= []).push(distro); }));
  }
  async wslClone(source: string, name: string): Promise<import("../bindings/OpJob").OpJob> {
    this.log("wslClone");
    const sourceDistro = this.wslDistro(source);
    const distro = this.newWslDistro(name);
    this.wslGuard(sourceDistro);
    const job = this.wslJob("distro_clone", distro, () => { (this.seed.wslDistros ??= []).push(distro); this.wslCloneSources.delete(job.id); });
    this.wslCloneSources.set(job.id, sourceDistro.name.toLowerCase());
    return structuredClone(job);
  }
  private wslCloneSources = new Map<string, string>();
  async wslDistros(): Promise<import("../bindings/Distro").Distro[]> {
    this.log("wslDistros");
    return structuredClone((this.seed.wslDistros ?? []).map(distro => ({ ...distro, ...this.wslCounts(distro) })));
  }
  private wslCounts(distro: import("../bindings/Distro").Distro) {
    const sessions = this.sessions.filter(s => s.host_id === (distro.hostId ?? `wsl:${distro.name}`) && !["exited", "error"].includes(s.state));
    return { sessions: sessions.length, working: sessions.filter(s => ["starting", "working", "needs_permission"].includes(s.state)).length };
  }
  private wslDistro(name: string): import("../bindings/Distro").Distro {
    if (!/^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/.test(name) || name.includes("..")) throw new Error("[invalid] distro_name");
    const distro = this.seed.wslDistros?.find(d => d.name.toLowerCase() === name.toLowerCase());
    if (!distro) throw new Error("[not_found] not found: distro");
    return distro;
  }
  private wslGuard(distro: import("../bindings/Distro").Distro): void {
    const hostId = distro.hostId ?? `wsl:${distro.name}`;
    const working = this.sessions.filter(s => s.host_id === hostId && ["starting", "working", "needs_permission"].includes(s.state)).map(s => s.id);
    const opRunning = this.seed.opsJobs?.find(j => j.phase === "running" && (j.hostId === hostId || j.distro?.toLowerCase() === distro.name.toLowerCase() || this.wslCloneSources.get(j.id) === distro.name.toLowerCase()))?.kind ?? null;
    const reboot = this.reboots.get(hostId);
    if (working.length || opRunning || (reboot && !reboot.finished)) {
      throw new Error(`[host_busy] ops_busy:${JSON.stringify({ working, opRunning, held: !!reboot && !reboot.finished })}`);
    }
  }
  async wslStart(name: string): Promise<void> {
    this.log("wslStart", name);
    const distro = this.wslDistro(name);
    if (distro.state !== "stopped") throw new Error("[conflict] distro_not_stopped");
    this.wslGuard(distro);
    distro.state = "running";
  }
  async wslStop(name: string, confirmedSessions: number, backupId: string | null): Promise<void> {
    this.log("wslStop");
    const distro = this.wslDistro(name);
    if (distro.state !== "running") throw new Error("[conflict] distro_not_running");
    this.wslGuard(distro);
    if (confirmedSessions !== this.wslCounts(distro).sessions) throw new Error("[conflict] count_changed");
    if (backupId !== null) {
      const backup = this.seed.backups?.find(b => b.id === backupId);
      const age = backup ? Date.now() - Date.parse(backup.createdAt) : NaN;
      if (backup?.worktrees.some((w) => w.statusSkipped)) throw new Error("[conflict] backup_has_skipped");
      if (!backup?.complete || backup.hostId !== (distro.hostId ?? `wsl:${distro.name}`) || !(age >= 0 && age <= 600_000)) throw new Error("[conflict] backup_not_usable");
    }
    distro.state = "stopped";
    const affected = this.sessions.filter(s => s.host_id === distro.hostId && s.mode === "terminal" && !["exited", "error"].includes(s.state));
    for (const session of affected) {
      this.seed.lostEntries = this.seed.lostEntries.filter(e => e.sessionId !== session.id);
      this.seed.lostEntries.push({ sessionId: session.id, hostId: session.host_id, teamLeadId: session.team?.role === "worker" ? session.team.lead_id : null, reason: "wsl_stopped", foundAt: new Date().toISOString(), conversation: null });
      this.dismissedLost.delete(session.id);
    }
    if (affected.length) this.emit("lost-changed", null);
  }
  async backupNeed(hostId: string, action: import("../bindings/OpKind").OpKind): Promise<import("../bindings/BackupNeed").BackupNeed> {
    this.log("backupNeed", hostId, action);
    const host = this.seed.hosts.find(h => h.id === hostId);
    return host?.enabled && (host.kind === "ssh" || host.kind === "wsl") &&
      ["distro_stop", "cleanup", "reboot"].includes(action) && this.seed.dirtyBackupHosts?.includes(hostId) ? "offered" : "none";
  }
  async backupCreate(hostId: string, reason: import("../bindings/BackupReason").BackupReason): Promise<import("../bindings/OpJob").OpJob> {
    this.log("backupCreate", hostId, reason);
    const host = this.seed.hosts.find(h => h.id === hostId);
    if (!host?.enabled || !(host.kind === "ssh" || host.kind === "wsl")) throw new Error("[invalid] backup_host_unsupported");
    const id = crypto.randomUUID();
    const job: import("../bindings/OpJob").OpJob = { id: crypto.randomUUID(), kind: "backup", hostId, distro: null, phase: "running", bytesDone: null, elapsedS: 0, error: null, backupId: id };
    (this.seed.opsJobs ??= []).push(job);
    // Complete the fake job before publishing the backup, matching the core's complete-only transition.
    job.phase = "done";
    (this.seed.backups ??= []).unshift({ id, hostId, hostName: host?.name ?? hostId, kind: "work", reason,
      path: `C:/demo/backups/${id}`, bytes: 0, complete: true, createdAt: new Date().toISOString(), worktrees: [] });
    return structuredClone(job);
  }
  async backupList(): Promise<import("../bindings/Backup").Backup[]> {
    this.log("backupList");
    return structuredClone(this.seed.backups ?? []).sort((a, b) => b.createdAt.localeCompare(a.createdAt));
  }
  async backupDelete(id: string): Promise<void> {
    this.log("backupDelete", id);
    this.seed.backups = (this.seed.backups ?? []).filter(b => b.id !== id);
  }
  async provisionCheck(hostId: string): Promise<import("../bindings/ProvisionReport").ProvisionReport> {
    this.log("provisionCheck");
    const host = this.seed.hosts.find(h => h.id === hostId);
    if (!host?.enabled || !["wsl", "ssh"].includes(host.kind)) throw new Error("[invalid] provision_host");
    const report = this.seed.provisionReports?.[hostId];
    if (report) return structuredClone(report);
    const keys: import("../bindings/ProvisionKey").ProvisionKey[] = ["git", "tmux", "work_root", "git_identity", "claude", "codex", "claude_signed_in", "codex_signed_in", "disk", "apt", "sudo"];
    return { hostId, ready: false, items: keys.map(key => ({ key, state: "unknown", detail: null, fixable: false, copyCommand: null })) };
  }
  private provisionPtys = new Map<string, { hostId: string; items: import("../bindings/ProvisionKey").ProvisionKey[] }>();
  async provisionTerminal(hostId: string, items: import("../bindings/ProvisionKey").ProvisionKey[], cols: number, rows: number, onData: (data: string) => void): Promise<string> {
    this.log("provisionTerminal");
    if (!items.length || items.some(key => !["git", "tmux", "work_root"].includes(key))) throw new Error("[invalid] provision_key");
    const host = this.seed.hosts.find(h => h.id === hostId);
    if (!host?.enabled || !["wsl", "ssh"].includes(host.kind) || !host.work_root || !validWorkRoot(host.work_root)) throw new Error("[invalid] provision_host");
    if (host.kind === "wsl" && this.seed.wslDistros?.find(d => d.name === host.distro)?.state !== "running") throw new Error("[invalid] provision_host");
    const working = this.sessions.filter(s => s.host_id === hostId && ["starting", "working", "needs_permission"].includes(s.state)).map(s => s.id);
    const opRunning = this.seed.opsJobs?.find(j => j.hostId === hostId && j.phase === "running")?.kind ?? null;
    const held = Array.from(this.provisionPtys.values()).some(pty => pty.hostId === hostId) || !!this.reboots.get(hostId) && !this.reboots.get(hostId)!.finished;
    if (working.length || opRunning || held) throw new Error(`[host_busy] ops_busy:${JSON.stringify({ working, opRunning, held })}`);
    const limit = this.seed.settings.terminal.max_terminals;
    if (this.ptys.size >= limit) throw new Error(`[terminal_limit] Too many terminals open (limit ${limit}). Close one or raise the limit in Settings.`);
    const key = `host-provision:${crypto.randomUUID()}`;
    this.provisionPtys.set(key, { hostId, items: [...items] });
    this.ptys.set(key, onData);
    this.ptyInfos.set(key, { id: key, pid: null, started_at: new Date().toISOString(), title: null, hosted: false, unjobbed: false, history_error: false });
    onData("provision ready\r\n");
    return key;
  }
  async opsJobs(): Promise<import("../bindings/OpJob").OpJob[]> {
    this.log("opsJobs");
    return structuredClone(this.seed.opsJobs ?? []);
  }
  async placementSuggest(agent: import("../bindings/AgentKind").AgentKind, repoId: string): Promise<import("../bindings/HostChoice").HostChoice[]> {
    this.log("placementSuggest", agent, repoId);
    const repo = this.seed.projects.flatMap(p => p.repos).find(r => r.id === repoId);
    if (!repo) throw new Error(`[not_found] not found: repo ${repoId}`);
    const choices = this.seed.placement ?? this.seed.hosts.map((host): import("../bindings/HostChoice").HostChoice => host.id === "local"
      ? { hostId: "local", cpuPct: 18, freeRamMb: 9200, freeDiskGb: 120, blocked: null, suggested: true }
      : { hostId: host.id, cpuPct: null, freeRamMb: null, freeDiskGb: null, blocked: host.enabled ? "no_reading" : "disabled", suggested: false });
    return structuredClone(repo.path ? choices : choices.map(choice => choice.hostId === "local"
      ? { ...choice, freeDiskGb: null, blocked: "no_repo_mapping" as const, suggested: false } : choice));
  }
  private diskReports = new Map<string, import("../bindings/DiskReport").DiskReport>();
  async diskScan(hostId: string): Promise<import("../bindings/OpJob").OpJob> {
    this.log("diskScan", hostId);
    const host = this.seed.hosts.find(h => h.id === hostId);
    if (!host?.enabled || !["wsl", "ssh"].includes(host.kind)) throw new Error("[invalid] disk_scan_host");
    if (!host.work_root || !validWorkRoot(host.work_root)) throw new Error("[invalid] disk_scan_work_root");
    const found = this.seed.diskScans?.[hostId];
    const report: import("../bindings/DiskReport").DiskReport = found ? structuredClone(found) : { hostId, ok: true, complete: true, scannedAt: "", top: [], cleanable: [], cleanableKb: 0 };
    report.scannedAt = new Date().toISOString();
    this.diskReports.set(hostId, report);
    const job: import("../bindings/OpJob").OpJob = { id: crypto.randomUUID(), kind: "disk_scan", hostId, distro: null, phase: "done", bytesDone: null, elapsedS: 0, error: null, backupId: null };
    (this.seed.opsJobs ??= []).push(job);
    return structuredClone(job);
  }
  async diskReport(hostId: string): Promise<import("../bindings/DiskReport").DiskReport | null> {
    this.log("diskReport", hostId);
    return structuredClone(this.diskReports.get(hostId) ?? null);
  }
  async diskCleanup(hostId: string, items: import("../bindings/CleanupItem").CleanupItem[], confirmedKb: number, backupId: string | null): Promise<import("../bindings/CleanupReport").CleanupReport> {
    this.log("diskCleanup", hostId, items, confirmedKb, backupId);
    const scan = this.diskReports.get(hostId);
    if (!items.length || new Set(items.map(item => item.path)).size !== items.length) throw new Error("[invalid] cleanup_items");
    if (!scan || Date.now() - Date.parse(scan.scannedAt) > 10 * 60_000) throw new Error("[conflict] cleanup_scan_stale");
    const picked = items.map(item => scan.cleanable.find(c => c.path === item.path && c.category === item.category));
    if (picked.some(item => !item)) throw new Error("[conflict] cleanup_not_scanned");
    const deleted = picked as import("../bindings/BigItem").BigItem[];
    const freedKb = deleted.reduce((sum, item) => sum + item.kb, 0);
    if (freedKb !== confirmedKb) throw new Error("[conflict] cleanup_total_changed");
    // Like the core: the scan is used up, the next cleanup needs a new one.
    this.diskReports.delete(hostId);
    return structuredClone({ hostId, complete: true, deleted, skipped: [], freedKb });
  }
  async devServers(hostId: string): Promise<import("../bindings/DevServer").DevServer[]> {
    this.log("devServers", hostId);
    if (hostId !== "local" && !this.seed.hosts.some(h => h.id === hostId)) throw new Error(`[not_found] not found: host ${JSON.stringify(hostId)}`);
    return structuredClone((this.seed.devServers ?? []).filter(server => server.hostId === hostId));
  }
  async opsJobCancel(id: string): Promise<void> {
    this.log("opsJobCancel", id);
    const job = this.seed.opsJobs?.find(job => job.id === id);
    if (job?.phase === "running") job.phase = "cancelled";
  }
  private restored = new Set<string>();
  private dismissedLost = new Set<string>();

  private clearLostEntries(ids: string[]): boolean {
    const count = this.seed.lostEntries.length;
    const targets = new Set(ids);
    this.seed.lostEntries = this.seed.lostEntries.filter(entry => !targets.has(entry.sessionId));
    for (const id of targets) this.dismissedLost.delete(id);
    return this.seed.lostEntries.length !== count;
  }

  async lostRestore(sessionIds: string[], freshAgent: boolean): Promise<import("../bindings/RestoreResult").RestoreResult[]> {
    this.log("lostRestore", sessionIds, freshAgent);
    const before = this.seed.lostEntries.length;
    const results = sessionIds.map(sessionId => {
      const entry = this.seed.lostEntries.find(e => e.sessionId === sessionId);
      const configured = this.seed.restoreOutcomes[sessionId];
      let outcome: import("../bindings/RestoreOutcome").RestoreOutcome;
      // Same order as Rust (recovery/mod.rs restore_with): the session row first, then the ledger, then the lost mark.
      if (!this.sessions.some(s => s.id === sessionId)) outcome = { kind: "Failed", reason: "session_not_found" };
      else if (this.restored.has(sessionId)) outcome = { kind: "AlreadyRunning" };
      else if (!entry) outcome = { kind: "Failed", reason: "session_not_lost" };
      else outcome = configured ?? (entry.conversation === true || freshAgent
        ? { kind: "Restored" } : { kind: "NoConversation" });
      const canRecord = outcome.kind === "Restored" || outcome.kind === "AlreadyRunning";
      if (canRecord || outcome.kind === "StartedNotRecorded") {
        this.restored.add(sessionId);
      }
      if (canRecord && configured?.kind !== "StartedNotRecorded") {
        this.seed.lostEntries = this.seed.lostEntries.filter(e => e.sessionId !== sessionId);
        this.dismissedLost.delete(sessionId);
      }
      return structuredClone({ sessionId, outcome });
    });
    if (this.seed.lostEntries.length !== before) this.emit("lost-changed", null);
    return results;
  }
  private tmuxSession(id: string): Session {
    const session = this.sessionById(id);
    const host = this.seed.hosts.find(h => h.id === session.host_id);
    if (session.mode !== "terminal" || !host?.enabled || host.kind === "local" || !session.worktree || session.team) {
      throw new Error("[remote_tmux_terminal_missing] This session has no remote tmux terminal");
    }
    return session;
  }

  async sessionScroll(id: string, op: import("../bindings/ScrollOp").ScrollOp, lines: number): Promise<import("../bindings/ScrollState").ScrollState> {
    // Same clamp 1..=500 as Rust (`lines.clamp(1, 500)`); the call records the applied count.
    this.log("sessionScroll", id, op, Math.min(500, Math.max(1, Math.trunc(lines) || 1)));
    this.tmuxSession(id);
    const state = this.seed.scrollStates[id] ?? { in_copy_mode: false, alternate: false };
    // Like Rust: Exit leaves copy-mode even on the alternate screen; nothing enters it there.
    if (op === "exit") state.in_copy_mode = false;
    else if (!state.alternate) state.in_copy_mode = true;
    this.seed.scrollStates[id] = state;
    return structuredClone(state);
  }

  async sessionClearHistory(id: string): Promise<void> {
    this.log("sessionClearHistory", id);
    this.tmuxSession(id);
  }
  async lostList(includeDismissed = false): Promise<import("../bindings/LostEntry").LostEntry[]> {
    this.log("lostList");
    return structuredClone(this.seed.lostEntries.filter(e => (includeDismissed || !this.dismissedLost.has(e.sessionId)) && this.sessions.some(s => s.id === e.sessionId))).sort((a, b) =>
      a.hostId.localeCompare(b.hostId) || a.foundAt.localeCompare(b.foundAt));
  }

  async rebootCheck(hostId: string): Promise<import("../bindings/RebootCheck").RebootCheck> {
    this.log("rebootCheck", hostId);
    const host = this.seed.hosts.find(h => h.id === hostId);
    if (!host) throw new Error(`[not_found] not found: host ${JSON.stringify(hostId)}`);
    const refused = host.kind !== "ssh" ? "ssh_only" : !host.enabled ? "host_disabled" : null;
    const base: import("../bindings/RebootCheck").RebootCheck = {
      hostId, allowed: false, reason: refused, permission: "unknown", sudoersHint: null,
      sessions: [], working: [], liveTmux: 0, dirty: [], rebootRequired: null,
      updates: null, securityUpdates: null, checkedAtMs: Math.floor(performance.now()),
    };
    if (refused) return base;
    const sessions = this.sessions.filter(s => s.host_id === hostId);
    const details = structuredClone(this.seed.rebootCheck);
    const reason = details.permission === "root" || details.permission === "sudo" ? null
      : details.permission === "sudo_needs_password" ? "sudo_needs_password"
      : details.permission === "denied" ? "permission_denied" : "permission_unknown";
    return { ...base, ...details, allowed: reason === null, reason,
      sessions: sessions.map(s => s.id), working: sessions.filter(s => s.state === "working").map(s => s.id) };
  }

  private reboots = new Map<string, { status: import("../bindings/Maintenance").Maintenance; next: import("../bindings/Phase").Phase[]; finished: boolean; stopFollow: boolean }>();
  private rebootStarting = new Set<string>();
  async rebootStart(hostId: string, typedName: string, mode: import("../bindings/WaitMode").WaitMode): Promise<import("../bindings/Maintenance").Maintenance> {
    const host = this.seed.hosts.find(h => h.id === hostId);
    if (!host) throw new Error(`[not_found] not found: host ${JSON.stringify(hostId)}`);
    if (host.kind !== "ssh" || !host.enabled || typedName.trim() !== host.name) {
      throw new Error("[invalid] reboot_name_or_host_invalid");
    }
    const active = this.reboots.get(hostId);
    if (this.rebootStarting.has(hostId) || (active && !active.finished)) throw new Error("[conflict] reboot_running");
    this.rebootStarting.add(hostId);
    const status: import("../bindings/Maintenance").Maintenance = {
      hostId, phase: "waiting", mode: structuredClone(mode), working: [], waitedS: 0, sinceSendS: null, error: null, askedAgain: false,
    };
    const run = { status, next: [] as import("../bindings/Phase").Phase[], finished: false, stopFollow: false };
    this.reboots.set(hostId, run);
    try {
      const check = await this.rebootCheck(hostId);
      if (status.phase === "cancelled") return structuredClone(status);
      if (!check.allowed) throw new Error("reboot_refused");
      const working = this.sessions.filter(s => s.host_id === hostId && ["starting", "working", "needs_permission", "sleeping", "disconnected"].includes(s.state)).map(s => s.id);
      if ("Now" in mode && mode.Now.confirmed_cut !== working.length) throw new Error("[invalid] reboot_confirmation_changed");
      if ("AfterTurns" in mode && (mode.AfterTurns.max_wait_min < 1 || mode.AfterTurns.max_wait_min > 240)) throw new Error("[invalid] reboot_mode_invalid");
      status.working = working;
      run.next = [...(this.seed.rebootPhases ?? ["following", "back"])];
      return structuredClone(status);
    } catch (error) {
      if (status.phase === "cancelled") return structuredClone(status);
      status.phase = "failed";
      run.finished = true;
      throw error;
    } finally {
      this.rebootStarting.delete(hostId);
      if (status.phase === "cancelled") run.finished = true;
    }
  }
  async rebootCancel(hostId: string): Promise<void> {
    const run = this.reboots.get(hostId);
    if (run && ["waiting", "sending", "following"].includes(run.status.phase)) {
      if (run.status.sinceSendS !== null) {
        run.stopFollow = true;
        run.status.error = "reboot_already_sent";
      } else {
        run.status.phase = "cancelled";
        run.finished = !this.rebootStarting.has(hostId);
      }
      run.next = [];
    }
  }
  async rebootStatus(hostId: string): Promise<import("../bindings/Maintenance").Maintenance | null> {
    const run = this.reboots.get(hostId);
    if (!run) return null;
    if (run.stopFollow) run.finished = true;
    const next = run.next.shift();
    if (next) run.status.phase = next;
    if (run.status.phase === "following") run.status.sinceSendS = 0;
    if (!["waiting", "sending", "following"].includes(run.status.phase)) run.finished = true;
    return structuredClone(run.status);
  }
  // M13-T16: no process text enters the fake call log.
  async sessionSetLimits(id: string, limits: import("../bindings/SessionLimits").SessionLimits): Promise<Session> {
    this.log("sessionSetLimits", id, limits);
    return this.setLimits(id, limits, false);
  }
  async teamSetLimits(leadId: string, limits: import("../bindings/SessionLimits").SessionLimits): Promise<Session> {
    this.log("teamSetLimits", leadId, limits);
    return this.setLimits(leadId, limits, true);
  }
  private setLimits(id: string, limits: import("../bindings/SessionLimits").SessionLimits, team: boolean): Session {
    const session = this.sessionById(id);
    if (team && session.team?.role !== "lead") throw new Error("[session_is_not_team_lead] Session is not a team lead");
    for (const value of [limits.ram_mb, limits.cpu_pct]) {
      if (value !== null && (!Number.isInteger(value) || value < 0 || value > 4294967295)) throw new Error("[invalid] Invalid limit");
    }
    const normalized = { ram_mb: limits.ram_mb || null, cpu_pct: limits.cpu_pct || null };
    if (team) session.team_limits = normalized;
    else session.limits = normalized;
    session.updated_at = new Date().toISOString();
    this.emit("session-changed", structuredClone(session));
    return structuredClone(session);
  }
  async watchdogReport(hostId: string): Promise<import("../bindings/WatchdogReport").WatchdogReport> {
    this.log("watchdogReport", hostId);
    const host = this.seed.hosts.find(h => h.id === hostId);
    if (!host) throw new Error(`[not_found] not found: host ${JSON.stringify(hostId)}`);
    const unknown = { hostId, ok: false, procs: [], owner: [], findings: [], skipped: 0 };
    // The core keeps a report for this computer too: only the limit findings of its sessions (no process scan).
    if (host.kind === "local") return this.seed.settings.hosts_ops.watchdog.off_hosts.includes(hostId) ? unknown : structuredClone({
      hostId, ok: true, procs: [], owner: [], skipped: 0,
      findings: this.seed.watchdogReport.findings.filter(f => f.sessionId && this.sessions.find(s => s.id === f.sessionId)?.host_id === "local"),
    });
    if (!["ssh", "wsl"].includes(host.kind) || !host.enabled || this.seed.settings.hosts_ops.watchdog.off_hosts.includes(hostId)) return unknown;
    return structuredClone({ ...this.seed.watchdogReport, hostId });
  }

  private readonly watchdogStopped = new Map<string, {
    at: number;
    survivors: import("../bindings/ProcIdentity").ProcIdentity[];
  }>();
  private readonly watchdogFrozen = new Map<string, Set<number>>();

  async watchdogAct(hostId: string, target: import("../bindings/WatchTarget").WatchTarget, action: import("../bindings/WatchAction").WatchAction): Promise<import("../bindings/ActReport").ActReport> {
    this.log("watchdogAct", hostId, target, action);
    const host = this.seed.hosts.find(h => h.id === hostId);
    if (!host) throw new Error(`[not_found] not found: host ${JSON.stringify(hostId)}`);
    const report: import("../bindings/ActReport").ActReport = { signalled: [], skipped_changed: [], refused: [], still_alive_after_stop: null };
    if (host.kind === "local") {
      if (action !== "stop" || target.kind !== "session") throw new Error("[watchdog_local_unsupported] không hỗ trợ trên máy này");
      if (this.sessionById(target.session_id).host_id !== hostId) throw new Error("[invalid] watchdog session belongs to another host");
      await this.sessionSleep(target.session_id);
      report.still_alive_after_stop = false;
      return report;
    }
    if (host.kind !== "ssh" && host.kind !== "wsl") throw new Error("[invalid] watchdog action requires an Ubuntu host");

    const configuredScan = this.seed.watchdogReport;
    const scan = configuredScan.ok && host.enabled && !this.seed.settings.hosts_ops.watchdog.off_hosts.includes(hostId) ? configuredScan : null;
    const owners = new Map(scan?.owner);
    const procs = new Map(scan?.procs.map(p => [p.pid, p]));
    const current = target.kind === "process" ? [target.pid] :
      (scan?.owner ?? []).filter(([, owner]) => owner === target.session_id).map(([pid]) => pid);
    const seen = target.kind === "process" ? [target] : [...target.procs].sort((a, b) => a.pid - b.pid);
    const key = JSON.stringify([hostId, target.kind, target.kind === "session" ? target.session_id : null,
      seen.map(p => [p.pid, p.start_ticks, p.fingerprint])]);
    const stopped = this.watchdogStopped.get(key);
    const matches = (seen: import("../bindings/ProcIdentity").ProcIdentity) => {
      const proc = procs.get(seen.pid);
      return proc?.startTicks === seen.start_ticks && proc.fingerprint === seen.fingerprint;
    };
    if (action === "force_stop" && stopped) {
      if (Date.now() - stopped.at < 10_000) {
        report.refused = seen.map(p => p.pid);
        return report;
      }
      for (const p of stopped.survivors) {
        (matches(p) ? report.signalled : report.skipped_changed).push(p.pid);
      }
      stopped.survivors = stopped.survivors.filter(p => !report.signalled.includes(p.pid));
      if (!stopped.survivors.length) this.watchdogStopped.delete(key);
    } else {
      const currentPids = new Set(current);
      if (!seen.length || seen.length !== currentPids.size || new Set(seen.map(p => p.pid)).size !== seen.length ||
          seen.some(p => p.pid <= 1 || !currentPids.has(p.pid) || !owners.has(p.pid) || !matches(p))) {
        throw new Error("[watchdog_processes_changed] The processes changed. Review them and try again.");
      }
      if (action === "force_stop") report.refused = current;
      else report.signalled = current;
    }

    const survivors = new Set<number>();
    if (action === "stop" && report.signalled.length) {
      for (const pid of report.signalled) {
        if (this.seed.watchdogStopSurvivors?.includes(pid)) survivors.add(pid);
      }
      if (survivors.size) {
        this.watchdogStopped.set(key, { at: Date.now(), survivors: seen.filter(p => survivors.has(p.pid))
          .map(({ pid, start_ticks, fingerprint }) => ({ pid, start_ticks, fingerprint })) });
      }
      report.still_alive_after_stop = survivors.size > 0;
    }
    const affected = new Set<string>();
    for (const pid of report.signalled) {
      if (survivors.has(pid)) continue;
      const owner = target.kind === "session" ? target.session_id : owners.get(pid);
      if (owner === undefined) continue;
      const frozen = this.watchdogFrozen.get(owner) ?? new Set<number>();
      if (action === "freeze") frozen.add(pid);
      else frozen.delete(pid);
      if (frozen.size) this.watchdogFrozen.set(owner, frozen);
      else this.watchdogFrozen.delete(owner);
      affected.add(owner);
    }
    for (const session of this.sessions.filter(s => s.host_id === hostId && affected.has(s.id))) {
      if (this.watchdogFrozen.has(session.id)) session.watchdog_frozen = true;
      else delete session.watchdog_frozen;
      this.emit("session-changed", structuredClone(session));
    }
    return report;
  }

  async lostDismiss(sessionIds: string[]): Promise<void> {
    this.log("lostDismiss", sessionIds);
    const before = this.dismissedLost.size;
    for (const id of sessionIds) {
      if (this.seed.lostEntries.some(e => e.sessionId === id) && this.sessions.some(s => s.id === id)) this.dismissedLost.add(id);
    }
    if (this.dismissedLost.size !== before) this.emit("lost-changed", null);
  }
  readonly monitorLeases = new Map<string, number>();

  async monitorSnapshot(): Promise<HostSnapshot[]> {
    this.log("monitorSnapshot");
    return structuredClone(this.seed.monitorSnapshots);
  }

  async monitorHistory(hostId: string): Promise<Sample[]> {
    this.log("monitorHistory", hostId);
    return structuredClone(this.seed.monitorHistory[hostId] ?? []);
  }

  async monitorSessions(): Promise<SessionUsage[]> {
    this.log("monitorSessions");
    return structuredClone(this.seed.monitorSessions);
  }

  async hostInfo(hostId: string): Promise<HostInfo> {
    this.log("hostInfo", hostId);
    if (hostId !== "local") throw new Error("[invalid] host info is only available for this computer for now");
    return structuredClone(this.seed.localHostInfo);
  }

  async monitorWatch(hostId: string): Promise<void> {
    this.log("monitorWatch", hostId);
    this.monitorLeases.set(hostId, Date.now() + 30_000);
  }

  async monitorReopen(hostId: string): Promise<void> {
    this.log("monitorReopen", hostId);
    if (!this.seed.hosts.some(h => h.id === hostId)) throw new Error("Host not found");
    this.monitorLeases.set(hostId, Date.now() + 30_000);
    this.seed.monitorSnapshots = this.seed.monitorSnapshots.filter(s => s.host_id !== hostId);
  }

  async sessionReconnectStop(id: string): Promise<void> {
    this.log("sessionReconnectStop", id);
    const session = this.sessionById(id);
    session.reconnect = null;
    this.emit("session-changed", structuredClone(session));
  }
  private sessionsCreated = 0;
  private readonly trackingSince = new Date().toISOString();
  private readonly reportedAgentModels = new Map<AgentKind, Map<string, AgentModel>>();

  async agentModels(agent: AgentKind): Promise<AgentModel[]> {
    this.log("agentModels", agent);
    if (agent === "blank") return [];
    const reported = this.reportedAgentModels.get(agent) ?? new Map<string, AgentModel>();
    this.reportedAgentModels.set(agent, reported);
    for (const session of this.sessions) {
      if (session.agent === agent) {
        for (const model of this.seed.modelsBySession?.[session.id] ?? []) reported.set(model.value, structuredClone(model));
      }
    }
    // Same offline aliases / recorded Codex ids as ChatRuntime::agent_models.
    const defaults = agent === "claude"
      ? [["default", "Default"], ["sonnet", "Sonnet"], ["opus", "Opus"], ["haiku", "Haiku"]] as const
      : [["gpt-6-luna", "gpt-6-luna"], ["gpt-6.1-sol", "gpt-6.1-sol"]] as const;
    const models = new Map<string, AgentModel>(defaults.map(([value, display_name]) => [value, {
      value, display_name, supported_efforts: [], default_effort: null, is_default: value === "default",
    }]));
    for (const [value, model] of [...reported].sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0)) models.set(value, model);
    // An alias a reported row runs is that row (S-MD-1).
    const covered = new Set([...models.values()].flatMap(m => m.aliases ?? []));
    return structuredClone([...models.values()].filter(m => !covered.has(m.value)));
  }
  orcaImport: Omit<OrcaImportStatus, "accounts"> = { detected: false, claude: 0, codex: 0 };

  async syncOrcaAccounts(): Promise<OrcaImportStatus> {
    this.log("syncOrcaAccounts");
    if (!this.seed.settings.orca_import_enabled) {
      const removed = new Set(this.seed.accounts.filter(a => a.source === "orca").map(a => a.id));
      this.seed.accounts = this.seed.accounts.filter(a => !removed.has(a.id));
      this.seed.usage = this.seed.usage.filter(reading => !removed.has(reading.account_id));
      for (const session of this.seed.sessions) if (session.account_id && removed.has(session.account_id)) session.account_id = null;
    }
    return { ...this.orcaImport, accounts: structuredClone(this.seed.accounts) };
  }
  async sessionModels(id: string): Promise<AgentModel[]> {
    this.log("sessionModels", id);
    this.sessionById(id);
    return structuredClone(this.seed.modelsBySession?.[id] ?? []);
  }

  async sessionSetModelSettings(id: string, model: string | null, effort: string | null): Promise<Session> {
    this.log("sessionSetModelSettings", id, model, effort);
    const session = this.sessionById(id);
    if (session.mode !== "chat" || session.agent === "blank") throw new Error("[invalid] This session has no model controls");
    const models = this.seed.modelsBySession?.[id] ?? [];
    const selected = offeredModel(models, model);
    if (model?.trim() === "" || effort?.trim() === "") throw new Error("[invalid] Model and effort must not be empty");
    const effortOffered = (m: AgentModel | undefined) => effort !== null && (m?.supported_efforts.includes(effort) || (effort === "ultracode" && !!m?.supports_ultracode));
    if (models.length && ((model !== null && !selected) || (effort !== null && !effortOffered(selected)))) throw new Error("[invalid] This model or effort was not offered by the agent");
    session.model = model;
    session.effort = effort;
    this.emit("session-changed", structuredClone(session));
    return structuredClone(session);
  }

  async sessionSetFast(id: string, fast: boolean): Promise<Session> {
    this.log("sessionSetFast", id, fast);
    const session = this.sessionById(id);
    if (session.mode !== "chat" || session.agent === "blank") throw new Error("[invalid] This session has no model controls");
    const models = this.seed.modelsBySession?.[id] ?? [];
    if (fast && models.length && !offeredModel(models, session.model)?.supports_fast) throw new Error("[invalid] This model has no Fast mode");
    session.fast = fast;
    this.emit("session-changed", structuredClone(session));
    return structuredClone(session);
  }

  async sessionCompact(id: string): Promise<void> {
    this.log("sessionCompact", id);
    const session = this.sessionById(id);
    if (session.mode !== "chat" || session.agent === "blank" || session.state !== "waiting_input") throw new Error("[invalid] Context can only be compacted in an idle running chat");
    this.appendItem(id, { type: "notice", text: session.agent === "codex" ? "notice.codex_context_compacted" : "notice.compacted" });
  }
  readonly seed: Seed;
  calls: { name: string; args: unknown[] }[] = [];
  /** S-SH-4 (M28-T06): the saved tabs, in the core's order, and each open workspace's active tab and last visit. */
  private tabRows: TabRef[] = [];
  private tabInput = new Map<string, string>();
  /** M27-T02: the terminal tabs whose fake shell runs a command: a line starting `ping ` keeps it busy until Ctrl C or its end. */
  private busyTabs = new Set<string>();
  private tabSeq = 0;
  private openWorkspaces = new Map<string, { active: string | null; last_visit: string }>();
  private currentWorkspace: string | null = null;
  keybindingsReloadResult: KeybindingsReload = { applied: 0, invalid: [] };

  async keybindingsPath(): Promise<string> {
    this.log("keybindingsPath");
    return "C:\\Users\\you\\AppData\\Roaming\\com.agentconsole.app\\keybindings.json";
  }

  async keybindingsReload(): Promise<KeybindingsReload> {
    this.log("keybindingsReload");
    return structuredClone(this.keybindingsReloadResult);
  }
  /** What `pickFolder` resolves with. Stays set until a test changes it. */
  nextFolder: string | null = null;
  private listeners = new Map<EventName, Set<(payload: never) => void>>();
  private failures = new Map<string, string>();
  /** Where each running pty's output goes: what its last `ptyOpen` was given. A pty that exited has none. */
  private ptys = new Map<string, (data: string) => void>();
  /** S-RS-4: the subscription each pty's output goes to (its last `ptyOpen`), by session. */
  private ptySubscriptions = new Map<string, number>();
  private nextPtySubscription = 1;
  private ptyInfos = new Map<string, PtyInfo>();
  private hostedTerminals = new Map<string, FakeHostedTerminal>();
  private nextHostView = 1n;
  knownCommands = new Set(["code", "cursor"]);
  /** S-AC-17: the Claude auth variable names `accountsEnvWarning` answers (none by default). */
  envWarning: string[] = [];
  private nextProjectId = 1;
  private nextSessionId = 1;
  private teamBudgets = new Map<string, number>();
  private removedWorkerTokens = new Map<string, number>();
  private nextAccountId = 1;
  /** The open "Switched to <account>" question: its id and the sessions it listed (S-AC-16). */
  private switchAsk: { phase: "review" | "resume"; value: import("../bindings/SwitchReview").SwitchReview } | null = null;
  /** Sessions with verified shared history in this fixture. */
  readonly resumableAccounts = new Set<string>();
  readonly accountStopFailures = new Set<string>();
  dbFailNext: DbError | null = null;
  dbLatencyMs = 0;
  dbHuge = false;
  private dbActiveRuns = new Map<string, AbortController>();
  private dbCursors = new Map<string, FakeDbCursor>();
  private dbHistoryEntries = new Map<string, DbHistoryEntry[]>();
  private nextDbHistoryId = 1;
  private dbPasswords = new Map<string, string>();
  private dbStatuses = new Map<string, DbConnectionStatus>();
  private nextDbConnectionId = 1;
  private cleanupReview: { hash: string; ids: string[]; confirmed: boolean } | null = null;
  /** `<repo id>:<branch>` of the branches that outlived their session (deleted without the branch), as git keeps them. */
  private kept = new Set<string>();
  /** S-SB-7: what a session's delete dialog is told (see `setDeletePreview`); a session not in here has no local-only files. */
  private deletePreviews = new Map<string, DeletePreview>();
  private archiveChoices = new Map<string, { attempt: number; files?: LocalOnlyFiles; proof?: BranchMergeProof }>();
  /** Cleanup applies its own rule (S-SE-13) and never asks about local-only files. */
  private cleaningUp = false;
  private managedLogins = new Map<string, { provider: Provider; accountId: string | null; configDir: string; resolve: (list: Account[]) => void; reject: (error: Error) => void }>();

  constructor(seed: Seed = defaultSeed()) {
    this.seed = seed;
    const ssh = sshState.get(seed) ?? { tuples: new Map<string, string>(), pins: new Set<string>() };
    sshState.set(seed, ssh);
    this.sshTuples = ssh.tuples;
    this.sshPins = ssh.pins;
    for (const connection of seed.dbConnections) {
      if (connection.has_password) this.dbPasswords.set(connection.id, "demo-password");
    }
  }

  /** Test helper: the next call of `method` rejects with `message` (and is still logged); later calls work again. */
  failNext(method: keyof Api, message: string): void {
    this.failures.set(method, message);
  }

  /** Test helper: the sessions the fake holds, live (a test can change them directly). */
  get sessions(): Session[] {
    return this.seed.sessions;
  }

  async appInfo(): Promise<AppInfo> {
    this.log("appInfo");
    return structuredClone(this.seed.appInfo);
  }

  async uiPong(seq: number): Promise<void> {
    this.log("uiPong", seq);
  }

  async appRestart(): Promise<void> {
    this.log("appRestart");
  }

  private pendingQuit: RunningWork | null = null;
  private quitTimer: ReturnType<typeof setTimeout> | null = null;
  private exiting = false;

  async appQuit(force: boolean): Promise<void> {
    this.log("appQuit", force);
    if (this.exiting) return;
    if (!force && this.quitTimer !== null) return;
    const sessions = this.sessions.filter(
      session => session.mode === "chat" && (session.state === "working" || session.state === "needs_permission"),
    ).length;
    const kept_local_terminals = this.seed.settings.terminal.keep_terminals_running ? [...this.ptyInfos.values()].filter(info => info.hosted).length : 0;
    const remote = new Set(this.sessions.filter(session => this.isRemoteTerminal(session)).map(session => session.id));
    const kept_remote_terminals = [...this.ptyInfos.values()].filter(info => !info.hosted && remote.has(info.id)).length;
    const terminals = this.ptyInfos.size - kept_local_terminals - kept_remote_terminals;
    if (force || this.pendingQuit || !this.seed.settings.general.confirm_close_running || (!sessions && !terminals && !kept_local_terminals && !kept_remote_terminals)) {
      this.clearQuitRequest();
      this.exiting = true;
      for (const info of this.ptyInfos.values()) {
        if (info.hosted ? this.seed.settings.terminal.keep_terminals_running : remote.has(info.id)) continue;
        this.endHostedHistory(info.id, null);
        this.ptys.delete(info.id);
        this.ptyInfos.delete(info.id);
      }
      return;
    }
    this.quitTimer = setTimeout(() => {
      this.quitTimer = null;
      this.pendingQuit = { sessions, terminals, kept_local_terminals, kept_remote_terminals, uncounted: false };
      this.emit("app://quit-requested", { ...this.pendingQuit });
    }, 0);
  }

  async appQuitPending(): Promise<RunningWork | null> {
    this.log("appQuitPending");
    return this.pendingQuit && { ...this.pendingQuit };
  }

  async appQuitCancel(): Promise<void> {
    this.log("appQuitCancel");
    this.clearQuitRequest();
  }

  private clearQuitRequest(): void {
    if (this.quitTimer !== null) clearTimeout(this.quitTimer);
    this.quitTimer = null;
    this.pendingQuit = null;
  }

  async settingsGet(): Promise<Settings> {
    this.log("settingsGet");
    return structuredClone(this.seed.settings);
  }

  async branchPrefixCheck(prefix: string): Promise<string | null> {
    this.log("branchPrefixCheck", prefix);
    return !prefix || /[\u0000-\u0020\u007f~^:?*\[\\]/u.test(prefix) ? "Invalid branch prefix" : null;
  }

  async branchNamePreview(projectId: string | null): Promise<string> {
    this.log("branchNamePreview", projectId);
    const project = projectId === null ? null : this.projectById(projectId);
    const prefix = project?.config.branch_prefix ?? this.seed.settings.default_branch_prefix;
    return prefix === "git_username" && project && !project.repos[0]?.path ? "fix-login" : branchName(prefix, "fix-login");
  }

  async setZoom(factor: number): Promise<void> {
    this.log("setZoom", factor);
  }

  /** Same contract as the Rust side: an absent key keeps the value, `null` clears a path. */
  async settingsSet(patch: SettingsPatch): Promise<Settings> {
    this.log("settingsSet", patch);
    // S-BG-1 S-BG-3: only import / clear may change the stored image reference.
    if (patch.background) {
      const { file, source_name, animated, width, height, bytes } = this.seed.settings.background;
      patch = { ...patch, background: { ...patch.background, file, source_name, animated, width, height, bytes } };
    }
    if (patch.cleanup) {
      const old = this.seed.settings.cleanup;
      const next = { ...patch.cleanup, runs: old.runs, confirmed_rules_hash: old.confirmed_rules_hash, confirmed_session_ids: old.confirmed_session_ids };
      if (this.cleanupRulesHash(next) !== this.cleanupRulesHash(old)) {
        next.confirmed_rules_hash = null;
        next.confirmed_session_ids = [];
        this.cleanupReview = null;
      }
      patch = { ...patch, cleanup: next };
    }
    const followingTeams = patch.team && patch.team.token_budget !== this.seed.settings.team.token_budget
      ? this.sessions.filter(s => s.team?.role === "lead" && !this.teamBudgets.has(s.id))
        .map(s => this.teamSnapshot(s.id))
      : [];
    const settings: Record<string, unknown> = this.seed.settings;
    for (const [key, value] of Object.entries(patch)) {
      if (value !== undefined) settings[key] = structuredClone(value);
    }
    this.emit("settings-changed", structuredClone(this.seed.settings));
    for (const previous of followingTeams) this.applyTeamBudget(previous.lead_id, previous.paused);
    return structuredClone(this.seed.settings);
  }

  private cleanupRulesHash(rules: CleanupSettings = this.seed.settings.cleanup): string {
    return JSON.stringify([rules.merged, rules.unchanged, rules.inactive, rules.inactive_days, rules.keep_when, rules.pinned]);
  }

  /** Browser demo: clean worktrees are unchanged; done sessions simulate locally merged branches. No Git is run. */
  private scanCleanup(): CleanupPreview {
    const rules = this.seed.settings.cleanup;
    const result: CleanupPreview = { remove: [], kept: [], next_run_at: cleanupEnabled(rules) ? new Date(Date.now() + 3600000).toISOString() : null };
    for (const session of this.sessions) {
      const worktree = session.worktree;
      if (!worktree) continue;
      const git = this.seed.gitStatusBySession[session.id];
      let cause: Cause | undefined;
      if (this.worktreeIsShared(session)) cause = "shared_worktree";
      else if (session.pinned || rules.pinned.includes(session.id)) cause = "pinned";
      else if (["starting", "working", "needs_permission", "waiting_input"].includes(session.state) || this.ptyInfos.has(session.id)) cause = "running";
      else if (git?.files.length) cause = "uncommitted_changes";
      else if (git && git.ahead > 0) cause = "unpushed_commits";
      else if (rules.keep_when === "any_local_files" && Object.keys(this.seed.filesBySession[session.id] ?? {}).some(p => /(^|\/)\.env(?:\.|$)/.test(p))) cause = "ignored_files";
      const reasons: Reason[] = [];
      if (rules.merged && session.state === "done") reasons.push("merged");
      if (rules.unchanged && !git?.ahead && !git?.files.length) reasons.push("unchanged");
      if (rules.inactive && Date.now() - Date.parse(session.updated_at) > rules.inactive_days * 86400000) reasons.push("inactive");
      if (!cause && !reasons.length) cause = "no_rule_matched";
      if (cause) result.kept.push({ session_id: session.id, cause, title: session.title });
      else result.remove.push({ session_id: session.id, worktree_path: worktree.path, branch: worktree.branch, reasons });
    }
    return result;
  }

  async cleanupPreview(): Promise<CleanupPreview> {
    this.log("cleanupPreview");
    const preview = this.scanCleanup();
    const hash = this.cleanupRulesHash();
    const ids = preview.remove.map(c => c.session_id);
    const confirmed = this.cleanupReview?.confirmed === true && this.cleanupReview.hash === hash && JSON.stringify(this.cleanupReview.ids) === JSON.stringify(ids);
    this.cleanupReview = { hash, ids, confirmed };
    return structuredClone(preview);
  }

  async cleanupConfirmRules(): Promise<void> {
    this.log("cleanupConfirmRules");
    if (!this.cleanupReview || this.cleanupReview.hash !== this.cleanupRulesHash()) throw new Error("[invalid] preview cleanup rules again before confirming");
    if (this.cleanupReview.confirmed) return;
    const candidates = this.scanCleanup().remove;
    this.seed.settings.cleanup = { ...this.seed.settings.cleanup, confirmed_rules_hash: this.cleanupReview.hash, confirmed_session_ids: this.cleanupReview.ids.filter(id => candidates.some(c => c.session_id === id)) };
    this.cleanupReview.confirmed = true;
    this.emit("settings-changed", structuredClone(this.seed.settings));
    const rules = this.seed.settings.cleanup;
    if (cleanupEnabled(rules)) await this.runCleanup(rules.confirmed_session_ids, "rule_change");
  }

  async cleanupRun(ids: string[]): Promise<CleanupRun> {
    this.log("cleanupRun", ids);
    return this.runCleanup(ids, "manual");
  }

  private async runCleanup(ids: string[], trigger: CleanupRun["trigger"]): Promise<CleanupRun> {
    const preview = this.scanCleanup();
    const run: CleanupRun = { at: new Date().toISOString(), trigger, removed: [], kept_count: preview.kept.length + preview.remove.length, errors: [], freed_bytes: 0, kept: preview.kept.slice(0, 50), error: null };
    for (const candidate of preview.remove.filter(c => ids.includes(c.session_id))) {
      try {
        const session = this.sessions.find(s => s.id === candidate.session_id);
        const project = this.seed.projects.find(p => p.id === session?.project_id);
        this.cleaningUp = true;
        try {
          await this.sessionDelete(candidate.session_id, candidate.reasons.includes("merged"));
        } finally {
          this.cleaningUp = false;
        }
        run.removed.push({ session_id: candidate.session_id, branch: candidate.branch, title: session?.title ?? "", project: project?.name ?? "", reasons: candidate.reasons, freed_bytes: null });
        run.freed_bytes = null;
        run.kept_count--;
      } catch (e) {
        run.errors.push({ session_id: candidate.session_id, error: describeError(e).detail });
      }
    }
    this.seed.settings.cleanup = { ...this.seed.settings.cleanup, runs: [run, ...this.seed.settings.cleanup.runs].slice(0, 20) };
    this.emit("settings-changed", structuredClone(this.seed.settings));
    return structuredClone(run);
  }

  async pickFolder(): Promise<string | null> {
    this.log("pickFolder");
    return this.nextFolder;
  }

  nextPickedImage: string | null | undefined = undefined;
  private nextBackgroundPick = 0;
  private nextBackgroundId = 1;

  // S-BG-1 S-BG-3: deterministic demo inputs, without reading the filesystem.
  async pickImage(): Promise<string | null> {
    this.log("pickImage");
    if (this.nextPickedImage !== undefined) return this.nextPickedImage;
    const paths = ["C:\\fixtures\\gradient.png", "C:\\fixtures\\checker.png", "C:\\fixtures\\anim.gif"];
    return paths[this.nextBackgroundPick++ % paths.length]!;
  }

  async backgroundImport(path: string): Promise<Settings> {
    this.log("backgroundImport", path);
    const text = path.toLowerCase();
    const error: BackgroundError = { kind: "unsupported", message: "Unsupported image format", limit: null, actual: null, width: null, height: null };
    if (text.includes("too-big")) Object.assign(error, { kind: "too_big", message: "File exceeds the size limit", limit: 20 * 1024 ** 2, actual: 24 * 1024 ** 2 });
    else if (text.includes("huge")) Object.assign(error, { kind: "too_many_pixels", message: "Image exceeds the pixel limit", limit: 3840 * 2160, actual: 6000 * 4000, width: 6000, height: 4000 });
    else if (text.includes(".txt")) { /* unsupported */ }
    else if (text.includes("broken")) Object.assign(error, { kind: "corrupt", message: "Image header cannot be read" });
    else if (text.includes("missing")) Object.assign(error, { kind: "not_found", message: "Image file was not found" });
    else {
      const animated = text.includes(".gif") || text.includes("anim");
      const fixture = animated ? "anim" : text.includes("checker") ? "checker" : "gradient";
      const file = `bg-${fixture}-${this.nextBackgroundId++}.${animated ? "gif" : "png"}`;
      const url = this.backgroundUrl(file);
      this.seed.settings.background = {
        ...this.seed.settings.background, file, source_name: path.split(/[\\/]/).at(-1)!, animated,
        width: animated ? 1280 : 1920, height: animated ? 720 : 1080,
        bytes: atob(url.slice(url.indexOf(",") + 1)).length,
      };
      this.emit("settings-changed", structuredClone(this.seed.settings));
      return structuredClone(this.seed.settings);
    }
    throw error;
  }

  async backgroundClear(): Promise<Settings> {
    this.log("backgroundClear");
    this.seed.settings.background = { ...this.seed.settings.background, file: "", source_name: "", animated: false, width: 0, height: 0, bytes: 0 };
    this.emit("settings-changed", structuredClone(this.seed.settings));
    return structuredClone(this.seed.settings);
  }

  backgroundUrl(file: string): string {
    return file.startsWith("bg-anim-") ? BACKGROUND_ANIMATED : file.startsWith("bg-checker-") ? BACKGROUND_CHECKER : BACKGROUND_GRADIENT;
  }

  async windowMinimize(): Promise<void> {
    this.log("windowMinimize");
  }

  async windowToggleMaximize(): Promise<void> {
    this.log("windowToggleMaximize");
  }

  async windowClose(): Promise<void> {
    this.log("windowClose");
  }

  async projectsList(): Promise<Project[]> {
    this.log("projectsList");
    return structuredClone(this.seed.projects);
  }

  async projectScanFolder(path: string): Promise<ScanResult> {
    this.log("projectScanFolder", path);
    return structuredClone(this.scanOf(path));
  }

  /** The same rules as the Rust `ProjectService::add`: mode must fit the scan, names are unique ignoring case. */
  async projectAdd(input: AddProjectInput): Promise<Project[]> {
    this.log("projectAdd", input);
    const scan = this.scanOf(input.path);
    const several = scan.kind === "multi_repo";
    const draft = (name: string, root_path: string, kind: ProjectKind, repos: ScannedRepo[]) => ({ name, root_path, kind, repos });
    if (input.mode === "repo" && scan.kind !== "repo") throw new Error(`[not_single_git_repository] Not a single Git repository: ${scan.path}`);
    if ((input.mode === "group" || input.mode === "separate") && !several) {
      throw new Error(`[not_multi_git_repository] Not a folder with several Git repositories: ${scan.path}`);
    }
    const [first] = scan.repos;
    const drafts =
      input.mode === "repo" && first
        ? [draft(first.name, first.path, "repo", [first])]
        : input.mode === "group"
          ? [draft(scan.name, scan.path, "group", scan.repos)]
          : input.mode === "separate"
            ? scan.repos.map(r => draft(r.name, r.path, "repo", [r]))
            : [draft(scan.name, scan.path, "folder", [])];
    return this.insertProjects(drafts);
  }

  async projectAddRemote(input: AddRemoteProjectInput): Promise<Project> {
    this.log("projectAddRemote", input);
    const name = input.name.trim();
    if (name === "") throw new Error("[project_name_required] Project name is required");
    if (!validProjectName(name)) throw new Error("[invalid_project_name] Invalid project name");

    const host = this.mappingHost(input.host_id);
    const path = this.probeRemoteRepo(host, input.path);
    this.ensureRemoteLocationFree(host.id, path);
    const repo = { name: pathSegments(path).at(-1)!, path: null, default_branch: "main" };
    const [project] = this.insertProjects(
      [{ name, root_path: null, kind: "repo", repos: [repo] }],
      { host_id: host.id, path },
    );
    return project!;
  }
  async projectAttachRepo(input: AttachRepoInput): Promise<Project> {
    this.log("projectAttachRepo", input);
    const project = this.projectById(input.project_id);
    this.requireRepoProject(project);
    const host = this.mappingHost(input.host_id);
    const remotePath = host.kind === "local" ? null : this.probeRemoteRepo(host, input.path);
    const checkout = remotePath === null
      ? this.probeLocalRepo(input.path)
      : { name: pathSegments(remotePath).at(-1)!, path: null, default_branch: "main" };
    if (checkout.path !== null) this.ensureLocalLocationFree(checkout.path);
    if (remotePath !== null) this.ensureRemoteLocationFree(host.id, remotePath);
    if (project.kind === "repo") {
      this.ensureAnchorChangeAllowed(project);
      project.kind = "group";
      project.root_path = null;
    }
    const repo = { ...checkout, id: crypto.randomUUID(), project_id: project.id };
    project.repos.push(repo);
    if (remotePath !== null) {
      const paths = this.remoteRepoPaths.get(host.id) ?? new Map<string, string>();
      paths.set(repo.id, remotePath);
      this.remoteRepoPaths.set(host.id, paths);
    }
    this.emit("projects-changed", structuredClone(this.seed.projects));
    return structuredClone(project);
  }
  async projectDetachRepo(projectId: string, repoId: string): Promise<Project> {
    this.log("projectDetachRepo", projectId, repoId);
    const project = this.projectById(projectId);
    const repo = this.memberRepo(project, repoId);
    if (project.repos.length === 1) throw new Error("[last_repository] Remove the project to detach its last repository");
    this.ensureRepoUnused(repoId, false);
    this.rememberLocalCheckout(repo);
    project.repos.splice(project.repos.indexOf(repo), 1);
    for (const paths of this.remoteRepoPaths.values()) paths.delete(repo.id);
    this.emit("projects-changed", structuredClone(this.seed.projects));
    return structuredClone(project);
  }
  async projectSetLocalRepoPath(projectId: string, repoId: string, path: string | null): Promise<Project> {
    this.log("projectSetLocalRepoPath", projectId, repoId, path);
    const project = this.projectById(projectId);
    const repo = this.memberRepo(project, repoId);
    const nextPath = path === null ? null : this.probeLocalRepo(path).path;
    if (this.localPathKey(repo.path) !== this.localPathKey(nextPath)) {
      if (nextPath === null) this.ensureRemoteLocationRemains(repoId, null);
      else this.ensureLocalLocationFree(nextPath, repoId);
      this.ensureRepoUnused(repoId, true);
      if (project.kind === "repo") {
        this.ensureAnchorChangeAllowed(project);
        project.root_path = nextPath;
      }
      this.rememberLocalCheckout(repo);
      repo.path = nextPath;
    }
    this.emit("projects-changed", structuredClone(this.seed.projects));
    return structuredClone(project);
  }
  private mappingHost(id: string): Host {
    const host = this.seed.hosts.find(host => host.id === id);
    if (!host) throw new Error("[not_found] not found: host " + JSON.stringify(id));
    return host;
  }
  private requireRepoProject(project: Project): void {
    if (project.kind === "folder") throw new Error("[project_folder_only] Folder projects cannot contain repositories");
  }
  private memberRepo(project: Project, repoId: string): Repo {
    this.requireRepoProject(project);
    const repo = project.repos.find(repo => repo.id === repoId);
    if (!repo) throw new Error("[not_found] not found: repository in project");
    return repo;
  }
  private ensureAnchorChangeAllowed(project: Project): void {
    if (project.config.ledger !== null) throw new Error("[conflict] Disable the project ledger before changing its local folder");
  }
  private ensureRepoUnused(repoId: string, localOnly: boolean): void {
    if (this.sessions.some(session => session.worktree?.repo_id === repoId && (!localOnly || !isRemoteWorktree(session)))) {
      throw new Error("[repository_in_use] This repository is used by a worktree or a pending deletion");
    }
  }
  private ensureRemoteLocationRemains(repoId: string, excludedHost: string | null): void {
    if (![...this.remoteRepoPaths].some(([host, paths]) => host !== excludedHost && paths.has(repoId))) {
      throw new Error("[last_location] A repository must keep at least one location");
    }
  }
  private localPathKey(path: string | null): string | null {
    return path?.split(/[\\/]+/).filter(part => part !== ".").join("\\").replace(/\\+$/, "").toLowerCase() ?? null;
  }
  private probeLocalRepo(path: string): ScannedRepo {
    const key = this.localPathKey(path);
    const checkouts = [
      ...Object.values(this.seed.scans).flatMap(scan => scan.repos),
      ...this.seed.projects.flatMap(project => project.repos),
    ];
    const checkout = checkouts.find(repo => repo.path !== null && this.localPathKey(repo.path) === key);
    if (!checkout) throw new Error("[not_git_repository] Choose the root of a Git repository");
    return { name: checkout.name, default_branch: checkout.default_branch, path };
  }
  private rememberLocalCheckout(repo: Repo): void {
    const { name, path, default_branch } = repo;
    if (path !== null) {
      this.seed.scans[path] ??= { kind: "repo", path, name, repos: [{ name, path, default_branch }] };
    }
  }
  private ensureLocalLocationFree(path: string, repoId?: string): void {
    const key = this.localPathKey(path);
    if (this.seed.projects.some(project => project.repos.some(repo => repo.id !== repoId && this.localPathKey(repo.path) === key))) {
      throw new Error("[repository_location_taken] A repository is already registered at this location");
    }
  }
  private ensureRemoteLocationFree(hostId: string, path: string, repoId?: string): void {
    const paths = this.remoteRepoPaths.get(hostId);
    if (paths && [...paths].some(([id, saved]) => id !== repoId && saved === path)) {
      throw new Error("[repository_location_taken] A repository is already registered at this location");
    }
  }
  private setRemoteRepoPath(hostId: string, repoId: string, path: string | null): void {
    const host = this.mappingHost(hostId);
    if (host.kind === "local") throw new Error("[local_host_uses_local_repo] This computer uses the local repository path");
    if (path !== null && !validWorkRoot(path)) {
      throw new Error("[remote_git_operation_refused] git: Invalid remote repository path");
    }
    const repo = this.seed.projects.flatMap(project => project.repos).find(repo => repo.id === repoId);
    if (!repo) throw new Error("[not_found] not found: repository " + JSON.stringify(repoId));
    const nextPath = path === null ? null : "/" + pathSegments(path).join("/");
    const mappings = this.remoteRepoPaths.get(hostId) ?? new Map<string, string>();
    if (nextPath !== (mappings.get(repoId) ?? null)) {
      if (nextPath === null) {
        if (!repo.path) this.ensureRemoteLocationRemains(repoId, hostId);
        mappings.delete(repoId);
      } else {
        this.ensureRemoteLocationFree(hostId, nextPath, repoId);
        mappings.set(repoId, nextPath);
        this.remoteRepoPaths.set(hostId, mappings);
      }
    }
    this.emit("projects-changed", structuredClone(this.seed.projects));
  }
  private probeRemoteRepo(host: Host, path: string): string {
    if (!host.enabled || (host.kind !== "ssh" && host.kind !== "wsl")) {
      throw new Error("[host_unreachable] Choose an enabled SSH or WSL host and retry");
    }
    if (!validWorkRoot(path) || (host.kind === "ssh" && path.includes("\\"))) {
      throw new Error("[remote_repository_invalid] Choose the root of a Git repo with commits and a usable default branch");
    }
    if (!host.work_root || !validWorkRoot(host.work_root) || (host.kind === "ssh" && host.work_root.includes("\\"))) {
      throw new Error("[invalid_host_work_folder] Check that the host's working folder exists and is trusted");
    }
    const target = host.kind === "wsl" ? host.distro : host.target;
    const directSsh = host.kind === "ssh" && host.id.startsWith("ssh:direct:") && host.ssh_checked;
    if (target === null ? !directSsh : !validTarget(target) || target.includes("@-")) {
      throw new Error("[invalid_host_target] Check the SSH or WSL host settings and retry");
    }
    if (host.kind === "wsl") {
      const distro = host.distro?.toLowerCase();
      const running = this.seed.wslDistros?.some(d => d.name.toLowerCase() === distro && d.state === "running");
      if (!running || distro === "docker-desktop" || distro === "docker-desktop-data") {
        throw new Error("[host_unreachable] Start the WSL distribution and retry");
      }
    }

    return "/" + pathSegments(path).join("/");
  }

  /** A URL with "missing" in it fails like a repository that does not exist; any other becomes a Repo project named after the URL. */
  async projectClone(url: string, destDir: string): Promise<Project> {
    this.log("projectClone", url, destDir);
    const name = repoNameFromUrl(url);
    if (!name) throw new Error("[invalid_git_url] Invalid Git URL");
    if (url.includes("missing")) throw new Error("[git] fatal: repository not found");
    return this.insertNewRepo(name, `${destDir}\\${name}`);
  }

  async projectCreate(name: string, parentDir: string): Promise<Project> {
    this.log("projectCreate", name, parentDir);
    const clean = name.trim();
    if (!validProjectName(clean)) throw new Error("[invalid_project_name] Invalid project name");
    return this.insertNewRepo(clean, `${parentDir}\\${clean}`);
  }

  async hostsList(): Promise<Host[]> {
    this.log("hostsList");
    return structuredClone(this.seed.hosts);
  }

  readonly sshConfiguredRoutes = new Set<string>();
  readonly sshEncryptedKeys = new Set<string>();
  private readonly sshChecks = new Map<string, { draft: SshDraft; tuple: string; result: SshCheck; expires: number }>();
  private readonly sshTuples: Map<string, string>;
  private readonly sshPins: Set<string>;

  async sshCheckStart(draft: SshDraft): Promise<SshCheck> {
    this.log("sshCheckStart", draft.kind);
    const fail = (problem: SshProblem): SshCheck => ({ kind: "failed", step: "port", id: null, problem });
    const id = crypto.randomUUID();
    let tuple: string;
    let result: SshCheck = { kind: "next", id, step: "port" };
    if (draft.kind === "alias") {
      const { alias } = draft;
      if (!validTarget(alias) || alias.includes("@-")) return fail("invalid");
      const existing = this.seed.hosts.find(h => h.id === "ssh:" + alias);
      if (existing) return { kind: "existing", host: structuredClone(existing) };
      if (!this.seed.sshAliases.includes(alias)) return fail("alias_unresolved");
      tuple = JSON.stringify([alias.toLowerCase(), 22, "dev"]);
      if (this.sshConfiguredRoutes.has(draft.alias)) result = { kind: "configured_route", id, alias: draft.alias };
    } else {
      let address = draft.address.trim().toLowerCase().replace(/\.$/, "").replace(/^\[(.+:.+)\]$/, "$1");
      const user = draft.user.trim();
      const name = draft.name.trim();
      if (!name || name.length > 80 || !draft.key_path || !Number.isInteger(draft.port) || draft.port < 1 || draft.port > 65535 ||
          !/^[a-z0-9_][a-z0-9_.-]{0,63}$/i.test(user) || !address || address.length > 253 ||
          /[\r\n\t]/.test(draft.name + draft.address + draft.user)) return fail("invalid");
      if (address.includes(":")) {
        try { address = new URL("http://[" + address + "]").hostname.slice(1, -1); } catch { return fail("invalid"); }
      } else if (address.split(".").some(label => !/^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/i.test(label)) ||
          (/^[\d.]+$/.test(address) && (address.split(".").length !== 4 || address.split(".").some(n => +n > 255 || String(+n) !== n)))) return fail("invalid");
      draft = { ...draft, name, address, user };
      tuple = JSON.stringify([address, draft.port, user]);
    }
    if (result.kind !== "configured_route") {
      const existing = this.seed.hosts.find(h => this.sshTuples.get(h.id) === tuple);
      if (existing) return { kind: "existing", host: structuredClone(existing) };
    }
    const name = draft.kind === "alias" ? draft.alias : draft.name;
    if (this.seed.hosts.some(h => h.name.toLowerCase() === name.toLowerCase())) return fail("name_taken");
    if (draft.kind === "direct") {
      if (/\.ppk$/i.test(draft.key_path)) return fail("ppk");
      if (/\.(zip|rar|7z|tar|gz|tgz|bz2|xz)$/i.test(draft.key_path)) return fail("archive");
    }
    this.sshChecks.set(id, { draft: structuredClone(draft), tuple, result, expires: Date.now() + 300000 });
    return structuredClone(result);
  }

  async sshCheckStep(id: string, action: SshAction, remember: boolean): Promise<SshCheck> {
    this.log("sshCheckStep", id, action, remember);
    const check = this.sshChecks.get(id);
    const fail = (problem: SshProblem): SshCheck => {
      this.sshChecks.delete(id);
      return { kind: "failed", id, step: check?.result.kind === "next" ? check.result.step : "port", problem };
    };
    if (!check || check.expires <= Date.now() || (remember && action !== "load_key")) return fail("stale");
    const { draft, tuple, result } = check;
    const [address, port] = JSON.parse(tuple) as [string, number, string];
    const pin = JSON.stringify([address, port]);
    const next = (value: SshCheck) => {
      check.expires = Date.now() + 300000;
      check.result = value;
      return structuredClone(value);
    };
    if (result.kind === "next" && action === "advance") {
      switch (result.step) {
        case "port": return next({ kind: "next", id, step: "fingerprint" });
        case "fingerprint": return next(this.sshPins.has(pin) ? { kind: "next", id, step: "login" } :
          { kind: "trust", id, address, port, algorithm: "ssh-ed25519", fingerprint: "SHA256:fixture" });
        case "login": return next(draft.kind === "direct" && this.sshEncryptedKeys.has(draft.key_path) ?
          { kind: "needs_agent", id } : { kind: "next", id, step: "system" });
        case "system": return next({ kind: "next", id, step: "tools" });
        case "tools": return next({ kind: "ready", id, facts: { os: "Linux", cpu: 4, ram_mib: 8192, disk_free_mib: 4096, tmux: true, claude: false, codex: true } });
      }
    }
    if (result.kind === "trust" && action === "confirm") {
      this.sshPins.add(pin);
      return next({ kind: "next", id, step: "login" });
    }
    if (result.kind === "needs_agent" && action === "load_key") return next({ kind: "next", id, step: "system" });
    const route = result.kind === "configured_route";
    if (!(route && action === "save_route") && !(result.kind === "ready" && action === "save")) return fail("stale");
    if (draft.kind === "alias" && (this.sshConfiguredRoutes.has(draft.alias) !== route || !this.seed.sshAliases.includes(draft.alias))) return fail("stale");
    this.sshChecks.delete(id);
    const existing = this.seed.hosts.find(h => (!route && this.sshTuples.get(h.id) === tuple) || (draft.kind === "alias" && h.id === "ssh:" + draft.alias));
    if (existing) return { kind: "existing", host: structuredClone(existing) };
    const name = draft.kind === "alias" ? draft.alias : draft.name;
    if (this.seed.hosts.some(h => h.name.toLowerCase() === name.toLowerCase())) return fail("name_taken");
    const host: Host = { id: draft.kind === "alias" ? "ssh:" + draft.alias : "ssh:direct:" + crypto.randomUUID(),
      name, kind: "ssh", target: draft.kind === "alias" ? draft.alias : null, work_root: null, enabled: true, distro: null, ssh_checked: !route };
    if (!route) this.sshTuples.set(host.id, tuple);
    this.seed.hosts.push(host);
    return { kind: "saved", host: structuredClone(host) };
  }

  async sshCheckCancel(id: string): Promise<void> {
    this.log("sshCheckCancel", id);
    this.sshChecks.delete(id);
  }

  async sshHostLoadKey(hostId: string, remember: boolean): Promise<SshProblem | null> {
    this.log("sshHostLoadKey", hostId, remember);
    return this.seed.hosts.some(h => h.id === hostId && h.kind === "ssh" && !h.target && h.ssh_checked) ? null : "invalid";
  }


  /** The fake finds no new distros. */
  async hostsDetect(): Promise<Host[]> {
    this.log("hostsDetect");
    return structuredClone(this.seed.hosts);
  }

  /** The core's `HostService::add_ssh`: the same alias rule, the same duplicate check, nothing contacted. */
  async hostsAddSsh(alias: string): Promise<Host> {
    this.log("hostsAddSsh", alias);
    return this.addRemoteHost("ssh", "SSH alias", alias);
  }

  async hostsAddDocker(container: string): Promise<Host> {
    this.log("hostsAddDocker", container);
    return this.addRemoteHost("docker", "container name", container);
  }

  private addRemoteHost(kind: "ssh" | "docker", what: string, target: string): Host {
    // like the core, never repeat a refused name (it may hold a control character)
    if (!validTarget(target)) {
      throw new Error(`[invalid_host_target] not a valid ${what}: use 1 to 64 letters, digits, '.', '_', '@' or '-', starting with a letter or digit`);
    }
    const id = `${kind}:${target}`;
    if (this.seed.hosts.some(h => h.id === id)) throw new Error(`[host_already_exists] ${what} ${target} is already a host`);
    const host: Host = { id, kind, name: target, distro: null, enabled: true, target, work_root: null };
    this.seed.hosts.push(host);
    return structuredClone(host);
  }

  /** The core's `HostService::update`: all of the patch or none of it; this computer has no work folder and is always on. */
  async hostUpdate(id: string, patch: HostPatch): Promise<Host> {
    this.log("hostUpdate", id, patch);
    const folder = patch.work_root;
    if (typeof folder === "string" && !validWorkRoot(folder)) {
      throw new Error("[invalid_host_work_folder] a work folder must be an absolute path on the host: it starts with '/', has no '..' segment and no control character, is not the root, and has at most 4096 bytes");
    }
    const host = this.seed.hosts.find(h => h.id === id);
    if (!host) throw new Error(`[not_found] not found: host ${JSON.stringify(id)}`);
    if (host.kind === "local" && typeof folder === "string") throw new Error("[local_host_has_no_work_folder] this computer has no work folder");
    if (host.kind === "local" && patch.enabled === false) throw new Error("[local_host_always_on] this computer is always on");
    if (patch.enabled !== undefined) host.enabled = patch.enabled;
    // a host that is switched off loses its port forwards (the core's `HostService::update`)
    if (patch.enabled === false) this.forwards.delete(id);
    if (folder !== undefined) host.work_root = folder;
    return structuredClone(host);
  }

  async hostRemove(id: string): Promise<void> {
    this.log("hostRemove", id);
    const host = this.seed.hosts.find(h => h.id === id);
    if (!host) throw new Error(`[not_found] not found: host ${JSON.stringify(id)}`);
    if (host.kind === "local") throw new Error("[local_host_always_on] this computer is always on");
    if (this.sessions.some(session => session.host_id === id) || this.remoteRepoPaths.get(id)?.size) {
      throw new Error("[host_in_use] this host is used by sessions or projects");
    }
    this.sshTuples.delete(id);
    this.seed.hosts = this.seed.hosts.filter(h => h.id !== id);
    this.forwards.delete(id);
  }

  private readonly remoteRepoPaths = new Map<string, Map<string, string>>();

  async hostRepoPath(id: string, repoId: string): Promise<string | null> {
    this.log("hostRepoPath", id, repoId);
    return this.remoteRepoPaths.get(id)?.get(repoId) ?? null;
  }

  async hostSetRepoPath(id: string, repoId: string, path: string | null): Promise<void> {
    this.log("hostSetRepoPath", id, repoId, path);
    this.setRemoteRepoPath(id, repoId, path);
  }

  /**
   * The core's `HostService::preflight` for the cases that need no process: an unknown host is an error, this computer has
   * no preflight (`local_host`), a host with no work folder is not asked (`no_work_root`). Any other host answers with
   * `seed.hostPreflight`; a test changes the seed to see another answer.
   */
  async hostPreflight(id: string): Promise<Preflight> {
    this.log("hostPreflight", id);
    const host = this.seed.hosts.find(h => h.id === id);
    if (!host) throw new Error(`[not_found] not found: host ${JSON.stringify(id)}`);
    if (host.kind === "local") return preflightFailed("local_host");
    if (host.work_root === null) return preflightFailed("no_work_root");
    return structuredClone(this.seed.hostPreflight);
  }

  /**
   * The core's `HostService::ports` for the cases that need no process: an unknown host, a host that is switched off and this
   * computer are errors; any other host lists `seed.hostPorts` (a test changes the seed to see another list).
   */
  async hostPorts(id: string): Promise<ListeningPort[]> {
    this.log("hostPorts", id);
    const host = this.seed.hosts.find(h => h.id === id);
    if (!host) throw new Error(`[not_found] not found: host ${JSON.stringify(id)}`);
    if (!host.enabled) throw new Error("[invalid] the host is switched off");
    if (host.kind === "local") throw new Error("[invalid] not run on this host: this computer is not a remote host");
    return structuredClone(this.seed.hostPorts);
  }

  /**
   * The forwards `portForward` handed out: host id, then remote port, to the local port each one listens on (the core's
   * `Forwards`). `hostUpdate` drops the ones of a host that it switches off.
   */
  private readonly forwards = new Map<string, Map<number, number>>();
  private nextForwardPort = 49_152;

  /**
   * The core's `HostService::port_forward`, with the same checks in the same order: an unknown host, a port that is not 1 to 65535,
   * a host that is switched off, this computer. WSL answers the port itself; Docker the port itself if `seed.hostPorts` lists it;
   * SSH a local port, the same one for the same remote port until `portForwardStop`. Nothing is listening: the number is all
   * there is.
   */
  async portForward(id: string, port: number): Promise<number> {
    this.log("portForward", id, port);
    const host = this.seed.hosts.find(h => h.id === id);
    if (!host) throw new Error(`[not_found] not found: host ${JSON.stringify(id)}`);
    if (!Number.isInteger(port) || port < 1 || port > 65535) throw new Error("[invalid] a port is 1 to 65535");
    if (!host.enabled) throw new Error("[invalid] the host is switched off");
    if (host.kind === "local") throw new Error("[invalid] this computer is not a remote host");
    if (host.kind === "wsl") return port;
    if (host.kind === "docker") {
      if (!this.seed.hostPorts.some(p => p.port === port)) throw new Error("[invalid] the container does not publish that port");
      return port;
    }
    const open = this.forwards.get(id) ?? new Map<number, number>();
    const known = open.get(port);
    if (known !== undefined) return known;
    const local = this.nextForwardPort++;
    open.set(port, local);
    this.forwards.set(id, open);
    return local;
  }

  /** Ends the forward; one that is not there, or a host that is not there, is fine (the core's `port_forward_stop`). */
  async portForwardStop(id: string, port: number): Promise<void> {
    this.log("portForwardStop", id, port);
    this.forwards.get(id)?.delete(port);
  }

  /**
   * The core's `HostService::open_vscode` for the cases that need no process, with the same checks in the same order: an unknown
   * host, a host that is switched off, this computer, an unusable remote name, a host with no usable work folder, a path that is not an absolute path
   * (`validWorkRoot`), a path that is not the work folder or under it (normalized segments). Anything else resolves; nothing is
   * opened, and no text repeats the path.
   */
  async hostOpenVscode(id: string, path: string): Promise<void> {
    this.log("hostOpenVscode", id, path);
    const host = this.seed.hosts.find(h => h.id === id);
    if (!host) throw new Error(`[not_found] not found: host ${JSON.stringify(id)}`);
    if (!host.enabled) throw new Error("[vs_code_remote_open_failed] the host is switched off");
    if (host.kind === "local") throw new Error("[vs_code_remote_open_failed] not run on this host: this computer is not a remote host");
    const name = host.kind === "wsl" ? host.distro : host.target;
    if (name == null || !validTarget(name) || name.includes("@-") || (host.kind === "docker" && name.includes("@"))) {
      throw new Error("[vs_code_remote_open_failed] not run on this host: unusable remote name");
    }
    const root = host.work_root;
    if (root === null || !validWorkRoot(root)) throw new Error("[vs_code_remote_open_failed] not opened in VS Code Remote: the host has no usable work folder");
    if (!validWorkRoot(path)) throw new Error("[vs_code_remote_open_failed] not opened in VS Code Remote: the path is not an absolute path on the host");
    const base = pathSegments(root);
    const wanted = pathSegments(path);
    if (wanted.length < base.length || base.some((segment, i) => wanted[i] !== segment)) {
      throw new Error("[vs_code_remote_open_failed] not opened in VS Code Remote: the path is not in the work folder of the host");
    }
  }

  /** The `Host` names of a pretend `~/.ssh/config`: `seed.sshAliases`. */
  async sshAliases(): Promise<string[]> {
    this.log("sshAliases");
    return [...this.seed.sshAliases];
  }

  async sshKeyCreate(name: string, alias: string, hostName: string, user: string): Promise<import("../bindings/SshKey").SshKey> {
    this.log("sshKeyCreate");
    if (!/^[a-z0-9-]{1,32}$/.test(name) || `${user}@${hostName}`.length > 64 || ![alias, hostName, user].every(value => /^[a-zA-Z0-9][a-zA-Z0-9._-]{0,63}$/.test(value))) throw new Error("[ssh_key_refused] SSH key operation refused");
    const keys = this.seed.sshKeys ??= [];
    if (keys.some(key => key.name === name)) throw new Error("[ssh_key_exists] SSH key already exists");
    const path = `C:/fake-data/ssh/${name}`;
    const publicKey = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA agent-console";
    const script = 'set -eu; mkdir -p ~/.ssh; chmod 700 ~/.ssh; touch ~/.ssh/authorized_keys; if grep -qxF -- "$1" ~/.ssh/authorized_keys; then :; else result=$?; [ "$result" -eq 1 ] || exit "$result"; echo >> ~/.ssh/authorized_keys; echo "$1" >> ~/.ssh/authorized_keys; fi; chmod 600 ~/.ssh/authorized_keys; echo OK';
    const quote = (value: string) => `'${value.replaceAll("'", "'\\''")}'`;
    const remote = ["sh", "-c", script, "sh", publicKey].map(quote).join(" ");
    const key = { name, path, public_key: publicKey, fingerprint: "SHA256:fake-preview-key", install_command: `ssh -- '${user}@${hostName}' ${quote(remote)}`, config_snippet: `Host ${alias}\n    HostName ${hostName}\n    User ${user}\n    IdentityFile "${path}"\n    IdentitiesOnly yes\n`, used_by: [] as string[] };
    keys.push(key);
    return structuredClone(key);
  }
  async sshKeyList(): Promise<import("../bindings/SshKey").SshKey[]> {
    this.log("sshKeyList");
    return structuredClone(this.seed.sshKeys ?? []);
  }
  async sshKeyDelete(name: string): Promise<void> {
    this.log("sshKeyDelete");
    if (!/^[a-z0-9-]{1,32}$/.test(name)) throw new Error("[ssh_key_refused] SSH key operation refused");
    this.seed.sshKeys = (this.seed.sshKeys ?? []).filter(key => key.name !== name);
  }
  async sshKeyInstallTerminal(target: string, name: string, cols: number, rows: number, onData: (data: string) => void): Promise<string> {
    this.log("sshKeyInstallTerminal");
    const match = /^([a-zA-Z0-9][a-zA-Z0-9._-]{0,63})@([a-zA-Z0-9][a-zA-Z0-9._-]{0,63})(?::([0-9]+))?$/.exec(target);
    if (!match || `${match[1]}@${match[2]}`.length > 64 || (match[3] !== undefined && !(Number(match[3]) >= 1 && Number(match[3]) <= 65535)) || !(this.seed.sshKeys ?? []).some(key => key.name === name) || !cols || !rows) throw new Error("[ssh_key_refused] SSH key operation refused");
    const key = `ssh-key-install:${crypto.randomUUID()}`;
    if (this.ptys.size >= this.seed.settings.terminal.max_terminals) throw new Error(`[terminal_limit] Too many terminals open (limit ${this.seed.settings.terminal.max_terminals}). Close one or raise the limit in Settings.`);
    this.ptyInfos.set(key, { id: key, pid: null, started_at: new Date().toISOString(), title: null, hosted: false, unjobbed: false, history_error: false });
    this.ptys.set(key, onData);
    onData("Password: ");
    return key;
  }

  /** The same checks as the Rust `ProjectService::update`: all of the patch or none of it. */
  async projectUpdate(id: string, patch: ProjectPatch): Promise<Project> {
    this.log("projectUpdate", id, patch);
    const project = this.projectById(id);
    const name = patch.name?.trim();
    if (name === "") throw new Error("[project_name_required] Project name is required");
    if (name !== undefined && this.seed.projects.some(p => p.id !== id && p.name.toLowerCase() === name.toLowerCase())) {
      throw new Error(`[project_name_taken] A project named "${name}" already exists`);
    }
    // The core's rule (`projects.rs`): "" is "no colour"; anything else is a 3- or 6-digit hex, stored as #rrggbb in lower case.
    const color = patch.color === undefined || patch.color === "" ? patch.color : normalizeHexColor(patch.color);
    if (color === null) throw new Error(`[unknown_project_color] Unknown project colour: ${patch.color}`);
    if (patch.config?.ledger) this.requireLocalProjectRoot(project);
    if (name !== undefined) project.name = name;
    if (color !== undefined) project.color = color;
    if (patch.hidden !== undefined) project.hidden = patch.hidden;
    if (patch.sort !== undefined) project.sort = patch.sort;
    if (patch.config !== undefined) project.config = structuredClone(patch.config);
    this.emit("projects-changed", structuredClone(this.seed.projects));
    return structuredClone(project);
  }

  private projectRemovalReview(id: string): ProjectRemovalPreview {
    this.projectById(id);
    const session_ids = this.seed.sessions.filter(session => session.project_id === id).map(session => session.id).sort();
    const queued = session_ids.flatMap(sessionId => (this.queues.get(sessionId) ?? []).map(row => row.id)).sort();
    const transcript = session_ids.flatMap(sessionId => (this.seed.transcripts[sessionId] ?? [])
      .map(row => [sessionId, row.seq] as const));
    const tabs = this.tabRows.filter(tab => tab.kind === "terminal" && session_ids.includes(tab.session_id))
      .map(tab => tab.id).sort();
    return {
      token: JSON.stringify([id, session_ids, queued, transcript, tabs]),
      session_ids, queued_messages: queued.length, transcript_items: transcript.length,
    };
  }
  async projectRemovePreview(id: string): Promise<ProjectRemovalPreview> {
    this.log("projectRemovePreview", id);
    return this.projectRemovalReview(id);
  }
  async projectRemove(id: string, token: string): Promise<ProjectRemovalResult> {
    this.log("projectRemove", id, token);
    const project = this.projectById(id);
    if (this.projectRemovalReview(id).token !== token) {
      throw new Error("[session_changed_during_deletion] Project removal preview changed");
    }
    if (this.seed.sessions.some(session => session.project_id === id && session.worktree
      && this.sessionWorktreeRepos.has(session.worktree.id))) {
      throw new Error("[invalid] Delete owned remote sessions before removing the project");
    }
    for (const mappings of this.remoteRepoPaths.values()) {
      for (const repo of project.repos) mappings.delete(repo.id);
    }
    this.seed.projects.splice(this.seed.projects.indexOf(project), 1);
    const lostCount = this.seed.lostEntries.length;
    for (const session of this.seed.sessions) {
      if (session.project_id === id) {
        this.queues.delete(session.id);
        delete this.seed.transcripts[session.id];
        this.teamBudgets.delete(session.id);
        this.removedWorkerTokens.delete(session.id);
        this.seed.lostEntries = this.seed.lostEntries.filter(e => e.sessionId !== session.id);
        this.dismissedLost.delete(session.id);
      }
    }
    this.seed.sessions.splice(0, this.seed.sessions.length, ...this.seed.sessions.filter(s => s.project_id !== id));
    this.emit("projects-changed", structuredClone(this.seed.projects));
    if (this.seed.lostEntries.length !== lostCount) this.emit("lost-changed", null);
    return { cleanup_pending: false };
  }

  async sessionsList(): Promise<Session[]> {
    this.log("sessionsList");
    return structuredClone(this.seed.sessions);
  }

  /**
   * Follows the core's `SessionService::create`: a creature name no live session of the project has, a worktree
   * at `<repo parent>\.worktrees\<repo name>\<slug>` (`-2`, `-3` on a clash), the branch from the project's prefix
   * (or the one asked for: an existing one is checked out), state `starting`. A branch that is taken fails like git. With a
   * name and a branch the folder is named after the name.
   */
  private readonly sessionWorktreeRepos = new Map<string, string>();

  async sessionCreate(input: CreateSessionInput): Promise<Session> {
    this.log("sessionCreate", input);
    if (input.team && input.agent === "blank") throw new Error("[blank_terminal_cannot_lead] a blank terminal cannot lead a team");
    const hostId = input.host_id ?? "local";
    let worktree: Session["worktree"] = null;
    if (input.worktree_id != null) {
      const references = this.sessions.filter(s => s.worktree?.id === input.worktree_id);
      const existing = references[0]?.worktree;
      const project = this.seed.projects.find(p => p.id === input.project_id);
      if (!existing || !project?.repos.some(r => r.id === existing.repo_id)
        || references.some(s => s.project_id !== input.project_id || s.host_id !== hostId || s.team?.role === "worker")
        || (input.repo_id != null && existing.repo_id !== input.repo_id)) {
        throw new Error("[invalid] worktree of another project/repo/host, worktree not found, or worktree reserved for a team worker");
      }
      worktree = existing;
    }
    const project = this.projectById(input.project_id);
    const taken = new Set(this.seed.sessions.filter(s => s.project_id === project.id).map(s => s.creature));
    let creature = "";
    for (let n = 1; !creature; n++) {
      creature = FAKE_CREATURES.map(c => (n === 1 ? c : `${c}-${n}`)).find(c => !taken.has(c)) ?? "";
    }
    const repoId = worktree?.repo_id ?? input.repo_id;
    const repo = project.kind === "folder" ? undefined : repoId == null ? project.repos[0] : project.repos.find(r => r.id === repoId);
    if (!repo && project.kind !== "folder") throw new Error("[not_found] not found: repository in project");
    if (!repo && hostId !== "local") throw new Error("[remote_repository_required] Remote sessions require a repository");
    const location = repo && this.requireRepoHost(repo.id, hostId);
    if (location?.workRoot && ((input.mode ?? "chat") !== "terminal" || input.team)) {
      throw new Error("[local_host_required] This session requires a local host");
    }
    if (worktree && this.sessionWorktreeRepos.get(worktree.id) !== (location?.workRoot ? location.path : undefined)) {
      throw new Error("[remote_git_operation_refused] Remote Git operation refused");
    }
    // S-CW-10: a remote-only branch works on its local branch, and the folder is named after that one
    const local = !worktree && repo && input.branch != null ? this.localOfRemote(repo, input.branch) : null;
    const slug = slugify(input.name ?? "") || local || input.branch || creature;
    if (!worktree && repo && location) {
      const base = input.base_ref ?? repo.default_branch;
      const existing = input.branch != null && this.branchExists(repo, input.branch);
      const branch = local ?? input.branch ?? branchName(project.config.branch_prefix, slug);
      if (!existing && this.branchExists(repo, branch)) throw new Error(`[branch_exists] git: fatal: a branch named '${branch}' already exists`);
      const busy = existing ? this.checkedOutAt(repo, branch, hostId, location.path) : null;
      if (busy) throw new Error(`[branch_checked_out] fatal: '${branch}' is already used by worktree at '${busy}'`);
      const folder = location.workRoot
        ? `${location.workRoot.replace(/\/+$/, "")}/ac-wt-new-wt-${this.nextSessionId}`
        : `${location.path.replace(/[\\/][^\\/]*$/, "")}\\.worktrees\\${repo.name}\\${slugify(slug) || creature}`;
      let path = folder;
      for (let n = 2; this.seed.sessions.some(s => s.cwd === path); n++) path = `${folder}-${n}`;
      worktree = { id: `new-wt-${this.nextSessionId}`, repo_id: repo.id, path, branch, base_ref: base };
    }
    const cwd = worktree ? worktree.path : this.requireLocalProjectRoot(project);
    if (!cwd) throw new Error("[invalid] Worktree path is empty");
    const now = new Date().toISOString();
    const session: Session = {
      team: input.team ? { role: "lead" } : null,
      id: `new-s-${this.nextSessionId++}`,
      project_id: project.id,
      worktree,
      cwd,
      host_id: hostId,
      account_id: input.account_id ?? null,
      parent_id: input.parent_id ?? null,
      title: input.name ?? creature,
      creature,
      auto_named: input.name == null && input.branch == null,
      agent: input.agent ?? "claude",
      mode: input.mode ?? "chat",
      state: "starting",
      work_status: "in_progress",
      note: input.note ?? "",
      pinned: false,
      ticket: null,
      unread: false,
      last_seen_seq: null,
      created_at: now,
      updated_at: now,
      permission_mode: this.startingMode(input.agent ?? "claude", input.mode ?? "chat"),
      model: input.model ?? null,
      effort: input.effort ?? null,
      context_usage: null,
      cost_usd: null,
      switch: noSwitch(),
    };
    session.ticket = this.ledgerTicket(project, session.title) ?? this.ledgerTicket(project, worktree?.branch ?? "");
    if (session.mode === "terminal" && (this.isRemoteTerminal(session) || session.agent !== "blank")) this.startTerminalPty(session);
    if (worktree && location?.workRoot) this.sessionWorktreeRepos.set(worktree.id, location.path);
    this.seed.sessions.push(session);
    this.sessionsCreated++;
    this.emit("session-changed", structuredClone(session));
    const prior = session.ticket ? this.ledgerPrior(project, session.ticket) : null;
    if (prior) {
      const rejected = prior.section.rejected;
      const text = `Prior work on ${prior.ticket} (from the project ledger):\nLast retest: ${prior.section.last_retest ?? "none recorded"}\n` +
        (rejected.length ? "Tried, rejected — do not retry these without new evidence:" + rejected.map(r => `\n- ${r.approach} (evidence: ${r.evidence ?? "not recorded"})`).join("") : "Tried, rejected: none recorded");
      const item: TranscriptItem = { seq: 1, at: now, event: { type: "notice", text } };
      this.seed.transcripts[session.id] = [item];
      this.emit("transcript-appended", { session_id: session.id, item: structuredClone(item) });
    }
    return structuredClone(session);
  }

  async sessionUpdate(id: string, patch: SessionPatch): Promise<Session> {
    this.log("sessionUpdate", id, patch);
    const session = this.sessionById(id);
    if (patch.title !== undefined) {
      session.title = patch.title;
      session.auto_named = false;
    }
    if (patch.note !== undefined) session.note = patch.note;
    if (patch.pinned !== undefined) session.pinned = patch.pinned;
    if (patch.work_status !== undefined) session.work_status = patch.work_status;
    session.updated_at = new Date().toISOString();
    this.emit("session-changed", structuredClone(session));
    return structuredClone(session);
  }

  private worktreeIsShared(session: Session): boolean {
    const id = session.worktree?.id;
    return id != null && this.sessions.some(s => s.id !== session.id && s.worktree?.id === id);
  }

  /**
   * Removes the session and frees its children. The branch can go with the final reference. Uncommitted changes (S-SB-7)
   * refuse, naming the first five files as the core does. Local-only files (S-SB-7) need the list the dialog showed. A
   * broken worktree (S-SB-7) is left as it is: the session goes, the branch stays.
   */
  async sessionDelete(id: string, deleteBranch: boolean, localFiles?: LocalOnlyFiles): Promise<boolean> {
    return (await this.sessionDeleteReviewed(id, deleteBranch, localFiles)).branch_deleted;
  }

  async sessionDeleteReviewed(id: string, deleteBranch: boolean, localFiles?: LocalOnlyFiles, expectedProof?: BranchMergeProof): Promise<SessionDeleteResult> {
    const args = expectedProof ? [localFiles, expectedProof] : localFiles === undefined ? [] : [localFiles];
    this.log("sessionDelete", id, deleteBranch, ...args);
    return this.deleteSession(id, deleteBranch, localFiles, this.cleaningUp, expectedProof);
  }

  async deletionWaiveArchive(jobId: string, attempt: number): Promise<SessionDeleteResult> {
    this.log("deletionWaiveArchive", jobId, attempt);
    for (const [id, preview] of this.deletePreviews) {
      const archive = preview.archive_failure;
      if (!archive || archive.job_id !== jobId || archive.attempt !== attempt) continue;
      const choice = this.archiveChoices.get(jobId);
      this.archiveChoices.delete(jobId);
      delete preview.archive_failure;
      const reviewed = choice?.attempt === attempt ? choice : undefined;
      return this.deleteSession(id, archive.delete_branch, reviewed?.files, false, reviewed?.proof);
    }
    throw new Error("[session_changed_during_deletion] session changed during deletion; preview again");
  }

  private deleteSession(id: string, deleteBranch: boolean, localFiles: LocalOnlyFiles | undefined, cleanup: boolean, expectedProof?: BranchMergeProof): SessionDeleteResult {
    const session = this.sessionById(id);
    const preview = this.deletePreviews.get(id);
    const broken = preview?.broken === true;
    if (!broken && preview && preview.uncommitted_total > 0) {
      const named = preview.uncommitted.slice(0, 5);
      const more = preview.uncommitted_total > named.length ? ` (+${preview.uncommitted_total - named.length})` : "";
      throw new Error(`[worktree_dirty] git: Worktree has modified or untracked files: ${named.join(", ")}${more}`);
    }
    const found = preview?.local_files;
    if (!cleanup && !broken && found && found.total > 0 && !sameLocalFiles(found, localFiles)) {
      throw new Error("[worktree_has_local_files] worktree has local-only files that are not in git");
    }
    const archive = preview?.archive_failure;
    if (archive) {
      archive.delete_branch &&= deleteBranch;
      this.archiveChoices.set(archive.job_id, { attempt: archive.attempt, files: cleanup ? undefined : localFiles, proof: expectedProof });
      throw new Error("[archive_failed] Archive script failed.");
    }
    const lastWorktree = this.worktreeIsShared(session) ? null : session.worktree;
    const proof = preview?.branch_proof;
    const branchDeleted = !!(deleteBranch && lastWorktree && !broken && proof && expectedProof
      && proof.target === expectedProof.target && proof.base === expectedProof.base
      && proof.result === expectedProof.result && proof.branch_tip === expectedProof.branch_tip);
    const branchChanged = proof && expectedProof && proof.branch_tip !== expectedProof.branch_tip;
    if (session.team?.role === "worker") {
      const leadId = session.team.lead_id;
      if (this.sessions.some(s => s.id === leadId && s.team?.role === "lead")) {
        const used = this.sessionTokens(id);
        this.removedWorkerTokens.set(leadId, (this.removedWorkerTokens.get(leadId) ?? 0) + used);
      }
    }
    this.seed.sessions.splice(this.seed.sessions.indexOf(session), 1);
    this.drafts.session.delete(id);
    this.deletePreviews.delete(id);
    // its tabs go with it, and the shells of its terminal tabs end (M27-T01)
    this.liveTabs();
    this.teamBudgets.delete(id);
    this.removedWorkerTokens.delete(id);
    for (const child of this.seed.sessions) if (child.parent_id === id) child.parent_id = null;
    if (lastWorktree && !branchDeleted) this.kept.add(`${lastWorktree.repo_id}:${lastWorktree.branch}`);
    this.emit("session-removed", { id });
    const lostCount = this.seed.lostEntries.length;
    this.seed.lostEntries = this.seed.lostEntries.filter(e => e.sessionId !== id);
    this.dismissedLost.delete(id);
    if (this.seed.lostEntries.length !== lostCount) this.emit("lost-changed", null);
    return {
      branch_deleted: branchDeleted,
      branch_kept: deleteBranch && session.worktree && !branchDeleted
        ? branchChanged ? "BranchChanged" : "MergeUnproved"
        : null,
    };
  }

  async sessionOpen(id: string, limit?: number): Promise<TranscriptPage> {
    this.log("sessionOpen", id, ...(limit === undefined ? [] : [limit]));
    this.setUnread(id, false);
    const items = this.transcriptRows(id);
    let start = Math.max(0, items.length - (limit || 200));
    if (start > 0) {
      const resolvedPermissions = new Set<string>();
      const resolvedQuestions = new Set<string>();
      for (let index = items.length - 1; index >= 0; index--) {
        const { event } = items[index]!;
        if (event.type === "permission_resolved") resolvedPermissions.add(event.request_id);
        else if (event.type === "question_resolved") resolvedQuestions.add(event.request_id);
        else if (event.type === "permission_requested" && !resolvedPermissions.has(event.request_id)) {
          start = Math.min(start, index);
        } else if (event.type === "question_asked" && !resolvedQuestions.has(event.request_id)) {
          start = Math.min(start, index);
        }
      }
    }
    return { items: structuredClone(items.slice(start)), has_more: start > 0 };
  }

  async sessionTranscriptPage(id: string, beforeSeq: number | null, limit?: number): Promise<TranscriptPage> {
    this.log("sessionTranscriptPage", id, beforeSeq, ...(limit === undefined ? [] : [limit]));
    this.sessionById(id);
    const items = this.transcriptRows(id);
    const cursor = beforeSeq === null ? -1 : items.findIndex(item => item.seq >= beforeSeq);
    const end = cursor < 0 ? items.length : cursor;
    const start = Math.max(0, end - Math.min(limit || 200, 1000));
    return { items: structuredClone(items.slice(start, end)), has_more: start > 0 };
  }

  async sessionTranscriptItem(id: string, seq: number): Promise<TranscriptItem> {
    this.log("sessionTranscriptItem", id, seq);
    this.sessionById(id);
    const row = this.transcriptRows(id).find(item => item.seq === seq);
    if (!row) throw new Error(`[not_found] not found: transcript row ${seq} of session ${id}`);
    return structuredClone(row);
  }

  async sessionTaskTranscript(id: string): Promise<TranscriptItem[]> {
    this.log("sessionTaskTranscript", id);
    this.sessionById(id);
    type TaskRows = {
      start?: TranscriptItem; toolStart?: TranscriptItem; finish?: TranscriptItem; toolFinish?: TranscriptItem; details: TranscriptItem[];
      known: boolean; latest: number;
    };
    const tasks = new Map<string, TaskRows>();
    const markers: TranscriptItem[] = [];
    // ponytail: match the core's 200 tasks and 20 step/progress rows per task.
    for (const row of this.transcriptRows(id)) {
      const { event } = row;
      if (event.type === "session_started" || event.type === "exited") {
        markers.push(row);
        continue;
      }
      switch (event.type) {
        case "task_started": case "task_progress": case "task_finished": case "task_step":
        case "tool_started": case "tool_finished":
          break;
        default:
          continue;
      }
      const taskId = event.type === "task_step" ? event.task_id : event.id;
      const task = tasks.get(taskId) ?? { known: false, latest: row.seq, details: [] };
      tasks.set(taskId, task);
      task.latest = row.seq;
      switch (event.type) {
        // A tool row and a lifecycle row complete each other (description, agent type): one of each kind, like the core.
        case "tool_started":
          task.known ||= event.name === "Agent" || event.name === "Task";
          task.toolStart ??= row;
          break;
        case "tool_finished":
          task.toolFinish = row;
          break;
        case "task_started":
          task.known = true;
          task.start ??= row;
          break;
        case "task_finished":
          task.known = true;
          task.finish = row;
          break;
        case "task_step": case "task_progress":
          task.known = true;
          task.details.push(row);
          if (task.details.length > 20) task.details.shift();
          break;
      }
    }
    const selected = [...tasks.values()].filter(task => task.known).sort((a, b) => b.latest - a.latest).slice(0, 200);
    for (const { start, toolStart, finish, toolFinish, details } of selected) {
      for (const row of [toolStart, start, finish, toolFinish]) if (row) markers.push(row);
      markers.push(...details);
    }
    return structuredClone(markers.sort((a, b) => a.seq - b.seq));
  }

  private transcriptRows(id: string): TranscriptItem[] {
    return [...(this.seed.transcripts[id] ?? [])].sort((a, b) => a.seq - b.seq);
  }

  async sessionMarkRead(id: string): Promise<void> {
    this.log("sessionMarkRead", id);
    this.setUnread(id, false);
  }

  async sessionMarkUnread(id: string): Promise<void> {
    this.log("sessionMarkUnread", id);
    this.setUnread(id, true);
  }

  async sessionFocus(id: string | null): Promise<void> {
    this.log("sessionFocus", id);
  }

  async tabsGet(): Promise<TabsState> {
    this.log("tabsGet");
    const keys = [...new Set(this.liveTabs().map(tab => this.tabKey(tab)))];
    const current = this.currentWorkspace !== null && keys.includes(this.currentWorkspace) ? this.currentWorkspace : null;
    return structuredClone({ workspaces: keys.map(key => this.workspaceTabs(key)), current });
  }

  async tabsOpen(target: TabTarget): Promise<WorkspaceTabs> {
    this.log("tabsOpen", target);
    const terminal = target.kind === "terminal";
    if (terminal && target.shell !== undefined) {
      // As the core: a shell must be one it knows and installed here (the fake's WSL always is).
      const installed: Record<string, boolean> = {
        pwsh: this.availableShells.powershell7, powershell: this.availableShells.windows_powershell,
        cmd: this.availableShells.cmd, "git-bash": this.availableShells.git_bash, wsl: true,
      };
      if (!(target.shell in installed)) throw new Error(`[invalid] unknown shell "${target.shell}"`);
      if (!installed[target.shell]) throw new Error(`[invalid] ${target.shell} was not found on PATH`);
    }
    const session = this.sessionById(target.session_id);
    if (((target.kind === "session" || terminal) !== (target.target === null)) || target.target === "") {
      throw new Error(`[invalid] a ${target.kind} tab ${target.kind === "session" || terminal ? "has no" : "needs a"} target`);
    }
    if (!terminal && target.shell !== undefined) throw new Error(`[invalid] a ${target.kind} tab has no shell`);
    if (terminal && !this.tabShellHost(session.host_id)) throw new Error("[local_host_required] a terminal tab runs a shell on this computer only");
    let tab = terminal ? undefined : this.liveTabs().find(t => t.session_id === session.id && t.kind === target.kind && t.target === target.target);
    if (!tab) {
      if (this.tabRows.length >= 500) throw new Error("[invalid] at most 500 tabs are open");
      // M27-T01: a terminal tab is always a new one, with the lowest number free in its workspace
      const number = () => {
        const key = this.tabKey({ id: "", kind: "terminal", session_id: session.id, target: null, pinned: false });
        const taken = new Set(this.liveTabs().filter(t => t.kind === "terminal" && this.tabKey(t) === key).map(t => Number(t.target)));
        let n = 1;
        while (taken.has(n)) n++;
        return String(n);
      };
      tab = { id: `tab-${++this.tabSeq}`, kind: target.kind, session_id: session.id, target: terminal ? number() : target.target, pinned: false };
      if (terminal && target.shell !== undefined) tab.shell = target.shell;
      this.tabRows.push(tab);
    }
    return structuredClone(this.activateTab(tab));
  }

  async tabsActivate(id: string | null): Promise<WorkspaceTabs | null> {
    this.log("tabsActivate", id);
    if (id === null) {
      this.currentWorkspace = null;
      return null;
    }
    return structuredClone(this.activateTab(this.tabById(id)));
  }

  async tabsClose(ids: string[]): Promise<void> {
    this.log("tabsClose", ids);
    // ponytail: an emptied workspace's entry stays; nothing shows it (`tabsGet` lists workspaces from their tabs)
    this.tabRows = this.liveTabs().filter(tab => !ids.includes(tab.id));
    // M27-T01: a closed terminal tab's shell ends with it
    for (const id of ids) this.endTabShell(id);
  }

  /** M27-T01: the tab's shell (PTY `tab:<id>`) starts when none runs; output, subscription and keys as in `ptyOpen`. */
  async termOpen(tabId: string, cols: number, rows: number, onData: (data: string) => void): Promise<PtyAttach> {
    this.log("termOpen", tabId, cols, rows, onData);
    const tab = this.tabById(tabId);
    if (tab.kind !== "terminal") throw new Error(`[invalid] tab ${tabId} is not a terminal`);
    const session = this.sessionById(tab.session_id);
    if (!this.tabShellHost(session.host_id)) throw new Error("[local_host_required] a terminal tab runs a shell on this computer only");
    const wsl = session.host_id !== "local";
    const key = `tab:${tabId}`;
    const greeting = wsl ? `fake login shell (${session.host_id})\r\n${session.cwd}$ `
      : `fake shell${tab.shell ? ` (${tab.shell})` : ""}\r\n${session.cwd}> `;
    if (!this.ptys.has(key)) {
      // M27-T08b: as the core, a stopped distro (or one the list does not name) is never booted by a terminal tab
      if (wsl && this.seed.wslDistros?.find(d => (d.hostId ?? `wsl:${d.name}`) === session.host_id)?.state !== "running") {
        throw new Error("[remote_terminal_refused] Remote terminal operation refused");
      }
      const limit = this.seed.settings.terminal.max_terminals;
      if (this.ptyInfos.size >= limit) throw new Error(`[terminal_limit] Too many terminals open (limit ${limit}). Close one or raise the limit in Settings.`);
      this.tabInput.delete(tabId);
      this.ptyInfos.set(key, { id: key, pid: null, started_at: new Date().toISOString(), title: `Terminal ${tab.target}`,
        hosted: !wsl && this.seed.settings.terminal.keep_terminals_running, unjobbed: false, history_error: false });
      this.startHostedHistory(key, greeting);
    }
    this.ptys.set(key, onData);
    const subscription = this.nextPtySubscription++;
    this.ptySubscriptions.set(key, subscription);
    onData(greeting);
    return { subscription };
  }

  async termWrite(tabId: string, data: string): Promise<void> {
    this.log("termWrite", tabId, data);
    const write = this.ptys.get(`tab:${tabId}`);
    if (!write) throw new Error(`[pty_not_attached] PTY not attached: tab:${tabId}`);
    if (data.includes("\x03")) this.busyTabs.delete(tabId);
    const lines = ((this.tabInput.get(tabId) ?? "") + data).split("\r");
    const pending = lines.pop()!;
    if (lines.includes("exit")) {
      this.endTabShell(tabId);
      this.emit("term-ended", { tab_id: tabId, code: 0 });
      return;
    }
    if (lines.some(line => line.startsWith("ping "))) this.busyTabs.add(tabId);
    // Five characters are enough to rule out an exact "exit" on this line, and to tell a `ping `.
    this.tabInput.set(tabId, pending.slice(0, 5));
    this.emitPtyOutput(`tab:${tabId}`, data.replace(/\r/g, "\r\n> "));
  }

  async termResize(tabId: string, cols: number, rows: number): Promise<void> {
    this.log("termResize", tabId, cols, rows);
  }

  /** S-RS-5: recorded only, as `ptyAck`. */
  async termAck(tabId: string, subscription: number, units: number): Promise<void> {
    this.log("termAck", tabId, subscription, units);
  }

  async termDetach(tabId: string, subscription: number): Promise<void> {
    this.log("termDetach", tabId, subscription);
    this.dropPtySubscription(`tab:${tabId}`, subscription);
  }

  /** M27-T02: a `ping ` line keeps the fake shell busy until Ctrl C; no shell runs no command. M27-T08b: a live WSL shell always does. */
  async termRunningWork(tabId: string): Promise<boolean> {
    this.log("termRunningWork", tabId);
    const wsl = this.sessionById(this.tabById(tabId).session_id).host_id !== "local";
    return this.ptys.has(`tab:${tabId}`) && (wsl || this.busyTabs.has(tabId));
  }

  /** M27-T08b: this computer and WSL run terminal tabs; SSH hosts and containers do not. */
  private tabShellHost(hostId: string): boolean {
    return hostId === "local" || hostId.startsWith("wsl:");
  }

  private endTabShell(tabId: string): void {
    const key = `tab:${tabId}`;
    this.endHostedHistory(key, 0);
    this.tabInput.delete(tabId);
    this.busyTabs.delete(tabId);
    this.ptys.delete(key);
    this.ptyInfos.delete(key);
    this.ptySubscriptions.delete(key);
  }

  async tabsPin(id: string, pinned: boolean): Promise<WorkspaceTabs> {
    this.log("tabsPin", id, pinned);
    const tab = this.tabById(id);
    const others = this.workspaceTabs(this.tabKey(tab)).tabs.filter(t => t.id !== id);
    const order = [...others.filter(t => t.pinned).map(t => t.id), id, ...others.filter(t => !t.pinned).map(t => t.id)];
    tab.pinned = pinned;
    return structuredClone(this.reorderTabs(order));
  }

  async tabsMove(id: string, to: number): Promise<WorkspaceTabs> {
    this.log("tabsMove", id, to);
    const tab = this.tabById(id);
    const order = this.workspaceTabs(this.tabKey(tab)).tabs;
    const pinnedCount = order.filter(t => t.pinned).length;
    const [start, end] = tab.pinned ? [0, pinnedCount - 1] : [pinnedCount, order.length - 1];
    const ids = order.map(t => t.id).filter(other => other !== id);
    ids.splice(Math.max(start, Math.min(end, Math.trunc(to))), 0, id);
    return structuredClone(this.reorderTabs(ids));
  }

  /** The core's workspace key (crates/ac-core/src/tabs.rs): the worktree, else the folder project on its host, else the session alone. */
  private tabKey(tab: TabRef): string {
    const session = this.sessionById(tab.session_id);
    if (session.worktree) return `wt:${session.worktree.id}`;
    const folder = this.seed.projects.find(project => project.id === session.project_id)?.kind === "folder";
    return folder ? `dir:${session.project_id}@${session.host_id}` : `s:${session.id}`;
  }

  /** The tabs in the core's order; a tab never outlives its session (ON DELETE CASCADE), and a terminal tab's shell goes with it. */
  private liveTabs(): TabRef[] {
    const known = new Set(this.seed.sessions.map(session => session.id));
    for (const tab of this.tabRows) if (!known.has(tab.session_id)) this.endTabShell(tab.id);
    this.tabRows = this.tabRows.filter(tab => known.has(tab.session_id));
    return this.tabRows;
  }

  private tabById(id: string): TabRef {
    const tab = this.liveTabs().find(t => t.id === id);
    if (!tab) throw new Error(`[not_found] not found: tab ${id}`);
    return tab;
  }

  private workspaceTabs(key: string): WorkspaceTabs {
    const tabs = this.liveTabs().filter(tab => this.tabKey(tab) === key);
    const open = this.openWorkspaces.get(key);
    const active = open?.active != null && tabs.some(tab => tab.id === open.active) ? open.active : null;
    return { key, tabs: [...tabs.filter(t => t.pinned), ...tabs.filter(t => !t.pinned)], active, last_visit: open?.last_visit ?? null };
  }

  private activateTab(tab: TabRef): WorkspaceTabs {
    const key = this.tabKey(tab);
    this.openWorkspaces.set(key, { active: tab.id, last_visit: new Date().toISOString().replace(/\.\d+Z$/, "Z") });
    this.currentWorkspace = key;
    return this.workspaceTabs(key);
  }

  /** Puts one workspace's tabs in `ids` order in the places they hold among all tabs, as the core reuses their positions. */
  private reorderTabs(ids: string[]): WorkspaceTabs {
    const byId = new Map(this.tabRows.map(tab => [tab.id, tab]));
    const slots = this.tabRows.flatMap((tab, index) => (ids.includes(tab.id) ? [index] : []));
    slots.forEach((slot, n) => { this.tabRows[slot] = byId.get(ids[n]!)!; });
    return this.workspaceTabs(this.tabKey(byId.get(ids[0]!)!));
  }

  async sessionSleep(id: string): Promise<Session> {
    this.log("sessionSleep", id);
    if (this.demoTasks.has(id)) this.cancelTurn(id);
    const session = this.moveTo(id, "sleeping");
    if (session.mode === "terminal" && session.host_id === "local") {
      this.endHostedHistory(id, null);
      this.ptys.delete(id);
      this.ptyInfos.delete(id);
      this.ptySubscriptions.delete(id);
    }
    if (session.team?.role === "worker" && this.clearLostEntries([id])) {
      this.emit("lost-changed", null);
    }
    return session;
  }

  /** Same running set as cleanup's protection of live sessions. */
  private teamRunning(session: Session): boolean {
    return ["starting", "working", "needs_permission", "waiting_input"].includes(session.state);
  }

  private sessionTokens(id: string): number {
    return (this.seed.transcripts[id] ?? []).reduce((sum, row) =>
      sum + (row.event.type === "turn_completed" ? (row.event.input_tokens ?? 0) + (row.event.output_tokens ?? 0) : 0), 0);
  }

  private teamSnapshot(leadId: string): TeamView {
    const lead = this.sessionById(leadId);
    const members = lead.team?.role === "lead" ? this.sessions.filter(s => s.id === leadId || s.team?.role === "worker" && s.team.lead_id === leadId) : [];
    const used = members.reduce((n, s) => n + this.sessionTokens(s.id), this.removedWorkerTokens.get(leadId) ?? 0);
    const custom = this.teamBudgets.get(leadId);
    const budget = custom ?? this.seed.settings.team.token_budget;
    return structuredClone({
      lead_id: leadId,
      roster_state: "current",
      running: this.sessions.filter(s => s.team?.role === "worker" && s.team.lead_id === leadId && this.teamRunning(s)).length,
      per_session_limit: this.seed.settings.team.max_workers_per_session,
      tokens_used: used, token_budget: budget, budget_custom: custom !== undefined, paused: budget > 0 && used >= budget,
      queued: (this.seed.teamQueued ?? []).filter(q => q.lead_id === leadId),
      spawn_requests: (this.seed.teamRequests ?? []).filter(r => r.lead_id === leadId),
    });
  }

  private announceTeam(leadId: string): void {
    this.emit("team-changed", this.teamSnapshot(leadId));
  }

  async teamView(leadId: string): Promise<TeamView> {
    this.log("teamView", leadId);
    return this.teamSnapshot(leadId);
  }

  async teamBudgetSet(leadId: string, budget: number | null): Promise<TeamView> {
    this.log("teamBudgetSet", leadId, budget);
    if (this.sessionById(leadId).team?.role !== "lead") throw new Error("[invalid] not a team lead");
    if (budget !== null && (!Number.isInteger(budget) || budget < 0 || budget >= 2 ** 64)) {
      throw new Error("invalid team budget");
    }
    const wasPaused = this.teamSnapshot(leadId).paused;
    if (budget === null) this.teamBudgets.delete(leadId);
    else this.teamBudgets.set(leadId, budget);

    return this.applyTeamBudget(leadId, wasPaused);
  }

  private applyTeamBudget(leadId: string, wasPaused: boolean): TeamView {
    if (!wasPaused && this.teamSnapshot(leadId).paused) {
      this.sleepTeamWorkers(leadId);
    }
    const view = this.teamSnapshot(leadId);
    this.emit("team-changed", view);
    return view;
  }

  async teamRestore(leadId: string): Promise<import("../bindings/TeamRestoreReport").TeamRestoreReport> {
    this.log("teamRestore", leadId);
    const lead = this.sessionById(leadId);
    if (lead.team?.role !== "lead") throw new Error("[invalid] not a team lead");
    const workers = this.sessions.filter(s => s.team?.role === "worker" && s.team.lead_id === leadId);
    const saved = (this.seed.teamQueued ?? []).filter(q => q.lead_id === leadId);
    const report: import("../bindings/TeamRestoreReport").TeamRestoreReport = {
      leadId, members: [], queueRestored: 0, queueTotal: saved.length,
      messagesDelivered: 0, messagesTotal: workers.reduce((n, w) => n + (this.queues.get(w.id)?.length ?? 0), 0),
    };
    const lost = (id: string) => this.seed.lostEntries.some(e => e.sessionId === id);
    const refusal = lead.host_id !== "local" ? "remote_team_not_supported" : this.teamSnapshot(leadId).paused ? "team_paused" : this.seed.teamRestoreFailures?.[leadId];
    if (refusal) {
      report.members.push([leadId, { kind: "NotRestored", reason: refusal }]);
      for (const w of workers) report.members.push([w.id, lost(w.id) ? { kind: "NotRestored", reason: refusal === "team_paused" ? refusal : "lead_not_restored" } : { kind: "LeftStopped" }]);
      return report;
    }
    let lostChanged = false;
    const restore = (session: Session) => {
      if (lost(session.id)) this.appendItem(session.id, { type: "notice", text: "notice.team_restored_cut" });
      lostChanged = this.clearLostEntries([session.id]) || lostChanged;
      this.restored.add(session.id);
      this.moveTo(session.id, "waiting_input");
    };
    try {
      restore(lead);
      report.members.push([leadId, { kind: "Restored" }]);
      for (const w of workers) {
        if (!lost(w.id)) { report.members.push([w.id, this.teamRunning(w) ? { kind: "Restored" } : { kind: "LeftStopped" }]); continue; }
        const failure = this.seed.teamRestoreFailures?.[w.id];
        if (failure) { report.members.push([w.id, { kind: "NotRestored", reason: failure }]); continue; }
        const running = workers.filter(s => s.id !== w.id && this.teamRunning(s)).length;
        const global = this.sessions.filter(s => s.team?.role === "worker" && s.id !== w.id && this.teamRunning(s)).length;
        if (running >= this.seed.settings.team.max_workers_per_session || global >= this.seed.settings.team.max_workers_global) {
          const queued = this.seed.teamQueued ??= [];
          if (!Object.values(this.seed.teamRestoreQueued ?? {}).includes(w.id)) {
            const queueId = `restore-${w.id}`;
            queued.push({ queue_id: queueId, lead_id: leadId, handle: `w${workers.indexOf(w) + 1}`, title: w.title, agent: w.agent, edit: false, position: queued.length + 1, reason: running >= this.seed.settings.team.max_workers_per_session ? "session_limit" : "global_limit" });
            (this.seed.teamRestoreQueued ??= {})[queueId] = w.id;
          }
          report.members.push([w.id, { kind: "Queued" }]);
          continue;
        }
        restore(w);
        report.members.push([w.id, { kind: "Restored" }]);
      }
      for (const q of saved) {
        const targetId = this.seed.teamRestoreQueued?.[q.queue_id];
        const running = this.sessions.filter(s => s.id !== targetId && s.team?.role === "worker" && s.team.lead_id === leadId && this.teamRunning(s)).length;
        const global = this.sessions.filter(s => s.id !== targetId && s.team?.role === "worker" && this.teamRunning(s)).length;
        if (running >= this.seed.settings.team.max_workers_per_session || global >= this.seed.settings.team.max_workers_global) { report.queueRestored++; continue; }
        if (targetId) {
          restore(this.sessionById(targetId));
          const member = report.members.find(([id]) => id === targetId);
          if (member) member[1] = { kind: "Restored" };
          delete this.seed.teamRestoreQueued![q.queue_id];
        } else {
          const worker = this.createTeamWorker({ request_id: q.queue_id, lead_id: leadId, title: q.title, agent: q.agent, edit: q.edit, task: this.seed.teamPendingTasks?.[q.queue_id] ?? q.title });
          report.members.push([worker.id, { kind: "Restored" }]);
        }
        this.seed.teamQueued = (this.seed.teamQueued ?? []).filter(row => row.queue_id !== q.queue_id);
        report.queueRestored++;
      }
      for (const w of workers) {
        if (!report.members.some(([id, o]) => id === w.id && o.kind === "Restored")) continue;
        for (const m of [...(this.queues.get(w.id) ?? [])]) {
          await this.sessionQueueSendNow(w.id, m.id);
          report.messagesDelivered++;
        }
      }
    } finally {
      if (lostChanged) this.emit("lost-changed", null);
    }
    this.announceTeam(leadId);
    return structuredClone(report);
  }

  async teamPendingCount(leadId: string): Promise<import("../bindings/PendingCount").PendingCount> {
    this.log("teamPendingCount", leadId);
    return this.pendingCount(leadId);
  }

  // Same rows as Rust's pending_discard: the lead's saved tasks and its workers' waiting messages.
  private pendingCount(leadId: string): import("../bindings/PendingCount").PendingCount {
    if (this.sessionById(leadId).team?.role !== "lead") throw new Error("[invalid] not a team lead");
    return {
      tasks: (this.seed.teamQueued ?? []).filter(q => q.lead_id === leadId).length,
      messages: this.sessions.filter(s => s.team?.role === "worker" && s.team.lead_id === leadId).reduce((n, w) => n + (this.queues.get(w.id)?.length ?? 0), 0),
    };
  }

  async teamPendingDiscard(leadId: string, expected: import("../bindings/PendingCount").PendingCount): Promise<void> {
    this.log("teamPendingDiscard", leadId, expected);
    const now = this.pendingCount(leadId);
    if (now.tasks !== expected.tasks || now.messages !== expected.messages) throw new Error("[invalid] pending_changed");
    for (const q of this.seed.teamQueued ?? []) {
      if (q.lead_id !== leadId) continue;
      if (this.seed.teamRestoreQueued) delete this.seed.teamRestoreQueued[q.queue_id];
      if (this.seed.teamPendingTasks) delete this.seed.teamPendingTasks[q.queue_id];
    }
    this.seed.teamQueued = (this.seed.teamQueued ?? []).filter(q => q.lead_id !== leadId);
    for (const worker of this.sessions.filter(s => s.team?.role === "worker" && s.team.lead_id === leadId)) this.queues.delete(worker.id);
    this.announceTeam(leadId);
  }

  async teamRequests(): Promise<SpawnRequest[]> {
    this.log("teamRequests");
    return structuredClone(this.seed.teamRequests ?? []);
  }

  private createTeamWorker(request: SpawnRequest): Session {
    const lead = this.sessionById(request.lead_id);
    let id: string;
    do { id = `new-s-${this.nextSessionId++}`; } while (this.sessions.some(s => s.id === id));
    const now = new Date().toISOString();
    const worker: Session = {
      ...structuredClone(lead), id, parent_id: null, team: { role: "worker", lead_id: lead.id },
      title: request.title, agent: request.agent, state: "working", auto_named: false,
      unread: false, last_seen_seq: null, pinned: false, created_at: now, updated_at: now,
      context_usage: null, cost_usd: null, switch: noSwitch(),
    };
    this.sessions.push(worker);
    this.seed.transcripts[id] = [];
    this.appendItem(id, { type: "user_message", text: request.task, attachments: [], steered: false });
    this.emit("session-changed", structuredClone(worker));
    return structuredClone(worker);
  }

  async teamSpawnAnswer(requestId: string, allow: boolean): Promise<void> {
    this.log("teamSpawnAnswer", requestId, allow);
    const request = this.seed.teamRequests?.find(r => r.request_id === requestId);
    if (!request) throw new Error(`[not_found] not found: spawn request ${requestId}`);
    this.sessionById(request.lead_id);
    this.seed.teamRequests = this.seed.teamRequests!.filter(r => r.request_id !== requestId);
    if (allow && !this.teamSnapshot(request.lead_id).paused) this.createTeamWorker(request);
    this.announceTeam(request.lead_id);
  }

  async teamStopAll(leadId: string): Promise<number> {
    this.log("teamStopAll", leadId);
    this.sessionById(leadId);
    this.seed.teamQueued = (this.seed.teamQueued ?? []).filter(q => q.lead_id !== leadId);
    this.seed.teamRequests = (this.seed.teamRequests ?? []).filter(r => r.lead_id !== leadId);
    const slept = this.sleepTeamWorkers(leadId);
    const workers = this.sessions.filter(s => s.team?.role === "worker" && s.team.lead_id === leadId);
    const lostChanged = this.clearLostEntries(workers.map(worker => worker.id));
    if (lostChanged) this.emit("lost-changed", null);
    this.announceTeam(leadId);
    return slept;
  }

  private sleepTeamWorkers(leadId: string): number {
    const workers = this.sessions.filter(s => s.team?.role === "worker" && s.team.lead_id === leadId && this.teamRunning(s));
    for (const worker of workers) {
      this.cancelTurn(worker.id);
      this.moveTo(worker.id, "sleeping");
    }
    return workers.length;
  }

  async teamWorkerRetry(workerId: string, agent: AgentKind | null): Promise<Session> {
    this.log("teamWorkerRetry", workerId, agent);
    const worker = this.sessionById(workerId);
    if (worker.team?.role !== "worker") throw new Error("[invalid] not a team worker");
    const leadId = worker.team.lead_id;
    if (this.teamSnapshot(leadId).paused) throw new Error("[invalid] team paused: budget reached");
    this.cancelTurn(workerId);
    let result: Session;
    if (agent === null) {
      result = this.moveTo(workerId, "starting");
      this.appendItem(workerId, { type: "user_message", text: "Continue the task where you stopped.", attachments: [], steered: false });
      this.turns.set(workerId, setTimeout(() => {
        if (this.sessions.find(s => s.id === workerId)?.state !== "starting") return;
        this.turns.delete(workerId);
        this.moveTo(workerId, "working");
        this.announceTeam(leadId);
      }, 300));
    } else {
      const task = this.seed.transcripts[workerId]?.find(item => item.event.type === "user_message")?.event;
      this.moveTo(workerId, "sleeping");
      result = this.createTeamWorker({ request_id: "", lead_id: leadId, title: worker.title, agent, edit: worker.worktree !== null, task: task?.type === "user_message" ? task.text : "" });
    }
    this.announceTeam(leadId);
    return result;
  }

  /** `starting` at once, `waiting_input` after 300 ms (the agent answering its handshake), unless the session was put to sleep or removed meanwhile. */
  async sessionWake(id: string): Promise<Session> {
    this.log("sessionWake", id);
    const session = this.sessionById(id);
    if (session.state === "disconnected") throw new Error("Session cannot wake");
    if (session.mode === "terminal" && (this.isRemoteTerminal(session) || session.agent !== "blank")) this.startTerminalPty(session);
    const woke = this.moveTo(id, "starting");
    setTimeout(() => {
      if (this.seed.sessions.find(s => s.id === id)?.state === "starting") this.moveTo(id, "waiting_input");
    }, 300);
    return woke;
  }

  /** Explicitly reattaches an offline remote terminal; it never creates a session or worktree. */
  async sessionReconnect(id: string): Promise<void> {
    this.log("sessionReconnect", id);
    const session = this.sessionById(id);
    const host = this.seed.hosts.find(h => h.id === session.host_id);
    if (session.mode !== "terminal" || session.state !== "disconnected"
      || !host?.enabled || host.kind === "local" || !session.worktree) {
      throw new Error("[remote_terminal_refused] Remote terminal operation refused");
    }
    this.startTerminalPty(session);
    session.reconnect = null;
    this.moveTo(id, "waiting_input");
  }

  private isRemoteTerminal(session: Session): boolean {
    return session.mode === "terminal" && this.seed.hosts.some(h => h.id === session.host_id && h.kind !== "local");
  }

  private startTerminalPty(session: Session): void {
    const host = this.seed.hosts.find(h => h.id === session.host_id);
    if (!host?.enabled) throw new Error("[remote_terminal_refused] Remote terminal operation refused");
    if (host.kind === "local" && this.ptys.has(session.id)) return;
    const limit = this.seed.settings.terminal.max_terminals;
    if (!this.ptys.has(session.id) && this.ptys.size >= limit) throw new Error(`[terminal_limit] Too many terminals open (limit ${limit}). Close one or raise the limit in Settings.`);
    this.ptyInfos.set(session.id, { id: session.id, pid: null, started_at: new Date().toISOString(), title: session.title,
      hosted: host.kind === "local" && this.seed.settings.terminal.keep_terminals_running, unjobbed: false, history_error: false });
    this.startHostedHistory(session.id, "fake shell\r\n> ");
    this.ptys.set(session.id, () => {});
  }

  async hostQuickTerminal(id: string, cols: number, rows: number, onData: (data: string) => void): Promise<string> {
    this.log("hostQuickTerminal", id, cols, rows, onData);
    const host = this.seed.hosts.find(h => h.id === id);
    if (!host?.enabled || host.kind === "local" || !host.work_root || !validWorkRoot(host.work_root)) {
      throw new Error("[remote_terminal_refused] Remote terminal operation refused");
    }
    const key = `host-quick:${crypto.randomUUID()}`;
    const limit = this.seed.settings.terminal.max_terminals;
    if (this.ptys.size >= limit) throw new Error(`[terminal_limit] Too many terminals open (limit ${limit}). Close one or raise the limit in Settings.`);
    this.ptyInfos.set(key, { id: key, pid: null, started_at: new Date().toISOString(), title: null, hosted: false, unjobbed: false, history_error: false });
    this.ptys.set(key, onData);
    onData("fake shell\r\n> ");
    return key;
  }

  async repoBranches(repoId: string, hostId?: string): Promise<string[]> {
    this.log("repoBranches", repoId, ...(hostId ? [hostId] : []));
    this.requireRepoHost(repoId, hostId);
    return this.branchesOf(repoId);
  }

  private requireRepoHost(repoId: string, hostId = "local"): { path: string; workRoot: string | null } {
    const host = this.seed.hosts.find(h => h.id === hostId);
    if (!host) throw new Error("[remote_git_operation_refused] Remote Git operation refused");
    if (host.kind === "local") {
      const repo = this.seed.projects.flatMap(project => project.repos).find(repo => repo.id === repoId);
      if (!repo) throw new Error(`[not_found] not found: repository ${repoId}`);
      if (!repo.path) throw new Error("[local_repository_missing] This repository has no local copy");
      return { path: repo.path, workRoot: null };
    }
    const path = this.remoteRepoPaths.get(hostId)?.get(repoId);
    if (!path) throw new Error("[remote_repository_path_missing] Remote repository path is missing");
    const name = host.kind === "wsl" ? host.distro : host.target;
    const direct = host.kind === "ssh" && host.target === null && host.ssh_checked;
    if (!host.enabled || !host.work_root || !validWorkRoot(host.work_root)
      || !validWorkRoot(path)
      || (!direct && (name == null || !validTarget(name) || name.includes("@-") || (host.kind === "docker" && name.includes("@"))))
      || (host.kind === "ssh" && (path.includes("\\") || host.work_root.includes("\\")))) {
      throw new Error("[remote_git_operation_refused] Remote Git operation refused");
    }
    return { path, workRoot: host.work_root };
  }

  /** The core's `branch_plan`: `<prefix>/<slug>` of the name (or the branch asked for), whether it exists, where it is checked out, the first free name. */
  /** S-SB-7: the preview `setDeletePreview` gave the session, else nothing to lose. */
  async sessionDeletePreview(id: string): Promise<DeletePreview> {
    this.log("sessionDeletePreview", id);
    this.sessionById(id);
    return structuredClone(this.deletePreviews.get(id) ?? emptyDeletePreview());
  }

  /**
   * Test and dev helper: what the delete dialog of `sessionId` is told (S-SB-7); a field left out is the empty one (no
   * local-only file, not broken, no uncommitted change). Not a command, so not in `calls`.
   */
  setDeletePreview(sessionId: string, preview: Partial<DeletePreview>): void {
    this.deletePreviews.set(sessionId, { ...emptyDeletePreview(), ...structuredClone(preview) });
  }

  async sessionBranchPlan(input: CreateSessionInput): Promise<BranchPlan | null> {
    this.log("sessionBranchPlan", input);
    const project = this.projectById(input.project_id);
    const hostId = input.host_id ?? "local";
    if (project.kind === "folder") {
      if (hostId !== "local") throw new Error("[remote_repository_required] Remote sessions require a repository");
      return null;
    }
    const repo = input.repo_id == null ? project.repos[0] : project.repos.find(r => r.id === input.repo_id);
    if (!repo) throw new Error("[not_found] not found: repository in project");
    const { path } = this.requireRepoHost(repo.id, hostId);
    const slug = slugify(input.name ?? "");
    const branch = input.branch ?? (slug ? branchName(project.config.branch_prefix, slug) : null);
    if (!branch) return null;
    const local = this.localOfRemote(repo, branch);
    if (local !== null) {
      let free = `${local}-2`;
      for (let n = 3; this.branchExists(repo, free) || this.branchExists(repo, `origin/${free}`); n++) free = `${local}-${n}`;
      return { branch, exists: true, checked_out_at: this.checkedOutAt(repo, local, hostId, path), free_name: free, local_branch: local };
    }
    let free = branch;
    for (let n = 2; this.branchExists(repo, free); n++) free = `${branch}-${n}`;
    return { branch, exists: this.branchExists(repo, branch), checked_out_at: this.checkedOutAt(repo, branch, hostId, path), free_name: free, local_branch: null };
  }

  /** Opens nothing; a test makes it fail with `failNext("openInEditor", …)`. */
  async openIn(id: string, path: string): Promise<void> {
    this.log("openIn", id, path);
    if (!this.seed.settings.general.open_in.some(app => app.id === id)) throw new Error(`[unknown_open_in] unknown open_in id: ${id}`);
  }

  async openInEditor(path: string): Promise<void> {
    this.log("openInEditor", path);
  }

  async openInEditorAt(hostId: string, path: string, line: number, column?: number): Promise<void> {
    this.log("openInEditorAt", hostId, path, line, column);
  }

  async openUrl(url: string): Promise<void> {
    this.log("openUrl", url);
  }

  availableShells: AvailableShells = { windows_powershell: true, powershell7: true, git_bash: true, cmd: true };

  async fontsInstalled(): Promise<FontInfo[]> {
    this.log("fontsInstalled");
    return structuredClone(this.seed.fonts);
  }

  async terminalAvailableShells(): Promise<AvailableShells> {
    this.log("terminalAvailableShells");
    return structuredClone(this.availableShells);
  }

  /** A shell that greets and echoes what is typed (a carriage return starts a new prompt line). Any session id works. */
  async ptyOpen(sessionId: string, cols: number, rows: number, onData: (data: string) => void, restart = false): Promise<PtyAttach> {
    this.log("ptyOpen", sessionId, cols, rows, onData);
    const session = this.seed.sessions.find(s => s.id === sessionId);
    if (session && this.isRemoteTerminal(session) && restart) {
      if ((session.state !== "exited" && session.state !== "error") || !session.worktree) {
        throw new Error("[remote_terminal_refused] Remote terminal operation refused");
      }
      this.startTerminalPty(session);
      this.moveTo(sessionId, "waiting_input");
    }
    // S-RS-4: viewing an owned remote session that is not running starts nothing: there is nothing to attach to
    if (session && this.isRemoteTerminal(session) && !this.ptys.has(sessionId)) return { subscription: null };
    if (session?.mode === "terminal" && session.state === "disconnected") return { subscription: null };
    if (!this.ptys.has(sessionId)) {
      const limit = this.seed.settings.terminal.max_terminals;
      if (this.ptys.size >= limit) throw new Error(`[terminal_limit] Too many terminals open (limit ${limit}). Close one or raise the limit in Settings.`);
      this.ptyInfos.set(sessionId, { id: sessionId, pid: null, started_at: new Date().toISOString(), title: session?.title ?? null,
        hosted: session?.mode === "terminal" && session.host_id === "local" && this.seed.settings.terminal.keep_terminals_running, unjobbed: false, history_error: false });
      this.startHostedHistory(sessionId, "fake shell\r\n> ");
    }
    this.ptys.set(sessionId, onData);
    const subscription = this.nextPtySubscription++;
    this.ptySubscriptions.set(sessionId, subscription);
    onData("fake shell\r\n> ");
    return { subscription };
  }

  async ptyDetach(sessionId: string, subscription: number): Promise<void> {
    this.log("ptyDetach", sessionId, subscription);
    this.dropPtySubscription(sessionId, subscription);
  }

  async hostViewOpen(key: string, fromSeq: string, cols: number, rows: number, onData: (event: HostViewEvent) => void): Promise<HostViewAttach> {
    this.log("hostViewOpen", key, fromSeq, cols, rows, onData);
    const from = hostSequence(fromSeq);
    const terminal = this.hostedTerminals.get(key);
    if (!terminal) throw new Error("[host_unavailable] Terminal host unavailable");
    if (from > terminal.seq + 1n) throw new Error("[invalid] Terminal sequence is ahead of output");
    const identity = { terminal: terminal.terminal, subscription: String(this.nextHostView++) };
    const initial = from === 0n ? 0n : from - 1n;
    const view: FakeHostView = {
      identity,
      send: event => {
        try { onData(event); }
        catch { terminal.views.delete(identity.subscription); }
      },
      sent: initial, acked: initial, paused: false,
    };
    terminal.views.set(identity.subscription, view);
    if (from === 0n) this.hostSnapshot(terminal, view, false);
    this.pumpHostView(terminal, view);
    return identity;
  }

  async hostViewAck(key: string, subscription: string, seq: string): Promise<void> {
    this.log("hostViewAck", key, subscription, seq);
    hostSequence(subscription);
    const parsed = hostSequence(seq);
    const terminal = this.hostedTerminals.get(key);
    const view = terminal?.views.get(subscription);
    if (!terminal || !view) return;
    if (parsed > view.sent) throw new Error("[invalid] Acknowledgement exceeds delivered terminal output");
    if (parsed > view.acked) view.acked = parsed;
    if (view.sent - view.acked < 128n * 1024n) view.paused = false;
    this.pumpHostView(terminal, view);
  }

  async hostViewDetach(key: string, subscription: string): Promise<void> {
    this.log("hostViewDetach", key, subscription);
    hostSequence(subscription);
    this.hostedTerminals.get(key)?.views.delete(subscription);
  }

  private startHostedHistory(key: string, greeting: string): void {
    this.hostedTerminals.delete(key);
    if (!this.ptyInfos.get(key)?.hosted) return;
    const bytes = new TextEncoder().encode(greeting);
    this.hostedTerminals.set(key, { terminal: crypto.randomUUID(), bytes, seq: BigInt(bytes.length), views: new Map() });
  }

  private emitPtyOutput(key: string, output: string): void {
    const terminal = this.hostedTerminals.get(key);
    if (terminal && !terminal.exit) {
      const append = new TextEncoder().encode(output);
      const fresh = append.subarray(Math.max(0, append.length - HOST_HISTORY));
      const retained = terminal.bytes.subarray(Math.max(0, terminal.bytes.length + fresh.length - HOST_HISTORY));
      terminal.bytes = new Uint8Array(retained.length + fresh.length);
      terminal.bytes.set(retained);
      terminal.bytes.set(fresh, retained.length);
      terminal.seq += BigInt(append.length);
      for (const view of terminal.views.values()) this.pumpHostView(terminal, view);
    }
    this.ptys.get(key)?.(output);
  }

  private endHostedHistory(key: string, code: number | null): void {
    const terminal = this.hostedTerminals.get(key);
    if (!terminal || terminal.exit) return;
    terminal.exit = { code };
    for (const view of terminal.views.values()) this.pumpHostView(terminal, view);
  }

  private hostSnapshot(terminal: FakeHostedTerminal, view: FakeHostView, gap: boolean): void {
    const end = terminal.seq;
    const start = end - BigInt(terminal.bytes.length);
    if (gap) view.send({ ...view.identity, type: "data_gap", from_seq: String(view.sent + 1n), to_seq: String(start) });
    if (!terminal.views.has(view.identity.subscription)) return;
    view.sent = start;
    view.acked = start;
    view.snapshot = { end, data: terminal.bytes, at: 0 };
    view.send({ ...view.identity, type: "snapshot_begin", from_seq: String(start + 1n), to_seq: String(end), bytes: terminal.bytes.length });
  }

  private pumpHostView(terminal: FakeHostedTerminal, view: FakeHostView): void {
    const id = view.identity.subscription;
    while (terminal.views.has(id)) {
      const snapshot = view.snapshot;
      if (snapshot && view.sent === snapshot.end) {
        view.snapshot = undefined;
        view.send({ ...view.identity, type: "snapshot_end", to_seq: String(snapshot.end) });
        continue;
      }
      const start = terminal.seq - BigInt(terminal.bytes.length);
      if (!snapshot && view.sent < start) {
        if (view.acked !== view.sent) return;
        this.hostSnapshot(terminal, view, true);
        continue;
      }
      if (!snapshot && view.sent === terminal.seq) {
        if (terminal.exit) {
          terminal.views.delete(id);
          view.send({ ...view.identity, type: "exit", code: terminal.exit.code });
        }
        return;
      }
      const credit = HOST_VIEW_CREDIT - Number(view.sent - view.acked);
      if (view.paused || credit === 0) {
        view.paused = true;
        return;
      }
      const data = snapshot?.data ?? terminal.bytes;
      const at = snapshot?.at ?? Number(view.sent - start);
      const bytes = [...data.subarray(at, at + Math.min(65536, credit))];
      view.sent += BigInt(bytes.length);
      if (snapshot) snapshot.at += bytes.length;
      view.send({ ...view.identity, type: snapshot ? "snapshot_chunk" : "output", seq: String(view.sent), bytes });
    }
  }

  /** S-RS-5: recorded only; the fake's shell never prints enough to be held. */
  async ptyAck(sessionId: string, subscription: number, units: number): Promise<void> {
    this.log("ptyAck", sessionId, subscription, units);
  }

  /** Test helper (S-RS-4): the view of `sessionId` missed a chunk, so its subscription ends and the window hears `pty-lost`. */
  losePty(sessionId: string): void {
    const subscription = this.ptySubscriptions.get(sessionId);
    if (subscription === undefined) return;
    this.dropPtySubscription(sessionId, subscription);
    this.emit("pty-lost", { subscription });
  }

  /** Only that view's: a newer view's stays. The pty runs on, its output going nowhere until the next open. */
  private dropPtySubscription(sessionId: string, subscription: number): void {
    if (this.ptySubscriptions.get(sessionId) !== subscription) return;
    this.ptySubscriptions.delete(sessionId);
    if (this.ptys.has(sessionId)) this.ptys.set(sessionId, () => {});
  }

  deliveries: DeliveryRow[] = [];
  holdNextReceipt = false;

  async deliveryList(sessionId: string): Promise<DeliveryRow[]> {
    return structuredClone(this.deliveries.filter(r => r.item.session_id === sessionId && r.item.state !== "delivered").sort((a, b) => a.seq - b.seq));
  }

  async deliveryRetry(id: string): Promise<DeliveryItem> {
    this.log("deliveryRetry", id);
    const row = this.deliveries.find(r => r.item.id === id);
    if (row?.retry !== "retry") throw new Error("delivery unavailable");
    this.deliveries = this.deliveries.filter(r => r !== row);
    const item = { ...row.item, id: crypto.randomUUID(), state: "delivered" as const, error: null };
    this.emit("delivery-changed", { session_id: item.session_id });
    return item;
  }

  async deliveryDiscard(id: string): Promise<void> {
    this.log("deliveryDiscard", id);
    const row = this.deliveries.find(r => r.item.id === id);
    if (!row) throw new Error("delivery unavailable");
    this.deliveries = this.deliveries.filter(r => r !== row);
    this.emit("delivery-changed", { session_id: row.item.session_id });
  }
  private drafts = { session: new Map<string, ComposerDraft>(), db: new Map<string, ComposerDraft>() };
  async draftGet(kind: DraftKind, sessionId: string): Promise<ComposerDraft | null> {
    this.log("draftGet", kind, sessionId);
    return structuredClone(this.drafts[kind].get(sessionId) ?? null);
  }
  async draftPut(draft: ComposerDraft): Promise<ComposerDraft> {
    this.log("draftPut", draft.kind, draft.session_id, draft.revision);
    const drafts = this.drafts[draft.kind];
    const current = drafts.get(draft.session_id);
    if (current && (current.revision > draft.revision || (current.revision === draft.revision &&
      (current.text !== draft.text || JSON.stringify(current.attachments) !== JSON.stringify(draft.attachments))))) {
      throw new Error("[conflict] The draft has a newer or different revision");
    }
    drafts.set(draft.session_id, structuredClone(draft));
    return structuredClone(draft);
  }
  async draftRemove(kind: DraftKind, sessionId: string, revision: number): Promise<void> {
    this.log("draftRemove", kind, sessionId, revision);
    const current = this.drafts[kind].get(sessionId);
    if (current && current.revision !== revision) throw new Error("[conflict] The draft has a newer or different revision");
    this.drafts[kind].delete(sessionId);
  }
  async draftFlushComplete(): Promise<void> {
    this.log("draftFlushComplete");
  }
  async draftAttachmentsMissing(kind: DraftKind, sessionId: string): Promise<string[]> {
    this.log("draftAttachmentsMissing", kind, sessionId);
    return this.drafts[kind].get(sessionId)?.attachments.filter(path => /^[\\/]{2}/.test(path) || this.chatImagesGone.has(path)) ?? [];
  }

  async terminalSendText(id: string, text: string): Promise<void> {
    this.log("terminalSendText", id, text);
    if (!this.ptyInfos.get(id)?.hosted || this.sessionById(id).state !== "waiting_input") {
      throw new Error("[input_refused_prompt] terminal input refused");
    }
    this.emitPtyOutput(id, `${text}\r\n> `);
  }

  async ptyWrite(sessionId: string, data: string): Promise<void> {
    const provision = this.provisionPtys.get(sessionId);
    if (provision) {
      // Demo completion: only the Enter key matters; typed bytes are never saved or logged.
      this.log("ptyWrite", sessionId);
      if (/[\r\n]/.test(data)) {
        const report = this.seed.provisionReports?.[provision.hostId];
        if (report) {
          for (const item of report.items) if (provision.items.includes(item.key)) {
            item.state = "ready"; item.fixable = false;
            item.detail = item.key === "git" ? "git version 2.43" : item.key === "tmux" ? "tmux 3.4" : "ok";
          }
          report.ready = ["git", "tmux", "work_root"].every(key => report.items.some(item => item.key === key && item.state === "ready"));
        }
        this.ptys.get(sessionId)?.("\r\nprovision done\r\n");
        this.provisionPtys.delete(sessionId); this.ptys.delete(sessionId); this.ptyInfos.delete(sessionId);
      }
      return;
    }
    if (sessionId.startsWith("ssh-key-install:") || sessionId.startsWith("host-provision:")) { this.log("ptyWrite", sessionId); return; }
    this.log("ptyWrite", sessionId, data);
    this.emitPtyOutput(sessionId, data.replace(/\r/g, "\r\n> "));
  }

  async ptyResize(sessionId: string, cols: number, rows: number): Promise<void> {
    this.log("ptyResize", sessionId, cols, rows);
  }

  async ptyList(): Promise<PtyInfo[]> {
    this.log("ptyList");
    return structuredClone([...this.ptyInfos.values()]);
  }

  async ptyKill(id: string): Promise<void> {
    this.log("ptyKill", id);
    this.provisionPtys.delete(id);
    if (!this.ptys.has(id)) return;
    if (this.seed.sessions.some(s => s.id === id)) this.ptyExit(id, null);
    else { this.endHostedHistory(id, null); this.ptys.delete(id); this.ptyInfos.delete(id); }
  }

  async ptyKillAll(): Promise<number> {
    this.log("ptyKillAll");
    this.provisionPtys.clear();
    let count = 0;
    for (const id of [...this.ptyInfos.keys()]) {
      if (!this.ptys.has(id)) continue;
      if (this.seed.sessions.some(s => s.id === id && s.mode === "terminal")) this.moveTo(id, "sleeping");
      this.endHostedHistory(id, null);
      this.ptys.delete(id);
      this.ptyInfos.delete(id);
      count++;
    }
    return count;
  }
  async hostStopAllLocal(keys: string[]): Promise<number> {
    this.log("hostStopAllLocal", keys);
    const entries = [...new Set(keys)].flatMap(key => this.ptyInfos.get(key) ?? []);
    for (const info of entries) {
      const owner = info.id.startsWith("tab:") ? this.tabById(info.id.slice(4)).session_id : info.id.replace(/:shell$/, "");
      const session = this.sessions.find(session => session.id === owner);
      if (info.id.startsWith("host-quick:") || (session && (session.host_id !== "local" || this.isRemoteTerminal(session))) || /(?:^|[\\/])(?:ssh|wsl|tmux)(?:\.exe)?$/i.test(info.title ?? "")) throw new Error("[remote_terminal_refused] Remote terminal operation refused");
    }
    let count = 0;
    for (const info of entries) {
      if (!this.ptys.has(info.id)) continue;
      if (this.sessions.some(s => s.id === info.id && s.mode === "terminal")) this.moveTo(info.id, "sleeping");
      this.endHostedHistory(info.id, null);
      this.ptys.delete(info.id);
      this.ptyInfos.delete(info.id);
      count++;
    }
    return count;
  }
  async hostSetTrayCountText(text: string): Promise<void> {
    this.log("hostSetTrayCountText", text);
    if ([...text].length > 256 || /\p{Cc}/u.test(text)) throw new Error("Invalid tray tooltip");
  }

  async appCommandCheck(command: string): Promise<boolean> {
    this.log("appCommandCheck", command);
    return this.knownCommands.has(command);
  }

  scanRows?: ScannedSignIn[];
  machineLogins?: HostSignIn[];
  configuredHosts?: SshConfigHost[];

  async accountsScan(onRow: (row: ScannedSignIn) => void): Promise<ScannedSignIn[]> {
    this.log("accountsScan");
    const rows = this.scanRows ? structuredClone(this.scanRows) : (["claude", "codex"] as const).map((provider): ScannedSignIn => {
      const status = this.seed.auth[statusKey(provider, null)] ?? { state: "logged_out", method: null, email: null, plan: null };
      return { provider, source: "system_default", folder: null, reference: null, status, problem: null,
        added: status.state === "logged_in" && !this.seed.accounts.some(a => a.provider === provider && a.is_default) };
    });
    for (const row of rows) onRow(structuredClone(row));
    return rows;
  }

  async accountUseScanned(provider: Provider, externalId: string): Promise<Account[]> {
    this.log("accountUseScanned", provider, externalId);
    const row = this.scanRows?.find(r => r.provider === provider && r.source === "orca" && r.reference === externalId);
    if (!row || !this.seed.settings.orca_import_enabled) throw new Error("Unavailable");
    let account = this.seed.accounts.find(a => a.provider === provider && a.external_id === externalId);
    if (!account) {
      account = { id: "scan-" + externalId, provider, label: row.status.email ?? provider, is_default: false,
        config_dir: "profile-" + externalId, source: "orca", external_id: externalId };
      this.seed.accounts.push(account);
      this.seed.auth[statusKey(provider, account.config_dir)] = row.status;
    }
    row.added = true;
    return this.accountSelect(provider, account.id);
  }

  async hostSignIns(hostId: string): Promise<HostSignIn[]> {
    this.log("hostSignIns", hostId);
    return this.machineLogins ?? (["claude", "codex"] as const).map(provider => ({
      provider, status: { state: "logged_out", email: null, method: null, plan: null },
      problem: null, checked_at: new Date().toISOString(),
    }));
  }

  async sshConfigHosts(): Promise<SshConfigHost[]> {
    this.log("sshConfigHosts");
    return this.configuredHosts ?? this.seed.sshAliases.map(alias => ({
      alias, address: alias, port: 22, user: "dev", key_path: "fixture-key",
      route: this.sshConfiguredRoutes.has(alias) ? "configured" : "direct",
      added: [...this.sshTuples.values()].includes(JSON.stringify([alias.toLowerCase(), 22, "dev"])),
    }));
  }

  async accountsList(): Promise<Account[]> {
    this.log("accountsList");
    const legacy = new Set(this.seed.accounts.filter(a => a.config_dir === null).map(a => a.id));
    this.seed.accounts = this.seed.accounts.filter(a => a.config_dir !== null);
    for (const session of this.seed.sessions) if (session.account_id && legacy.has(session.account_id)) session.account_id = null;
    return structuredClone(this.seed.accounts);
  }

  /** Registration without a disk, on a folder the app made: Claude stays unselected, Codex selects. Not a command (S-AC-14). */
  private addAccount(provider: Provider, label: string, configDir: string): Account[] {
    const clean = label.trim();
    if (clean === "") throw new Error("[account_label_empty] account label is empty");
    if (provider === "claude" && this.seed.accounts.some(a => a.provider === provider && a.label.toLowerCase() === clean.toLowerCase())) throw new Error("[claude_account_exists] This Claude account is already added.");
    if (provider === "codex") for (const account of this.seed.accounts) if (account.provider === provider) account.is_default = false;
    this.seed.accounts.push({ id: `new-acc-${this.nextAccountId++}`, provider, label: clean, config_dir: configDir, is_default: provider === "codex" });
    return structuredClone(this.seed.accounts);
  }

  /** Removing the selection returns to System default; sessions and usage lose the removed identity. */
  async accountRemove(id: string): Promise<Account[]> {
    this.log("accountRemove", id);
    const account = this.accountById(id);
    this.seed.accounts.splice(this.seed.accounts.indexOf(account), 1);
    this.seed.usage = this.seed.usage.filter(reading => reading.account_id !== id);
    for (const session of this.seed.sessions) if (session.account_id === id) session.account_id = null;
    return structuredClone(this.seed.accounts);
  }

  /** As the core (S-AC-17): a signed-out account of either provider is refused. The fake has no login files, so a Claude
   * account counts as signed out unless its status says logged in, and a Codex one only when its status says logged out. */
  async accountSelect(provider: Provider, id: string | null): Promise<Account[]> {
    this.log("accountSelect", provider, id);
    if (id !== null) {
      const account = this.accountById(id);
      if (account.provider !== provider) throw new Error("[account_provider_mismatch] the account belongs to another provider");
      const state = this.seed.auth[statusKey(provider, account.config_dir)]?.state;
      if (provider === "claude" ? state !== "logged_in" : state === "logged_out") throw new Error("[account_signed_out] Sign in to this account again before selecting it.");
    }
    this.requestAccountSwitch(provider, id);
    return structuredClone(this.seed.accounts);
  }

  async accountsEnvWarning(): Promise<string[]> {
    this.log("accountsEnvWarning");
    return [...this.envWarning];
  }

  private accountRuns(provider: Provider, id: string | null): Session[] {
    return this.seed.sessions.filter(s => s.host_id === "local" && s.agent === provider && s.account_id !== id && this.teamRunning(s));
  }

  private requestAccountSwitch(provider: Provider, id: string | null): void {
    this.switchAsk = null;
    const previous = this.seed.accounts.find(a => a.provider === provider && a.is_default)?.id ?? null;
    if (previous === id) return;
    const running = this.accountRuns(provider, id);
    if (running.some(s => s.team)) throw new Error("[conflict] Stop the affected team before switching accounts.");
    if (!running.length) {
      for (const a of this.seed.accounts) if (a.provider === provider) a.is_default = a.id === id;
      return;
    }
    const review = {
      id: crypto.randomUUID(), account_label: id === null ? null : this.accountById(id).label,
      sessions: running.map(s => ({ session_id: s.id, title: s.title, resumes: false })),
    };
    const value = { provider, previous_id: previous, target_id: id, review };
    this.switchAsk = { phase: "review", value };
    this.emit("account-switch-review", structuredClone(value));
  }

  async accountSwitchConfirm(askId: string, approve: boolean): Promise<import("../bindings/SwitchAsk").SwitchAsk | null> {
    this.log("accountSwitchConfirm", askId, approve);
    const pending = this.switchAsk;
    if (pending?.phase !== "review" || pending.value.review.id !== askId) throw new Error("[not_found] account switch review");
    this.switchAsk = null;
    if (!approve) return null;
    const { provider, previous_id, target_id, review } = pending.value;
    const current = this.seed.accounts.find(a => a.provider === provider && a.is_default)?.id ?? null;
    const running = this.accountRuns(provider, target_id);
    if (current !== previous_id || running.length !== review.sessions.length ||
      running.some(s => s.team || s.account_id !== previous_id || !review.sessions.some(x => x.session_id === s.id))) {
      throw new Error("[conflict] Account or session changed. Review the switch again.");
    }
    if (target_id !== null) {
      const target = this.accountById(target_id);
      const state = this.seed.auth[statusKey(provider, target.config_dir)]?.state;
      if (target.provider !== provider || (provider === "claude" ? state !== "logged_in" : state === "logged_out")) throw new Error("[account_signed_out] Sign in again.");
    }
    for (const s of running) {
      if (this.accountStopFailures.has(s.id)) throw new Error("[conflict] Session exit unverified.");
      this.moveTo(s.id, "sleeping");
    }
    for (const a of this.seed.accounts) if (a.provider === provider) a.is_default = a.id === target_id;
    review.id = crypto.randomUUID();
    for (const s of review.sessions) s.resumes = this.resumableAccounts.has(s.session_id);
    this.switchAsk = { phase: "resume", value: pending.value };
    return structuredClone(review);
  }

  async accountSwitchAnswer(askId: string, restart: string[], alwaysRestart: boolean): Promise<void> {
    this.log("accountSwitchAnswer", askId, restart, alwaysRestart);
    const pending = this.switchAsk;
    if (pending?.phase !== "resume" || pending.value.review.id !== askId) throw new Error("[not_found] account switch offer");
    this.switchAsk = null;
    const { provider, previous_id, target_id, review } = pending.value;
    if ((this.seed.accounts.find(a => a.provider === provider && a.is_default)?.id ?? null) !== target_id) throw new Error("[conflict] Account changed.");
    for (const item of review.sessions) {
      if (!restart.includes(item.session_id)) continue;
      const s = this.sessionById(item.session_id);
      if (s.state !== "sleeping" || s.account_id !== previous_id || s.host_id !== "local" || s.team || s.agent !== provider) throw new Error("[conflict] Session changed.");
      s.account_id = target_id;
      this.moveTo(s.id, "waiting_input");
    }
  }

  /** Like the core: a running local Codex terminal (no team member) restarts on the Codex choice. The fake has no rollouts, so it keeps its thread. */
  async sessionRestartOnChoice(sessionId: string): Promise<Session> {
    this.log("sessionRestartOnChoice", sessionId);
    const session = this.sessionById(sessionId);
    if (session.agent !== "codex" || session.mode !== "terminal" || session.host_id !== "local" || session.team) {
      throw new Error("[invalid] only a local Codex terminal session restarts on the Codex choice");
    }
    if (!this.teamRunning(session)) return structuredClone(session);
    session.account_id = this.seed.accounts.find(a => a.provider === "codex" && a.is_default)?.id ?? null;
    return this.moveTo(sessionId, "waiting_input");
  }

  accountLogin(provider: Provider, accountId: string | null, requestId: string, onUrl: (url: string) => void): Promise<Account[]> {
    this.log("accountLogin", provider, accountId, requestId);
    if (accountId) this.accountById(accountId);
    // like the core: every sign-in runs in a new folder the app made, "Sign in again" too (S-AC-4, S-AC-14)
    const configDir = `C:\\fake\\accounts\\${requestId}`;
    return new Promise((resolve, reject) => {
      this.managedLogins.set(requestId, { provider, accountId, configDir, resolve, reject });
      // like the CLIs: each prints its sign-in link (S-AC-7)
      onUrl(provider === "codex" ? `https://auth.openai.com/oauth/authorize?state=${requestId}` : `https://claude.ai/oauth/authorize?state=${requestId}`);
    });
  }

  /** As the core (S-AC-7): only a running Claude sign-in takes a code, one line of at most 512 characters. */
  async accountLoginCode(requestId: string, code: string): Promise<void> {
    this.log("accountLoginCode", requestId, code);
    const clean = code.trim();
    if (clean === "" || [...clean].length > 512 || /\p{Cc}/u.test(clean)) throw new Error("[invalid] A sign-in code is one line of at most 512 characters.");
    if (this.managedLogins.get(requestId)?.provider !== "claude") throw new Error("[not_found] not found: no Claude sign-in is waiting for a code");
  }

  async accountLoginCancel(requestId: string): Promise<void> {
    this.log("accountLoginCancel", requestId);
    const pending = this.managedLogins.get(requestId);
    this.managedLogins.delete(requestId);
    pending?.reject(new Error("cancelled"));
  }

  async openLoginUrl(url: string): Promise<void> {
    this.log("openLoginUrl", url);
  }

  async openDocsUrl(url: string): Promise<void> {
    this.log("openDocsUrl", url);
    if (url !== "https://docs.anthropic.com/en/docs/claude-code/setup" && url !== "https://github.com/openai/codex") throw new Error("this link is not allowed");
  }

  /** On a folder the app made: `C:\fake\accounts\<provider>-<n>`. */
  async accountAddIsolated(provider: Provider, label: string): Promise<Account[]> {
    this.log("accountAddIsolated", provider, label);
    if (provider === "codex" && this.seed.sessions.some(s => s.host_id === "local" && s.agent === provider && this.teamRunning(s))) {
      throw new Error("[conflict] Sign in before switching a running Codex session.");
    }
    return this.addAccount(provider, label, `C:\\fake\\accounts\\${provider}-${this.nextAccountId}`);
  }

  /**
   * The seed's reading for System default (`null`) or a listed account's folder; a listed folder it does not know has nobody
   * logged in. Like the core, any other folder is refused (S-AC-14).
   */
  async authStatus(provider: Provider, configDir: string | null): Promise<AuthStatus> {
    this.log("authStatus", provider, configDir);
    if (configDir !== null && !this.seed.accounts.some(a => a.provider === provider && a.config_dir === configDir)) throw new Error(`[not_found] not found: account folder ${configDir}`);
    return structuredClone(this.seed.auth[statusKey(provider, configDir)] ?? { state: "logged_out", method: null, email: null, plan: null });
  }

  /**
   * Test helper, not a command: the hidden sign-in (the last one started, or `id`) ends with `code`. With `as`, its login
   * folder is from then on logged in as that person, which is what a sign-in that worked leaves behind. Like the core,
   * "Sign in again" commits only for the account's own person (same e-mail, any case, and organization): the login then
   * replaces the account's in its folder, and an imported account moves into the new folder (S-AC-4, S-AC-13).
   */
  finishLogin(options: { id?: string; code?: number; as?: AuthStatus } = {}): void {
    const requestId = options.id ?? [...this.managedLogins.keys()].at(-1);
    const pending = requestId ? this.managedLogins.get(requestId) : undefined;
    if (!pending || !requestId) throw new Error("no sign-in is open");
    this.managedLogins.delete(requestId);
    const identity = options.as;
    if ((options.code ?? 0) !== 0 || identity?.state !== "logged_in" || !identity.email) {
      pending.reject(new Error(`${pending.provider === "claude" ? "Claude" : "Codex"} sign-in failed. Please try again.`)); return;
    }
    const saved = pending.accountId ? this.accountById(pending.accountId) : null;
    // S-AC-3: the same e-mail (any case) and organization or workspace is an account already added, for either provider
    if (!saved && this.seed.accounts.some(a => a.provider === pending.provider && a.label.toLowerCase() === identity.email!.toLowerCase() && (a.organization ?? null) === (identity.organization ?? null))) {
      pending.reject(new Error(pending.provider === "claude" ? "[claude_account_exists] This Claude account is already added." : "[codex_account_exists] This Codex account is already added.")); return;
    }
    if (saved) {
      const sameEmail = saved.label.toLowerCase() === identity.email.toLowerCase();
      if (!sameEmail || (saved.organization ?? null) !== (identity.organization ?? null)) {
        const who = (email: string, organization: string | null | undefined) => sameEmail && organization ? `${email} (${organization})` : email;
        pending.reject(new Error(`[reauth_other_account] You signed in as ${who(identity.email, identity.organization)}. Sign in again as ${who(saved.label, saved.organization)}.`)); return;
      }
      if (saved.source === "orca") {
        saved.config_dir = pending.configDir;
        delete saved.source;
        delete saved.external_id;
      }
    }
    const account: Account = saved ?? { id: `new-acc-${this.nextAccountId++}`, provider: pending.provider, config_dir: pending.configDir, label: identity.email, is_default: false };
    account.label = identity.email;
    account.organization = identity.organization;
    account.last_authenticated_at = new Date().toISOString();
    if (!saved) this.seed.accounts.push(account);
    this.seed.auth[statusKey(pending.provider, account.config_dir)] = identity;
    if (!saved && pending.provider === "codex") {
      try { this.requestAccountSwitch("codex", account.id); }
      catch (error) { pending.reject(error instanceof Error ? error : new Error("Switch failed")); return; }
    }
    pending.resolve(structuredClone(this.seed.accounts));
  }

  on<E extends EventName>(event: E, handler: (payload: EventPayload[E]) => void): () => void {
    const handlers = this.listeners.get(event) ?? new Set();
    this.listeners.set(event, handlers);
    handlers.add(handler);
    return () => {
      handlers.delete(handler);
    };
  }

  /** Test and dev helper: deliver a core event to every subscriber, as the Tauri bridge would. */
  emit<E extends EventName>(event: E, payload: EventPayload[E]): void {
    for (const handler of [...(this.listeners.get(event) ?? [])]) handler(payload as never);
  }

  /**
   * Test helper: the session's process ends with `code`. As in the core, the `exited` item is appended first and the
   * state moves to `exited` after it; the pty then says nothing until it is opened again. Not a command, so not in `calls`.
   */
  ptyExit(sessionId: string, code: number | null): void {
    this.endHostedHistory(sessionId, code);
    this.ptyInfos.delete(sessionId);
    const session = this.sessionById(sessionId);
    this.ptys.delete(sessionId);
    const items = (this.seed.transcripts[sessionId] ??= []);
    const item: TranscriptItem = { seq: (items.at(-1)?.seq ?? 0) + 1, at: new Date().toISOString(), event: { type: "exited", code } };
    items.push(item);
    this.emit("transcript-appended", { session_id: sessionId, item: structuredClone(item) });
    session.state = "exited";
    session.updated_at = item.at;
    this.emit("session-changed", structuredClone(session));
  }

  /** The scan the seed holds for `path`; a repo inside a scanned folder can also be asked for by its own path. */
  private scanOf(path: string): ScanResult {
    const scan = this.seed.scans[path];
    if (scan) return scan;
    for (const other of Object.values(this.seed.scans)) {
      const repo = other.repos.find(r => r.path === path);
      if (repo) return { kind: "repo", path, name: repo.name, repos: [repo] };
    }
    throw new Error(`[folder_missing] Folder does not exist: ${path}`);
  }

  private projectById(id: string): Project {
    const project = this.seed.projects.find(p => p.id === id);
    if (!project) throw new Error(`[not_found] not found: project ${id}`);
    return project;
  }
  private requireLocalProjectRoot(project: Project): string {
    if (!project.root_path) throw new Error("[local_project_root_missing] This project has no local folder");
    return project.root_path;
  }

  /** The repo's default branch first, then a few others the demo can pick; last a remote-only one, as the core lists it. */
  private branchesOf(repoId: string): string[] {
    const repo = this.seed.projects.flatMap(p => p.repos).find(r => r.id === repoId);
    if (!repo) throw new Error(`[not_found] not found: repository ${repoId}`);
    return [repo.default_branch, ...["develop", "feat/login", "fix/rounding"].filter(b => b !== repo.default_branch), "origin/feature"];
  }

  /**
   * S-CW-10, as the core's `pick_branch`: `origin/<name>` that the demo lists works on the local branch `<name>` (made
   * to track it, or the one already there). Null for a local or a new branch.
   */
  private localOfRemote(repo: Repo, branch: string): string | null {
    const name = branch.startsWith("origin/") ? branch.slice("origin/".length) : "";
    if (!name || name === "HEAD" || !this.branchesOf(repo.id).includes(branch)) return null;
    return name;
  }

  /** A branch of the repo: the demo's own, one a session works on, or one that outlived its session. */
  private branchExists(repo: Repo, branch: string): boolean {
    return (
      this.branchesOf(repo.id).includes(branch) ||
      this.kept.has(`${repo.id}:${branch}`) ||
      this.seed.sessions.some(s => s.worktree?.repo_id === repo.id && s.worktree.branch === branch)
    );
  }

  /** The folder that has the branch checked out: the repo itself for its default branch, else the session working on it. */
  private checkedOutAt(repo: Repo, branch: string, hostId: string, path: string): string | null {
    if (branch === repo.default_branch) return path;
    return this.seed.sessions.find(s => s.host_id === hostId && s.worktree?.repo_id === repo.id && s.worktree.branch === branch)?.cwd ?? null;
  }

  private accountById(id: string): Account {
    const account = this.seed.accounts.find(a => a.id === id);
    if (!account) throw new Error(`[not_found] not found: account ${id}`);
    return account;
  }

  private sessionById(id: string): Session {
    const session = this.seed.sessions.find(s => s.id === id);
    if (!session) throw new Error(`[not_found] not found: session ${id}`);
    return session;
  }

  /** Changes a session's state and announces it, as the core's `SessionChanged` does. */
  private moveTo(id: string, state: Session["state"]): Session {
    const session = this.sessionById(id);
    session.state = state;
    // as in the core: the stall mark (S-RS-7) belongs to a working session only
    if (state !== "working") delete session.stalled_since;
    session.updated_at = new Date().toISOString();
    this.emit("session-changed", structuredClone(session));
    return structuredClone(session);
  }

  private setUnread(id: string, unread: boolean): void {
    const session = this.sessionById(id);
    session.unread = unread;
    if (!unread) {
      const items = this.seed.transcripts[id] ?? [];
      session.last_seen_seq = items.reduce<number | null>((max, item) => max === null ? item.seq : Math.max(max, item.seq), null);
    }
    this.emit("session-changed", structuredClone(session));
  }

  private insertNewRepo(name: string, path: string): Project {
    const [added] = this.insertProjects([{ name, root_path: path, kind: "repo", repos: [{ name, path, default_branch: "main" }] }]);
    return added!;
  }

  /** All or nothing, like the core: a taken name rejects the whole call. Announces the new list. */
  private insertProjects(
    drafts: { name: string; root_path: string | null; kind: ProjectKind; repos: Pick<Repo, "name" | "path" | "default_branch">[] }[],
    location?: Pick<AddRemoteProjectInput, "host_id" | "path">,
  ): Project[] {
    const taken = new Set(this.seed.projects.map(p => p.name.toLowerCase()));
    for (const d of drafts) {
      if (taken.has(d.name.toLowerCase())) throw new Error(`[project_name_taken] A project named "${d.name}" already exists`);
      taken.add(d.name.toLowerCase());
    }
    const made = drafts.map((d, i): Project => {
      const id = `new-${this.nextProjectId++}`;
      return {
        id,
        name: d.name,
        root_path: d.root_path,
        kind: d.kind,
        color: "",
        hidden: false,
        sort: Math.max(-1, ...this.seed.projects.map(p => p.sort)) + 1 + i,
        repos: d.repos.map(r => ({ id: `${id}-${r.name}`, project_id: id, name: r.name, path: r.path, default_branch: r.default_branch })),
        config: { branch_prefix: structuredClone(this.seed.settings.default_branch_prefix), ticket_pattern: null, ledger: null, workflow: defaultProjectWorkflow() },
      };
    });
    if (location) {
      const paths = this.remoteRepoPaths.get(location.host_id) ?? new Map<string, string>();
      paths.set(made[0]!.repos[0]!.id, location.path);
      this.remoteRepoPaths.set(location.host_id, paths);
    }
    this.seed.projects.push(...made);
    this.emit("projects-changed", structuredClone(this.seed.projects));
    return structuredClone(made);
  }

  /** Every command starts here: it is logged, then fails if a test asked for that (see `failNext`). */
  private log(name: string, ...args: unknown[]): void {
    this.calls.push({ name, args });
    const message = this.failures.get(name);
    if (message !== undefined) {
      this.failures.delete(name);
      throw new Error(message);
    }
  }

  async ledgerDraft(sessionId: string, fresh: boolean): Promise<DraftResult> {
    this.log("ledgerDraft", sessionId, fresh);
    const pending = [...this.ledgerDrafts.values()].filter(d => d.session_id === sessionId && d.status === "draft");
    const latest = pending.at(-1);
    if (!fresh && latest) return { draft: structuredClone(latest), source: "saved", note: null };
    const session = this.sessionById(sessionId);
    if (session.ticket === null) throw new Error("[ticket_missing] Session has no ticket");
    const project = this.projectById(session.project_id);
    if (!project.config.ledger) throw new Error("[ledger_not_configured] Ledger is not configured for this project");
    this.requireLocalProjectRoot(project);
    const now = new Date().toISOString();
    const fields: Record<string, string> = {
      ticket: session.ticket, title: session.title, date: now.slice(0, 10), commit: "n/a",
      symptom: "unknown", root_cause: "unknown", fix: "unknown", tests: "unknown", rejected: "  - none", risks: "unknown",
    };
    let body = project.config.ledger.template.replace(/\{([^}]*)\}/g, (whole, key: string) => Object.hasOwn(fields, key) ? fields[key]! : whole);
    if (!body.startsWith(`## ${session.ticket}`)) body = `## ${session.ticket} — ${session.title}\n\n${body}`;
    const result: DraftResult = {
      draft: { id: crypto.randomUUID(), session_id: session.id, project_id: project.id, ticket: session.ticket, body_md: body, status: "draft", created_at: now, written_at: null },
      source: "template", note: "Drafted from the template only: browser demo has no agent",
    };
    for (const draft of pending) draft.status = "discarded";
    this.ledgerDrafts.set(result.draft.id, structuredClone(result.draft));
    return result;
  }

  async ledgerPriorForText(projectId: string, text: string): Promise<PriorAttempts | null> {
    this.log("ledgerPriorForText", projectId, text);
    const project = this.projectById(projectId);
    const ticket = this.ledgerTicket(project, text);
    return ticket === null ? null : this.ledgerPrior(project, ticket);
  }

  private ledgerTicket(project: Project, text: string): string | null {
    const pattern = project.config.ticket_pattern;
    if (pattern === null) return null;
    try {
      return new RegExp(pattern).exec(text)?.[0] ?? null;
    } catch {
      return null;
    }
  }

  /** Read the configured fake file using the core's heading, rejected-block and retest rules. */
  private ledgerPrior(project: Project, ticket: string): PriorAttempts | null {
    if (!project.root_path || !project.config.ledger) return null;
    const md = (this.seed.ledgerFiles?.[project.id] ?? "").replace(/\r\n/g, "\n");
    const section = md.split(/(?=^## )/m).find(s => s.startsWith("## ") && s.slice(3).trimStart().split(/\s+/)[0]!.replace(/[:—·-]+$/, "") === ticket);
    if (!section) return null;
    const [heading, ...lines] = section.split("\n");
    const label = lines.findIndex(l => /tried, rejected|đã thử, không dùng/i.test(l));
    const bullets: string[] = [];
    if (label >= 0) {
      for (const line of lines.slice(label + 1)) {
        if (!/^(?:  |\t)- /.test(line)) break;
        bullets.push(line.trimStart().slice(2));
      }
      if (!bullets.length) {
        const line = lines[label]!;
        const colon = line.indexOf(":");
        if (colon >= 0) bullets.push(line.slice(colon + 1).replace(/\*\*/g, ""));
      }
    }
    const rejected = bullets.map(b => b.trim()).filter(b => b !== "" && b.toLowerCase() !== "none").map(b => {
      const separator = / — | - evidence: | because /.exec(b);
      return separator ? {
        approach: b.slice(0, separator.index).trim(),
        evidence: b.slice(separator.index + separator[0].length).trim().replace(/^evidence: /, ""),
      } : { approach: b, evidence: null };
    });
    const retest = lines.find(l => /retest/i.test(l));
    return { ticket, section: {
      ticket, heading: heading!.slice(3), body: lines.join("\n"), rejected,
      last_retest: retest === undefined ? null : retest.trim().replace(/^- /, "").replace(/\*\*/g, "").replace(/^.*?retest/i, "").trim(),
    } };
  }

  private ledgerDrafts = new Map<string, LedgerDraft>();

  async ledgerWrite(draftId: string, body: string): Promise<LedgerDraft> {
    this.log("ledgerWrite", draftId, body);
    const draft = this.savedLedgerDraft(draftId);
    const project = this.projectById(draft.project_id);
    const config = project.config.ledger;
    if (!config) throw new Error("[ledger_not_configured] Ledger is not configured for this project");
    this.requireLocalProjectRoot(project);
    let depth = 0;
    if (/^(?:[/\\]|[A-Za-z]:)/.test(config.path) || config.path.split(/[/\\]/).some(part => {
      if (part === "..") return --depth < 0;
      if (part && part !== ".") depth++;
      return false;
    })) throw new Error("[ledger_path_outside_project] Ledger path must stay inside the project folder");
    const files = this.seed.ledgerFiles ??= {};
    const original = files[project.id] ?? "";
    const ending = original.includes("\r\n") ? "\r\n" : "\n";
    const sections = original.replace(/\r\n/g, "\n").split(/(?=^## )/m);
    const index = sections.findIndex(s => s.startsWith("## ") && s.slice(3).trimStart().split(/\s+/)[0]!.replace(/[:—·-]+$/, "") === draft.ticket);
    const edited = body.replace(/\r\n/g, "\n").replace(/\n+$/, "");
    let text: string;
    if (index >= 0) {
      sections[index] = edited + (index < sections.length - 1 ? "\n\n" : "\n");
      text = sections.join("");
    } else {
      const previous = original.replace(/\r\n/g, "\n").replace(/\n+$/, "");
      text = previous ? `${previous}\n\n${edited}` : edited;
    }
    files[project.id] = (text.replace(/\n+$/, "") + "\n").replace(/\n/g, ending);
    draft.status = "written";
    draft.written_at = new Date().toISOString();
    draft.body_md = body;
    for (const badge of this.computeLedgerBadges()) this.emit("ledger-changed", badge);
    return structuredClone(draft);
  }

  async ledgerDiscard(draftId: string): Promise<void> {
    this.log("ledgerDiscard", draftId);
    this.savedLedgerDraft(draftId).status = "discarded";
    for (const badge of this.computeLedgerBadges()) this.emit("ledger-changed", badge);
  }

  async ledgerBadges(): Promise<LedgerBadge[]> {
    this.log("ledgerBadges");
    return this.computeLedgerBadges();
  }

  private savedLedgerDraft(id: string): LedgerDraft {
    const draft = this.ledgerDrafts.get(id);
    if (!draft) throw new Error(`[not_found] not found: ledger draft ${id}`);
    return draft;
  }

  private computeLedgerBadges(): LedgerBadge[] {
    return this.sessions.map(s => {
      const project = this.projectById(s.project_id);
      const logged = [...this.ledgerDrafts.values()].some(d => d.session_id === s.id && d.status === "written");
      return {
        session_id: s.id, logged,
        not_logged: !!project.root_path && s.ticket !== null && project.config.ledger !== null && (s.state === "done" || s.work_status === "done") && !logged,
        tried: s.ticket === null ? 0 : this.ledgerPrior(project, s.ticket)?.section.rejected.length ?? 0,
      };
    });
  }

  health: HealthReport = { git: "git version 2.54.0", claude: "Claude Code 2.1.0", codex: "codex-cli 0.5.0", webview: "157.0" };
  logsPath = "C:\\Users\\demo\\AppData\\Roaming\\com.agentconsole.app\\logs";

  async healthCheck(): Promise<HealthReport> {
    this.log("healthCheck");
    return structuredClone(this.health);
  }

  async logsDir(): Promise<string> {
    this.log("logsDir");
    return this.logsPath;
  }

  storage: StorageInfo = { db_bytes: 184_000_000, backups_bytes: 96_000_000, free_bytes: 41_000_000_000, folder: "C:\Users\demo\AppData\Roaming\com.agentconsole.app" };
  /** What the next compact leaves; the fake keeps the same size when nothing is free. */
  compactedBytes = 64_000_000;

  async storageInfo(): Promise<StorageInfo> {
    this.log("storageInfo");
    return structuredClone(this.storage);
  }

  async storageCompact(): Promise<CompactResult> {
    this.log("storageCompact");
    const before = this.storage.db_bytes;
    if (this.storage.free_bytes !== null && this.storage.free_bytes < before) {
      throw new Error(`[storage_space] compacting needs ${before} bytes free`);
    }
    const after = Math.min(before, this.compactedBytes);
    this.storage = { ...this.storage, db_bytes: after };
    return { before, after };
  }

  // ---- M6 / M7 (changes, status bar, notifications, details) ----
  private gitCommitSequence = 0;
  private readonly lastGitCommit = new Map<string, { commit: string; review: CommitReview; staged: GitFileStatus[] }>();


  /** The seeded status of the session, or a clean one on its branch. A session without a worktree is refused, as the core does. */
  async gitStatus(sessionId: string): Promise<GitStatus> {
    this.log("gitStatus", sessionId);
    return this.gitReviewedStatus(this.statusOf(sessionId));
  }

  /**
   * A small unified diff of the file: fixed text, the staged side's a little different so a view can tell them apart. An
   * untracked file is all additions, as `git diff --no-index` prints it. `""` where git prints nothing (the other side
   * of the file, or a file that is not changed).
   */
  async gitDiff(sessionId: string, path: string, staged: boolean): Promise<string> {
    this.log("gitDiff", sessionId, path, staged);
    const file = this.statusOf(sessionId).files.find(f => f.path === path);
    if (!file || (staged ? file.index === "." || file.index === "?" : file.worktree === ".")) return "";
    const head = `diff --git a/${path} b/${path}`;
    if (file.index === "?") {
      return [head, "new file mode 100644", "index 0000000..5d6e7f8", "--- /dev/null", `+++ b/${path}`, "@@ -0,0 +1,3 @@", "+first line", "+second line", "+third line"].join("\n");
    }
    const body = staged
      ? [" first line", "-second line", "+second line (staged)", "+added by the stage", " last line"]
      : [" first line", "-second line", "+second line (edited)", "+added in the worktree", " last line"];
    return [head, "index 1a2b3c4..5d6e7f8 100644", `--- a/${path}`, `+++ b/${path}`, "@@ -1,3 +1,4 @@", ...body].join("\n");
  }

  /** The worktree letter moves into the index letter; an untracked file becomes added. */
  async gitStage(sessionId: string, paths: string[]): Promise<GitStatus> {
    this.log("gitStage", sessionId, paths);
    const { status, files } = this.filesOf(sessionId, paths);
    for (const f of files) {
      if (f.worktree === ".") continue;
      f.index = f.index === "?" || f.index === "A" ? "A" : f.worktree;
      f.worktree = ".";
    }
    return this.gitReviewedStatus(status);
  }

  /** The reverse: the index letter goes back to the worktree (an added file is untracked again). */
  async gitUnstage(sessionId: string, paths: string[]): Promise<GitStatus> {
    this.log("gitUnstage", sessionId, paths);
    const { status, files } = this.filesOf(sessionId, paths);
    for (const f of files) {
      if (f.index === "." || f.index === "?") continue;
      if (f.index === "A") {
        f.index = "?";
        f.worktree = "?";
      } else {
        f.worktree = f.worktree === "." ? f.index : f.worktree;
        f.index = ".";
      }
    }
    return this.gitReviewedStatus(status);
  }

  /** An untracked or only-modified file is gone from the list; a file with a staged half keeps it. */
  async gitDiscard(sessionId: string, paths: string[]): Promise<GitStatus> {
    this.log("gitDiscard", sessionId, paths);
    if (isRemoteWorktree(this.sessionById(sessionId))) throw new Error("[local_worktree_required] This operation requires a local worktree");
    const { status, files } = this.filesOf(sessionId, paths);
    status.files = status.files.filter(f => !files.includes(f) || (f.index !== "." && f.index !== "?"));
    for (const f of status.files) if (files.includes(f)) f.worktree = ".";
    return this.gitReviewedStatus(status);
  }

  async commitMessageSuggest(sessionId: string): Promise<string> {
    this.log("commitMessageSuggest", sessionId);
    const status = this.statusOf(sessionId);
    const settings = this.seed.settings.source_control;
    if (!settings.ai_enabled) throw new Error("[source_control_ai_disabled] Source control AI actions are disabled");
    const agent = settings.recipes.commit_message.agent;
    if (agent === "codex") throw new Error("[codex_recipe_unsupported] Codex text generation is not supported");
    // ponytail: custom_command is stored but not executed by the core yet.
    if (agent === "custom") throw new Error("[custom_recipe_disabled] Custom command is not supported");
    const staged = status.files.filter(f => f.index !== "." && f.index !== "?");
    if (!staged.length) throw new Error("Nothing staged to generate a commit message");
    return `Update ${staged.map(f => f.path).join(", ")}`;
  }

  /**
   * Like the core's `commit`: an empty message and nothing staged are refused. What was staged leaves the list, but an
   * untracked file and the unstaged half of a partly staged file stay (the plan's one-line rule would drop them). Moves `ahead`.
   */
  async gitCommit(sessionId: string, message: string, review: CommitReview): Promise<CommitResult> {
    this.log("gitCommit", sessionId, message, review);
    const status = this.statusOf(sessionId);
    if (message.trim() === "") throw new Error("[commit_message_empty] git: Commit message is empty");
    const current = this.gitReview(status);
    if (current.head !== review.head || current.branch_ref !== review.branch_ref || current.tree !== review.tree) {
      throw new Error("[commit_review_changed] git: HEAD, branch or staged tree changed since review");
    }
    const staged = (f: GitFileStatus) => f.index !== "." && f.index !== "?";
    if (!status.files.some(staged)) throw new Error("[git] git: nothing to commit");
    const commit = `fake-commit-${++this.gitCommitSequence}`;
    this.lastGitCommit.set(sessionId, { commit, review: { ...review }, staged: structuredClone(status.files.filter(staged)) });
    status.files = status.files.filter(f => !staged(f) || f.worktree !== ".");
    for (const f of status.files) if (staged(f)) f.index = ".";
    if (status.upstream) status.ahead += 1;
    status.review = { ...review, head: commit };
    return { commit, matches_review: true, differing_paths: [] };
  }

  async gitCommitUndo(sessionId: string, commit: string, review: CommitReview): Promise<void> {
    this.log("gitCommitUndo", sessionId, commit, review);
    const status = this.statusOf(sessionId);
    if (review.branch_ref === null) throw new Error("[commit_undo_detached] git: HEAD was detached at review");
    if (!review.head || !review.branch_ref.startsWith("refs/heads/")) {
      throw new Error("[commit_undo_unavailable] git: Undo requires a branch and parent");
    }
    const recorded = this.lastGitCommit.get(sessionId);
    const current = this.gitReview(status);
    if (recorded?.commit !== commit || recorded.review.head !== review.head || recorded.review.branch_ref !== review.branch_ref ||
        (current.branch_ref === review.branch_ref && current.head !== commit)) {
      throw new Error("[commit_undo_branch_moved] git: The reviewed branch moved");
    }
    if (current.branch_ref === review.branch_ref) {
      status.review = { ...review };
      if (status.upstream) status.ahead -= 1;
      for (const before of recorded.staged) {
        const file = status.files.find(item => item.path === before.path);
        if (!file) status.files.push({ ...before, worktree: "." });
        else if (file.index === ".") file.index = before.index;
      }
    }
    this.lastGitCommit.delete(sessionId);
  }


  async usageList(): Promise<UsageSnapshot[]> {
    this.log("usageList");
    return structuredClone(this.seed.usage);
  }

  async usageStats(range?: UsageRange): Promise<UsageStats> {
    this.log("usageStats", range);
    const usage = this.seed.settings.usage;
    const metadata = { sessions_created: this.sessionsCreated, tracking_since: this.trackingSince };
    if (!usage.claude_enabled && !usage.codex_enabled) return { days: [], providers: [], scanned_at: "", ...metadata };
    // "All" has no window: the demo generates 120 days for it.
    const count = periodDays(range ?? usage.range) ?? 120;
    const today = Date.parse(new Date().toISOString().slice(0, 10));
    const days = Array.from({ length: count }, (_, i) => (["claude", "codex"] as const)
      .filter(provider => usage[`${provider}_enabled`])
      .map(provider => {
        const scale = usage.scope === "all" ? 2 : 1;
        return { date: new Date(today - i * 86400000).toISOString().slice(0, 10), provider,
          model: provider === "claude" ? "claude-sonnet-4-5" : "gpt-5.3-codex",
          input: (12000 + (i % 7) * 1800) * scale, output: (2400 + (i % 5) * 320) * scale,
          cache_read: (8000 + (i % 3) * 1200) * scale, cache_write: provider === "claude" ? 1600 * scale : 0,
          reasoning: provider === "codex" ? 320 * scale : 0 };
      })).flat();
    const cwd = this.seed.projects.find(project => project.root_path)?.root_path
      ?? this.sessions.find(session => session.host_id === "local" && session.worktree)?.cwd ?? null;
    const providers = (["claude", "codex"] as const).filter(provider => usage[`${provider}_enabled`]).map(provider => {
      const rows = days.filter(day => day.provider === provider);
      const project = { cwd, input: 0, output: 0, cache_read: 0, cache_write: 0, reasoning: 0 };
      for (const row of rows) for (const key of ["input", "output", "cache_read", "cache_write", "reasoning"] as const) project[key] += row[key];
      return { provider, sessions: 1, turns: rows.length, zero_cache_turns: 0, projects: cwd ? [project] : [], errors: [] };
    });
    return { days, providers, scanned_at: new Date().toISOString(), ...metadata };
  }

  async sessionSearchStatus(): Promise<SessionSearchStatus> {
    this.log("sessionSearchStatus");
    const enabled = this.seed.settings.usage.session_search;
    const fields = new Set(["text", "summary", "output_preview", "message", "input", "questions", "answers", "diff"]);
    const searchable_sessions = enabled ? this.seed.sessions.filter(session =>
      (this.seed.transcripts[session.id] ?? []).some(item => Object.entries(item.event).some(([key, value]) =>
        fields.has(key) && value != null && (typeof value === "string" ? value.trim().length > 0 : true)))).length : 0;
    return { enabled, searchable_sessions, backfill_complete: enabled };
  }

  async sessionSearch(query: string): Promise<Hit[]> {
    this.log("sessionSearch", query);
    const q = query.trim().toLocaleLowerCase();
    if (!this.seed.settings.usage.session_search || !q) return [];
    return this.seed.sessions.flatMap(session => {
      const item = (this.seed.transcripts[session.id] ?? []).find(item =>
        (item.event.type === "user_message" || item.event.type === "assistant_text") && item.event.text.toLocaleLowerCase().includes(q));
      if (!item || !("text" in item.event)) return [];
      const at = item.event.text.toLocaleLowerCase().indexOf(q);
      return [{ session_id: session.id, title: session.title, snippet: item.event.text.slice(Math.max(0, at - 60), at + q.length + 100), at: item.at }];
    }).slice(0, 50);
  }

  /** Nothing to tell: the fake has no toasts. A test checks `calls`. */
  async uiSetOpenSession(id: string | null): Promise<void> {
    this.log("uiSetOpenSession", id);
  }

  /** Shows nothing; a test makes it fail with `failNext("notifyTest", …)`. */
  async notifyTest(): Promise<void> {
    this.log("notifyTest");
  }

  /** Opens nothing; a test makes it fail with `failNext("openFolder", …)`. */
  /** Opens nothing; refuses what `chatImage` would refuse, as the core does. */
  async openFile(sessionId: string, path: string): Promise<void> {
    this.log("openFile", sessionId, path);
    if (!this.chatImages.has(path)) throw new Error(`[image_refused] the picture cannot be shown: ${path}`);
  }

  async revealFile(sessionId: string, path: string): Promise<void> {
    this.log("revealFile", sessionId, path);
    if (!this.chatImages.has(path)) throw new Error(`[image_refused] the picture cannot be shown: ${path}`);
  }

  async openFolder(path: string): Promise<void> {
    this.log("openFolder", path);
  }

  /** The live status the git commands work on: the seeded one, or a clean one that is then kept (so a stage or a commit sticks). */
  private statusOf(sessionId: string): GitStatus {
    const session = this.sessionById(sessionId);
    if (!session.worktree) throw new Error("[session_worktree_missing] This session has no worktree");
    return (this.seed.gitStatusBySession[sessionId] ??= { branch: session.worktree.branch, upstream: null, ahead: 0, behind: 0, files: [] });
  }
  private gitReview(status: GitStatus): CommitReview {
    return {
      head: status.review ? status.review.head : "fake-base",
      branch_ref: status.branch === "(detached)" ? null : `refs/heads/${status.branch}`,
      tree: JSON.stringify(status.files.filter(file => file.index !== "." && file.index !== "?")
        .map(file => [file.path, file.index, file.renamed_from])),
    };
  }

  private gitReviewedStatus(status: GitStatus): GitStatus {
    return structuredClone({ ...status, review: this.gitReview(status) });
  }

  /** The files of `paths` in the live status. Every path is checked before the caller changes any (the core checks them all before it runs git). */
  private filesOf(sessionId: string, paths: string[]): { status: GitStatus; files: GitFileStatus[] } {
    const status = this.statusOf(sessionId);
    const remote = isRemoteWorktree(this.sessionById(sessionId));
    const files = paths.flatMap(path => {
      const invalid = remote
        ? path.includes("\\") || /\p{Cc}|^[a-z]:\//iu.test(path) || path.split("/").some(part => part === "" || part === "." || part === "..")
        : path.split(/[\\/]/).includes("..") || /^([a-z]:|[\\/])/i.test(path);
      if (invalid) throw new Error("[path_outside_worktree] git: Path must stay inside the worktree");
      const file = status.files.find(f => f.path === path);
      if (remote && !file) return [];
      if (!file) throw new Error(`[git] git: fatal: pathspec '${path}' did not match any files`);
      return [file];
    });
    return { status, files };
  }

  // ---- M4 chat: send, queue, stop, permission ----
  /** The messages waiting for each session's turn to end. */
  private queues = new Map<string, QueuedMessage[]>();

  seedQueuePreview(id: string, scenario: string): void {
    const session = this.sessionById(id);
    const hold = scenario === "queue-quota" || scenario === "queue-error" ? "limit"
      : scenario === "queue-stopped" ? "stopped" : scenario === "queue-failed" ? "failed" : undefined;
    const long = scenario === "queue-long";
    if (hold) {
      session.queue_hold = hold;
      session.state = "waiting_input";
    }
    if (long) session.title += " · Kiểm tra đối soát doanh thu theo kênh bán hàng và khu vực giao hàng";
    if (!["queue-empty", "queue-loading", "queue-read-error", "queue-offline"].includes(scenario)) {
      const messages = [
        { text: "Kiểm tra cách làm tròn tổng tiền trong các đơn hàng đã hoàn tất.", attachments: ["D:/demo/orders/reconciliation.csv"] },
        { text: "Chạy lại test cho các đơn có mã giảm giá.", attachments: [] },
      ];
      if (long) messages.push({
        text: "Đối chiếu báo cáo theo từng kênh bán hàng và kiểm tra các giao dịch hoàn tiền sau khi chốt kỳ. ".repeat(5),
        attachments: ["D:/demo/orders/regional-reconciliation-for-refunded-orders-and-discounted-items.csv"],
      });
      this.queues.set(id, messages.map((message, position) => ({
        ...message, id: `preview-queue-${position}`, position, session_id: id,
      })));
    }
    if (scenario === "queue-loading") this.sessionQueueList = () => new Promise(() => {});
    if (scenario === "queue-offline") this.sessionQueueList = async () => { throw new Error("[io] Queue connection lost"); };
    if (scenario === "queue-read-error") {
      const list = this.sessionQueueList.bind(this);
      let reads = 0;
      this.sessionQueueList = async (sessionId) => {
        if (++reads <= 2) throw new Error("[io] Could not read the saved queue");
        return list(sessionId);
      };
    }
    if (scenario === "queue-error" || scenario === "queue-uncertain" || scenario === "queue-rejected") {
      const states = scenario === "queue-error" ? ["failed", "attempted"] as const
        : scenario === "queue-rejected" ? ["failed"] as const : ["attempted"] as const;
      for (const state of states) {
        const text = state === "failed" ? "Đối chiếu khoản hoàn tiền trong báo cáo tuần." : "So sánh dữ liệu trước và sau khi làm tròn.";
        this.appendItem(id, { type: "user_message", text, attachments: ["D:/demo/orders/order-totals.csv"], steered: true });
        this.deliveries.push({
          item: { id: `preview-delivery-${state}`, session_id: id, state, error: null, request_id: null },
          seq: this.seed.transcripts[id]!.at(-1)!.seq, retry: "retry",
        });
      }
    }
  }
  /** The "agent finishes its turn" timer of each session whose turn `sessionSend` started; a seeded working session has none. */
  private turns = new Map<string, ReturnType<typeof setTimeout>>();
  /** The demo tools and their latest events, so an interruption closes every started card. */
  private demoTasks = new Map<string, { id: string; lastEvent: AgentEvent["type"] | null }[]>();
  private nextQueuedId = 1;
  private nextMessageId = 1;

  /** The core's `ChatRuntime::send_with_id` memory: per session, the answer of each client id, the last 64 (S-RS-13). */
  private sentIds = new Map<string, Array<{ clientId: string; answer: { outcome: SendOutcome } | { error: unknown } }>>();

  async sessionSend(id: string, text: string, attachments: string[], steer: boolean, clientId?: string): Promise<SendOutcome> {
    // the id is logged only when given: the calls of every send without one read as before
    this.log("sessionSend", id, text, attachments, steer, ...(clientId === undefined ? [] : [clientId]));
    if (clientId === undefined) return this.deliver(id, text, attachments, steer);
    const kept = this.sentIds.get(id) ?? [];
    let answer = kept.find(entry => entry.clientId === clientId)?.answer;
    if (!answer) {
      try {
        answer = { outcome: this.deliver(id, text, attachments, steer) };
      } catch (error) {
        answer = { error };
      }
      this.sentIds.set(id, [...kept, { clientId, answer }].slice(-64));
    }
    if ("error" in answer) throw answer.error;
    return structuredClone(answer.outcome);
  }

  /** The core's `ChatRuntime::restart` (S-RS-6): the turn ends at once, the agent starts again on the same conversation. */
  async sessionAgentRestart(id: string): Promise<Session> {
    this.log("sessionAgentRestart", id);
    const session = this.sessionById(id);
    if (session.mode !== "chat" || session.agent === "blank") throw new Error("[invalid] only a chat session's agent can restart");
    this.cancelTurn(id);
    for (const request_id of this.unanswered(id)) {
      this.appendItem(id, { type: "permission_resolved", request_id, decision: { type: "deny", reason: "stopped" }, auto: true, app_closed: false });
    }
    this.moveTo(id, "sleeping");
    const started = this.moveTo(id, "starting");
    setTimeout(() => {
      if (this.seed.sessions.find(s => s.id === id)?.state === "starting") this.moveTo(id, "waiting_input");
    }, 300);
    return started;
  }

  /** The core's `ChatRuntime::interrupt`: hold the queue before stopping the active turn (S-CH-20). */
  async sessionStop(id: string): Promise<void> {
    this.log("sessionStop", id);
    const session = this.sessionById(id);
    if (this.queues.get(id)?.length && session.queue_hold !== "stopped") {
      session.queue_hold = "stopped";
      this.emit("session-changed", structuredClone(session));
    }
    if (!this.busy(session)) return;
    this.cancelTurn(id);
    for (const request_id of this.unanswered(id)) {
      this.appendItem(id, { type: "permission_resolved", request_id, decision: { type: "deny", reason: "stopped" }, auto: true, app_closed: false });
    }
    this.appendItem(id, { type: "notice", text: "notice.stopped" });
    this.moveTo(id, "waiting_input");
    this.endTurn(id);
  }

  async sessionQueueList(id: string): Promise<QueuedMessage[]> {
    this.log("sessionQueueList", id);
    this.sessionById(id);
    return structuredClone(this.queues.get(id) ?? []);
  }

  /** Like the core, deleting a message that is not there is not an error. */
  async sessionQueueRemove(id: string, queuedId: string): Promise<QueuedMessage[]> {
    this.log("sessionQueueRemove", id, queuedId);
    this.sessionById(id);
    this.queues.set(
      id,
      (this.queues.get(id) ?? []).filter(m => m.id !== queuedId),
    );
    return this.announceQueue(id);
  }

  async sessionQueueSendNow(id: string, queuedId: string): Promise<QueuedMessage[]> {
    this.log("sessionQueueSendNow", id, queuedId);
    this.sessionById(id);
    const message = (this.queues.get(id) ?? []).find(m => m.id === queuedId);
    if (!message) throw new Error(`[not_found] not found: queued message ${queuedId}`);
    this.deliver(id, message.text, message.attachments, true);
    this.queues.set(
      id,
      (this.queues.get(id) ?? []).filter(m => m.id !== queuedId),
    );
    return this.announceQueue(id);
  }

  async sessionQueueClear(id: string): Promise<QueuedMessage[]> {
    this.log("sessionQueueClear", id);
    this.sessionById(id);
    this.queues.set(id, []);
    return this.announceQueue(id);
  }

  /** The core's `ChatRuntime::queue_resume` (S-CH-20): the hold goes, then the first message is sent as Steer now sends it. */
  async sessionQueueResume(id: string): Promise<QueuedMessage[]> {
    this.log("sessionQueueResume", id);
    const session = this.sessionById(id);
    if (session.queue_hold) {
      delete session.queue_hold;
      this.emit("session-changed", structuredClone(session));
    }
    const [first, ...rest] = this.queues.get(id) ?? [];
    if (first) {
      this.deliver(id, first.text, first.attachments, true);
      this.queues.set(id, rest);
    }
    return this.announceQueue(id);
  }

  /** The core's `ChatRuntime::answer_permission`: the answer goes on the transcript and the agent carries on (it says so 800 ms later). A request answered already, or never made, is "already answered". */
  async sessionPermission(id: string, requestId: string, decision: PermissionDecision): Promise<void> {
    this.log("sessionPermission", id, requestId, decision);
    this.sessionById(id);
    if (!this.unanswered(id).includes(requestId)) throw new Error("[invalid] This request was already answered");
    const request = this.seed.transcripts[id]?.map(i => i.event).find(e => e.type === "permission_requested" && e.request_id === requestId);
    if (decision.type !== "allow" && decision.type !== "deny" && (request?.type !== "permission_requested" || !request.choices?.some(c => c.type === decision.type))) throw new Error("[invalid] This permission decision was not offered");
    this.appendItem(id, { type: "permission_resolved", request_id: requestId, decision, auto: false, app_closed: false });
    this.moveTo(id, "working");
    this.cancelTurn(id);
    this.turns.set(
      id,
      setTimeout(() => this.finishTurn(id, decision.type !== "deny" ? "Done." : "Understood, I will not run it."), 800),
    );
  }

  /** Request ids the session asked and nobody answered yet, oldest first. */
  private unanswered(id: string): string[] {
    const items = this.seed.transcripts[id] ?? [];
    const answered = new Set(items.flatMap(i => (i.event.type === "permission_resolved" ? [i.event.request_id] : [])));
    return items.flatMap(i => (i.event.type === "permission_requested" && !answered.has(i.event.request_id) ? [i.event.request_id] : []));
  }

  /** A turn is on while the agent works or waits for a permission answer. */
  private busy(session: Session): boolean {
    return session.state === "working" || session.state === "needs_permission";
  }

  /**
   * The core's `rename_from_first_message` (S-CW-9): a session that still has its creature name is titled by the first four
   * words of the message. Never the branch or the worktree (user decision 17/11/2026); a message with no words names nothing.
   */
  private nameFromFirstMessage(session: Session, text: string): void {
    if (!this.seed.settings.source_control.auto_name_session) return;
    const title = text.split(/\s+/).filter(Boolean).slice(0, 4).join(" ");
    if (!session.auto_named || title === "") return;
    session.title = title;
    session.auto_named = false;
    session.updated_at = new Date().toISOString();
    this.emit("session-changed", structuredClone(session));
  }

  /**
   * The core's `ChatRuntime::send`. A busy agent queues the message unless `steer` injects it into the turn (a notice says
   * so while it works); an idle one (a sleeping one is woken) logs it, starts working and answers "Received: <text>" 800 ms later.
   */
  private deliver(id: string, text: string, attachments: string[], steer: boolean): SendOutcome {
    const session = this.sessionById(id);
    if (text.trim() === "" && attachments.length === 0) throw new Error("[invalid] empty message");
    if (session.agent === "blank") throw new Error("[invalid] blank sessions have no agent");
    this.nameFromFirstMessage(session, text);
    const busy = this.busy(session);
    if (busy && !steer) {
      const queue = this.queues.get(id) ?? [];
      const queued: QueuedMessage = {
        id: `fake-q-${this.nextQueuedId++}`,
        session_id: id,
        position: Math.max(-1, ...queue.map(m => m.position)) + 1,
        text,
        attachments: [...attachments],
      };
      this.queues.set(id, [...queue, queued]);
      this.announceQueue(id);
      return { type: "queued", queued: structuredClone(queued) };
    }
    if (steer && session.state === "working") this.appendItem(id, { type: "notice", text: "notice.steered" });
    this.appendItem(id, { type: "user_message", text, attachments: [...attachments], steered: steer });
    if (this.holdNextReceipt) {
      this.holdNextReceipt = false;
      const item: DeliveryItem = { id: crypto.randomUUID(), session_id: id, request_id: null, state: "attempted", error: null };
      this.deliveries.push({ item, seq: this.seed.transcripts[id]!.at(-1)!.seq, retry: "retry" });
      this.emit("delivery-changed", { session_id: id });
      return { type: "attempted", id: item.id };
    }
    if (!busy) {
      this.moveTo(id, "working");
      this.cancelTurn(id);
      if (text.trim().toLowerCase() === "ask me") {
        // the script word of the dev build: the agent stops to ask a question and waits for it (S-CH-11)
        this.turns.set(id, setTimeout(() => this.askQuestion(id), 300));
      } else if (session.agent === "claude" && session.mode === "chat" && session.team?.role === "lead" && /\bteam\b/i.test(text)) {
        this.demoTeam(session);
        this.demoSubagent(id, text);
      } else if (session.agent === "claude" && /\bsubagents?\b/i.test(text)) {
        this.demoSubagent(id, text, /\bsubagents\b/i.test(text) ? 3 : 1);
      } else {
        this.turns.set(
          id,
          setTimeout(() => this.finishTurn(id, `Received: ${text}`), 800),
        );
      }
    }
    return { type: "sent" };
  }

  private demoTeam(lead: Session): void {
    if (this.teamSnapshot(lead.id).paused) return;
    for (let index = 0; index < 2; index++) {
      const worker = this.createTeamWorker({ request_id: "", lead_id: lead.id, title: index === 0 ? "Sửa API" : "Viết test", agent: lead.agent, edit: false, task: index === 0 ? "Sửa API" : "Viết test" });
      if (index === 1) this.appendItem(worker.id, {
        type: "permission_requested", request_id: `fake-perm-${this.nextMessageId++}`,
        tool: "Bash", input: { command: "npm test" }, reason: null,
        deadline: new Date(Date.now() + 10 * 60 * 1000).toISOString(),
      });
      if (index === 1) this.moveTo(worker.id, "needs_permission");
    }
    if (!this.projectById(lead.project_id).config.workflow.team_skip_spawn_confirm) {
      (this.seed.teamRequests ??= []).push({ request_id: `fake-team-r-${this.nextMessageId++}`, lead_id: lead.id, title: "Review", agent: lead.agent, edit: false, task: "Review the changes" });
    }
    this.announceTeam(lead.id);
  }

  private demoSubagent(sessionId: string, text: string, count = 1): void {
    const summary = t("chat.task.demo.summary");
    const reply = t("chat.task.demo.reply", { text });
    const tasks: { id: string; lastEvent: AgentEvent["type"] | null }[] = [];
    const scripts = Array.from({ length: count }, (_, index): AgentEvent[] => {
      const id = `fake-agent-${this.nextMessageId++}`;
      tasks.push({ id, lastEvent: null });
      const description = t("chat.task.demo.description") + (count > 1 ? ` · ${index + 1}` : "");
      const usage = { total_tokens: 68300 + index * 12000, tool_uses: 3, duration_ms: 31000 };
      const model = "claude-haiku-5-5";
      return [
        { type: "tool_started", id, name: "Agent", input: { description, prompt: description, subagent_type: "Explore" } },
        { type: "task_started", id, description, agent_type: "Explore", background: true },
        { type: "task_progress", id, description: t("chat.task.demo.searching"), usage, last_tool: "Read" },
        { type: "task_step", task_id: id, id: `${id}-read`, tool: "Read", text: "src/orders.ts", ok: null, model },
        { type: "task_step", task_id: id, id: `${id}-read`, tool: null, text: "", ok: true, model },
        { type: "task_step", task_id: id, id: `${id}-missing`, tool: "Read", text: "tests/orders.test.ts", ok: null, model },
        { type: "task_step", task_id: id, id: `${id}-missing`, tool: null, text: "", ok: false, model },
        { type: "task_progress", id, description: t("chat.task.demo.reading"), usage: { ...usage, total_tokens: usage.total_tokens + 1000 }, last_tool: "Read" },
        { type: "task_step", task_id: id, id: `${id}-tests`, tool: "Read", text: "src/orders.test.ts", ok: true, model },
        { type: "task_finished", id, status: "completed", summary, usage: { ...usage, total_tokens: usage.total_tokens + 2000 } },
        { type: "tool_finished", id, ok: true, output_preview: summary },
      ];
    });
    // Start every tool first, then interleave their steps: the demo represents one parallel run.
    const events = scripts.flatMap(script => script.slice(0, 2));
    for (let step = 2; step < scripts[0]!.length; step++) events.push(...scripts.map(script => script[step]!));
    let index = 0;
    this.demoTasks.set(sessionId, tasks);
    const next = () => {
      if (this.demoTasks.get(sessionId) !== tasks) return;
      if (this.seed.sessions.find(s => s.id === sessionId)?.state !== "working") {
        this.demoTasks.delete(sessionId);
        this.turns.delete(sessionId);
        return;
      }
      const event = events[index++];
      if (event) {
        const taskId = event.type === "task_step" ? event.task_id : "id" in event ? event.id : null;
        const task = tasks.find(task => task.id === taskId);
        if (task) task.lastEvent = event.type;
        this.turns.set(sessionId, setTimeout(next, 300));
        this.appendItem(sessionId, event);
      } else {
        this.demoTasks.delete(sessionId);
        this.finishTurn(sessionId, reply);
      }
    };
    this.turns.set(sessionId, setTimeout(next, 300));
  }

  /** The agent asks one question with three options and waits (the session needs an answer); a stopped turn asks nothing. */
  private askQuestion(id: string): void {
    this.turns.delete(id);
    if (this.seed.sessions.find(s => s.id === id)?.state !== "working") return;
    this.appendItem(id, {
      type: "question_asked",
      request_id: `fake-q-${this.nextMessageId++}`,
      questions: [
        {
          header: "Colour",
          question: "Which colour do you prefer?",
          options: [
            { label: "Red", description: "Choose red" },
            { label: "Green", description: "Choose green" },
            { label: "Blue", description: "Choose blue" },
          ],
          multi_select: false,
          allow_other: true,
          secret: false,
        },
      ],
      deadline: new Date(Date.now() + 10 * 60 * 1000).toISOString(),
    });
    this.moveTo(id, "needs_permission");
  }

  /** The agent is done with `reply`, unless the turn was stopped, the session put to sleep or removed meanwhile. */
  private finishTurn(id: string, reply: string): void {
    this.turns.delete(id);
    if (this.seed.sessions.find(s => s.id === id)?.state !== "working") return;
    this.appendItem(id, { type: "assistant_text", id: `fake-msg-${this.nextMessageId++}:0`, text: reply });
    this.moveTo(id, "waiting_input");
    this.endTurn(id);
  }

  /** `turn_completed`, then one queued message goes out if the queue is not held. */
  private endTurn(id: string): void {
    this.appendItem(id, { type: "turn_completed", duration_ms: null, input_tokens: null, output_tokens: null, cost_usd: null });
    if (this.sessionById(id).queue_hold) return;
    const [next, ...rest] = this.queues.get(id) ?? [];
    if (!next) return;
    this.queues.set(id, rest);
    this.announceQueue(id);
    this.deliver(id, next.text, next.attachments, false);
  }

  private cancelTurn(id: string): void {
    clearTimeout(this.turns.get(id));
    this.turns.delete(id);
    const tasks = this.demoTasks.get(id);
    this.demoTasks.delete(id);
    for (const task of tasks ?? []) {
      if (!task.lastEvent || task.lastEvent === "tool_finished") continue;
      const completed = task.lastEvent === "task_finished";
      if (!completed) this.appendItem(id, { type: "task_finished", id: task.id, status: "stopped", summary: null });
      this.appendItem(id, { type: "tool_finished", id: task.id, ok: completed, output_preview: "" });
    }
  }

  /** Tells the UI the queue as it is now (`queue-changed`) and returns it. */
  private announceQueue(id: string): QueuedMessage[] {
    const items = structuredClone(this.queues.get(id) ?? []);
    this.emit("queue-changed", { session_id: id, items: structuredClone(items) });
    return items;
  }

  /** What the core's `append_event` does: the next `seq`, the item on the transcript `sessionOpen` returns, and `transcript-appended`. */
  private appendItem(id: string, event: AgentEvent): void {
    const items = (this.seed.transcripts[id] ??= []);
    const item: TranscriptItem = { seq: (items.at(-1)?.seq ?? 0) + 1, at: new Date().toISOString(), event };
    items.push(item);
    this.emit("transcript-appended", { session_id: id, item: structuredClone(item) });
  }

  // ---- M4 composer: files ----
  /** What `pickFiles` resolves with. Stays set until a test changes it. */
  nextPickedFiles: string[] = [];
  nextPickedSavePath: string | null = null;
  clipboardPaths: string[] = [];
  private fileDropHandlers = new Set<(paths: string[]) => void>();

  async pickFiles(): Promise<string[]> {
    this.log("pickFiles");
    return [...this.nextPickedFiles];
  }

  async pickSavePath(defaultName: string, filters: SavePathFilter[]): Promise<string | null> {
    this.log("pickSavePath", defaultName, filters);
    const path = this.nextPickedSavePath;
    this.nextPickedSavePath = null;
    return path;
  }

  /** Pictures the fake shows, by path; any other path is refused as the core would refuse it. */
  chatImages = new Map<string, ChatImage>();
  /** Paths the core would answer as gone (a deleted file, an old pasted copy). */
  chatImagesGone = new Set<string>();

  async chatImage(sessionId: string, path: string): Promise<ChatImage> {
    this.log("chatImage", sessionId, path);
    if (this.chatImagesGone.has(path)) throw new Error(`[image_missing] the picture is gone: ${path}`);
    const image = this.chatImages.get(path);
    if (!image) throw new Error(`[image_refused] the picture cannot be shown: ${path}`);
    return structuredClone(image);
  }

  async attachmentsFromClipboard(): Promise<string[]> {
    this.log("attachmentsFromClipboard");
    return [...this.clipboardPaths];
  }

  onFileDrop(handler: (paths: string[]) => void): () => void {
    this.fileDropHandlers.add(handler);
    return () => {
      this.fileDropHandlers.delete(handler);
    };
  }

  /** Test and dev helper: files are dropped on the window. Not a command, so not in `calls`. */
  dropFiles(paths: string[]): void {
    for (const handler of [...this.fileDropHandlers]) handler([...paths]);
  }

  // ---- M7 split view: peek ----
  /** The core's `SessionService::peek` (`sessions/peek.rs`): what a pane shows of a session, from the newest 200 transcript items. */
  /**
   * The core's `handoff_preview`, shortened: the brief has the original request and the next step only (the core's
   * builder is table-tested in Rust), and nothing resumes before a switch parks a conversation (M15-T06). The refusals
   * come in the core's order; it changes nothing.
   */
  async handoffPreview(id: string, target: SwitchTarget, labels: HandoffLabels): Promise<HandoffPreview> {
    this.log("handoffPreview", id, target, labels);
    const { session, account, modeFrom, modeTo, blocked } = this.switchFacts(id, target);
    const items = this.transcriptRows(id);
    const said = (e: TranscriptItem["event"]) => e.type === "user_message" && e.text.trim() !== "" ? e.text.trim() : null;
    const first = items.map(i => said(i.event)).find(text => text !== null) ?? null;
    const lastReply = items.map(i => i.event.type).lastIndexOf("assistant_text");
    const next = items.slice(lastReply + 1).map(i => said(i.event)).filter(text => text !== null).at(-1) ?? null;
    const brief = [
      ...(first === null ? [] : [`## ${labels.original_request}\n${first}`]),
      ...(next === null ? [] : [`## ${labels.next_step}\n${next.split("\n").map(line => `> ${line}`).join("\n")}`]),
    ].join("\n\n");
    return {
      target: structuredClone(target), account_label: account?.label ?? null, resume: false, brief,
      est_tokens: Math.ceil([...brief].length / 4), truncated: false,
      mode_from: modeFrom, mode_to: modeTo, mode_changed: modeTo !== modeFrom, blocked, old_agent_limited: session.switch.limit !== null,
    };
  }

  /**
   * The core's `session_switch_agent`, shortened: the session takes the target agent, account and mapped mode at once
   * (no process, no parked conversation to restore), with the divider and the mode notice. Refusals change nothing.
   */
  async sessionSwitchAgent(id: string, input: SwitchAgentInput): Promise<SwitchResult> {
    this.log("sessionSwitchAgent", id, input);
    if (new TextEncoder().encode(input.brief).length > 64 * 1024) throw new Error("[invalid] the brief is longer than 64 KiB");
    const { session, agent, account, modeFrom, modeTo, blocked } = this.switchFacts(id, input.target);
    if (blocked !== null) return { kind: "refused", block: blocked };
    const from = session.agent;
    const handoffId = input.brief === "" ? null : crypto.randomUUID();
    Object.assign(session, {
      agent, account_id: account?.id ?? null, permission_mode: modeTo, state: handoffId === null ? "waiting_input" : "working",
      switch: { ...session.switch, switched: true, limit: null },
    });
    this.appendItem(id, {
      type: "agent_switched", from, to: agent, account_changed: agent === from, handoff_id: handoffId,
      est_tokens: handoffId === null ? null : Math.ceil([...input.brief].length / 4),
    });
    if (modeTo !== modeFrom) this.appendItem(id, { type: "notice", text: `notice.sw_mode_mapped|${modeFrom}|${modeTo}` });
    this.emit("session-changed", structuredClone(session));
    return { kind: "switched", session: structuredClone(session), handoff_id: handoffId };
  }

  /** What the core decides before a switch of session `id` to `target`: the account, the mode, the first refusal. */
  private switchFacts(id: string, target: SwitchTarget) {
    const session = this.sessionById(id);
    if (target.agent === "blank") throw new Error("[invalid] a session switches to Claude or Codex");
    const agent = target.agent;
    const selected = (provider: Provider) => this.seed.accounts.find(a => a.provider === provider && a.is_default) ?? null;
    const current = session.account_id ?? (session.agent === "blank" ? null : selected(session.agent)?.id ?? null);
    const account = target.account_id !== null ? this.accountById(target.account_id)
      : agent === session.agent ? (current === null ? null : this.accountById(current))
      : selected(agent);
    if (account !== null && account.provider !== agent) throw new Error("[invalid] the account belongs to another agent");
    const modeFrom = session.permission_mode;
    const modeTo: PermissionMode = modeFrom === "bypass" || (modeFrom === "plan" && agent === "codex") ? "ask" : modeFrom;
    const signedIn = (this.seed.auth[statusKey(agent, account?.config_dir ?? null)]?.state ?? "logged_out") !== "logged_out";
    const blocked: SwitchBlock | null = session.state === "working" ? "working"
      : session.state === "needs_permission" ? "ask_open"
      : session.state === "starting" ? "starting"
      : session.mode === "terminal" ? "terminal_session"
      : session.team ? "team_member"
      : agent === session.agent && (account?.id ?? null) === current ? "same_conversation"
      : this.health[agent] === null ? "not_installed"
      : signedIn ? null : "not_signed_in";
    return { session, agent, account, modeFrom, modeTo, blocked };
  }

  async sessionPeek(id: string, lines?: number): Promise<SessionPeek> {
    this.log("sessionPeek", id, ...(lines === undefined ? [] : [lines]));
    const session = this.sessionById(id);
    const answered = new Set<string>();
    const peek: SessionPeek = { session_id: id, pending_permission: null, last_agent_text: null, last_error: null, last_notice: null,
      last_turn_completed: null,
      terminal_tail: session.mode === "terminal" && session.agent === "blank"
        ? (this.seed.terminalTails?.[id] ?? []).filter(line => line.trim() !== "").slice(-Math.max(1, Math.min(14, lines ?? 3))).map(line => Array.from(line.trimEnd()).slice(0, 200).join("")) : [],
    };
    let userSpoke = false; // looking back from the newest: a message of the user is newer than what is left to see
    let turnAfter = false; // a request for a permission or a message of the user is newer than what is looked at
    for (const item of (this.seed.transcripts[id] ?? []).slice(-200).reverse()) {
      const e = item.event;
      if (e.type === "permission_resolved") answered.add(e.request_id);
      else if (e.type === "permission_requested" && peek.pending_permission === null && !answered.has(e.request_id)) {
        const input = e.input as Record<string, unknown> | null;
        const line = [input?.command, input?.file_path].find(v => typeof v === "string") ?? JSON.stringify(e.input);
        const command = typeof input?.command === "string" ? input.command
          : Array.isArray(input?.command) ? input.command.filter(v => typeof v === "string").join(" ") : "";
        const gitPush = command.split(/[;&|\r\n]+/).some(statement => {
          const words = statement.trim().split(/\s+/).map(word => word.replace(/^["'`]+|["'`]+$/g, ""));
          return words.some((word, index) => {
            if (!/^(git|git\.exe)$/i.test(word.split(/[\\/]/).at(-1)!)) return false;
            let i = index + 1;
            while (words[i]?.startsWith("-")) {
              const option = words[i++];
              if (["-C", "-c", "--git-dir", "--work-tree"].includes(option!)) i++;
            }
            return words[i]?.toLowerCase() === "push";
          });
        });
        const file = typeof input?.file_path === "string" ? input.file_path
          : e.tool === "NotebookEdit" && typeof input?.notebook_path === "string" ? input.notebook_path : null;
        const parts = (path: string) => path.toLowerCase().split(/[\\/]+/).filter(p => p !== "" && p !== ".");
        const cwd = parts(session.cwd);
        const outside = (path: string) => {
          const resolved = parts(/^(?:[a-z]:|[\\/])/i.test(path) ? path : `${session.cwd}\\${path}`);
          const ambiguousRoot = /^[\\/](?![\\/])/.test(path) || /^[a-z]:(?![\\/])/i.test(path);
          return ambiguousRoot || parts(path).includes("..") || cwd.some((part, i) => resolved[i] !== part);
        };
        const riskyChanges = Array.isArray(input?.changes) && input.changes.some(change => {
          if (change === null || typeof change !== "object") return false;
          return change.kind?.type === "delete" || (typeof change.path === "string" && outside(change.path));
        });
        const risky = e.tool === "WebFetch" || e.tool === "WebSearch"
          || gitPush || /\bgit\s+push\b|\b(rm|rmdir|del|erase|rd|ri)\b|Remove-Item|\b(curl|wget|iwr|irm|scp|ssh)\b|Invoke-(WebRequest|RestMethod)|npm\s+publish/i.test(command)
          || (["Write", "Edit", "MultiEdit", "NotebookEdit"].includes(e.tool) && ((file !== null && outside(file)) || riskyChanges));
        peek.pending_permission = { request_id: e.request_id, tool: e.tool, input_summary: Array.from(String(line)).slice(0, 200).join(""), deadline: e.deadline, risky };
      } else if (e.type === "assistant_text" && peek.last_agent_text === null) peek.last_agent_text = e.text;
      else if (e.type === "error" && peek.last_error === null && !userSpoke) peek.last_error = e.message;
      // the core's rule: a notice that the worker waited for the user is stale once a request or a message of the user follows
      else if (e.type === "notice" && peek.last_notice === null && !(turnAfter && (e.text === "notice.team_trust" || e.text === "notice.team_open_terminal"))) peek.last_notice = e.text;
      else if (e.type === "turn_completed" && peek.last_turn_completed === null && !userSpoke) peek.last_turn_completed = item;
      else if (e.type === "user_message") userSpoke = true;
      turnAfter ||= e.type === "permission_requested" || e.type === "user_message";
    }
    return peek;
  }

  // ---- slash commands (S-CH-10) ----
  /** What each session's agent offers, once a test (or `setCommands`) has said so; a session that is not here gets the default of its agent. */
  private commandLists = new Map<string, AgentCommand[]>();

  /** The core's `ChatRuntime::commands`: a Claude chat session offers `FAKE_COMMANDS`, any other agent none (Codex's app-server has no list). */
  async sessionCommands(id: string): Promise<AgentCommand[]> {
    this.log("sessionCommands", id);
    const session = this.sessionById(id);
    const own = this.commandLists.get(id);
    return structuredClone(own ?? (session.agent === "claude" && session.mode === "chat" ? FAKE_COMMANDS : []));
  }

  // ---- agent questions (S-CH-11) ----
  /**
   * The core's `ChatRuntime::answer_question`: an answer that misses a question is refused and leaves it open; a late or
   * unknown one is "already answered"; otherwise it goes on the transcript and the agent carries on (800 ms later).
   */
  async sessionAnswerQuestion(id: string, requestId: string, answers: string[][] | null): Promise<void> {
    this.log("sessionAnswerQuestion", id, requestId, answers);
    this.sessionById(id);
    const asked = (this.seed.transcripts[id] ?? []).flatMap(i => (i.event.type === "question_asked" && i.event.request_id === requestId ? [i.event] : []));
    const resolved = (this.seed.transcripts[id] ?? []).some(i => i.event.type === "question_resolved" && i.event.request_id === requestId);
    if (asked.length === 0 || resolved) throw new Error("[invalid] This request was already answered");
    const questions = asked[0]!.questions;
    if (answers && (answers.length !== questions.length || answers.some(a => a.length === 0 || a.some(text => text.trim() === "")))) {
      throw new Error("[invalid] every question needs an answer");
    }
    const kept = answers && answers.map((a, i) => (questions[i]!.secret ? ["••••••"] : a));
    this.appendItem(id, { type: "question_resolved", request_id: requestId, answers: kept, auto: false, app_closed: false });
    this.moveTo(id, "working");
    this.cancelTurn(id);
    this.turns.set(
      id,
      setTimeout(() => this.finishTurn(id, answers ? `Got it: ${answers.map(a => a.join(", ")).join("; ")}.` : "Understood, I will go on without an answer."), 800),
    );
  }

  /** What a new session starts in: the default of its agent in Settings (S-PM-3); a terminal has no such control. */
  private startingMode(agent: Session["agent"], mode: Session["mode"]): Session["permission_mode"] {
    const defaults = agent === "claude" ? this.seed.settings.claude_defaults : agent === "codex" ? this.seed.settings.codex_defaults : undefined;
    return mode === "chat" && defaults ? defaults.permission_mode : "ask";
  }

  /** A mode the session cannot have is refused, as the core does; otherwise it is kept, noted on the transcript and announced at once (the real Claude confirms a few milliseconds later). */
  async sessionSetPermissionMode(id: string, mode: Session["permission_mode"]): Promise<Session> {
    this.log("sessionSetPermissionMode", id, mode);
    const session = this.sessionById(id);
    if (session.mode !== "chat" || session.agent === "blank" || (mode === "plan" && session.agent !== "claude")) {
      throw new Error(`[session_mode_unavailable] This session cannot be put in ${mode} mode`);
    }
    if (session.permission_mode === mode) return structuredClone(session);
    session.permission_mode = mode;
    this.appendItem(id, { type: "notice", text: `notice.mode.${mode}` });
    this.emit("session-changed", structuredClone(session));
    return structuredClone(session);
  }

  /** Test and dev helper: the agent of `id` reports `commands` (as a new process does) and the session is told with `commands-changed`. Not a command, so not in `calls`. */
  setCommands(id: string, commands: AgentCommand[]): void {
    this.commandLists.set(id, structuredClone(commands));
    this.emit("commands-changed", { session_id: id, commands: structuredClone(commands) });
  }

  // ---- Files tab (S-DT-4..7) ----
  /** The core's `files::list_dir`: the entries directly inside `dir`, folders first, then files, each by name ignoring case. */
  async filesList(sessionId: string, dir: string): Promise<FileEntry[]> {
    this.log("filesList", sessionId, dir);
    this.sessionById(sessionId);
    const folder = this.inside(dir.replace(/\/$/, ""));
    const files = this.folderFiles(sessionId);
    const prefix = folder === "" ? "" : `${folder}/`;
    const found = new Map<string, FileEntry>();
    for (const path of Object.keys(files)) {
      if (!path.startsWith(prefix)) continue;
      const [name = "", ...rest] = path.slice(prefix.length).split("/");
      found.set(name, { name, path: prefix + name, kind: rest.length > 0 ? "dir" : "file", ignored: this.fileIgnored(sessionId, prefix + name) });
    }
    if (folder !== "" && found.size === 0) throw new Error(folder in files ? `[path_not_folder] ${folder} is not a folder` : `[not_found] not found: ${folder}`);
    return [...found.values()].sort((a, b) => Number(a.kind === "file") - Number(b.kind === "file") || byName(a.name, b.name));
  }

  /** The core's `files::read_file`: a text file whole, a picture as its bytes in base64 (S-DT-9), a binary one or one over 1 MB (a picture: 20 MB) as a refusal that still has its size. */
  async filesRead(sessionId: string, path: string): Promise<FileRead> {
    this.log("filesRead", sessionId, path);
    this.sessionById(sessionId);
    this.inside(path);
    const files = this.folderFiles(sessionId);
    const file = files[path];
    if (file === undefined) {
      throw new Error(Object.keys(files).some(p => p.startsWith(`${path}/`)) ? `[path_not_file] ${path} is not a file` : `[not_found] not found: ${path}`);
    }
    if (typeof file === "string") return { path, size: new TextEncoder().encode(file).length, body: { type: "text", text: file } };
    if ("image" in file) return { path, size: atob(file.base64).length, body: { type: "image", mime: file.image, data: file.base64 } };
    return { path, size: file.size, body: { type: file.refuse } };
  }

  /** The core's `files::find_files`: paths containing the query, ignoring case, in path order, 300 at most. */
  async filesFind(sessionId: string, query: string): Promise<FileMatches> {
    this.log("filesFind", sessionId, query);
    const files = this.folderFiles(sessionId);
    const needle = query.trim().toLowerCase();
    if (needle === "") return { paths: [], truncated: false };
    const paths = Object.keys(files)
      .filter(p => !this.fileIgnored(sessionId, p) && p.toLowerCase().includes(needle))
      .sort(byName);
    return { paths: paths.slice(0, 300), truncated: paths.length > 300 };
  }

  private fileIgnored(sessionId: string, path: string): boolean {
    return (this.seed.ignoredPathsBySession?.[sessionId] ?? []).some(ignored => path === ignored || path.startsWith(`${ignored}/`));
  }

  private folderFiles(sessionId: string) {
    const session = this.sessionById(sessionId);
    if (this.seed.hosts.some(host => host.id === session.host_id && host.kind === "ssh")) {
      throw new Error("[ssh_files_unsupported] File browsing on SSH machines is not available yet");
    }
    return (this.seed.filesBySession[sessionId] ??= {});
  }

  /** `rel` if it stays inside the session's folder, as the core checks it: no `..`, no drive, no leading slash. */
  private inside(rel: string): string {
    if (rel.split(/[\\/]/).includes("..") || /^([a-zA-Z]:|[\\/])/.test(rel)) throw new Error("[path_outside_worktree] Path must stay inside the worktree");
    return rel;
  }

  // ---- database client (S-DB-1, S-DB-2) ----
  async dbConnectionsList(): Promise<DbConnection[]> {
    await this.beforeDbCall("dbConnectionsList");
    return structuredClone([...this.seed.dbConnections].sort((a, b) => byName(a.name, b.name)));
  }

  async dbConnectionSave(input: DbConnectionInput, acceptUnsafeRole = false): Promise<DbSaveOutcome> {
    const { password, id, ...fields } = input;
    await this.beforeDbCall("dbConnectionSave", { ...fields, id });
    validatedDbInput(input);
    if (id !== null) this.dbConnection(id);
    const probe = this.dbProbe(input);
    const role: DbRoleCheck = "kind" in probe ? { unchecked: { kind: probe.kind } }
      : probe.superuser || probe.can_write ? { unsafe: { superuser: probe.superuser, can_write: probe.can_write } } : "safe";
    if (input.agent_access && !acceptUnsafeRole && typeof role === "object" && "unsafe" in role) {
      throw dbError("unsafe_role", "Agent access to an unsafe role needs explicit acceptance");
    }
    const connection = this.persistDbConnection(input);
    if (typeof role === "object" && "unchecked" in role) this.dbStatuses.set(connection.id, { failed: { kind: role.unchecked.kind } });
    return { connection, role };
  }

  private persistDbConnection(input: DbConnectionInput): DbConnection {
    const { password, id, ...fields } = input;
    const { name, host } = validatedDbInput({ ...fields, id, password });
    const existing = id === null ? null : this.dbConnection(id);
    let savedId = existing?.id;
    if (!savedId) {
      do {
        savedId = `db-fake-${this.nextDbConnectionId++}`;
      } while (this.seed.dbConnections.some(connection => connection.id === savedId));
    }
    if (password === "") this.dbPasswords.delete(savedId);
    else if (password !== null) this.dbPasswords.set(savedId, password);
    const connection: DbConnection = {
      ...fields, id: savedId, name, host, has_password: this.dbPasswords.has(savedId),
      created_at: existing?.created_at ?? new Date().toISOString(), last_used_at: existing?.last_used_at ?? null,
    };
    if (existing) this.seed.dbConnections[this.seed.dbConnections.indexOf(existing)] = connection;
    else this.seed.dbConnections.push(connection);
    // the fake server has every database a connection points at (an edit to another database keeps the old ones)
    const catalog = this.seed.dbCatalog.get(savedId) ?? new Map();
    if (!catalog.has(connection.database)) catalog.set(connection.database, new Map([["public", []]]));
    this.seed.dbCatalog.set(savedId, catalog);
    this.dbStatuses.delete(savedId);
    return structuredClone(connection);
  }

  async dbConnectionDuplicate(id: string, name: string): Promise<DbConnection> {
    await this.beforeDbCall("dbConnectionDuplicate", id, name);
    const original = this.dbConnection(id);
    const copy = this.persistDbConnection({ ...original, id: null, name, write_enabled: false, agent_access: false, password: this.dbPasswords.get(id) ?? null });
    const catalog = this.seed.dbCatalog.get(id);
    if (catalog) this.seed.dbCatalog.set(copy.id, structuredClone(catalog));
    return copy;
  }

  async dbConnectionStatus(): Promise<DbConnectionState[]> {
    await this.beforeDbCall("dbConnectionStatus");
    return [...this.seed.dbConnections].sort((a, b) => byName(a.name, b.name))
      .map(({ id }) => ({ id, status: structuredClone(this.dbStatuses.get(id) ?? "idle") }));
  }

  async dbConnectionDelete(id: string): Promise<null> {
    await this.beforeDbCall("dbConnectionDelete", id);
    const connection = this.dbConnection(id);
    this.seed.dbConnections.splice(this.seed.dbConnections.indexOf(connection), 1);
    this.dbPasswords.delete(id);
    this.dbStatuses.delete(id);
    this.seed.dbCatalog.delete(id);
    return null;
  }

  async dbConnectionTest(input: DbConnectionInput): Promise<DbServerInfo> {
    const { password, ...fields } = input;
    await this.beforeDbCall("dbConnectionTest", fields);
    const result = this.dbProbe(input);
    if ("kind" in result) throw result;
    return result;
  }

  private dbProbe(input: DbConnectionInput): DbServerInfo | DbError {
    const { id, username, password, host } = validatedDbInput(input);
    if (host === "offline.invalid") return dbError("connect", "connection refused");
    const secret = password ?? (id === null ? null : this.dbPasswords.get(id));
    if (secret === "sai") {
      return { ...dbError("auth", `password authentication failed for user "${username}"`), sqlstate: "28P01" };
    }
    const superuser = username === "postgres";
    return { server_version: "18.4", user: username, superuser, can_write: superuser };
  }

  async dbParseUri(uri: string): Promise<DbConnectionInput> {
    // A URI can carry a password, including when the URI is malformed.
    await this.beforeDbCall("dbParseUri");
    const match = /^postgres(?:ql)?:\/\/(.*)$/i.exec(uri.trim());
    if (!match) throw dbError("invalid", "Expected a postgres:// or postgresql:// URI");
    const rest = match[1]!;
    const queryStart = rest.indexOf("?");
    const address = queryStart < 0 ? rest : rest.slice(0, queryStart);
    let sslmode: DbSslMode = "prefer";
    for (const parameter of (queryStart < 0 ? "" : rest.slice(queryStart + 1)).split("&")) {
      const [key, ...valueParts] = parameter.split("=");
      if (key !== "sslmode") continue;
      const value = valueParts.join("=");
      if (!sslModes.has(value)) throw dbError("invalid", `Unknown sslmode: ${value}`);
      sslmode = value as DbSslMode;
    }
    try {
      const url = new URL(`postgres://${address.replaceAll("#", "%23")}`);
      const host = decodeURIComponent(url.hostname.replace(/^\[(.*)\]$/, "$1")) || "localhost";
      const username = decodeURIComponent(url.username) || "postgres";
      const database = decodeURIComponent(url.pathname.slice(1)) || username;
      const authority = address.split("/")[0]!;
      const userInfo = authority.slice(0, Math.max(0, authority.lastIndexOf("@")));
      return {
        id: null, name: `${database}@${host}`, host, port: url.port ? Number(url.port) : 5432,
        database, username, sslmode, color: PROJECT_COLORS[0], write_enabled: false, agent_access: false,
        environment: "none",
        password: userInfo.includes(":") ? decodeURIComponent(url.password) : null,
      };
    } catch {
      throw dbError("invalid", "Invalid PostgreSQL URI");
    }
  }

  async dbDisconnect(id: string): Promise<null> {
    await this.beforeDbCall("dbDisconnect", id);
    this.dbStatuses.delete(id);
    return null;
  }

  async dbDatabases(connectionId: string): Promise<string[]> {
    await this.beforeDbCall("dbDatabases", connectionId);
    const connection = this.connectedDb(connectionId);
    connection.last_used_at = new Date().toISOString();
    return [...(this.seed.dbCatalog.get(connectionId)?.keys() ?? [])].sort(byName);
  }

  async dbSchemas(connectionId: string, database: string): Promise<DbSchema[]> {
    await this.beforeDbCall("dbSchemas", connectionId, database);
    return [...this.dbDatabase(connectionId, database).keys()].map(name => ({
      name, system: name.startsWith("pg_") || name === "information_schema",
    })).sort((a, b) => Number(a.system) - Number(b.system));
  }

  async dbCatalog(connectionId: string, database: string): Promise<DbCatalog> {
    await this.beforeDbCall("dbCatalog", connectionId, database);
    const source = this.dbDatabase(connectionId, database);
    const result: DbCatalog = { schemas: [], truncated: false, read_at: new Date().toISOString() };
    const encoder = new TextEncoder();
    const size = (value: unknown) => encoder.encode(JSON.stringify(value)).byteLength;
    let bytes = size(result); let relations = 0; let columns = 0;
    const accept = (extra: number) => {
      if (bytes + extra > 8 * 1024 * 1024) { result.truncated = true; return false; }
      bytes += extra; return true;
    };
    const order = (a: string, b: string) => a < b ? -1 : a > b ? 1 : 0;
    for (const [name, objects] of [...source].sort(([a], [b]) => order(a, b))) {
      if (name === "pg_catalog" || name === "information_schema" || name.startsWith("pg_toast") || name.startsWith("pg_temp_")) continue;
      const schema: DbCatalog["schemas"][number] = { name, relations: [], functions: [] };
      if (!accept(size(schema) + Number(result.schemas.length > 0))) return result;
      result.schemas.push(schema);
      for (const object of [...objects].filter(object => ["table", "partitioned_table", "view", "materialized_view", "foreign_table"].includes(object.kind)).sort((a, b) => order(a.name, b.name))) {
        if (relations === 20_000) { result.truncated = true; return result; }
        const available = 100_000 - columns;
        const fields = object.info?.columns ?? [];
        const relation: DbCatalogRelation = {
          name: object.name, kind: object.kind,
          columns: fields.slice(0, available).map(column => ({ name: column.name, type_name: column.data_type, nullable: column.nullable, primary_key: object.primaryKeys?.includes(column.name) ?? false })),
          foreign_keys: structuredClone(object.foreignKeys ?? []), comment: object.info?.comment ?? null,
        };
        if (!accept(size(relation) + Number(schema.relations.length > 0))) return result;
        schema.relations.push(relation); relations++; columns += relation.columns.length;
        if (fields.length > available) { result.truncated = true; return result; }
      }
      const functions = [...new Set(objects.filter(object => object.kind === "function" || object.kind === "aggregate").map(object => object.name))].sort(order);
      for (const name of functions) {
        if (!accept(size(name) + Number(schema.functions.length > 0))) return result;
        schema.functions.push(name);
      }
    }
    return result;
  }

  async dbObjects(connectionId: string, database: string, schema: string): Promise<DbObject[]> {
    await this.beforeDbCall("dbObjects", connectionId, database, schema);
    return this.dbSchemaObjects(connectionId, database, schema)
      .map(({ name, kind, signature, row_estimate }) => ({ name, kind, signature, row_estimate }))
      .sort((a, b) => byName(a.name, b.name) || byName(a.signature ?? "", b.signature ?? ""));
  }

  async dbTableInfo(connectionId: string, database: string, schema: string, name: string): Promise<DbTableInfo> {
    await this.beforeDbCall("dbTableInfo", connectionId, database, schema, name);
    const matches = this.dbSchemaObjects(connectionId, database, schema).filter(object => object.name === name);
    const info = matches.find(object => object.info)?.info;
    if (info) return structuredClone(info);
    if (matches.length) throw dbError("invalid", `${schema}.${name} does not have table structure`);
    throw dbError("not_found", `Object ${schema}.${name} does not exist`);
  }

  async dbObjectDdl(connectionId: string, database: string, schema: string, name: string, kind: DbObjectKind, signature: string | null): Promise<string> {
    await this.beforeDbCall("dbObjectDdl", connectionId, database, schema, name, kind, signature);
    const matches = this.dbSchemaObjects(connectionId, database, schema).filter(object =>
      object.name === name && object.kind === kind && (signature === null || object.signature === signature),
    );
    if (matches.length > 1) throw dbError("invalid", `${schema}.${name} is overloaded; specify its signature`);
    const object = matches[0];
    if (!object) throw dbError("not_found", `Object ${schema}.${name} does not exist`);
    if (object.ddl) return object.ddl;
    if (object.info) return tableDdl(`${sqlIdentifier(schema)}.${sqlIdentifier(name)}`, object.info);
    throw dbError("invalid", `DDL is unavailable for ${schema}.${name}`);
  }

  private async beforeDbCall(name: string, ...args: unknown[]): Promise<void> {
    const pending = this.dbFailNext;
    this.dbFailNext = null;
    try {
      this.log(name, ...args);
    } catch (error) {
      throw pending ?? dbError("internal", error instanceof Error ? error.message : String(error));
    }
    if (this.dbLatencyMs > 0) await new Promise<void>(resolve => setTimeout(resolve, this.dbLatencyMs));
    if (pending) throw pending;
  }

  private dbConnection(id: string): DbConnection {
    const connection = this.seed.dbConnections.find(candidate => candidate.id === id);
    if (!connection) throw dbError("not_found", `Connection ${id} does not exist`);
    return connection;
  }

  private dbDatabase(connectionId: string, database: string): Map<string, FakeDbObject[]> {
    this.connectedDb(connectionId);
    const entry = this.seed.dbCatalog.get(connectionId)?.get(database);
    if (!entry) throw dbError("database", `database "${database}" does not exist`);
    return entry;
  }

  private connectedDb(id: string): DbConnection {
    const connection = this.dbConnection(id);
    if (connection.host === "offline.invalid") {
      this.dbStatuses.set(id, { failed: { kind: "connect" } });
      throw dbError("connect", "connection refused");
    }
    this.dbStatuses.set(id, "connected");
    return connection;
  }

  private dbSchemaObjects(connectionId: string, database: string, schema: string): FakeDbObject[] {
    const objects = this.dbDatabase(connectionId, database).get(schema);
    if (!objects) throw dbError("not_found", `Schema ${schema} does not exist`);
    return objects;
  }

  async dbSplit(sql: string): Promise<DbStatement[]> {
    await this.beforeDbCall("dbSplit", sql);
    return splitFakeSql(sql);
  }

  async dbRun(tabId: string, connectionId: string, database: string, sql: string, explain: DbExplain | null, prodConfirm: string | null = null): Promise<DbRun> {
    const started = Date.now();
    const history: DbHistoryEntry = {
      id: "db-history-" + this.nextDbHistoryId++, sql, source: "user", session_id: null,
      started_at: new Date(started).toISOString(), duration_ms: null, rows: null, error: null,
    };
    const entries = this.dbHistoryEntries.get(connectionId) ?? [];
    entries.unshift(history);
    this.dbHistoryEntries.set(connectionId, entries);

    const run = new AbortController();
    const before = this.beforeDbCall("dbRun", tabId, connectionId, database, sql, explain, prodConfirm);
    const busy = this.dbActiveRuns.has(tabId);
    if (!busy) {
      this.dbActiveRuns.set(tabId, run);
      this.dbCursors.delete(tabId);
    }
    try {
      await before;
      if (busy) throw dbError("invalid", "A query is already running in this tab");
      const cancelled = dbError("cancelled", "Query cancelled");
      if (run.signal.aborted) throw cancelled;
      const statements = splitFakeSql(sql);
      const connectionReadOnly = !this.dbConnection(connectionId).write_enabled;
      this.checkFakeDbStatements(sql, statements, connectionReadOnly);
      if (this.dbConnection(connectionId).environment === "prod" && statements.some(stmt => stmt.kind !== "read") && prodConfirm !== database) {
        throw dbError("prod_confirm", "Type the target database name before writing to prod");
      }
      const catalog = this.dbDatabase(connectionId, database);
      const readOnly = connectionReadOnly || statements.every(stmt => stmt.kind === "read");
      if (explain !== null && statements.length !== 1) throw dbError("invalid", "EXPLAIN requires one statement");
      if (/\bpg_sleep\b/i.test(sql)) {
        await new Promise<never>((_, reject) => run.signal.addEventListener("abort", () => reject(cancelled), { once: true }));
      }

      const notices: DbNotice[] = [];
      const results: DbRun["results"] = [];
      const plan = explain === null ? null : JSON.stringify([{ Plan: { "Node Type": "Result" } }]);
      if (plan === null) {
        for (const [index, stmt] of statements.entries()) {
          const text = sql.slice(stmt.from, stmt.to);
          const notice = /^raise\s+notice\b\s*'((?:[^']|'')*)'/i.exec(text);
          if (notice) notices.push({ severity: "NOTICE", message: notice[1]!.replaceAll("''", "'"), detail: null, hint: null });
          const source = stmt.kind === "read" && stmt.keyword !== "RAISE" ? this.fakeDbSource(text, catalog) : null;
          const limit = index === statements.length - 1 ? DB_PAGE_SIZE : DB_BUFFER_LIMIT;
          const overflow = source !== null && source.count > limit;
          const hasMore = overflow && limit === DB_PAGE_SIZE;
          if (hasMore) this.dbCursors.set(tabId, { source, offset: limit, touchedAt: Date.now() });
          results.push({
            statement: index, keyword: stmt.keyword, columns: source?.columns ?? [],
            rows: source === null ? [] : fakeDbRows(source, 0, limit),
            rows_affected: source === null && /^(?:UPDATE|INSERT|DELETE)$/.test(stmt.keyword) ? 1 : null,
            has_more: hasMore, truncated: overflow && !hasMore, duration_ms: 0,
          });
        }
      }
      history.rows = results.reduce((count, result) => count + (result.rows_affected ?? result.rows.length), 0);
      return { results, notices, read_only: readOnly, plan, duration_ms: Date.now() - started };
    } catch (error) {
      history.error = describeError(error).detail;
      throw error;
    } finally {
      history.duration_ms = Date.now() - started;
      if (!busy) this.dbActiveRuns.delete(tabId);
    }
  }

  async dbFetch(tabId: string): Promise<DbPage> {
    const cursor = this.dbCursors.get(tabId);
    await this.beforeDbCall("dbFetch", tabId);
    if (this.dbCursors.get(tabId) !== cursor) throw dbError("expired", "Query results have expired");
    if (this.dbActiveRuns.has(tabId)) throw dbError("invalid", "A query is already running in this tab");
    if (!cursor || Date.now() - cursor.touchedAt >= DB_PAGE_IDLE_MS) {
      this.dbCursors.delete(tabId);
      throw dbError("expired", "Query results have expired");
    }
    const rows = fakeDbRows(cursor.source, cursor.offset, DB_PAGE_SIZE);
    cursor.offset += rows.length;
    cursor.touchedAt = Date.now();
    const hasMore = cursor.offset < cursor.source.count;
    if (!hasMore) this.dbCursors.delete(tabId);
    return { rows, has_more: hasMore, notices: [] };
  }

  async dbCancel(tabId: string): Promise<null> {
    const active = this.dbActiveRuns.get(tabId);
    await this.beforeDbCall("dbCancel", tabId);
    active?.abort();
    return null;
  }

  async dbCloseTab(tabId: string): Promise<null> {
    await this.beforeDbCall("dbCloseTab", tabId);
    this.dbActiveRuns.get(tabId)?.abort();
    this.dbCursors.delete(tabId);
    return null;
  }

  async dbHistory(connectionId: string, limit: number, before: string | null): Promise<DbHistoryEntry[]> {
    await this.beforeDbCall("dbHistory", connectionId, limit, before);
    this.dbConnection(connectionId);
    const entries = this.dbHistoryEntries.get(connectionId) ?? [];
    const index = before === null ? -1 : entries.findIndex(entry => entry.id === before);
    if (before !== null && index < 0) return [];
    return structuredClone(entries.slice(index + 1, index + 1 + Math.min(500, Math.max(1, Math.trunc(limit)))));
  }

  async dbExport(tabId: string, connectionId: string, database: string, sql: string, format: DbExportFormat, path: string): Promise<DbExportDone> {
    const active = new AbortController();
    const busy = this.dbActiveRuns.has(tabId);
    if (!busy) this.dbActiveRuns.set(tabId, active);
    try {
      await this.beforeDbCall("dbExport", tabId, connectionId, database, sql, format, path);
      if (busy) throw dbError("invalid", "A query is already running in this tab");
      const cancelled = dbError("cancelled", "Export cancelled");
      if (active.signal.aborted) throw cancelled;
      const catalog = this.dbDatabase(connectionId, database);
      const [stmt, ...more] = splitFakeSql(sql);
      if (!stmt || more.length || stmt.kind !== "read" || !/^(?:SELECT|WITH|VALUES|TABLE)$/.test(stmt.keyword) || !path.trim()) {
        throw dbError("invalid", "Export requires one read query and a path");
      }
      const source = this.fakeDbSource(sql.slice(stmt.from, stmt.to), catalog);
      if (/\bpg_sleep\b/i.test(sql)) {
        await new Promise<never>((_, reject) => active.signal.addEventListener("abort", () => reject(cancelled), { once: true }));
      }
      // Preview only. Report a size estimate without writing a file or generating the whole result.
      return { rows: source.count, bytes: source.count * source.columns.length * (format === "csv" ? 12 : 24) };
    } finally {
      if (!busy) this.dbActiveRuns.delete(tabId);
    }
  }

  private checkFakeDbStatements(sql: string, statements: DbStatement[], readOnly: boolean): void {
    for (const [statement, stmt] of statements.entries()) {
      const text = sql.slice(stmt.from, stmt.to);
      const transaction = DB_TRANSACTION.exec(text);
      const reason = transaction ? "transaction_control" : readOnly && stmt.kind !== "read" ? "read_only" : null;
      if (!reason) continue;
      const from = stmt.from;
      const token = transaction?.[0] ?? text.slice(0, stmt.keyword.length);
      throw {
        ...dbError("rejected", "Statement blocked: " + token),
        rejection: { statement, from, to: from + token.length, reason, token },
      };
    }
  }

  private fakeDbSource(text: string, catalog: Map<string, FakeDbObject[]>): FakeDbRows {
    if (this.dbHuge && /^select\s+\*\s+from\s+big$/i.test(text)) return fakeBigSource();
    const series = /\bgenerate_series\s*\(\s*(-?\d+)\s*,\s*(-?\d+)\s*\)/i.exec(text);
    if (series) {
      const start = Number(series[1]);
      const end = Number(series[2]);
      if (Number.isSafeInteger(start) && Number.isSafeInteger(end) && Number.isSafeInteger(end - start + 1)) {
        return { columns: [{ name: "generate_series", type_name: "int4" }], count: Math.max(0, end - start + 1), row: i => [String(start + i)] };
      }
    }
    const table = /\bfrom\s+(?:("(?:[^"]|"")*"|\w+)\s*\.\s*)?("(?:[^"]|"")*"|\w+)/i.exec(text);
    const nameOf = (ident: string) => ident.startsWith('"') ? ident.slice(1, -1).replaceAll('""', '"') : ident.toLowerCase();
    const name = table ? nameOf(table[2]!) : null;
    const schema = table?.[1] ? nameOf(table[1]) : "public";
    const info = catalog.get(schema)?.find(object => object.name === name)?.info;
    if (info) {
      const columns = info.columns.map(column => {
        const type = column.data_type.replace(/\(.*/, "");
        const names: Record<string, string> = { bigint: "int8", integer: "int4", "character varying": "varchar", "timestamp with time zone": "timestamptz" };
        return { name: column.name, type_name: names[type] ?? type };
      });
      return {
        columns,
        // The tree's SELECT 100 fixture uses a trailing integer LIMIT.
        count: Math.min(info.row_estimate ?? 3, Number(/\blimit\s+(\d+)\s*;?\s*$/i.exec(text)?.[1] ?? Infinity)),
        row: i => columns.map(({ type_name }, col) => {
          if (info.columns[col]!.nullable && i % 7 === 6) return null;
          if (type_name === "numeric") return ((i + 1) * 100).toFixed(2);
          if (type_name === "timestamptz") return new Date(Date.UTC(2026, 0, 1) + i * 1000).toISOString();
          if (type_name.startsWith("int")) return String(i + 1);
          return name + "-" + (i + 1);
        }),
      };
    }
    const scalar = /^select\s+(-?\d+)$/i.exec(text);
    if (scalar) return { columns: [{ name: "?column?", type_name: "int4" }], count: 1, row: () => [scalar[1]!] };
    return { columns: [{ name: "value", type_name: "int4" }], count: 3, row: i => [String(i + 1)] };
  }
}
