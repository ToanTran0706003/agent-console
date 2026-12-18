import type { AgentEvent } from "../bindings/AgentEvent";
import { FakeApi } from "./fake";
import { fakeDbTable, teamSeed, type Seed } from "./seed";
import { RECORDED_CLAUDE_MODELS, RECORDED_CODEX_MODELS } from "./recordedModels";

/** `?scenario=team-pair` (M28-T04): the team seed cut to two workers, one asking to run `npm test`, and the lead's team calls. */
function teamPair(): Seed {
  const seed = teamSeed();
  const lead = seed.sessions.find(s => s.id === "team-lead")!;
  seed.sessions = seed.sessions.filter(s => !/^team-w[3-5]$/.test(s.id));
  seed.teamQueued = [];
  seed.teamRequests = [];
  const at = (seq: number, event: AgentEvent) => ({ seq, at: new Date(Date.now() - (40 - seq) * 60_000).toISOString(), event });
  const titles = ["Sửa lỗi làm tròn tiền", "Viết test cho hoá đơn"];
  for (const [index, id] of ["team-w1", "team-w2"].entries()) {
    const worker = seed.sessions.find(s => s.id === id)!;
    worker.title = `${lead.creature}-w${index + 1}`;
    if (index === 1) {
      worker.state = "working";
      seed.transcripts[id] = [at(1, { type: "user_message", text: titles[1]!, attachments: [], steered: false }),
        at(2, { type: "assistant_text", id: "w2-a", text: "Đã thêm 6 test cho làm tròn.\nĐang chạy lại bộ test hoá đơn…" })];
    }
  }
  const call = (seq: number, id: string, tool: string, input: unknown): ReturnType<typeof at> => at(seq, { type: "tool_started", id, name: `mcp__ac_team__${tool}`, input });
  const done = (seq: number, id: string, output: string) => at(seq, { type: "tool_finished", id, ok: true, output_preview: output });
  seed.transcripts[lead.id] = [
    at(1, { type: "user_message", text: "Chia việc sửa lỗi làm tròn tiền cho hai worker: một người sửa, một người viết test.", attachments: [], steered: false }),
    at(2, { type: "assistant_text", id: "l-a1", text: "Mình chia làm hai phần và giao cho hai worker." }),
    call(3, "c1", "team_create_worker", { title: titles[0], agent: "claude", task: "Sửa hàm làm tròn trong billing/round.ts", edit: true }),
    done(4, "c1", '{"worker":"w1","status":"started"}'),
    call(5, "c2", "team_create_worker", { title: titles[1], agent: "codex", task: "Viết test cho hoá đơn", edit: true }),
    done(6, "c2", '{"worker":"w2","status":"started"}'),
    call(7, "c3", "team_send", { worker: "w1", text: "Giữ nguyên chữ ký hàm, chỉ sửa cách làm tròn.\nBáo lại khi xong." }),
    done(8, "c3", '{"ok":true}'),
    call(9, "c4", "team_wait", { worker: "any", timeout_s: 50 }),
  ];
  return seed;
}

function slowPreview(fake: FakeApi): FakeApi {
  return new Proxy(fake, {
    get(target, key) {
      const value = Reflect.get(target, key);
      if (typeof value !== "function") return value;
      // accountLogin returns a pending promise without being declared async.
      if (value.constructor.name !== "AsyncFunction" && key !== "accountLogin") return value.bind(target);
      return async (...args: unknown[]) => {
        try {
          // Keep the original receiver so internal calls and events run at the fake's normal speed.
          return await Reflect.apply(value, target, args);
        } finally {
          await new Promise<void>(resolve => setTimeout(resolve, 800));
        }
      };
    },
  });
}

/**
 * The plain-browser preview: the fake plus one account found already signed in elsewhere, so the linked state shows.
 * `?scenario=` seeds the states a design audit needs (UI_AUDIT_2): empty, long, many, error, onboarding; huge (UI_AUDIT_3); accents (UI_AUDIT_4); db-huge; db-error.
 * `?scenario=ssh-host` adds an SSH host (build-box) for the reboot dialog (M13-T22).
 * `?scenario=tmux` puts the terminal session "Dò lỗi bằng terminal" on build-box, dropped and reconnecting (M13-T24).
 * `?scenario=watchdog` adds build-box with watchdog findings, a session over its CPU limit and a frozen session (M13-T23).
 * `?scenario=placement` adds build-box, each host's load with one suggestion, and dev servers with owners (M14-T17).
 * `?scenario=slow` adds 800 ms to fake command results and leaves events on their normal schedule.
 * `?scenario=stats-loading` and `stats-error` turn the Claude usage switch on and hold or refuse its scan (Settings › Thống kê).
 * `?scenario=stats-empty` has no project and no session, with the app already set up, so Settings › Thống kê shows its first-run state.
 * `?scenario=db-envs` (M20-T19) lists a PROD, a STAGING, a development and an unnamed connection, one in each status: connected, not connected, failed.
 * `?scenario=db-loading` never answers the status read (the working glyph); `?scenario=db-none` has no connection.
 * `?scenario=composer-menu` adds the recorded Claude catalog and a context reading to the UAT session; `composer-menu-codex`
 * makes it a Codex chat with the recorded Codex catalog (M28-T05).
 * `?scenario=workspaces` (M28-T07) puts "Báo cáo doanh thu" and "Tối ưu truy vấn" in the worktree of "Sửa lỗi đơn hàng", and
 * "Đẩy nhánh lên remote" in the one of "UAT-95": two workspaces of several tabs each.
 * `?scenario=worktree-card` (M27-T06b) adds a Codex session, "Rà soát truy vấn", to the worktree of "Tối ưu truy vấn" (Claude).
 * `?scenario=local-files` (M32-T03): deleting "Sửa lỗi đơn hàng" lists 2 local-only files, deleting "Báo cáo doanh thu" 60 (50 shown).
 * `?scenario=dirty-worktree` (M32-T05): deleting "Sửa lỗi đơn hàng" lists 26 uncommitted changes (20 shown).
 * `?scenario=archive-failed` (M33-T12): deleting "Tài liệu API" shows the archive gate and its waiver.
 * `?scenario=leftover-cleanup` (M33-T13): deleting "Tài liệu API" shows the pending checkout cleanup.
 * `?scenario=unclean-exit` (M31-T12): the last run left its run mark, so the start says it did not close normally.
 * `lang=en` in the query opens it in English (UI_AUDIT_4).
 * ponytail: browser preview only; the Tauri window uses the real API.
 */
export function previewFake(scenario = new URLSearchParams(location.search).get("scenario")): FakeApi {
  const fake = new FakeApi(scenario === "team" ? teamSeed() : scenario === "team-pair" ? teamPair() : undefined);
  const seed = fake.seed;
  fake.orcaImport = { detected: true, claude: 1, codex: 0 };
  const lang = new URLSearchParams(location.search).get("lang");
  if (lang === "en" || lang === "vi") seed.settings.language = lang;
  if (scenario === "queue" || scenario?.startsWith("queue-")) {
    const session = seed.sessions.find(row => row.id === "s-run")!;
    session.host_id = "local";
    fake.seedQueuePreview(session.id, scenario);
    void fake.tabsOpen({ kind: "session", session_id: session.id, target: null });
  }
  if (scenario?.startsWith("scan-")) {
    const long = scenario === "scan-long";
    const failed = scenario === "scan-error";
    fake.scanRows = [
      { provider: "claude", source: "system_default", folder: long ? "D:/sandbox/" + "team-workspace/".repeat(12) : "D:/sandbox/claude",
        reference: "CLAUDE_CONFIG_DIR", added: !failed, problem: failed ? "timeout" : null,
        status: { state: failed ? "unknown" : "logged_in", method: "account", email: failed ? null : "Demo", plan: null,
          organization: long ? "Development and quality engineering ".repeat(8) : "Sandbox" } },
      { provider: "codex", source: "system_default", folder: null, reference: null, added: false, problem: failed ? "missing_cli" : null,
        status: { state: failed ? "unknown" : "logged_out", method: null, email: null, plan: null } },
    ];
    if (!failed) fake.scanRows.push({ provider: "codex", source: "orca", reference: "demo", folder: null, added: false,
      problem: null, status: { state: "logged_in", method: "account", email: "Demo", plan: null, organization: "Workspace" } });
  }
  if (scenario === "projects-error") {
    const list = fake.projectsList.bind(fake);
    let reads = 0;
    fake.projectsList = async () => {
      if (++reads <= 2) throw new Error("[io] Could not load projects");
      return list();
    };
  }
  if (scenario === "projects-folder") {
    seed.projects[0]!.kind = "folder";
    seed.projects[0]!.repos = [];
    seed.sessions = seed.sessions.filter(s => s.project_id !== "a");
  }
  if (scenario === "projects" || scenario === "projects-long") {
    void fake.hostSetRepoPath("wsl:Ubuntu", "a-api", "/srv/work/project-a/api");
    if (scenario === "projects-long") {
      const project = seed.projects[0]!;
      project.repos.find(repo => repo.id === "a-api")!.path = null;
      seed.sessions = seed.sessions.filter(session => session.worktree?.repo_id !== "a-api");
      project.name = "Hệ thống quản lý bán hàng và phân phối miền Nam (bản thử nghiệm)";
      project.root_path = "C:/code/enterprise/warehouse/integration/services/operations/regional-sales/distribution/southern-region/project-a";
      for (const repo of project.repos) if (repo.path) repo.path = project.root_path + "/" + repo.name;
    }
  }
  if (scenario === "projects-remote-only" || scenario === "projects-rootless-long" || scenario === "projects-rootless-error") {
    const project = seed.projects[0]!;
    project.root_path = null;
    for (const repo of project.repos) repo.path = null;
    seed.sessions = seed.sessions.filter(session => session.project_id !== project.id);
    const long = scenario === "projects-rootless-long";
    if (long) project.name = "Hệ thống quản lý bán hàng và phân phối miền Nam (bản thử nghiệm)";
    void fake.hostSetRepoPath("wsl:Ubuntu", "a-api", long
      ? "/srv/work/enterprise/warehouse/integration/services/operations/regional-sales/distribution/southern-region/project-a/api"
      : "/srv/work/project-a/api");
    if (scenario === "projects-rootless-error") {
      const read = fake.hostRepoPath.bind(fake);
      let attempts = 0;
      fake.hostRepoPath = (host, repo) => host === "wsl:Ubuntu" && repo === "a-api" && ++attempts <= 2
        ? Promise.reject(new Error("[io] Could not load repository mapping"))
        : read(host, repo);
    }
  }
  if (scenario === "changes" || scenario === "changes-error" || scenario === "changes-long") {
    if (scenario === "changes-error") {
      const diff = fake.gitDiff.bind(fake);
      // The development preview mounts effects twice under StrictMode.
      let reads = 0;
      fake.gitDiff = async (...args) => {
        if (++reads <= 2) throw new Error("[git] fatal: bad revision HEAD");
        return diff(...args);
      };
    }
    if (scenario === "changes-long") {
      const status = seed.gitStatusBySession["s-run"]!;
      status.branch = "feature/reporting/order-delivery-time-by-region-and-customer-sales-channel";
      status.files[0]!.path = "src/queries/warehouse/analytics/delivery/sales-by-distribution-channel-and-order-date.sql";
    }
    seed.settings.source_control.recipes.commit_message.agent = "claude";
    seed.gitStatusBySession["s-run"]!.files[0]!.worktree = "M";
  }
  if (scenario === "workspaces") {
    const share = (owner: string, ...ids: string[]) => {
      const worktree = seed.sessions.find(session => session.id === owner)!.worktree;
      for (const session of seed.sessions) if (ids.includes(session.id)) session.worktree = worktree;
    };
    share("s-a1", "s-a2", "s-run");
    share("s-wait", "s-perm");
  }
  if (scenario === "board") {
    seed.sessions = seed.sessions.filter(s => ["s-perm", "s-wait", "s-a2", "s-run", "s-exit", "s-sleep"].includes(s.id));
    const ages: Record<string, number> = { "s-perm": 2, "s-wait": 6, "s-a2": 8, "s-run": 3, "s-sleep": 45 };
    for (const session of seed.sessions) session.updated_at = new Date(Date.now() - (ages[session.id] ?? 0) * 60000).toISOString();
    seed.hosts.push({ id: "ssh:build-box", kind: "ssh", name: "build-box", distro: null, enabled: true, target: "build-box", work_root: "/work", ssh_checked: true });
    const shell = seed.sessions.find(s => s.id === "s-exit")!;
    shell.title = "Kiểm tra build";
    shell.state = "working";
    shell.host_id = "ssh:build-box";
    shell.updated_at = new Date().toISOString();
    seed.terminalTails = { ...seed.terminalTails, [shell.id]: [
      "$ npm run build", "> vite build", "vite v7 building for production...", "transforming modules...",
      "✓ 184 modules transformed", "rendering chunks...", "computing gzip size...", "dist/index.html  0.51 kB",
      "dist/assets/index.css  18.42 kB", "dist/assets/index.js  248.16 kB", "✓ built in 3.18s", "$ ",
    ] };
    seed.sessions.find(s => s.id === "s-perm")!.title = "Kiểm tra đơn hàng";
    const lastText = seed.transcripts["s-perm"]!.find(item => item.event.type === "assistant_text")?.event;
    if (lastText?.type === "assistant_text") lastText.text = "Mình sẽ chạy npm test.";
    const permission = seed.transcripts["s-perm"]!.find(item => item.event.type === "permission_requested")?.event;
    if (permission?.type === "permission_requested") permission.input = { command: "npm test" };
  }
  if (scenario === "worktree-card") {
    const run = seed.sessions.find(session => session.id === "s-run")!;
    const later = (at: string, minutes: number) => new Date(Date.parse(at) + minutes * 60000).toISOString();
    seed.sessions.push({ ...run, id: "s-run-codex", title: "Rà soát truy vấn", agent: "codex", state: "waiting_input",
      created_at: later(run.created_at, 30), updated_at: later(run.updated_at, -5) });
  }
  if (scenario === "composer-menu" || scenario === "composer-menu-codex" || scenario === "chat-loss" || scenario === "chat-long") {
    const session = seed.sessions.find(session => session.id === "s-wait")!;
    session.host_id = "local";
    if (scenario === "chat-loss") fake.failNext("sessionOpen", "[io] Could not read the saved transcript");
    if (scenario === "chat-long") {
      const long = "uat-95-feature-".repeat(10);
      session.title += " · " + long;
      session.cwd = "C:/project/" + long + "/orders";
      if (session.worktree) Object.assign(session.worktree, { path: session.cwd, branch: long + "orders" });
      const rows = seed.transcripts[session.id]!;
      const last = rows.at(-1)!;
      rows.push({ ...last, seq: last.seq + 1, event: { type: "assistant_text", id: "long", text: session.cwd.repeat(4) } });
    }
    session.context_usage = { used_tokens: 108700, max_tokens: 400000, percent: 27.175 };
    // S-MD-1: the catalogs the core makes of the recorded CLI replies.
    const codex = scenario === "composer-menu-codex";
    if (codex) Object.assign(session, { agent: "codex", model: null, effort: null });
    seed.modelsBySession = { ...seed.modelsBySession, [session.id]: structuredClone(codex ? RECORDED_CODEX_MODELS : RECORDED_CLAUDE_MODELS) };
  }
  seed.accounts.push({ id: "linked-claude", provider: "claude", label: "lin@example.com", config_dir: "C:\\Users\\you\\.claude-work", is_default: false, source: "orca" });
  seed.auth["claude|C:\\Users\\you\\.claude-work"] = { state: "logged_in", method: "account", email: "lin@example.com", plan: "pro" };

  if (scenario === "startup-sessions-error") fake.sessionsList = async () => { throw new Error("[io] Failed to read the saved sessions: access is denied (os error 5)"); };
  if (scenario === "startup-hosts-error") fake.hostsList = async () => { throw new Error("[io] Failed to read the saved hosts: access is denied (os error 5)"); };
  if (scenario === "startup-settings-error") fake.settingsGet = async () => { throw new Error("[io] Failed to open the application database: sharing violation (os error 32)"); };

  if (scenario === "empty") {
    seed.projects = []; seed.sessions = []; seed.dbConnections = [];
    seed.dbCatalog.clear();
    seed.settings.onboarding_done = false;
    const path = "C:\\code\\demo";
    fake.nextFolder = path;
    seed.scans[path] = { kind: "repo", path, name: "demo", repos: [{ path, name: "demo", default_branch: "main" }] };
  }
  const firstDb = seed.dbConnections[0];
  if (scenario === "db-huge" && firstDb) {
    fake.dbHuge = true;
    const schemas = seed.dbCatalog.get(firstDb.id)?.get(firstDb.database);
    const id = { name: "id", data_type: "bigint", nullable: false, default: null, comment: null };
    schemas?.set("public", Array.from({ length: 1000 }, (_, i) =>
      fakeDbTable(`bang_${String(i + 1).padStart(4, "0")}`, [id], i + 1, 8192),
    ));
  }
  if (scenario === "db-error" && firstDb) {
    const databases = fake.dbDatabases.bind(fake);
    fake.dbDatabases = connectionId => {
      if (connectionId === firstDb.id) {
        fake.dbFailNext ??= {
          kind: "connect", message: "connection refused (os error 10061)",
          sqlstate: null, detail: null, hint: null, position: null, rejection: null,
        };
      }
      return databases(connectionId);
    };
  }
  // M20-T19: the connection list of the review pictures. Preview only; the statuses are the fake's own answers, replaced.
  if (scenario === "db-envs" && seed.dbConnections[0] && seed.dbConnections[1]) {
    const [production, local] = seed.dbConnections;
    seed.dbConnections.push(
      { ...production!, id: "db-staging", name: "Kho bán hàng (staging)", environment: "staging", write_enabled: false },
      { ...local!, id: "db-reports", name: "Báo cáo nội bộ", environment: "none", write_enabled: false },
    );
    for (const id of ["db-staging", "db-reports"]) seed.dbCatalog.set(id, seed.dbCatalog.get(production!.id)!);
    fake.dbConnectionStatus = async () => [
      { id: "db-production", status: "connected" }, { id: "db-staging", status: "idle" },
      { id: "db-local", status: { failed: { kind: "connect" } } }, { id: "db-reports", status: "idle" },
    ];
  }
  if (scenario === "db-loading") fake.dbConnectionStatus = () => new Promise(() => {});
  if (scenario === "db-none") { seed.dbConnections = []; seed.dbCatalog.clear(); }
  if (scenario === "onboarding") seed.settings.onboarding_done = false;
  // M19-T07: two pictures and a text file to attach with "Đính kèm file", drawn here so the preview needs no file.
  if (scenario === "images") {
    const folder = "C:\\Users\\demo\\AppData\\Roaming\\com.agentconsole.app\\pasted\\";
    const picture = (from: string, to: string) => {
      const canvas = document.createElement("canvas");
      canvas.width = 320; canvas.height = 200;
      const g = canvas.getContext("2d");
      if (g) {
        const fill = g.createLinearGradient(0, 0, 320, 200);
        fill.addColorStop(0, from); fill.addColorStop(1, to);
        g.fillStyle = fill; g.fillRect(0, 0, 320, 200);
        g.fillStyle = "rgba(255,255,255,.85)"; g.fillRect(24, 24, 180, 18); g.fillRect(24, 56, 120, 12);
      }
      const data = canvas.toDataURL("image/png").split(",")[1] ?? "";
      return { mime: "image/png", data, size: Math.floor(data.length * 3 / 4) };
    };
    fake.chatImages.set(`${folder}loi-don-hang.png`, picture("#2563eb", "#9333ea"));
    fake.chatImages.set(`${folder}bang-gia.png`, picture("#059669", "#f59e0b"));
    fake.nextPickedFiles = [`${folder}loi-don-hang.png`, `${folder}bang-gia.png`, "C:\\code\\demo\\notes.md"];
    // M19-T08: the same pictures sent, one gone, one read by the agent and one in its Markdown answer.
    const wait = seed.sessions.find(x => x.title === "Sửa lỗi đơn hàng");
    if (wait) {
      const shot = `${wait.cwd}\\docs\\man-hinh-loi.png`;
      fake.chatImages.set(shot, picture("#dc2626", "#f97316"));
      const at = "2026-11-25T09:00:00Z";
      fake.chatImagesGone.add(`${folder}cu.png`);
      seed.transcripts[wait.id] = [
        { seq: 1, at, event: { type: "user_message", text: "Đơn hàng bị tạo hai lần, ảnh chụp đây.", attachments: [`${folder}loi-don-hang.png`, `${folder}bang-gia.png`, `${folder}cu.png`], steered: false } },
        { seq: 2, at, event: { type: "tool_started", id: "read-1", name: "Read", input: { file_path: shot } } },
        { seq: 3, at, event: { type: "tool_finished", id: "read-1", ok: true, output_preview: "" } },
        { seq: 4, at, event: { type: "assistant_text", id: "a-1", text: "Mình thấy nút Lưu vẫn bấm được khi đang gửi:\n\n![Màn hình lỗi](docs/man-hinh-loi.png)\n\nẢnh trên mạng thì chỉ hiện mô tả: ![logo](https://example.com/logo.png)" } },
      ];
    }
  }
  // M13-T22: an SSH host for the reboot dialog and the terminal banner
  if (scenario === "watchdog") {
    seed.hosts.push({ id: "ssh:build-box", kind: "ssh", name: "build-box", distro: null, enabled: true, target: "build-box", work_root: "/home/demo/work" });
    const run = seed.sessions.find(x => x.id === "s-run");
    if (run) { run.host_id = "ssh:build-box"; run.limits = { ram_mb: 8192, cpu_pct: 200 }; }
    const frozen = seed.sessions.find(x => x.id === "s-a1");
    if (frozen) frozen.watchdog_frozen = true;
    const proc = (pid: number, comm: string, rssMb: number, cpuPct: number, elapsedS: number, args: string) =>
      ({ pid, ppid: 900, uid: 1000, startTicks: 5000 + pid, rssMb, cpuPct, elapsedS, comm, args, fingerprint: `fp${pid}` });
    seed.watchdogReport = {
      ok: true, skipped: 0,
      procs: [proc(4211, "rustc", 7340, 96, 412, "rustc --crate-name ac_core --edition=2021 crates/ac-core/src/lib.rs -C opt-level=3"),
        proc(4212, "cc1plus", 410, 380, 185, "cc1plus -quiet -O2 src/engine.cpp"), proc(3120, "java", 6650, 12, 7410, "java -Xmx8g -jar gradle-daemon.jar")],
      owner: [[4211, "s-run"], [4212, "s-run"]],
      findings: [
        { rule: { RamMb: 6144 }, pids: [4211], sessionId: "s-run", firstSeenMs: 0 },
        { rule: "SessionCpu", pids: [4211, 4212], sessionId: "s-run", firstSeenMs: 0 },
        { rule: { RamMb: 6144 }, pids: [3120], sessionId: null, firstSeenMs: 0 },
      ],
    };
  }
  if (scenario === "tmux") {
    seed.hosts.push({ id: "ssh:build-box", kind: "ssh", name: "build-box", distro: null, enabled: true, target: "build-box", work_root: "/home/demo/work" });
    const term = seed.sessions.find(x => x.id === "s-sleep");
    if (term) { term.host_id = "ssh:build-box"; term.state = "disconnected"; term.reconnect = { attempt: 2, next_in_s: 15 }; }
  }
  if (scenario === "three-terminals") {
    const host_id = "ssh:build-box";
    seed.hosts.push({ id: host_id, kind: "ssh", name: "build-box", enabled: true, distro: null, target: "build-box", work_root: "/srv/work" });
    seed.hostPreflight.codex = "Codex";
    seed.hostPreflight.signed_in.codex = true;
    void fake.hostSetRepoPath(host_id, "a-api", "/srv/api");
    let worktree_id: string | undefined;
    for (const agent of ["claude", "codex", "blank"] as const) {
      const name = agent === "blank" ? "Shell" : agent === "claude" ? "Claude" : "Codex";
      void fake.sessionCreate({ agent, name, host_id, worktree_id, project_id: "a", repo_id: "a-api", mode: "terminal",
        branch: null, parent_id: null, account_id: null, base_ref: null, note: null });
      const session = seed.sessions.at(-1)!;
      worktree_id = session.worktree!.id;
      session.cwd = session.worktree!.path = "/srv/work/ac-wt-" + worktree_id;
      session.state = "waiting_input";
      void fake.tabsOpen({ session_id: session.id, kind: "session", target: null });
    }
  }
  if (scenario === "machines") {
    seed.sshAliases = ["gateway", "linux-box"];
    fake.sshConfiguredRoutes.add("gateway");
    const example = new URLSearchParams(location.search).get("sshState");
    const key = example === "archive" ? "fixture/key.zip" : example === "ppk" ? "fixture/key.ppk" : "fixture/key";
    fake.pickFiles = async () => [key];
    if (example === "needs_agent") fake.sshEncryptedKeys.add(key);
    const start = fake.sshCheckStart.bind(fake);
    fake.sshCheckStart = async draft => {
      if (draft.kind === "direct" && (draft.address === "changed.test" || example === "changed"))
        return { kind: "failed", id: null, step: "fingerprint", problem: "changed" };
      if (example === "timeout" || example === "permissions" || example === "agent_disabled" || example === "login")
        return { kind: "failed", id: null, step: example === "timeout" ? "port" : "login", problem: example };
      return start(draft);
    };
  }
  if (scenario === "machines" || scenario === "ssh-host") seed.hosts.push({ id: "ssh:build-box", kind: "ssh", name: "build-box", distro: null, enabled: true, target: "build-box", work_root: "/home/demo/work" });
  if (scenario === "placement") {
    // M14-T17: Run on with each host's load and one suggestion; dev servers on cards, in Details and in the port list.
    seed.hosts.push({ id: "ssh:build-box", kind: "ssh", name: "build-box", distro: null, enabled: true, target: "build-box", work_root: "/home/demo/work" });
    seed.settings.default_mode = "terminal";
    seed.placement = [
      { hostId: "local", cpuPct: 78, freeRamMb: 2150, freeDiskGb: 41.2, blocked: null, suggested: false },
      { hostId: "wsl:Ubuntu", cpuPct: 9, freeRamMb: 6350, freeDiskGb: 86.4, blocked: null, suggested: true },
      { hostId: "ssh:build-box", cpuPct: null, freeRamMb: null, freeDiskGb: null, blocked: "no_reading", suggested: false },
    ];
    // Owners on a WSL host come with M14-T11; shown here so the port list's owner column can be reviewed.
    // Core lists a port once per host: these replace the base seed's WSL entry.
    seed.devServers = [...(seed.devServers ?? []).filter(d => d.hostId !== "wsl:Ubuntu"), { hostId: "wsl:Ubuntu", port: 3000, address: "0.0.0.0", pid: 812, program: "node", sessionId: "s-wait" },
      { hostId: "wsl:Ubuntu", port: 5432, address: "0.0.0.0", pid: 77, program: "postgres", sessionId: null }];
    seed.hostPorts = [3000, 5432, 22].map(port => ({ port, address: "0.0.0.0", process: null }));
  }
  if (scenario === "fresh") {
    seed.projects = []; seed.sessions = []; seed.accounts = []; seed.auth = {};
    fake.orcaImport = { detected: false, claude: 0, codex: 0 };
    seed.appInfo.claude_version = null; seed.appInfo.codex_version = null;
    fake.health.claude = null; fake.health.codex = null;
  }
  if (scenario === "long") {
    const long = "Sửa lỗi làm tròn tiền khuyến mại khi đơn hàng có nhiều dòng quà tặng trùng mã";
    seed.projects[0]!.name = "Hệ thống quản lý bán hàng và phân phối miền Nam (bản thử nghiệm)";
    for (const s of seed.sessions.slice(0, 4)) {
      s.title = long;
      s.note = "Ghi chú dài: kiểm tra lại toàn bộ luồng đồng bộ ngoại tuyến trước khi gửi bản dựng cho người kiểm thử";
      if (s.worktree) { s.worktree.branch = "nguyen-van-a/sua-loi-lam-tron-tien-khuyen-mai-nhieu-dong-qua-tang"; s.worktree.path = "C:\\Users\\nguyen.van.a\\Documents\\Projects\\he-thong-ban-hang\\.worktrees\\sua-loi-lam-tron-tien-khuyen-mai-nhieu-dong-qua-tang"; }
      s.cwd = s.worktree?.path ?? s.cwd;
      s.context_usage = { used_tokens: 987_654_321, max_tokens: 1_000_000_000, percent: 98 };
      s.cost_usd = 123456.78;
    }
  }
  if (scenario === "many") {
    const base = seed.sessions[0]!;
    for (let i = 1; i <= 50; i++) seed.sessions.push({ ...structuredClone(base), id: `many-${i}`, title: `Phiên số ${i}`, pinned: false, unread: i % 7 === 0, state: (["working", "waiting_input", "done", "error", "sleeping"] as const)[i % 5]! });
    const files = seed.filesBySession["s-run"] ??= {};
    for (let i = 1; i <= 200; i++) files[`src/module-${String(Math.ceil(i / 20)).padStart(2, "0")}/file-${String(i).padStart(3, "0")}.ts`] = `export const n = ${i};\n`;
  }
  if (scenario === "huge") {
    // UI_AUDIT_3: the data set of docs/reviews/PERF.md — 500 sessions in one project, one of them ("perf-5k") with a
    // 5 000-message transcript of ~230 characters each and a tree of 25 000 files (src/m000…m199 × 100, flat/ × 5 000).
    const base = seed.sessions.find(s => s.id === "s-run")!;
    const clone = (id: string, title: string) => ({ ...structuredClone(base), id, title, state: "sleeping" as const, pinned: false, unread: false, parent_id: null, note: "" });
    const text = "Mình đã kiểm tra lại luồng đồng bộ ngoại tuyến: đơn hàng được ghi vào hàng đợi trước, rồi gửi lên máy chủ khi có mạng; nếu máy chủ trả lỗi trùng mã thì bản ghi cục bộ được đánh dấu và hiện lại cho người dùng.";
    seed.sessions.push(clone("perf-5k", "perf-5k"));
    for (let i = seed.sessions.length; i < 500; i++) seed.sessions.push(clone(`huge-${i}`, `Phiên số ${i}`));
    seed.transcripts["perf-5k"] = Array.from({ length: 5000 }, (_, i) => ({
      seq: i + 1, at: new Date(Date.UTC(2026, 10, 18, 1, 0, i)).toISOString(),
      event: i % 2 ? { type: "assistant_text" as const, id: `p5k${i}:0`, text } : { type: "user_message" as const, text, attachments: [], steered: false },
    }));
    const files: Record<string, string> = (seed.filesBySession["perf-5k"] = {});
    for (let m = 0; m < 200; m++) for (let f = 0; f < 100; f++) files[`src/m${String(m).padStart(3, "0")}/f${f}.rs`] = "";
    for (let f = 0; f < 5000; f++) files[`flat/f${f}.txt`] = "";
  }
  if (scenario === "accents") {
    // UI_AUDIT_4: the tallest Vietnamese letters (a capital with two marks above, Ẫ Ặ Ỡ Ẩ Ổ Ữ, and a dot below, Ặ Ộ Ợ Ự Ỵ) in
    // everything the user names and the agent writes: projects, titles, notes, branches, messages, file names.
    const titles = ["ĐẶT LẠI MẪU HOÁ ĐƠN ĐỎ", "Ổn định Ứng dụng: Ẩn Ấn phẩm Ỡm ờ", "SỬA LỖI ĐỒNG BỘ NGOẠI TUYẾN", "Ộp ẹp: Ợ hơi, Ự, Ỵ, Ặc Ẵm", "KIỂM THỬ GIỎ HÀNG QUÀ TẶNG", "Ẩm thực Ẫn Ỹ Ỷ Ễ Ữ", "TỐI ƯU TRUY VẤN TỒN KHO", "BỔ SUNG ỨNG DỤNG ĐỠ LỖI", "Ờ Ở Ỡ Ợ Ừ Ử Ữ Ự", "QUẢN LÝ ẤN PHẨM"];
    seed.projects.forEach((p, i) => { p.name = ["ỨNG DỤNG BÁN HÀNG ĐỖ ẪM", "Ổ ĐĨA Ẩn Ỡ", "Ặc Ỡ Ợ Ự"][i % 3]!; });
    seed.sessions.forEach((s, i) => {
      s.title = titles[i % titles.length]!;
      s.note = "Ghi chú: ẪM Ỡ ĐẶT LẠI, Ộp ẹp Ự";
      if (s.worktree) s.worktree.branch = `ung-dung/ĐẶT-LẠI-MẪU-${i}`;
    });
    // a paragraph long enough to wrap, so a line's two marks meet the dot below of the line above it, and code
    const para = "ĐẶT LẠI MẪU HOÁ ĐƠN ĐỎ, SỬA LỖI ĐỒNG BỘ NGOẠI TUYẾN, KIỂM THỬ GIỎ HÀNG QUÀ TẶNG, Ộp ẹp Ợ Ự Ỵ Ặc. ".repeat(4);
    const code = "```ts\n// ĐẶT LẠI MẪU: SỬA LỖI ĐỒNG BỘ, Ộp ẹp Ợ Ự\nconst MẪU = \"Ỗ Ỡ Ữ Ặ Ẫ\";\nconst LỖI = \"ĐỒNG BỘ ỘP ẸP\";\n```";
    for (const items of Object.values(seed.transcripts)) for (const item of items) {
      if (item.event.type === "user_message" || item.event.type === "assistant_text") item.event.text = `ẪM Ỡ ĐẶT LẠI MẪU HOÁ ĐƠN, Ộp ẹp Ợ Ự Ỵ.\n\n${para}\n\n${item.event.type === "assistant_text" ? `${code}\n\n` : ""}${item.event.text}`;
    }
    (seed.filesBySession["s-run"] ??= {})["Tài liệu/ẢNH ĐẶT HÀNG Ỡ.md"] = "# ĐẶT LẠI MẪU\n\nỔn định Ứng dụng: Ẩn Ấn phẩm\n";
    seed.gitStatusBySession["s-run"]?.files.push({ path: "Tài liệu/ẢNH ĐẶT HÀNG Ỡ.md", index: "?", worktree: "?", renamed_from: null });
  }
  // M20-T18: the Stats pane's two unsteady states for the review pictures, with the Claude switch already on: the scan never answers, or is refused.
  if (scenario === "stats-loading" || scenario === "stats-error") {
    seed.settings.usage = { ...seed.settings.usage, claude_enabled: true };
    fake.usageStats = scenario === "stats-loading"
      ? () => new Promise(() => {})
      : async () => { throw new Error("[io] Cannot read the Claude usage folder: access is denied (os error 5)"); };
  }
  if (scenario === "stats-empty") { seed.projects = []; seed.sessions = []; }
  if (scenario === "unclean-exit") seed.appInfo.unclean_exit = { version: seed.appInfo.version, started_at: new Date(Date.now() - 3_600_000).toISOString() };
  if (scenario === "local-files") {
    fake.setDeletePreview("s-a1", { local_files: { paths: [".env", "local.db"], total: 2, complete: true } });
    const logs = Array.from({ length: 58 }, (_, i) => `logs/run-${String(i + 1).padStart(2, "0")}.log`);
    fake.setDeletePreview("s-a2", { local_files: { paths: [".env", ".env.local", ...logs].slice(0, 50), total: 60, complete: true } });
  }
  // M32-T04: a worktree Git can no longer read, for the delete dialog's screenshots.
  if (scenario === "broken-worktree") fake.setDeletePreview("s-a1", { broken: true });
  if (scenario === "archive-failed") fake.setDeletePreview("s-a3", {
    archive_failure: { job_id: "archive-preview", attempt: 1, error: { kind: "exit_code", code: 9 }, delete_branch: false },
  });
  if (scenario === "leftover-cleanup") {
    const preview = fake.sessionDeletePreview.bind(fake);
    fake.sessionDeletePreview = async id => {
      const path = id === "s-a3" && seed.sessions.find(session => session.id === id)?.worktree?.path;
      if (path) throw new Error(`[worktree_cleanup_pending] ${path}`);
      return preview(id);
    };
  }
  // M32-T05: a worktree with 26 uncommitted changes (the first 20 listed), in Git's order, for the delete dialog's screenshots.
  if (scenario === "dirty-worktree") {
    const changed = ["README.md", "src/cart/Cart.tsx", "src/cart/cart.css", "src/cart/useCart.ts", "src/i18n/vi.ts", "src/sync/offline.ts"];
    const added = Array.from({ length: 20 }, (_, i) => `src/cart/gifts/gift-${String(i + 1).padStart(2, "0")}.test.ts`);
    fake.setDeletePreview("s-a1", { uncommitted: [...changed, ...added].slice(0, 20), uncommitted_total: 26 });
  }
  if (scenario === "error") {
    seed.appInfo.claude_version = null; seed.appInfo.git_version = null;
    for (const s of seed.sessions.slice(0, 3)) s.state = "error";
    fake.gitStatus = async () => { throw new Error("fatal: not a git repository (or any of the parent directories): .git"); };
    fake.repoBranches = async () => { throw new Error("git: command not found"); };
  }
  return scenario === "slow" ? slowPreview(fake) : fake;
}
