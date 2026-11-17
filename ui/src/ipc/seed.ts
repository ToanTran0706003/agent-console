import type { Account } from "../bindings/Account";
import type { AgentEvent } from "../bindings/AgentEvent";
import type { AppInfo } from "../bindings/AppInfo";
import type { GitStatus } from "../bindings/GitStatus";
import type { Host } from "../bindings/Host";
import type { Project } from "../bindings/Project";
import type { ProjectKind } from "../bindings/ProjectKind";
import type { ScanResult } from "../bindings/ScanResult";
import type { Session } from "../bindings/Session";
import type { Settings } from "../bindings/Settings";
import type { TranscriptItem } from "../bindings/TranscriptItem";
import type { UsageSnapshot } from "../bindings/UsageSnapshot";
import { PROJECT_COLORS } from "../features/sidebar/colors";

/**
 * What `FakeApi` starts from. `scans` is what `projectScanFolder` returns per folder path (any other
 * path rejects). `transcripts` is what `sessionOpen` returns per session id (none: an empty transcript).
 * `accounts` is the list the fake's account commands work on. Later milestones add more.
 */
export type Seed = {
  settings: Settings;
  appInfo: AppInfo;
  projects: Project[];
  scans: Record<string, ScanResult>;
  hosts: Host[];
  sessions: Session[];
  transcripts: Record<string, TranscriptItem[]>;
  accounts: Account[];
  /**
   * What `gitStatus` returns per session id (the Changes tab). A session with a worktree and no entry here is clean.
   * Seeded: `s-run` has one staged, one modified and one untracked file. The git commands change these entries.
   */
  gitStatusBySession: Record<string, GitStatus>;
  /** What `usageList` returns: the latest reading per account and window. Seeded: claude 82 % and codex 16 % on `seven_day`. */
  usage: UsageSnapshot[];
};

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
    config: { branch_prefix: "git_username", ticket_pattern: null, ledger: null },
  };
}

const at = (hour: number, minute = 0) => `2026-11-16T${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}:00Z`;

/**
 * A seed session on the local host with a worktree at `<repo parent>\.worktrees\<repo name>\<slug>` and the
 * branch `demo/<slug>`, as the core lays them out. `rest` overrides anything.
 */
function session(projects: Project[], id: string, projectId: string, repoId: string, slug: string, title: string, rest: Partial<Session>): Session {
  const repo = projects.find(p => p.id === projectId)!.repos.find(r => r.id === repoId)!;
  const path = `${repo.path.replace(/\\[^\\]*$/, "")}\\.worktrees\\${repo.name}\\${slug}`;
  return {
    id,
    project_id: projectId,
    worktree: { id: `wt-${id}`, repo_id: repoId, path, branch: `demo/${slug}`, base_ref: "main" },
    cwd: path,
    host_id: "local",
    account_id: null,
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
    created_at: at(8),
    updated_at: at(8),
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
 * `s-start` and `s-exit` cover the two states left.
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
  ];
}

/** `settings` equals the Rust `Settings::default()`. */
export function defaultSeed(): Seed {
  const projects = [
    project("a", "Project A", "group", 0, [["a-api", "api"], ["a-mobile", "mobile"]]),
    project("b", "Project B", "repo", 1, [["b-main", "project-b"]]),
    project("c", "Project C", "repo", 2, [["c-main", "project-c"]]),
  ];
  return {
    settings: {
      language: "vi",
      theme: "system",
      keep_awake: "auto",
      permission_timeout_secs: 600,
      default_agent: "claude",
      default_mode: "chat",
      notify_permission: true,
      notify_turn_done: true,
      claude_path: null,
      codex_path: null,
      worktree_root: null,
      sidebar: { group_by: "project", sort_by: "activity", layout: "detailed", show_done: false, collapsed: false },
    },
    appInfo: {
      version: "0.1.0",
      data_dir: "C:\\Users\\demo\\AppData\\Roaming\\com.agentconsole.app",
      git_version: "git version 2.54.0.windows.1",
      claude_version: "2.1.0 (Claude Code)",
      codex_version: "codex-cli 0.5.0",
      default_ledger_template: "## {ticket} — {title}\n",
    },
    projects,
    scans: {},
    hosts: [
      { id: "local", kind: "local", name: "DESKTOP-DEMO", distro: null, enabled: true },
      { id: "wsl:Ubuntu", kind: "wsl", name: "Ubuntu", distro: "Ubuntu", enabled: false },
    ],
    sessions: seedSessions(projects),
    // one account per provider, both its default, on the provider's own login (no config folder)
    accounts: [
      { id: "acc-claude", provider: "claude", label: "Claude", config_dir: null, is_default: true },
      { id: "acc-codex", provider: "codex", label: "Codex", config_dir: null, is_default: true },
    ],
    transcripts: {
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
    usage: [
      // resets in the future (three days; two hours) whenever the seed is built, so the popover has a time to show
      { account_id: "acc-claude", provider: "claude", window: "seven_day", used_percent: 82, resets_at: new Date(Date.now() + 3 * 24 * 3600 * 1000).toISOString() },
      { account_id: "acc-codex", provider: "codex", window: "seven_day", used_percent: 16, resets_at: new Date(Date.now() + 2 * 3600 * 1000).toISOString() },
    ],
  };
}
