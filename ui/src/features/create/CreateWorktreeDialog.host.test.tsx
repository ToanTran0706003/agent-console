// S-VM-10, S-CW-2
import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { CreateSessionInput } from "../../bindings/CreateSessionInput";
import { t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { useMonitor } from "../../state/monitor";
import { renderWithApi } from "../../test/render";
import { CreateWorktreeDialog } from "./CreateWorktreeDialog";

// New control labels assumed by this contract: Đường dẫn repo trên máy chủ / Lưu đường dẫn.
const hostId = "ssh:build-box";
const pathLabel = "Đường dẫn repo trên máy";
const create = () => screen.getByRole("button", { name: /^Tạo/ });
afterEach(() => vi.restoreAllMocks());

function remoteApi() {
  const api = new FakeApi();
  api.seed.hosts.find(host => host.id === "wsl:Ubuntu")!.enabled = false;
  api.seed.hosts.push({ id: hostId, kind: "ssh", name: "Build box", distro: null, enabled: true, target: "build-box", work_root: "/srv/worktrees" });
  api.seed.settings.default_mode = "terminal";
  api.seed.projects[0]!.config.workflow.base_ref = null;
  for (const repo of api.seed.projects[0]!.repos) repo.default_branch = "main";
  return api;
}

async function openDialog(api: FakeApi, hostFilter?: string, baseRef = "develop") {
  const result = renderWithApi(<CreateWorktreeDialog />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    if (hostFilter) useUi.getState().setHostFilter(hostFilter);
    useUi.getState().openCreate({ projectId: "a" });
  });
  if (!hostFilter) await screen.findByText(t("create.branchFromHelp", { base: baseRef }));
  return result;
}

test("a repository without a local copy uses only its selected remote mapping", async () => {
  const api = remoteApi();
  api.seed.projects[0]!.root_path = null;
  api.seed.projects[0]!.repos[0]!.path = null;
  await api.hostSetRepoPath(hostId, "a-api", "/srv/repos/api");
  const { user } = await openDialog(api, "local");

  expect(await screen.findByText("Không có bản sao trên máy này")).toBeVisible();
  expect(create()).toBeDisabled();
  expect(api.calls.some(call => call.name === "repoBranches")).toBe(false);
  expect(document.querySelector(".cw-preview")).toBeNull();
  await expect(api.repoBranches("a-api")).rejects.toThrow("[local_repository_missing]");
  expect((await api.placementSuggest("claude", "a-api")).find(host => host.hostId === "local"))
    .toMatchObject({ blocked: "no_repo_mapping", freeDiskGb: null, suggested: false });

  await user.selectOptions(screen.getByLabelText(/Chạy trên/), hostId);
  await waitFor(() => expect(create()).toBeEnabled());
  expect(document.querySelector(".cw-preview")).toHaveTextContent("worktrees/…");
  const branch: CreateSessionInput = {
    project_id: "a", repo_id: "a-api", branch: "main", agent: "claude", mode: "terminal",
    host_id: null, name: null, base_ref: null, account_id: null, parent_id: null, note: null,
  };
  await expect(api.sessionBranchPlan(branch)).rejects.toThrow("[local_repository_missing]");
  await expect(api.sessionBranchPlan({ ...branch, host_id: hostId })).resolves.toMatchObject({
    checked_out_at: "/srv/repos/api",
  });
  await user.click(create());
  await waitFor(() => expect(api.sessions.at(-1)!.cwd).toMatch(/^\/srv\/worktrees\/ac-wt-/));
});

test("remote selection waits for its mapping, reads and plans on that host, and keeps two repo mappings separate", async () => {
  const api = remoteApi();
  await api.hostSetRepoPath(hostId, "a-api", "/srv/repos/api");
  await api.hostSetRepoPath(hostId, "a-mobile", "/srv/repos/mobile");
  const realPath = api.hostRepoPath.bind(api);
  let release!: (path: string | null) => void;
  const paths = vi.spyOn(api, "hostRepoPath").mockImplementation((id, repo) =>
    id === hostId && repo === "a-api" ? new Promise(resolve => { release = resolve; }) : realPath(id, repo));
  const realBranches = api.repoBranches.bind(api);
  const branches = vi.spyOn(api, "repoBranches").mockImplementation(async (repo, host) => {
    const local = await realBranches(repo, host);
    return host === hostId ? ["main", repo === "a-api" ? "remote-api-only" : "remote-mobile-only"] : local;
  });
  const plans = vi.spyOn(api, "sessionBranchPlan");
  const creations = vi.spyOn(api, "sessionCreate");
  const { user } = await openDialog(api);
  const picker = screen.getByLabelText(/Chạy trên/);
  expect(picker.closest(".cw-field")?.parentElement).toHaveClass("cw-body");
  expect(screen.getByLabelText("Dự án").closest(".cw-field")?.parentElement).toHaveClass("cw-body");
  expect(within(picker).queryByRole("option", { name: "Ubuntu" })).toBeNull();
  branches.mockClear();
  await user.selectOptions(picker, hostId);
  await waitFor(() => expect(paths).toHaveBeenCalledWith(hostId, "a-api"));
  expect(create()).toBeDisabled();
  expect(branches).not.toHaveBeenCalled();
  expect(screen.queryByText(/Nhánh mới tách từ develop/)).toBeNull();
  await act(async () => release("/srv/repos/api"));
  await waitFor(() => expect(screen.getByLabelText(pathLabel)).toHaveValue("/srv/repos/api"));
  await waitFor(() => expect(branches).toHaveBeenCalledWith("a-api", hostId));
  expect(screen.queryByText(/Nhánh mới tách từ develop/)).toBeNull();
  await user.selectOptions(screen.getByLabelText("Repo"), "a-mobile");
  await waitFor(() => expect(paths).toHaveBeenCalledWith(hostId, "a-mobile"));
  await waitFor(() => expect(screen.getByLabelText(pathLabel)).toHaveValue("/srv/repos/mobile"));
  await waitFor(() => expect(branches).toHaveBeenLastCalledWith("a-mobile", hostId));
  const suggestions = () => Array.from(document.querySelectorAll("datalist option")).map(option => option.getAttribute("value"));
  await waitFor(() => expect(suggestions()).toContain("remote-mobile-only"));
  expect(suggestions()).not.toContain("remote-api-only");
  expect(suggestions()).not.toContain("develop");
  await user.click(screen.getByRole("tab", { name: "Tên" }));
  await user.type(screen.getByLabelText(/Tạo từ/), "remote task");
  await waitFor(() => expect(plans).toHaveBeenCalledWith(expect.objectContaining({ project_id: "a", repo_id: "a-mobile", host_id: hostId, mode: "terminal" })));
  await user.click(create());
  await waitFor(() => expect(creations).toHaveBeenCalledWith(expect.objectContaining({ project_id: "a", repo_id: "a-mobile", host_id: hostId, mode: "terminal" })));
  expect(creations.mock.calls[0]![0]).not.toHaveProperty("base_ref");
  expect(screen.queryByRole("dialog")).toBeNull();
});

test.each(["claude", "codex", "blank"] as const)("creates a %s terminal on the selected SSH host", async agent => {
  const api = remoteApi();
  api.seed.hostPreflight.codex = "codex-test";
  api.seed.hostPreflight.signed_in.codex = true;
  await api.hostSetRepoPath(hostId, "a-api", "/srv/repos/api");
  const creations = vi.spyOn(api, "sessionCreate");
  const { user } = await openDialog(api, hostId);
  await waitFor(() => expect(create()).toBeEnabled());
  await user.selectOptions(screen.getByLabelText(t("create.agent")), agent);
  await user.click(create());
  await waitFor(() => expect(creations).toHaveBeenCalledTimes(1));
  expect(creations.mock.calls[0]![0]).toMatchObject({ host_id: hostId, repo_id: "a-api", agent, mode: "terminal" });
});

test("Advanced uses an explicitly selected remote base branch", async () => {
  const api = remoteApi();
  await api.hostSetRepoPath(hostId, "a-api", "/srv/repos/api");
  const creations = vi.spyOn(api, "sessionCreate");
  const realBranches = api.repoBranches.bind(api);
  vi.spyOn(api, "repoBranches").mockImplementation((repo, host) => host === hostId ? Promise.resolve(["main", "release"]) : realBranches(repo, host));
  const { user } = await openDialog(api);
  await user.selectOptions(screen.getByLabelText(/Chạy trên/), hostId);
  await waitFor(() => expect(create()).toBeEnabled());
  await user.click(screen.getByRole("button", { name: /Nâng cao/ }));
  await user.selectOptions(screen.getByLabelText("Nhánh gốc"), "release");
  await user.click(create());
  await waitFor(() => expect(creations).toHaveBeenCalledWith(expect.objectContaining({ host_id: hostId, base_ref: "release" })));
});

// S-VM-10
test.each(["disabled", "removed"] as const)("a sidebar-preselected WSL host that is %s stays selected and blocks mouse and keyboard Create until another host is chosen", async state => {
  const api = remoteApi();
  const id = "wsl:Ubuntu";
  Object.assign(api.seed.hosts.find(host => host.id === id)!, { enabled: true, work_root: "/home/user/worktrees" });
  await api.hostSetRepoPath(id, "a-api", "/home/user/repos/api");
  const creations = vi.spyOn(api, "sessionCreate");
  const preflight = vi.spyOn(api, "hostPreflight");
  const { user } = await openDialog(api, id);
  const picker = screen.getByLabelText(/Chạy trên/);
  expect(picker).toHaveValue(id);
  await waitFor(() => expect(create()).toBeEnabled());
  act(() => useHosts.setState(s => ({ hosts: state === "removed"
    ? s.hosts.filter(host => host.id !== id)
    : s.hosts.map(host => host.id === id ? { ...host, enabled: false } : host) })));
  expect(picker).toHaveValue(id);
  expect(within(picker).getByRole("option", { selected: true })).toBeDisabled();
  expect(screen.getByRole("alert")).toHaveTextContent(t("vm22.selectAnotherHost"));
  expect(create()).toBeDisabled();
  await user.click(create());
  await user.click(screen.getByLabelText(/Tạo từ/));
  await user.keyboard("{Control>}{Enter}{/Control}");
  expect(picker).toHaveValue(id);
  expect(creations).not.toHaveBeenCalled();
  expect(preflight).not.toHaveBeenCalled();
  await user.selectOptions(picker, "local");
  await waitFor(() => expect(create()).toBeEnabled());
  expect(screen.queryByRole("alert")).toBeNull();
  await user.click(create());
  await waitFor(() => expect(creations).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ host_id: "local" })));
  expect(preflight).not.toHaveBeenCalled();
});

// S-CW-2, S-VM-10
test("configured workflow base_ref overrides the native remote default in the hint, Advanced and Create", async () => {
  const api = remoteApi();
  api.seed.projects[0]!.config.workflow.base_ref = "release";
  await api.hostSetRepoPath(hostId, "a-api", "/srv/repos/api");
  const realBranches = api.repoBranches.bind(api);
  const branches = vi.spyOn(api, "repoBranches").mockImplementation((repo, host) => host === hostId ? Promise.resolve(["main", "release"]) : realBranches(repo, host));
  const creations = vi.spyOn(api, "sessionCreate");
  const { user } = await openDialog(api, undefined, "release");
  await user.selectOptions(screen.getByLabelText(/Chạy trên/), hostId);
  await waitFor(() => expect(branches).toHaveBeenCalledWith("a-api", hostId));
  await waitFor(() => expect(create()).toBeEnabled());
  expect(screen.getByText(/Nhánh mới tách từ release/)).toBeInTheDocument();
  expect(screen.queryByText(/Nhánh mới tách từ main/)).toBeNull();
  await user.click(screen.getByRole("button", { name: /Nâng cao/ }));
  expect(screen.getByLabelText("Nhánh gốc")).toHaveValue("release");
  expect(within(screen.getByLabelText("Nhánh gốc")).getByRole("option", { name: "main" })).toBeInTheDocument();
  await user.click(create());
  await waitFor(() => expect(creations).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ project_id: "a", repo_id: "a-api", host_id: hostId, base_ref: "release", mode: "terminal" })));
});

test.each(["disabled", "removed"])("an explicit host that is %s keeps the pick and blocks local fallback", async state => {
  const api = remoteApi();
  await api.hostSetRepoPath(hostId, "a-api", "/srv/repos/api");
  const creations = vi.spyOn(api, "sessionCreate");
  const { user } = await openDialog(api);
  await user.selectOptions(screen.getByLabelText(/Chạy trên/), hostId);
  await waitFor(() => expect(create()).toBeEnabled());
  act(() => useHosts.setState(s => ({ hosts: state === "removed" ? s.hosts.filter(h => h.id !== hostId) : s.hosts.map(h => h.id === hostId ? { ...h, enabled: false } : h) })));
  expect(screen.queryByLabelText(/Chạy trên/)).toBeNull();
  expect(screen.getByRole("alert")).toHaveTextContent(t("vm22.selectAnotherHost"));
  expect(create()).toBeDisabled();
  await user.click(create());
  await user.click(screen.getByLabelText(/Tạo từ/));
  await user.keyboard("{Control>}{Enter}{/Control}");
  expect(creations).not.toHaveBeenCalled();
  screen.getByRole("button", { name: t("host.local") }).focus();
  await user.keyboard(" ");
  await waitFor(() => expect(create()).toBeEnabled());
  expect(screen.queryByRole("alert")).toBeNull();
  expect(screen.getByLabelText("Agent")).toHaveFocus();
  await user.keyboard("{Control>}{Enter}{/Control}");
  await waitFor(() => expect(creations).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ host_id: "local" })));
});

test("one enabled host hides Run on even with disabled hosts present", async () => {
  const api = remoteApi();
  api.seed.hosts = api.seed.hosts.map(host => ({ ...host, enabled: host.kind === "local" }));
  await openDialog(api);
  expect(screen.queryByLabelText(/Chạy trên/)).toBeNull();
  expect(screen.queryByText(t("create.runOn"))).toBeNull();
  expect(create()).toBeEnabled();
});

test("unknown WSL does not read branches, plan or preflight until Create", async () => {
  const api = remoteApi();
  const id = "wsl:Debian";
  api.seed.hosts.push({ id, kind: "wsl", name: "Debian", distro: "Debian", enabled: true, target: null, work_root: "/srv/worktrees" });
  await api.hostSetRepoPath(id, "a-api", "/srv/repos/api");
  const branches = vi.spyOn(api, "repoBranches");
  const plans = vi.spyOn(api, "sessionBranchPlan");
  const preflight = vi.spyOn(api, "hostPreflight");
  const { user } = await openDialog(api);
  await user.selectOptions(screen.getByLabelText(/Chạy trên/), id);
  act(() => useMonitor.setState({ snapshots: {} }));
  await waitFor(() => expect(create()).toBeEnabled());
  await user.type(screen.getByLabelText(/Tạo từ/), "remote task");
  await new Promise(resolve => setTimeout(resolve, 300));
  expect(branches.mock.calls.some(call => call[1] === id)).toBe(false);
  expect(plans.mock.calls.some(call => call[0].host_id === id)).toBe(false);
  expect(preflight).not.toHaveBeenCalled();
});

test("an unloaded host registry keeps the default Windows Create available", async () => {
  const api = remoteApi();
  const creations = vi.spyOn(api, "sessionCreate");
  const preflight = vi.spyOn(api, "hostPreflight");
  const { user } = await openDialog(api);
  act(() => useHosts.setState({ hosts: [] }));
  expect(create()).toBeEnabled();
  await user.click(create());
  await waitFor(() => expect(creations).toHaveBeenCalledTimes(1));
  expect(creations.mock.calls[0]![0].host_id).toBeUndefined();
  expect(preflight).not.toHaveBeenCalled();
});

test.each(["stopped", "unknown"] as const)("Create continues when intentional preflight starts %s WSL", async state => {
  const api = remoteApi();
  const id = "wsl:Debian";
  api.seed.hosts.push({ id, kind: "wsl", name: "Debian", distro: "Debian", enabled: true, target: null, work_root: "/srv/worktrees" });
  await api.hostSetRepoPath(id, "a-api", "/srv/repos/api");
  let release!: (value: typeof api.seed.hostPreflight) => void;
  const preflight = vi.spyOn(api, "hostPreflight").mockImplementation(() => new Promise(resolve => { release = resolve; }));
  const creations = vi.spyOn(api, "sessionCreate");
  const plans = vi.spyOn(api, "sessionBranchPlan").mockResolvedValue(null);
  const branches = vi.spyOn(api, "repoBranches");
  const { user } = await openDialog(api);
  act(() => useMonitor.setState(s => ({ snapshots: { ...s.snapshots, [id]: { ...api.seed.monitorSnapshots[0]!, host_id: id, state, alerts: [] } } })));
  await user.selectOptions(screen.getByLabelText(/Chạy trên/), id);
  await waitFor(() => expect(create()).toBeEnabled());
  await user.click(screen.getByRole("tab", { name: "Tên" }));
  await user.type(screen.getByLabelText(/Tạo từ/), "remote task");
  await new Promise(resolve => setTimeout(resolve, 300));
  expect(preflight).not.toHaveBeenCalled();
  expect(branches.mock.calls.some(call => call[1] === id)).toBe(false);
  expect(plans.mock.calls.some(call => call[0].host_id === id)).toBe(false);
  await user.click(create());
  expect(preflight).toHaveBeenCalledExactlyOnceWith(id);
  act(() => useMonitor.setState(s => ({ snapshots: { ...s.snapshots, [id]: { ...s.snapshots[id]!, state: "running" } } })));
  await act(async () => release(api.seed.hostPreflight));
  await waitFor(() => expect(creations).toHaveBeenCalledExactlyOnceWith({
    project_id: "a", repo_id: "a-api", host_id: id, name: "remote task", agent: "claude", mode: "terminal",
  }));
});

test("a changed draft cancels creation waiting on user-triggered preflight", async () => {
  const api = remoteApi();
  await api.hostSetRepoPath(hostId, "a-api", "/srv/repos/api");
  let release!: (value: typeof api.seed.hostPreflight) => void;
  const preflight = vi.spyOn(api, "hostPreflight").mockImplementation(() => new Promise(resolve => { release = resolve; }));
  const creations = vi.spyOn(api, "sessionCreate");
  const { user } = await openDialog(api);
  await user.selectOptions(screen.getByLabelText(/Chạy trên/), hostId);
  await waitFor(() => expect(create()).toBeEnabled());
  await user.click(create());
  expect(preflight).toHaveBeenCalledExactlyOnceWith(hostId);
  expect(screen.getByRole("button", { name: t("create.addProject") })).toBeDisabled();
  expect(within(screen.getByLabelText(t("create.project"))).getByRole("option", { name: t("create.addProjectOption") })).toBeDisabled();
  await user.type(screen.getByLabelText(pathLabel), "/changed");
  await act(async () => release(api.seed.hostPreflight));
  expect(creations).not.toHaveBeenCalled();
  expect(create()).toBeDisabled();
});

test("failed preflight shows its translated reason without creating", async () => {
  const api = remoteApi();
  await api.hostSetRepoPath(hostId, "a-api", "/srv/repos/api");
  api.seed.hostPreflight = { ...api.seed.hostPreflight, ok: false, reason: "no_tmux" };
  const creations = vi.spyOn(api, "sessionCreate");
  const { user } = await openDialog(api);
  await user.selectOptions(screen.getByLabelText(/Chạy trên/), hostId);
  await waitFor(() => expect(create()).toBeEnabled());
  await user.click(create());
  expect(await screen.findByRole("alert")).toHaveTextContent(/tmux/);
  expect(creations).not.toHaveBeenCalled();
});

test.each(["blank", "claude"] as const)("remote Create checks only the selected agent's sign-in: %s", async agent => {
  const api = remoteApi();
  await api.hostSetRepoPath(hostId, "a-api", "/srv/repos/api");
  api.seed.hostPreflight = {
    ...api.seed.hostPreflight,
    ok: true, reason: null, codex: "codex-cli 1.0",
    signed_in: { claude: false, codex: false },
  };
  const creations = vi.spyOn(api, "sessionCreate");
  const { user } = await openDialog(api);
  await user.selectOptions(screen.getByLabelText(/Chạy trên/), hostId);
  await user.selectOptions(screen.getByLabelText("Agent"), agent);
  await waitFor(() => expect(create()).toBeEnabled());
  await user.click(create());
  if (agent === "blank") {
    await waitFor(() => expect(creations).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ host_id: hostId, agent })));
  } else {
    expect(await screen.findByRole("alert")).toHaveTextContent("Đăng nhập Claude Code trên Build box");
    expect(creations).not.toHaveBeenCalled();
  }
});

test("remote warnings use the selected snapshot and new alerts disarm confirmation", async () => {
  const api = remoteApi();
  await api.hostSetRepoPath(hostId, "a-api", "/srv/repos/api");
  api.seed.monitorSnapshots[0]!.alerts = ["high_cpu"];
  const creations = vi.spyOn(api, "sessionCreate");
  const { user } = await openDialog(api);
  await user.selectOptions(screen.getByLabelText(/Chạy trên/), hostId);
  await waitFor(() => expect(create()).toBeEnabled());
  // The local machine's warning does not follow the selection to a remote host.
  expect(screen.queryByText(t("monitor.reason.high_cpu"))).toBeNull();
  act(() => useMonitor.setState(s => ({ snapshots: { ...s.snapshots, [hostId]: { ...api.seed.monitorSnapshots[0]!, host_id: hostId, alerts: ["low_ram"] } } })));
  await user.click(create());
  expect(screen.getByRole("button", { name: /^Vẫn tạo/ })).toBeEnabled();
  expect(creations).not.toHaveBeenCalled();
  act(() => useMonitor.setState(s => ({ snapshots: { ...s.snapshots, [hostId]: { ...s.snapshots[hostId]!, alerts: ["low_disk"] } } })));
  await user.click(create());
  expect(screen.getByRole("button", { name: /^Vẫn tạo/ })).toBeEnabled();
  expect(creations).not.toHaveBeenCalled();
});

test("a missing mapping blocks mouse and shortcut creation until the selected repo's POSIX path is saved", async () => {
  const api = remoteApi();
  const paths = vi.spyOn(api, "hostRepoPath");
  const saves = vi.spyOn(api, "hostSetRepoPath");
  const creations = vi.spyOn(api, "sessionCreate");
  const { user } = await openDialog(api);
  await user.selectOptions(screen.getByLabelText(/Chạy trên/), hostId);
  await user.selectOptions(screen.getByLabelText("Repo"), "a-mobile");
  await waitFor(() => expect(paths).toHaveBeenCalledWith(hostId, "a-mobile"));
  const field = screen.getByLabelText(pathLabel);
  expect(field).toHaveValue("");
  expect(create()).toBeDisabled();
  await user.click(create());
  await user.keyboard("{Control>}{Enter}{/Control}");
  expect(creations).not.toHaveBeenCalled();
  await user.type(field, "/srv/repos/mobile");
  await user.click(screen.getByRole("button", { name: "Lưu đường dẫn" }));
  await waitFor(() => expect(saves).toHaveBeenCalledWith(hostId, "a-mobile", "/srv/repos/mobile"));
  expect(await api.hostRepoPath(hostId, "a-api")).toBeNull();
  expect(await api.hostRepoPath(hostId, "a-mobile")).toBe("/srv/repos/mobile");
  await waitFor(() => expect(create()).toBeEnabled());
  await user.click(create());
  await waitFor(() => expect(creations).toHaveBeenCalled());
  const input: CreateSessionInput = creations.mock.calls[0]![0];
  expect(input).toMatchObject({ repo_id: "a-mobile", host_id: hostId, mode: "terminal" });
});

test.each([
  ["missing", null, null, "Cài Codex trên Build box"],
  ["signed out", "installed", false, "Đăng nhập Codex trên Build box"],
  ["unknown", "installed", null, "Không thể xác nhận đăng nhập Codex trên Build box"],
] as const)("remote Codex %s cannot borrow this computer's sign-in", async (_, cli, signedIn, remedy) => {
  const api = remoteApi();
  expect((await api.authStatus("codex", null)).state).toBe("logged_in");
  await api.hostSetRepoPath(hostId, "a-api", "/srv/repos/api");
  api.seed.hostPreflight.codex = cli;
  api.seed.hostPreflight.signed_in.codex = signedIn;
  const createSession = vi.spyOn(api, "sessionCreate");
  const quick = vi.spyOn(api, "hostQuickTerminal");
  const { user } = await openDialog(api, hostId);
  await user.selectOptions(screen.getByLabelText("Agent"), "codex");
  await waitFor(() => expect(create()).toBeEnabled());
  await user.click(create());
  expect(await screen.findByRole("alert")).toHaveTextContent(remedy);
  expect(createSession).not.toHaveBeenCalled();
  expect(quick).not.toHaveBeenCalled();
});
