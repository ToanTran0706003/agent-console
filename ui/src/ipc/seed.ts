import type { FontInfo } from "../bindings/FontInfo";
import type { Account } from "../bindings/Account";
import type { AgentEvent } from "../bindings/AgentEvent";
import type { AgentModel } from "../bindings/AgentModel";
import type { AppInfo } from "../bindings/AppInfo";
import type { AuthStatus } from "../bindings/AuthStatus";
import type { DbColumn } from "../bindings/DbColumn";
import type { DbColumnMeta } from "../bindings/DbColumnMeta";
import type { DbConnection } from "../bindings/DbConnection";
import type { DbConstraint } from "../bindings/DbConstraint";
import type { DbCatalogForeignKey } from "../bindings/DbCatalogForeignKey";
import type { DbObject } from "../bindings/DbObject";
import type { DbTableInfo } from "../bindings/DbTableInfo";
import type { GitStatus } from "../bindings/GitStatus";
import type { Host } from "../bindings/Host";
import type { Project } from "../bindings/Project";
import type { ProjectWorkflow } from "../bindings/ProjectWorkflow";
import type { Provider } from "../bindings/Provider";
import type { ProjectKind } from "../bindings/ProjectKind";
import type { QueuedWorker } from "../bindings/QueuedWorker";
import type { ScanResult } from "../bindings/ScanResult";
import type { Session } from "../bindings/Session";
import type { SwitchState } from "../bindings/SwitchState";
import type { Settings } from "../bindings/Settings";
import type { SpawnRequest } from "../bindings/SpawnRequest";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import type { UsageSnapshot } from "../bindings/UsageSnapshot";
import { PROJECT_COLORS } from "../features/sidebar/colors";

/** Settings blocks as Rust defaults them (S-SE-2). Each settings package replaces its own entry with its defaults. */
export const SETTINGS_BLOCK_DEFAULTS: Pick<Settings,
  "terminal" | "network" | "agents_launch" | "chat" | "appearance" | "statusbar" | "notifications" | "general"
  | "quick_commands" | "source_control" | "worktree" | "cleanup" | "usage" | "shortcuts" | "background" | "team" | "hosts_ops"
  | "accounts"> = {
  hosts_ops: { auto_reconnect: true, watchdog: {
    rules: [{ RamMb: 6144 }, { CpuPctFor: { pct: 350, secs: 120 } },
      { CompilerCount: { names: ["cc1", "cc1plus", "clang", "rustc", "javac", "dotnet"], max: 6 } }],
    off_hosts: [],
  } },
  team: { max_workers_per_session: 4, max_workers_global: 8, min_free_ram_mb: 1536, min_free_disk_gb: 5, token_budget: 0 },
  background: { file: "", source_name: "", animated: false, width: 0, height: 0, bytes: 0, fit: "cover", dim: 40, blur: false, paused: false, pause_inactive: true, panel_transparency: 0 },
  terminal: {
    keep_terminals_running: false,
    select_without_shift: true,
    font_size: 13, font_family: "JetBrains Mono", font_weight: 400, font_weight_bold: 700,
    line_height: 1.2, defaults_version: 1, cursor_style: "block", cursor_blink: false, scrollback: 10000, scroll_sensitivity: 1,
    fast_scroll_sensitivity: 5, scroll_on_input: true, copy_on_select: true, copy_trims_gutter: true,
    right_click_paste: true, allow_osc52: true, word_separator: null, min_contrast: null, gpu: "auto",
    theme_dark: "", theme_light: "", use_separate_light: true, color_overrides: {}, padding_x: null, padding_y: null,
    middle_click_paste: false, bell_notify: false, attention_highlight: false, max_terminals: 256, shell: { kind: "auto" },
  },
  network: { proxy_url: null, proxy_bypass: null },
  agents_launch: { claude: { args: "", env: [] }, codex: { args: "", env: [] }, trust_workspace: true },
  chat: {
    contrast: 100, font_family: "", font_size: 14, code_font_size: 12, width: "comfortable", turn_diffs: true,
    enter_queues: true, scroll_on_send: true, mark_new: true,
  },
  appearance: { app_font_family: "", show_git_ignored: true, show_pinned_in_groups: false, cache_timer: false, cache_timer_ttl_secs: 300, minimize_to_tray_on_close: false },
  statusbar: { usage_display: "used", show_claude: true, show_codex: true, show_monitor: true },
  notifications: { enabled: true, suppress_when_focused: true, session_error: true, session_exited: true },
  general: { confirm_close_running: true, confirm_delete_worktree: true, open_in: [], open_in_default: null },
  quick_commands: { items: [] },
  shortcuts: { bindings: {}, terminal_policy: "app_first" },
  worktree: {
    nest_by_project: true, refresh_local_base: false,
    default_model: { claude: null, codex: null }, default_effort: { claude: null, codex: null },
    auto_resume_on_restart: false, idle_sleep_minutes: null,
  },
  source_control: {
    group_order: "changes_first", compare_base: "repository_default", auto_rename_branch: true,
    auto_name_session: true, ai_enabled: true, custom_command: "", ledger_model: "haiku",
    recipes: {
      commit_message: { agent: "none", args: "", template: "{basePrompt}" },
      branch_name: { agent: "none", args: "", template: "{basePrompt}" },
    },
  },
  cleanup: { enabled: null, merged: false, unchanged: false, inactive: false, inactive_days: 30, keep_when: "any_local_files", pinned: [], runs: [], confirmed_rules_hash: null, confirmed_session_ids: [] },
  usage: { claude_enabled: false, codex_enabled: false, scope: "this_app", range: "d30", session_search: false },
  accounts: { running_claude: "ask" },
};


/** The key of one login in a list of statuses: a provider and its login folder (`null`: the provider's own default folder). */
/** `Session.switch` of a session that never switched and has no limit (S-SW-1); a new object each time. */
export const noSwitch = (): SwitchState => ({ switched: false, limit: null, near_limit: null, scheduled: null, switch_back: null });

export const statusKey = (provider: Provider, configDir: string | null) => `${provider}|${configDir ?? ""}`;

export function defaultProjectWorkflow(): ProjectWorkflow {
  return {
    icon: null, base_ref: null, worktree_root: null, setup_script: "",
    setup_policy: "run_by_default", wait_for_setup: false, archive_script: "",
    linked_paths: [], trust_workspace: null, team_skip_spawn_confirm: false,
  };
}

/**
 * What `FakeApi` starts from. `scans` is what `projectScanFolder` returns per folder path (any other
 * path rejects). `transcripts` holds the saved rows per session id (none: an empty transcript).
 * `accounts` is the list the fake's account commands work on. Later milestones add more.
 */
export type Seed = {
  fonts: FontInfo[];
  provisionReports?: Record<string, import("../bindings/ProvisionReport").ProvisionReport>;
  wslDistros?: import("../bindings/Distro").Distro[];
  /** Demo app data root for WSL exports/imports; no real filesystem is used. */
  wslDataDir?: string;
  opsJobs?: import("../bindings/OpJob").OpJob[];
  backups?: import("../bindings/Backup").Backup[];
  /** S-OPS-9: the hosts `placementSuggest` ranks; absent = this computer suggested, every other host without a reading. */
  placement?: import("../bindings/HostChoice").HostChoice[];
  /** S-OPS-12: what a scan of each host finds; `diskReport` stays null until `diskScan` ran for that host. */
  diskScans?: Record<string, import("../bindings/DiskReport").DiskReport>;
  /** S-OPS-11: the listening ports `devServers` returns, any host. */
  devServers?: import("../bindings/DevServer").DevServer[];
  dirtyBackupHosts?: string[];
  /** Deterministic launch failures for the team recovery preview. */
  teamRestoreFailures?: Record<string, string>;
  teamRestoreQueued?: Record<string, string>;
  teamPendingTasks?: Record<string, string>;
  restoreOutcomes: Record<string, import("../bindings/RestoreOutcome").RestoreOutcome>;
  scrollStates: Record<string, import("../bindings/ScrollState").ScrollState>;
  lostEntries: import("../bindings/LostEntry").LostEntry[];
  monitorSnapshots: import("../bindings/HostSnapshot").HostSnapshot[];
  monitorHistory: Record<string, import("../bindings/Sample").Sample[]>;
  /** What `monitorSessions` returns: usage of some running sessions (S-VM-4); the others have none. */
  monitorSessions: import("../bindings/SessionUsage").SessionUsage[];
  localHostInfo: import("../bindings/HostInfo").HostInfo;
  /** What `hostPreflight` returns for a remote host that has a work folder (S-VM-9): git and tmux there, Claude there, Codex not. */
  hostPreflight: import("../bindings/Preflight").Preflight;
  /** What `hostPorts` returns for a remote host (S-VM-12): sorted by port, one row per port, no process name. */
  hostPorts: import("../bindings/ListeningPort").ListeningPort[];
  teamQueued?: QueuedWorker[];
  teamRequests?: SpawnRequest[];
  dbConnections: DbConnection[];
  dbCatalog: Map<string, Map<string, Map<string, FakeDbObject[]>>>;
  modelsBySession?: Record<string, AgentModel[]>;
  settings: Settings;
  appInfo: AppInfo;
  projects: Project[];
  scans: Record<string, ScanResult>;
  hosts: Host[];
  watchdogReport: Omit<import("../bindings/WatchdogReport").WatchdogReport, "hostId">;
  watchdogStopSurvivors?: number[];
  rebootCheck: Pick<import("../bindings/RebootCheck").RebootCheck,
    "permission" | "sudoersHint" | "liveTmux" | "dirty" | "rebootRequired" | "updates" | "securityUpdates">;
  rebootPhases?: import("../bindings/Phase").Phase[];
  /** What `sshAliases` returns: the `Host` names of a pretend `~/.ssh/config`. */
  sshAliases: string[];
  sshKeys?: import("../bindings/SshKey").SshKey[];
  sessions: Session[];
  transcripts: Record<string, TranscriptItem[]>;
  /** Read-only shell preview; agent terminals never expose a screen tail. */
  terminalTails?: Record<string, string[]>;
  accounts: Account[];
  /** What `authStatus` returns per login folder (`statusKey`): who is logged in. A folder with no entry has nobody. */
  auth: Record<string, AuthStatus>;
  /**
   * What `gitStatus` returns per session id (the Changes tab). A session with a worktree and no entry here is clean.
   * Seeded: `s-run` has one staged, one modified and one untracked file. The git commands change these entries.
   */
  gitStatusBySession: Record<string, GitStatus>;
  /** What `usageList` returns: the latest reading per account and window. Seeded: claude 82 % and codex 16 % on `seven_day`. */
  usage: UsageSnapshot[];
  /** Configured ledger file contents by project id (the fake has no filesystem). */
  ledgerFiles?: Record<string, string>;
  /**
   * The files of a session's folder, for the Files tab (S-DT-4): path (with `/`) to its text, to a picture (S-DT-9), or to a
   * stand-in the viewer refuses (binary, or over 1 MB) with the size it claims. A session that is not here has an empty folder. Seeded: `s-run`.
   */
  filesBySession: Record<string, Record<string, FakeFile>>;
  /** Paths flagged by Git in the fake's listings; a folder also flags its descendants. */
  ignoredPathsBySession?: Record<string, string[]>;
};

export type FakeDbObject = DbObject & { info?: DbTableInfo; ddl?: string; primaryKeys?: string[]; foreignKeys?: DbCatalogForeignKey[] };

export type FakeDbRows = {
  columns: DbColumnMeta[];
  count: number;
  row: (index: number) => (string | null)[];
};

export function fakeBigSource(): FakeDbRows {
  const types = ["int4", "text", "numeric", "timestamptz", "bool", "jsonb", "text", "int4", "numeric", "text"];
  const columns = types.map((type_name, index) => ({ name: "col_" + (index + 1), type_name }));
  return {
    columns,
    count: 100_000,
    row: row => columns.map(({ type_name }, col) => {
      if ((row * columns.length + col + 1) % 7 === 0) return null;
      const value = row + 1;
      switch (type_name) {
        case "int4": return String(value);
        case "numeric": return (value + 0.25).toFixed(2);
        case "timestamptz": return new Date(Date.UTC(2026, 0, 1) + row * 1000).toISOString();
        case "bool": return String(row % 2 === 0);
        case "jsonb": return JSON.stringify({ id: value });
        default: return "Row " + value;
      }
    }),
  };
}

function dbColumn(name: string, data_type: string, options: Partial<DbColumn> = {}): DbColumn {
  return { name, data_type, nullable: false, default: null, comment: null, ...options };
}

export function fakeDbTable(
  name: string, columns: DbColumn[], row_estimate: number | null, total_bytes: number,
  constraints: DbConstraint[] = [], indexes: DbTableInfo["indexes"] = [], triggers: DbTableInfo["triggers"] = [],
): FakeDbObject {
  return {
    name, kind: "table", signature: null, row_estimate,
    info: { kind: "table", columns, indexes, constraints, triggers, row_estimate, total_bytes, comment: null },
  };
}

function demoDbCatalog(): Map<string, Map<string, FakeDbObject[]>> {
  const id = dbColumn("id", "bigint", { default: "GENERATED ALWAYS AS IDENTITY" });
  const orderData = [dbColumn("id", "bigint"), dbColumn("tong_tien", "numeric(14,2)")];
  const viewInfo = {
    columns: orderData, indexes: [], constraints: [], triggers: [], row_estimate: null, total_bytes: null, comment: null,
  };
  const primaryKey = (table: string): DbConstraint => ({ name: `${table}_pkey`, kind: "primary_key", definition: "PRIMARY KEY (id)" });
  const orders = fakeDbTable(
    "don_hang",
    [id, dbColumn("ma", "character varying(24)"), dbColumn("khach_hang_id", "bigint"),
      dbColumn("tong_tien", "numeric(14,2)", { default: "0" }), dbColumn("cap_nhat_luc", "timestamp with time zone", { default: "now()" })],
    128405, 18_874_368,
    [primaryKey("don_hang"),
      { name: "don_hang_khach_fk", kind: "foreign_key", definition: "FOREIGN KEY (khach_hang_id) REFERENCES public.khach_hang(id)" },
      { name: "don_hang_ma_key", kind: "unique", definition: "UNIQUE (ma)" },
      { name: "don_hang_tong_check", kind: "check", definition: "CHECK (tong_tien >= 0)" }],
    [{ name: "don_hang_pkey", definition: "CREATE UNIQUE INDEX don_hang_pkey ON public.don_hang USING btree (id)", primary: true, unique: true },
      { name: "don_hang_ma_key", definition: "CREATE UNIQUE INDEX don_hang_ma_key ON public.don_hang USING btree (ma)", primary: false, unique: true },
      { name: "don_hang_khach_idx", definition: "CREATE INDEX don_hang_khach_idx ON public.don_hang USING btree (khach_hang_id)", primary: false, unique: false }],
    [{ name: "don_hang_bo_qua_cap_nhat_trung", definition: "CREATE TRIGGER don_hang_bo_qua_cap_nhat_trung BEFORE UPDATE ON public.don_hang FOR EACH ROW EXECUTE FUNCTION suppress_redundant_updates_trigger()", enabled: true }],
  );
  const objects: FakeDbObject[] = [
    orders,
    fakeDbTable("khach_hang", [id, dbColumn("ten", "text"), dbColumn("email", "text", { nullable: true })], 8620, 1_048_576, [primaryKey("khach_hang")]),
    fakeDbTable("san_pham", [id, dbColumn("ten", "text"), dbColumn("gia", "numeric(14,2)")], null, 8192, [primaryKey("san_pham")]),
    fakeDbTable("chi_tiet_don_hang", [id, dbColumn("don_hang_id", "bigint"), dbColumn("san_pham_id", "bigint"), dbColumn("so_luong", "integer")], 384000, 32_505_856, [primaryKey("chi_tiet_don_hang"),
      { name: "chi_tiet_don_hang_don_fk", kind: "foreign_key", definition: "FOREIGN KEY (don_hang_id) REFERENCES public.don_hang(id)" },
      { name: "chi_tiet_don_hang_san_pham_fk", kind: "foreign_key", definition: "FOREIGN KEY (san_pham_id) REFERENCES public.san_pham(id)" }]),
    { name: "v_don_hang", kind: "view", signature: null, row_estimate: null,
      info: { ...viewInfo, kind: "view" },
      ddl: `CREATE VIEW public.v_don_hang AS SELECT id, tong_tien FROM public.don_hang;` },
    { name: "mv_doanh_thu", kind: "materialized_view", signature: null, row_estimate: 128405,
      info: { ...viewInfo, kind: "materialized_view", row_estimate: 128405, total_bytes: 7_340_032 },
      ddl: `CREATE MATERIALIZED VIEW public.mv_doanh_thu AS SELECT id, tong_tien FROM public.don_hang;` },
    { name: "so_don_hang", kind: "sequence", signature: null, row_estimate: null,
      ddl: `CREATE SEQUENCE public.so_don_hang AS bigint START WITH 1;` },
    { name: "tong_don_hang", kind: "function", signature: "ma_khach bigint", row_estimate: null,
      ddl: `CREATE FUNCTION public.tong_don_hang(ma_khach bigint) RETURNS numeric LANGUAGE sql AS $$ SELECT coalesce(sum(tong_tien), 0) FROM public.don_hang WHERE khach_hang_id = ma_khach $$;` },
    { name: "tong_don_hang", kind: "function", signature: "ma_don text", row_estimate: null,
      ddl: `CREATE FUNCTION public.tong_don_hang(ma_don text) RETURNS numeric LANGUAGE sql AS $$ SELECT tong_tien FROM public.don_hang WHERE ma = ma_don $$;` },
    { name: "lam_moi_doanh_thu", kind: "procedure", signature: "", row_estimate: null,
      ddl: `CREATE PROCEDURE public.lam_moi_doanh_thu() LANGUAGE sql AS $$ REFRESH MATERIALIZED VIEW public.mv_doanh_thu $$;` },
  ];
  for (const object of objects) if (object.kind === "table") object.primaryKeys = ["id"];
  orders.foreignKeys = [{ columns: ["khach_hang_id"], ref_schema: "public", ref_table: "khach_hang", ref_columns: ["id"] }];
  objects.find(object => object.name === "chi_tiet_don_hang")!.foreignKeys = [
    { columns: ["don_hang_id"], ref_schema: "public", ref_table: "don_hang", ref_columns: ["id"] },
    { columns: ["san_pham_id"], ref_schema: "public", ref_table: "san_pham", ref_columns: ["id"] },
  ];
  return new Map([
    ["banhang", new Map([["public", objects], ["kho", []], ["pg_catalog", []], ["information_schema", []]])],
    ["postgres", new Map([["public", []], ["pg_catalog", []], ["information_schema", []]])],
  ]);
}

function demoDbSeed(): Pick<Seed, "dbConnections" | "dbCatalog"> {
  const base = {
    port: 5432, database: "banhang", agent_access: false,
    created_at: "2026-11-18T01:00:00.000Z", last_used_at: null,
  };
  const dbConnections: DbConnection[] = [
    { ...base, id: "db-production", name: "Kho bán hàng (production)", host: "banhang.example.com",
      username: "bao_cao", sslmode: "require", color: PROJECT_COLORS[0], has_password: true, write_enabled: false, environment: "prod" },
    { ...base, id: "db-local", name: "Thử nghiệm cục bộ", host: "localhost",
      username: "postgres", sslmode: "prefer", color: PROJECT_COLORS[2], has_password: false, write_enabled: true, environment: "dev" },
  ];
  return { dbConnections, dbCatalog: new Map(dbConnections.map(connection => [connection.id, demoDbCatalog()])) };
}

/** A file of the fake's folders: its text, or a stand-in the viewer refuses. */
export type FakeFile =
  | string
  | { refuse: "binary" | "too_large"; size: number }
  /** A picture the viewer draws (S-DT-9): its content type and its bytes in base64, as the core's `files::read_file` sends them. */
  | { image: string; base64: string };

/** A 64 x 40 PNG with transparent corners, so the viewer's checkerboard shows (181 bytes). */
const LOGO_PNG =
  "iVBORw0KGgoAAAANSUhEUgAAAEAAAAAoCAYAAABOzvzpAAAAfElEQVR42u3QoREDIRRAwSsnDWEoB42mCAxtoCmCNoiKuLg/2H0zr4F9Hkm/Pnmf6CnPq0vuV49cwwMAAAAAAAAAAAAA8A/Q9ome2ry6tH71aDU8AAAAAAAAAAAAAAAAAAB4Aax9oqc1ry6rXz1WDQ8AAAAAAAAAACDp+QJR1eLrXIZ0wQAAAABJRU5ErkJggg==";
const svgImage = (svg: string): FakeFile => ({ image: "image/svg+xml", base64: btoa(svg) });

const DEFAULT_LEDGER_TEMPLATE = `## {ticket} — {title}

- **Retest** {date}. Commit \`{commit}\`.
- **Symptom**: {symptom}
- **Root cause**: {root_cause}
- **Fix**: {fix}
- **Tests**: {tests}
- **Tried, rejected**:
{rejected}
- **Open risks / not proven**: {risks}
`;

/** A seed project: ids are fixed (`a`, `b`, `c`; repos `a-api`, `a-mobile`, `b-main`, `c-main`) because later tests use them. */
function project(id: string, name: string, kind: ProjectKind, colour: number, repos: [id: string, name: string][]): Project {
  const root = `C:\\code\\${name.toLowerCase().replace(" ", "-")}`;
  return {
    id,
    name,
    root_path: root,
    kind,
    color: PROJECT_COLORS[colour]!,
    hidden: false,
    sort: colour,
    repos: repos.map(([repoId, repoName]) => ({
      id: repoId,
      project_id: id,
      name: repoName,
      path: kind === "group" ? `${root}\\${repoName}` : root,
      default_branch: "main",
    })),
    config: { branch_prefix: "git_username", ticket_pattern: null, ledger: null, workflow: defaultProjectWorkflow() },
  };
}

const at = (hour: number, minute = 0) => `2026-11-16T${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}:00Z`;

/**
 * A seed session on the local host with a worktree at `<repo parent>\.worktrees\<repo name>\<slug>` and the
 * branch `demo/<slug>`, as the core lays them out. `rest` overrides anything.
 */
function session(projects: Project[], id: string, projectId: string, repoId: string, slug: string, title: string, rest: Partial<Session>): Session {
  const repo = projects.find(p => p.id === projectId)!.repos.find(r => r.id === repoId)!;
  if (!repo.path) throw new Error(`Missing local path in seed for repo ${repoId}`);
  const path = `${repo.path.replace(/\\[^\\]*$/, "")}\\.worktrees\\${repo.name}\\${slug}`;
  return {
    id,
    project_id: projectId,
    worktree: { id: `wt-${id}`, repo_id: repoId, path, branch: `demo/${slug}`, base_ref: "main" },
    cwd: path,
    host_id: "local",
    limits: { ram_mb: null, cpu_pct: null },
    team_limits: { ram_mb: null, cpu_pct: null },
    account_id: null,
    model: null,
    effort: null,
    context_usage: null,
    cost_usd: null,
    switch: noSwitch(),
    parent_id: null,
    title,
    creature: slug,
    auto_named: false,
    agent: "claude",
    mode: "chat",
    state: "waiting_input",
    work_status: "in_progress",
    note: "",
    pinned: false,
    ticket: null,
    unread: false,
    last_seen_seq: null,
    created_at: at(8),
    updated_at: at(8),
    permission_mode: "ask",
    ...rest,
  };
}

function item(seq: number, minute: number, event: AgentEvent): TranscriptItem {
  return { seq, at: at(10, minute), event };
}

/**
 * Sessions in every state across projects a, b and c. These ids are fixed because later tests use them:
 * `s-a1` (pinned, parent of `s-a2` and `s-a3`), `s-a3` (done), `s-run`, `s-wait` (unread, with a note),
 * `s-perm` (pending request `req-1`) and `s-sleep` (a terminal session). `s-a2` is the failed one;
 * `s-start` and `s-exit` cover the two states left. `s-stalled` is a working chat whose agent has said nothing since
 * 10:32 (S-RS-7).
 */
function seedSessions(projects: Project[]): Session[] {
  const s = (id: string, projectId: string, repoId: string, slug: string, title: string, rest: Partial<Session>) =>
    session(projects, id, projectId, repoId, slug, title, rest);
  return [
    s("s-a1", "a", "a-api", "sua-loi-don-hang", "Sửa lỗi đơn hàng", { creature: "triton", pinned: true, created_at: at(8), updated_at: at(10, 30) }),
    s("s-a2", "a", "a-api", "bao-cao-doanh-thu", "Báo cáo doanh thu", { creature: "manta", parent_id: "s-a1", state: "error", created_at: at(8, 20), updated_at: at(10, 5) }),
    s("s-a3", "a", "a-api", "tai-lieu-api", "Tài liệu API", { creature: "otter", parent_id: "s-a1", state: "done", work_status: "done", created_at: at(8, 40), updated_at: at(9, 10) }),
    s("s-run", "a", "a-mobile", "toi-uu-truy-van", "Tối ưu truy vấn", { creature: "narwhal", state: "working", created_at: at(9), updated_at: at(10, 45) }),
    s("s-wait", "b", "b-main", "uat-95", "UAT-95 làm tròn tiền", {
      creature: "dolphin",
      unread: true,
      last_seen_seq: 16,
      note: "check totals",
      ticket: "UAT-95",
      work_status: "in_review",
      created_at: at(7, 30),
      updated_at: at(10, 20),
    }),
    s("s-perm", "b", "b-main", "day-nhanh-len-remote", "Đẩy nhánh lên remote", { creature: "beluga", state: "needs_permission", created_at: at(9, 30), updated_at: at(10, 40) }),
    s("s-sleep", "c", "c-main", "do-loi-bang-terminal", "Dò lỗi bằng terminal", { creature: "axolotl", state: "sleeping", mode: "terminal", agent: "codex", created_at: at(6), updated_at: at(7) }),
    s("s-start", "c", "c-main", "oarfish", "oarfish", { creature: "oarfish", auto_named: true, state: "starting", work_status: "todo", created_at: at(10, 50), updated_at: at(10, 50) }),
    s("s-exit", "c", "c-main", "terminal-trong", "Terminal trống", { creature: "stingray", state: "exited", mode: "terminal", agent: "blank", created_at: at(5), updated_at: at(5, 30) }),
    s("s-ticket", "c", "c-main", "ticket-12", "TICKET-12 Duplicate gift line", { ticket: "TICKET-12", state: "done", work_status: "done" }),
    s("s-stalled", "c", "c-main", "chuyen-du-lieu-cu", "Chuyển dữ liệu cũ", { creature: "nautilus", state: "working", stalled_since: at(10, 32), created_at: at(10, 25), updated_at: at(10, 32) }),
  ];
}

/** `settings` equals the Rust `Settings::default()`. */
export function defaultSeed(): Seed {
  const now = Date.now();
  const history = Array.from({ length: 720 }, (_, i) => ({
    at_ms: now - (719 - i) * 5000, cpu_pct: 18 + 7 * Math.sin(i / 20),
    ram_used_mb: 12_288, ram_total_mb: 32_768, swap_used_mb: 512, swap_total_mb: 8192,
  }));
  const projects = [
    project("a", "Project A", "group", 0, [["a-api", "api"], ["a-mobile", "mobile"]]),
    project("b", "Project B", "repo", 1, [["b-main", "project-b"]]),
    // M20-T18: a and b keep legacy colours, so the screens show the old-to-new mapping; c has none, like a new project.
    { ...project("c", "Project C", "repo", 2, [["c-main", "project-c"]]), color: "" },
  ];
  // Project C doubles as the ledger demo (M8): a ticket pattern, a ledger file and session s-ticket.
  projects[2]!.config = {
    branch_prefix: "git_username", ticket_pattern: "TICKET-\\d+",
    ledger: { path: "docs/LEDGER.md", template: DEFAULT_LEDGER_TEMPLATE }, workflow: defaultProjectWorkflow(),
  };
  return {
    ...demoDbSeed(),
    fonts: [
      ...["Arial", "Calibri", "Segoe UI", "Tahoma", "Verdana"].map(family => ({ family, monospace: false, vietnamese: true })),
      { family: "Impact", monospace: false, vietnamese: false },
      ...["Cascadia Code", "Cascadia Mono", "Consolas", "Courier New"].map(family => ({ family, monospace: true, vietnamese: true })),
      { family: "Lucida Console", monospace: true, vietnamese: false },
    ],
    opsJobs: [],
    provisionReports: {
      "wsl:Ubuntu": {
        hostId: "wsl:Ubuntu", ready: false,
        items: [
          { key: "git", state: "ready", detail: null, fixable: false, copyCommand: null },
          { key: "tmux", state: "missing", detail: null, fixable: true, copyCommand: null },
          { key: "work_root", state: "ready", detail: null, fixable: false, copyCommand: null },
          { key: "git_identity", state: "missing", detail: null, fixable: false, copyCommand: 'git config --global user.name "<tên của bạn>"\ngit config --global user.email "<email>"' },
          { key: "claude", state: "missing", detail: null, fixable: false, copyCommand: "curl -fsSL https://claude.ai/install.sh | bash" },
          { key: "codex", state: "missing", detail: null, fixable: false, copyCommand: "npm install -g @openai/codex" },
          { key: "claude_signed_in", state: "unknown", detail: null, fixable: false, copyCommand: "claude auth login" },
          { key: "codex_signed_in", state: "unknown", detail: null, fixable: false, copyCommand: "codex login" },
          { key: "disk", state: "unknown", detail: null, fixable: false, copyCommand: null },
          { key: "apt", state: "ready", detail: null, fixable: false, copyCommand: null },
          { key: "sudo", state: "ready", detail: "password", fixable: false, copyCommand: null },
        ],
      },
    },
    wslDistros: [
      { name: "Ubuntu", state: "running", version: 2, isDefault: true, hostId: "wsl:Ubuntu", sessions: 2, working: 0 },
      { name: "Debian", state: "stopped", version: 2, isDefault: false, hostId: null, sessions: 0, working: 0 },
    ],
    devServers: [
      { hostId: "local", port: 5173, address: "127.0.0.1", pid: 4120, program: null, sessionId: "s-run" },
      { hostId: "local", port: 5432, address: "0.0.0.0", pid: 3880, program: null, sessionId: null },
      { hostId: "wsl:Ubuntu", port: 3000, address: "0.0.0.0", pid: null, program: "node", sessionId: null },
    ],
    diskScans: {
      "wsl:Ubuntu": {
        hostId: "wsl:Ubuntu", ok: true, complete: true, scannedAt: "",
        top: [
          { path: "/home/demo/work/ticket-12", kb: 6291456, category: null, sessionId: "s-ticket" },
          { path: "/home/demo/work/ticket-12/target", kb: 5033164, category: null, sessionId: "s-ticket" },
          { path: "/home/demo/work/uat-95", kb: 3355443, category: null, sessionId: "s-wait" },
          { path: "/home/demo/.cache", kb: 2202009, category: null, sessionId: null },
          { path: "/home/demo/work/uat-95/node_modules", kb: 1468006, category: null, sessionId: "s-wait" },
          { path: "/home/demo/.npm", kb: 943718, category: null, sessionId: null },
        ],
        cleanable: [
          { path: "/home/demo/.cache", kb: 2202009, category: "user_cache", sessionId: null },
          { path: "/home/demo/.npm/_cacache", kb: 891289, category: "npm_cache", sessionId: null },
          { path: "/home/demo/work/ticket-12/target", kb: 5033164, category: "build_output", sessionId: "s-ticket" },
          { path: "/tmp/demo-build-2611", kb: 122880, category: "old_tmp", sessionId: null },
        ],
        cleanableKb: 2202009 + 891289 + 5033164 + 122880,
      },
    },
    backups: [
      { id: "demo-work-complete", hostId: "wsl:Ubuntu", hostName: "Ubuntu", kind: "work", reason: "manual", path: "C:/demo/backups/ubuntu/20261124-090000", bytes: 5308416, complete: true, createdAt: new Date(now - 3 * 3600000).toISOString(), worktrees: [
        { path: "/home/demo/work/api", sessionId: null, patchBytes: 4096, untrackedFiles: 3, skippedFiles: ["recordings/demo-video.mp4"], bundleCommits: 2, statusSkipped: null },
        { path: "/home/demo/work/web", sessionId: null, patchBytes: 12288, untrackedFiles: 2, skippedFiles: [], bundleCommits: 1, statusSkipped: null },
      ] },
      { id: "demo-work-missing", hostId: "wsl:Ubuntu", hostName: "Ubuntu", kind: "work", reason: "before_stop", path: "C:/demo/backups/ubuntu/20261123-150000", bytes: 0, complete: true, createdAt: new Date(now - 11 * 3600000).toISOString(), worktrees: [
        { path: "/home/demo/work/legacy", sessionId: null, patchBytes: 0, untrackedFiles: 0, skippedFiles: [], bundleCommits: 0, statusSkipped: "git_config_unsafe" },
      ] },
      { id: "demo-distro-debian", hostId: null, hostName: "Debian", kind: "distro", reason: "manual", path: "C:/demo/backups/wsl/Debian.tar", bytes: 1288490189, complete: true, createdAt: new Date(now - 2 * 86400000).toISOString(), worktrees: [] },
    ],
    dirtyBackupHosts: ["wsl:Ubuntu"],
    scrollStates: {},
    restoreOutcomes: {},
    // A lost entry always belongs to a session that exists (Rust reads it from the row).
    lostEntries: [
      { sessionId: "s-sleep", hostId: "ssh:build-box", teamLeadId: "demo-team-lead", reason: "host_rebooted", foundAt: new Date(now).toISOString(), conversation: null },
    ],
    monitorSnapshots: [
      {
        host_id: "local", state: "running", sample: history[719]!,
        health: null,
        per_core: Array.from({ length: 12 }, (_, i) => 12 + i),
        disks: [{ mount: "C:", free_gb: 180, total_gb: 512 }, { mount: "D:", free_gb: 650, total_gb: 1024 }],
        net_rx_bps: 125_000, net_tx_bps: 24_000, uptime_s: 86_400, alerts: [],
      },
      {
        host_id: "wsl:Ubuntu", state: "running", sample: history[719]!, per_core: [12, 18, 8, 21], disks: [{ mount: "/", free_gb: 50, total_gb: 100 }],
        health: null,
        net_rx_bps: null, net_tx_bps: null, uptime_s: null, alerts: [],
      },
      {
        host_id: "ssh:build-box", state: "running", sample: null, per_core: [], disks: [],
        net_rx_bps: null, net_tx_bps: null, uptime_s: 86_400, alerts: [],
        health: {
          readAtMs: now, bootId: "11111111-1111-4111-8111-111111111111", os: "Ubuntu 24.04.1 LTS",
          rebootRequired: true, rebootPackages: ["linux-image-demo"], updates: 12, securityUpdates: 5,
          failedUnits: ["demo.service"], disks: [{ mount: "/", free_gb: 50, total_gb: 100 }],
        },
      },
    ],
    monitorHistory: { local: history },
    monitorSessions: [
      { session_id: "s-a1", cpu_pct: 1.2, ram_mb: 305, processes: 4 },
      { session_id: "s-run", cpu_pct: 8.5, ram_mb: 612, processes: 7 },
      { session_id: "s-wait", cpu_pct: 0.3, ram_mb: 248, processes: 3 },
      { session_id: "s-perm", cpu_pct: 0.4, ram_mb: 231, processes: 3 },
    ],
    localHostInfo: {
      os: "Windows 11 Pro (build 26200)", kernel: null, cpu_model: "12-core desktop CPU", cores: 12,
      ram_total_mb: 32_768, ip: "192.0.2.10", virt: "bare_metal", wsl_version: "2.7.8.0",
      wslconfig: null, docker: null,
    },
    hostPreflight: {
      ok: true, reachable: true, git: "git version 2.34.1", claude: "2.1.326 (Claude Code)", codex: null,
      signed_in: { claude: true, codex: null }, tmux: "tmux 3.2a", free_disk_gb: 25.2, reason: null,
    },
    hostPorts: [
      { port: 3000, address: "127.0.0.1", process: null },
      { port: 5173, address: "0.0.0.0", process: null },
      { port: 8080, address: "::", process: null },
    ],
    settings: {
      default_branch_prefix: "git_username",
      language: "vi",
      theme: "system",
      ui_scale: 100,
      keep_awake: "auto",
      permission_timeout_secs: 600,
      default_agent: "claude",
      default_mode: "chat",
      notify_permission: true,
      notify_turn_done: true,
      claude_path: null,
      codex_path: null,
      worktree_root: null,
      sidebar: { group_by: "project", sort_by: "activity", layout: "detailed", show_done: false, collapsed: false, hosts_collapsed: false },
      // the demo is an install that has been used: the welcome flow does not open over it (a test turns it off)
      onboarding_done: true,
      orca_import_enabled: true,
      claude_defaults: { permission_mode: "ask" },
      codex_defaults: { permission_mode: "ask" },
      // settings blocks (S-SE-2): each package fills its own; empty until then
      ...structuredClone(SETTINGS_BLOCK_DEFAULTS),
    },
    appInfo: {
      version: "0.1.0",
      data_dir: "C:\\Users\\demo\\AppData\\Roaming\\com.agentconsole.app",
      git_version: "git version 2.54.0.windows.1",
      claude_version: "2.1.0 (Claude Code)",
      codex_version: "codex-cli 0.5.0",
      default_ledger_template: DEFAULT_LEDGER_TEMPLATE,
    },
    projects,
    scans: {},
    ledgerFiles: {
      c: "# Ledger\n\n## TICKET-12 — Duplicate gift line\n\n- **Retest** 2026-11-16. Commit `abc123`.\n- **Tried, rejected**:\n  - merge by product code — same bug\n  - round in the view — export still differs\n",
    },
    hosts: [
      { id: "local", kind: "local", name: "DESKTOP-DEMO", distro: null, enabled: true, target: null, work_root: null },
      { id: "wsl:Ubuntu", kind: "wsl", name: "Ubuntu", distro: "Ubuntu", enabled: true, target: null, work_root: "/home/demo/work" },
    ],
    watchdogReport: { ok: true, procs: [], owner: [], findings: [], skipped: 0 },
    rebootCheck: {
      permission: "sudo", sudoersHint: "demo ALL=(root) NOPASSWD: /usr/sbin/reboot",
      liveTmux: 0, dirty: [], rebootRequired: true, updates: 12, securityUpdates: 5,
    },
    rebootPhases: ["following", "back"],
    sshAliases: ["build-box", "staging"],
    sessions: seedSessions(projects).map(session => ["s-wait", "s-ticket"].includes(session.id) ? { ...session, host_id: "wsl:Ubuntu" } : session),
    // System default is virtual; only explicitly added isolated logins are stored.
    accounts: [],
    // both default logins are signed in, as on the machine of someone who has used the CLIs
    auth: {
      "claude|": { state: "logged_in", method: "account", email: "ada@example.com", plan: "max" },
      "codex|": { state: "logged_in", method: "account", email: "ada@example.com", plan: "pro" },
    },
    // Every chat session has something to read; `s-start` has not started and the two terminal sessions keep their
    // exits in the transcript, so they begin empty. `s-run` has exactly one fenced code block and no inline code (a
    // test finds it by role); `s-wait` has a table, inline code, a failed tool, a diff and a notice.
    terminalTails: { "s-exit": ["PS C:\\code\\project-c> git status", "On branch main", "nothing to commit, working tree clean"] },
    transcripts: {
      "s-a1": [
        item(1, 0, { type: "session_started", agent_ref: "ref-a1", model: "claude-opus" }),
        item(2, 1, { type: "user_message", text: "Đơn hàng bị tạo hai lần khi bấm Lưu liên tiếp. Sửa giúp mình.", attachments: [], steered: false }),
        item(3, 2, {
          type: "assistant_text",
          id: "a1m1:0",
          text: "Mình tìm ra nguyên nhân: nút Lưu vẫn bấm được khi yêu cầu đang gửi.\n\n1. Thêm cờ đang gửi vào form\n2. Vô hiệu hoá nút Lưu khi cờ bật\n3. Viết test cho trường hợp bấm hai lần",
        }),
        item(4, 3, { type: "tool_started", id: "a1t1", name: "Edit", input: { file_path: "lib\\orders\\order_form.dart" } }),
        item(5, 3, { type: "tool_finished", id: "a1t1", ok: true, output_preview: "The file lib\\orders\\order_form.dart has been updated." }),
        item(6, 4, { type: "assistant_text", id: "a1m2:0", text: "Đã sửa xong, test mới xanh. Bạn muốn mình mở PR luôn không?" }),
        item(7, 4, { type: "turn_completed", duration_ms: 41000, input_tokens: 8200, output_tokens: 640, cost_usd: 0.031 }),
      ],
      "s-a2": [
        item(1, 0, { type: "session_started", agent_ref: "ref-a2", model: "claude-opus" }),
        item(2, 1, { type: "user_message", text: "Làm báo cáo doanh thu theo tháng cho năm nay.", attachments: [], steered: false }),
        item(3, 2, { type: "assistant_text", id: "a2m1:0", text: "Mình bắt đầu bằng truy vấn tổng hợp theo tháng." }),
        item(4, 3, { type: "tool_started", id: "a2t1", name: "Bash", input: { command: "psql -f reports/revenue_by_month.sql" } }),
        item(5, 3, { type: "tool_finished", id: "a2t1", ok: false, output_preview: "psql: error: connection to server failed: Connection refused" }),
        item(6, 4, { type: "error", message: "API Error: Connection error." }),
        item(7, 4, { type: "exited", code: 3 }),
      ],
      "s-a3": [
        item(1, 0, { type: "session_started", agent_ref: "ref-a3", model: "claude-opus" }),
        item(2, 1, { type: "user_message", text: "Viết tài liệu cho API đơn hàng.", attachments: ["C:\\code\\project-a\\docs\\orders-draft.md"], steered: false }),
        item(3, 2, { type: "tool_started", id: "a3t1", name: "Write", input: { file_path: "docs\\orders.md" } }),
        item(4, 2, { type: "tool_finished", id: "a3t1", ok: true, output_preview: "File created successfully at: docs\\orders.md" }),
        item(5, 3, { type: "assistant_text", id: "a3m1:0", text: "Đã tạo `docs/orders.md` với ba phần: tạo đơn, tra cứu đơn và huỷ đơn." }),
        item(6, 3, { type: "turn_completed", duration_ms: 22000, input_tokens: 5100, output_tokens: 410, cost_usd: 0.018 }),
      ],
      "s-run": [
        item(1, 0, { type: "session_started", agent_ref: "ref-run", model: "claude-sonnet" }),
        item(2, 1, { type: "user_message", text: "Danh sách đơn hàng tải rất chậm. Tối ưu truy vấn giúp mình.", attachments: [], steered: false }),
        item(3, 2, { type: "thinking", id: "runm1:0", summary: null }),
        item(4, 2, { type: "assistant_text", id: "runm1:1", text: "Mình sẽ đo thời gian chạy và xem kế hoạch truy vấn trước khi sửa." }),
        item(5, 3, { type: "tool_started", id: "runt1", name: "Bash", input: { command: "dotnet test --filter Orders" } }),
        item(6, 4, { type: "tool_finished", id: "runt1", ok: true, output_preview: "Passed: 12, Failed: 0 (4.2 s)" }),
        item(7, 4, { type: "tool_started", id: "runt2", name: "Read", input: { file_path: "src\\Orders\\OrderQuery.cs" } }),
        item(8, 4, { type: "tool_finished", id: "runt2", ok: true, output_preview: "public IQueryable<Order> Recent() => db.Orders" }),
        item(9, 5, {
          type: "assistant_text",
          id: "runm2:0",
          text: "Truy vấn quét cả bảng vì thiếu chỉ mục theo ngày giao. Mình đề xuất:\n\n```sql\nCREATE INDEX ix_orders_delivery_date\n  ON orders (delivery_date DESC);\n```\n\nĐang chạy lại bài đo để so sánh.",
        }),
        item(10, 6, { type: "tool_started", id: "runt3", name: "Bash", input: { command: "dotnet test --filter Orders" } }),
      ],
      "s-stalled": [
        item(1, 25, { type: "session_started", agent_ref: "ref-stalled", model: "claude-sonnet" }),
        item(2, 30, { type: "user_message", text: "Chuyển dữ liệu khách hàng cũ sang bảng mới.", attachments: [], steered: false }),
        item(3, 31, { type: "assistant_text", id: "stallm1:0", text: "Mình chạy script chuyển dữ liệu rồi đếm lại số dòng ở hai bảng." }),
        item(4, 32, { type: "tool_started", id: "stallt1", name: "Bash", input: { command: "python scripts/migrate_customers.py" } }),
      ],
      "s-wait": [
        item(1, 0, { type: "session_started", agent_ref: "ref-wait", model: "claude-opus" }),
        item(2, 1, { type: "notice", text: "notice.branchRenamed|demo/dolphin → demo/uat-95-lam-tron-tien" }),
        item(3, 1, { type: "user_message", text: "UAT-95: tổng tiền trên app là 197.458,56 đ nhưng API trả 197.458 đ. Xem giúp mình.", attachments: ["C:\\code\\project-b\\request.md"], steered: false }),
        item(4, 2, { type: "thinking", id: "waitm1:0", summary: null }),
        item(5, 2, {
          type: "assistant_text",
          id: "waitm1:1",
          text: "Mình đã đọc yêu cầu. Cùng một giỏ hàng, hai bên ra khác nhau:\n\n| Chế độ | Tổng hiển thị |\n|---|---|\n| API (chuẩn) | 197.458 đ |\n| App | 197.458,56 đ |\n\nOnline là chuẩn, nên mình sửa phía App. Mình viết test đỏ trước.",
        }),
        item(6, 3, { type: "tool_started", id: "waitt1", name: "Read", input: { file_path: "lib\\order_total.dart" } }),
        item(7, 3, { type: "tool_finished", id: "waitt1", ok: true, output_preview: "double total(List<Line> lines) => ..." }),
        item(8, 4, { type: "tool_started", id: "waitt2", name: "Bash", input: { command: "flutter test test/order_total_test.dart" } }),
        item(9, 4, { type: "tool_finished", id: "waitt2", ok: false, output_preview: "Expected: 197458\n  Actual: 197458.56" }),
        item(10, 5, { type: "tool_started", id: "waitt3", name: "Edit", input: { file_path: "lib\\order_total.dart" } }),
        item(11, 5, {
          type: "file_changed",
          id: "waitt3",
          path: "lib\\order_total.dart",
          kind: "update",
          diff: "@@ -12,3 +12,3 @@ int total(List<Line> lines) {\n-  return lines.fold(0.0, (s, l) => s + l.amount);\n+  return lines.fold<int>(0, (s, l) => s + l.amount.round());\n   // taxes are added after rounding",
        }),
        item(12, 5, { type: "tool_finished", id: "waitt3", ok: true, output_preview: "The file lib\\order_total.dart has been updated." }),
        item(13, 6, { type: "tool_started", id: "waitt4", name: "Bash", input: { command: "flutter test" } }),
        item(14, 6, { type: "tool_finished", id: "waitt4", ok: true, output_preview: "All tests passed!" }),
        item(15, 7, {
          type: "assistant_text",
          id: "waitm2:0",
          text: "Đã sửa xong. Tổng tiền giờ làm tròn giống API:\n\n- Test đỏ: `Expected: 197458, Actual: 197458.56`\n- Sửa: làm tròn từng dòng về đồng trước khi cộng\n- Test xanh: 14 test\n\n```dart\nfinal total = lines.fold<int>(0, (s, l) => s + l.amount.round());\n```",
        }),
        item(16, 7, { type: "turn_completed", duration_ms: 63000, input_tokens: 12400, output_tokens: 870, cost_usd: 0.052 }),
        item(17, 8, { type: "user_message", text: "Cảm ơn. Kiểm tra giúp mình trường hợp có khuyến mại nữa.", attachments: [], steered: false }),
        item(18, 9, { type: "assistant_text", id: "waitm3:0", text: "Mình sẽ thử với khuyến mại KM-1108 và hai sản phẩm lẻ, rồi báo lại." }),
        item(19, 9, { type: "turn_completed", duration_ms: 9000, input_tokens: 3000, output_tokens: 120, cost_usd: 0.009 }),
      ],
      "s-perm": [
        item(1, 0, { type: "session_started", agent_ref: "ref-perm", model: "claude-opus" }),
        item(2, 1, { type: "user_message", text: "Đẩy nhánh này lên remote giúp mình", attachments: [], steered: false }),
        item(3, 2, { type: "assistant_text", id: "m1", text: "Mình sẽ chạy git push." }),
        item(4, 3, {
          type: "permission_requested",
          request_id: "req-1",
          tool: "Bash",
          input: { command: "git push" },
          reason: null,
          // always ten minutes ahead of when the seed was built, so a countdown has something to count
          deadline: new Date(Date.now() + 10 * 60 * 1000).toISOString(),
        }),
      ],
    },
    gitStatusBySession: {
      "s-run": {
        branch: "demo/toi-uu-truy-van",
        upstream: "origin/demo/toi-uu-truy-van",
        ahead: 2,
        behind: 0,
        files: [
          { path: "src/queries/orders.sql", index: "M", worktree: ".", renamed_from: null },
          { path: "src/queries/report.sql", index: ".", worktree: "M", renamed_from: null },
          { path: "docs/ghi chú truy vấn.md", index: "?", worktree: "?", renamed_from: null },
        ],
      },
    },
    filesBySession: {
      "s-run": {
        "README.md": "# Tối ưu truy vấn\n\nDanh sách đơn hàng tải chậm vì quét cả bảng.\n\n- thêm chỉ mục theo ngày giao\n- đo lại bằng `EXPLAIN`\n\n```sql\nCREATE INDEX ix_orders_delivery_date ON orders (delivery_date DESC);\n```\n",
        ".gitignore": "target/\n*.log\nnode_modules/\ndist/\n",
        "node_modules/demo/index.js": "export {};\n",
        "dist/bundle.js": "console.log('demo');\n",
        "package.json": '{\n  "name": "demo-toi-uu-truy-van",\n  "private": true\n}\n',
        "src/index.ts": "export {};\n",
        "src/queries/orders.sql": "SELECT id, total, delivery_date\nFROM orders\nWHERE delivery_date > now() - interval '30 days'\nORDER BY delivery_date DESC;\n",
        "src/queries/report.sql": "SELECT customer_id, sum(total) AS revenue\nFROM orders\nGROUP BY customer_id;\n",
        "docs/ghi chú truy vấn.md": "# Ghi chú truy vấn\n\nChỉ mục theo ngày giao giúp `ORDER BY` không phải sắp xếp lại.\n",
        "assets/logo.png": { image: "image/png", base64: LOGO_PNG },
        "assets/diagram.svg": svgImage(
          '<svg xmlns="http://www.w3.org/2000/svg" width="240" height="120" viewBox="0 0 240 120"><rect x="4" y="4" width="232" height="112" rx="12" fill="none" stroke="#6366f1" stroke-width="4"/><circle cx="60" cy="60" r="28" fill="#6366f1"/><path d="M110 60h96M190 44l16 16-16 16" fill="none" stroke="#6366f1" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"/></svg>',
        ),
        "assets/icons/svg/home.svg": svgImage('<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M3 11 12 3l9 8v10H3z" fill="#6366f1"/></svg>'),
        "assets/icons/svg/folder.svg": svgImage('<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M3 6h7l2 2h9v11H3z" fill="#6366f1"/></svg>'),
        "assets/app.exe": { refuse: "binary", size: 4096 },
        "data/dump.sql": { refuse: "too_large", size: 5 * 1024 * 1024 },
      },
    },
    ignoredPathsBySession: { "s-run": ["node_modules", "dist"] },
    usage: [
      // resets in the future (three days; two hours) whenever the seed is built, so the popover has a time to show
      { account_id: "system:claude", provider: "claude", window: "seven_day", used_percent: 82, resets_at: new Date(Date.now() + 3 * 24 * 3600 * 1000).toISOString() },
      { account_id: "system:codex", provider: "codex", window: "seven_day", used_percent: 16, resets_at: new Date(Date.now() + 2 * 3600 * 1000).toISOString() },
    ],
  };
}

/** Opt-in meeting preview; defaultSeed stays free of team sessions. */
export function teamSeed(seed: Seed = defaultSeed()): Seed {
  const result = structuredClone(seed);
  const base = result.sessions.find(s => s.mode === "chat" && s.agent === "claude");
  if (!base) throw new Error("team seed needs a Claude chat session");
  const lead: Session = { ...structuredClone(base), id: "team-lead", title: "Agent team", state: "working", team: { role: "lead" }, parent_id: null, auto_named: false, pinned: false };
  result.sessions.push(lead);
  result.transcripts[lead.id] = [];
  const states = ["needs_permission", "needs_permission", "error", "sleeping", "done"] as const;
  for (const [index, state] of states.entries()) {
    const id = `team-w${index + 1}`;
    result.sessions.push({ ...structuredClone(lead), id, title: `Worker ${index + 1}`, parent_id: null, team: { role: "worker", lead_id: lead.id }, state, created_at: new Date(Date.parse(lead.created_at) + (index + 1) * 1000).toISOString() });
    result.transcripts[id] = [item(1, 0, { type: "user_message", text: `Task ${index + 1}`, attachments: [], steered: false })];
    if (index < 2) result.transcripts[id]!.push(item(2, 1, {
      type: "permission_requested", request_id: `team-perm-${index + 1}`, tool: "Bash",
      input: { command: index === 0 ? "npm test" : "git push" }, reason: null,
      deadline: new Date(Date.now() + 600_000).toISOString(),
    }));
    if (index === 2) result.transcripts[id]!.push(item(2, 1, { type: "error", message: "notice.team_worker_start_failed|w3" }));
    if (index === 3) result.transcripts[id]!.push(item(2, 1, { type: "notice", text: "notice.team_app_closed" }));
  }
  result.teamQueued = [{ queue_id: "team-q1", lead_id: lead.id, handle: "w6", title: "Queued worker", agent: "codex", edit: false, position: 1, reason: "session_limit" }];
  result.teamPendingTasks = { "team-q1": "Review the queued task" };
  result.teamRequests = [true, false].map((edit, index) => ({ request_id: `team-r${index + 1}`, lead_id: lead.id, title: edit ? "Edit API" : "Review API", agent: "claude", edit, task: edit ? "Fix the API" : "Review the API" }));
  result.settings.team = { ...result.settings.team, token_budget: 100_000 };
  return result;
}
