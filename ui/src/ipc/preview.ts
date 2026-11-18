import { FakeApi } from "./fake";

/**
 * The plain-browser preview: the fake plus one account found already signed in elsewhere, so the linked state shows.
 * `?scenario=` seeds the states a design audit needs (UI_AUDIT_2): empty, long, many, error, onboarding.
 * ponytail: browser preview only; the Tauri window and the tests never read it.
 */
export function previewFake(scenario = new URLSearchParams(location.search).get("scenario")): FakeApi {
  const fake = new FakeApi();
  const seed = fake.seed;
  fake.orcaImport = { detected: true, claude: 1, codex: 0 };
  seed.accounts.push({ id: "linked-claude", provider: "claude", label: "lin@example.com", config_dir: "C:\\Users\\you\\.claude-work", is_default: false, source: "orca" });
  seed.auth["claude|C:\\Users\\you\\.claude-work"] = { state: "logged_in", method: "account", email: "lin@example.com", plan: "pro" };

  if (scenario === "empty") { seed.projects = []; seed.sessions = []; }
  if (scenario === "onboarding") seed.settings.onboarding_done = false;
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
  if (scenario === "error") {
    seed.appInfo.claude_version = null; seed.appInfo.git_version = null;
    for (const s of seed.sessions.slice(0, 3)) s.state = "error";
    fake.gitStatus = async () => { throw new Error("fatal: not a git repository (or any of the parent directories): .git"); };
    fake.repoBranches = async () => { throw new Error("git: command not found"); };
  }
  return fake;
}
