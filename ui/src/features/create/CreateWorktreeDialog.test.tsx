import { act, cleanup, screen, waitFor, within } from "@testing-library/react";
import { expect, test } from "vitest";
import App from "../../app/App";
import type { CreateSessionInput } from "../../bindings/CreateSessionInput";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { useOverlayStore } from "../../ui/overlay";
import { CreateWorktreeDialog } from "./CreateWorktreeDialog";
import css from "./create.css?raw";
import { defaultProjectWorkflow } from "../../ipc/seed";

type User = ReturnType<typeof renderWithApi>["user"];

const lastCreate = (api: FakeApi) => api.calls.filter(c => c.name === "sessionCreate").at(-1)!.args[0] as CreateSessionInput;
const nameInput = () => screen.getByLabelText(/Tạo từ|Create from/i);
const submit = (user: User) => user.click(screen.getByRole("button", { name: /Tạo|Create/ }));
const openAdvanced = (user: User) => user.click(screen.getByRole("button", { name: /Nâng cao|Advanced/ }));

/**
 * The dialog alone, with the stores `App` would have loaded, open for project `a`, and its branches arrived.
 * A test that opens it twice gets a fresh tree each time: the stores are shared, so a tree left mounted would open too.
 */
async function openDialog(prefill: Parameters<ReturnType<typeof useUi.getState>["openCreate"]>[0] = { projectId: "a" }, api = new FakeApi()) {
  cleanup();
  const r = renderWithApi(<CreateWorktreeDialog />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    useUi.getState().openCreate(prefill);
  });
  await screen.findByText(/(?:Nhánh mới tách từ|The new branch starts from) develop/);
  return r;
}

// S-CW-6
test("empty form creates with defaults (all optional)", async () => {
  const { api, user } = await openDialog();
  await submit(user);
  expect(lastCreate(api)).toMatchObject({ project_id: "a", agent: "claude", mode: "chat", base_ref: "develop" });
  expect(lastCreate(api).name).toBeUndefined();
});

// AUDIT bug #7: one test per field. The value reaches CreateSessionInput.
// S-CW-3
test("field: Branch from → base_ref", async () => {
  const { api, user } = await openDialog();
  await user.click(screen.getByRole("button", { name: /^(?:Nâng cao|Advanced)/ }));
  await user.selectOptions(screen.getByRole("combobox", { name: /Nhánh gốc|Base branch/ }), "main");
  await submit(user);
  expect(lastCreate(api).base_ref).toBe("main");
});
// S-CW-3
test("field: Name tab → name", async () => {
  const { api, user } = await openDialog();
  await user.click(screen.getByRole("tab", { name: /Tên|Name/ }));
  await user.type(nameInput(), "Sửa tổng");
  await submit(user);
  expect(lastCreate(api).name).toBe("Sửa tổng");
});
// S-CW-3
test("field: Branch tab → branch", async () => {
  const { api, user } = await openDialog();
  await user.click(screen.getByRole("tab", { name: /Nhánh|Branch/ }));
  await user.type(nameInput(), "feat/x");
  await submit(user);
  expect(lastCreate(api).branch).toBe("feat/x");
});
// S-CW-4
test("field: Agent → agent", async () => {
  const { api, user } = await openDialog();
  await user.selectOptions(screen.getByLabelText("Agent"), "codex");
  await submit(user);
  expect(lastCreate(api).agent).toBe("codex");
});
// S-CW-4
test("field: Mode → mode", async () => {
  const { api, user } = await openDialog();
  await user.click(screen.getByRole("radio", { name: "Terminal" }));
  await submit(user);
  expect(lastCreate(api).mode).toBe("terminal");
});
// S-CW-4
test("field: Blank Terminal forces terminal and hides mode", async () => {
  const { api, user } = await openDialog();
  await user.selectOptions(screen.getByLabelText("Agent"), "blank");
  expect(screen.queryByRole("radio", { name: "Terminal" })).toBeNull();
  await submit(user);
  expect(lastCreate(api)).toMatchObject({ agent: "blank", mode: "terminal" });
});
// S-CW-2
test("field: Run on → host_id", async () => {
  const configured = new FakeApi();
  configured.seed.hosts.find(host => host.kind === "wsl")!.enabled = true;
  const { api, user } = await openDialog({ projectId: "a" }, configured);
  await user.selectOptions(screen.getByLabelText(/Chạy trên|Run on/), "local");
  await submit(user);
  expect(lastCreate(api).host_id).toBe("local");
});
// S-CW-5
test("field: Parent → parent_id", async () => {
  const { api, user } = await openDialog();
  await openAdvanced(user);
  await user.selectOptions(screen.getByLabelText(/Phiên cha|Parent session/), "s-a1");
  await submit(user);
  expect(lastCreate(api).parent_id).toBe("s-a1");
});
// S-CW-5
test("field: Note → note", async () => {
  const { api, user } = await openDialog();
  await openAdvanced(user);
  await user.type(screen.getByLabelText(/Ghi chú|Note/), "xem lại");
  await submit(user);
  expect(lastCreate(api).note).toBe("xem lại");
});
// S-CW-5
test("field: Advanced branch name overrides", async () => {
  const { api, user } = await openDialog();
  await openAdvanced(user);
  await user.type(screen.getByLabelText(/Tên nhánh|Branch name/), "feature/my");
  await submit(user);
  expect(lastCreate(api).branch).toBe("feature/my");
});
test("Set as default persists default_agent and mode", async () => {
  const { api, user } = await openDialog();
  await user.selectOptions(screen.getByLabelText("Agent"), "codex");
  await user.click(screen.getByLabelText(/Đặt làm mặc định|Set as default/));
  await submit(user);
  expect(api.calls.some(c => c.name === "settingsSet" && (c.args[0] as { default_agent?: string }).default_agent === "codex")).toBe(true);
});
// S-CW-8
test("keys: Enter in name focuses Agent, Enter on Agent creates, Ctrl+Enter creates, Esc closes", async () => {
  const { api, user } = await openDialog();
  await user.type(nameInput(), "x{Enter}");
  expect(screen.getByLabelText("Agent")).toHaveFocus();
  await user.keyboard("{Enter}");
  expect(api.calls.filter(c => c.name === "sessionCreate")).toHaveLength(1);
  const r2 = await openDialog();
  await r2.user.keyboard("{Control>}{Enter}{/Control}");
  expect(r2.api.calls.some(c => c.name === "sessionCreate")).toBe(true);
  const r3 = await openDialog();
  await r3.user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
});
// S-CW-7
test("git error shows inline and keeps the dialog open", async () => {
  const { api, user } = await openDialog();
  api.failNext("sessionCreate", "fatal: a branch named x already exists");
  await submit(user);
  expect(screen.getByRole("alert")).toHaveTextContent("already exists");
  expect(screen.getByRole("dialog")).toBeInTheDocument();
});
test("Ctrl+N does not open while another overlay is open", async () => {
  const { user } = renderWithApi(<App />);
  useOverlayStore.getState().openOverlay("palette");
  await user.keyboard("{Control>}n{/Control}");
  expect(screen.queryByRole("dialog", { name: /Phiên mới|New session/ })).toBeNull();
});

// Extras beyond the plan.
test("Ctrl+N opens it for the current session's project, and not again while it is open", async () => {
  const { user } = renderWithApi(<App />);
  await screen.findByText("Xem song song");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  act(() => useUi.setState({ currentSessionId: "s-wait" }));
  await user.keyboard("{Control>}n{/Control}");
  expect(await screen.findByRole("dialog", { name: /Phiên mới/ })).toBeInTheDocument();
  expect(useUi.getState().createDialog).toEqual({ open: true, projectId: "b" });
  expect((screen.getByLabelText(/^Dự án/) as HTMLSelectElement).value).toBe("b");
  await user.keyboard("{Control>}n{/Control}");
  expect(screen.getAllByRole("dialog")).toHaveLength(1);
});

test("the form follows the settings: default agent and form, and the project that was asked for", async () => {
  const api = new FakeApi();
  api.seed.settings.default_agent = "codex";
  api.seed.settings.default_mode = "terminal";
  await openDialog({ projectId: "c" }, api);
  expect((screen.getByLabelText("Agent") as HTMLSelectElement).value).toBe("codex");
  expect(screen.getByRole("radio", { name: "Terminal" })).toHaveAttribute("aria-checked", "true");
  expect((screen.getByLabelText(/^Dự án/) as HTMLSelectElement).value).toBe("c");
  // the default agent is not offered as "Set as default" again
  expect(screen.queryByLabelText(/Đặt làm mặc định/)).toBeNull();
});

// S-CW-7
test("success: the session is stored, opened, its project expanded, the dialog closed, and the mode remembered", async () => {
  const { api, user } = await openDialog({ projectId: "b" });
  await user.click(screen.getByRole("radio", { name: "Terminal" }));
  await submit(user);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  const created = Object.values(useSessions.getState().byId).find(s => s.id.startsWith("new-s-"))!;
  expect(created).toMatchObject({ project_id: "b", mode: "terminal", state: "starting" });
  expect(useUi.getState()).toMatchObject({ currentSessionId: created.id, view: "chat" });
  expect(useUi.getState().openProjects.has("b")).toBe(true);
  expect(useUi.getState().createDialog).toEqual({ open: false });
  expect(api.calls.filter(c => c.name === "settingsSet").map(c => c.args[0])).toEqual([{ default_mode: "terminal" }]);
});

test("nothing is saved when the form and the settings agree", async () => {
  const { api, user } = await openDialog();
  await submit(user);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(api.calls.some(c => c.name === "settingsSet")).toBe(false);
});

test("a name is the title; the Smart tab turns an existing branch into a checkout and a ticket into the name", async () => {
  const api = new FakeApi();
  api.seed.projects[0]!.config.ticket_pattern = "STT-\\d+";
  const { user } = await openDialog({ projectId: "a" }, api);
  await user.type(nameInput(), "fix STT-69 total");
  await submit(user);
  expect(lastCreate(api)).toMatchObject({ name: "STT-69" });
  expect(lastCreate(api).branch).toBeUndefined();
  const again = await openDialog({ projectId: "a" }, api);
  await again.user.type(nameInput(), "feat/login");
  await submit(again.user);
  expect(lastCreate(api)).toMatchObject({ branch: "feat/login" });
  expect(lastCreate(api).name).toBeUndefined();
});

// S-CW-2
test("a group project shows its repos; the repo picked decides the branches and repo_id", async () => {
  const api = new FakeApi();
  const { user } = await openDialog({ projectId: "a" }, api);
  const repo = screen.getByLabelText("Repo");
  expect(within(repo).getAllByRole("option").map(o => o.textContent)).toEqual(["Repo · api", "Repo · mobile"]);
  expect(lastRepoBranchesCall(api)).toBe("a-api");
  await user.selectOptions(repo, "a-mobile");
  await waitFor(() => expect(lastRepoBranchesCall(api)).toBe("a-mobile"));
  await submit(user);
  expect(lastCreate(api)).toMatchObject({ repo_id: "a-mobile", base_ref: "develop" });
});
const lastRepoBranchesCall = (api: FakeApi) => api.calls.filter(c => c.name === "repoBranches").at(-1)?.args[0];

// S-CW-2
test("a single-repo project has no Repo picker; a folder project has no branch chip, no Branch tab and no branch name", async () => {
  const api = new FakeApi();
  api.seed.projects.push({ id: "f", name: "Notes", root_path: "C:\\notes", kind: "folder", color: "#475569", hidden: false, sort: 9, repos: [], config: { branch_prefix: "git_username", ticket_pattern: null, ledger: null, workflow: defaultProjectWorkflow() } });
  const { user } = await openDialog({ projectId: "b" }, api);
  expect(screen.queryByLabelText("Repo")).toBeNull();
  expect(screen.getByText(/Nhánh mới tách từ/)).toBeInTheDocument();
  await user.selectOptions(screen.getByLabelText(/^Dự án/), "f");
  expect(screen.queryByText(/Nhánh mới tách từ/)).toBeNull();
  expect(screen.queryByRole("tab", { name: /Nhánh/ })).toBeNull();
  await openAdvanced(user);
  expect(screen.queryByLabelText(/Tên nhánh/)).toBeNull();
  await submit(user);
  expect(lastCreate(api)).toMatchObject({ project_id: "f" });
  expect(lastCreate(api).base_ref).toBeUndefined();
});

test("changing the project resets the parent to none and lists only that project's sessions", async () => {
  const { user } = await openDialog();
  await openAdvanced(user);
  const parent = screen.getByLabelText(/Phiên cha/) as HTMLSelectElement;
  expect(within(parent).getAllByRole("option").map(o => o.getAttribute("value"))).toEqual(["", "s-a1", "s-a2", "s-a3", "s-run"]);
  await user.selectOptions(parent, "s-run");
  await user.selectOptions(screen.getByLabelText(/^Dự án/), "b");
  expect((screen.getByLabelText(/Phiên cha/) as HTMLSelectElement).value).toBe("");
  expect(within(screen.getByLabelText(/Phiên cha/)).getAllByRole("option").map(o => o.getAttribute("value"))).toEqual(["", "s-wait", "s-perm"]);
});

test("a prefilled parent opens Advanced with it picked, and a prefilled name fills the input", async () => {
  const { api, user } = await openDialog({ projectId: "a", parentId: "s-a1", name: "STT-7" });
  expect((screen.getByLabelText(/Phiên cha/) as HTMLSelectElement).value).toBe("s-a1");
  expect(nameInput()).toHaveValue("STT-7");
  await submit(user);
  expect(lastCreate(api)).toMatchObject({ parent_id: "s-a1", name: "STT-7" });
});

test("while a host is picked in the sidebar the session starts on it", async () => {
  const api = new FakeApi();
  api.seed.hosts.find(h => h.id === "wsl:Ubuntu")!.enabled = false; // a switched-off WSL host is not offered
  api.seed.hosts.push({ id: "wsl:Debian", kind: "wsl", name: "Debian", distro: "Debian", enabled: true, target: null, work_root: "/srv/worktrees" });
  await api.hostSetRepoPath("wsl:Debian", "a-api", "/srv/repos/api");
  api.seed.monitorSnapshots.push({ ...api.seed.monitorSnapshots[0]!, host_id: "wsl:Debian", state: "running" });
  const r = renderWithApi(<CreateWorktreeDialog />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useUi.setState({ hostFilter: "wsl:Debian" });
    useUi.getState().openCreate({ projectId: "a" });
  });
  await waitFor(() => expect(screen.getByRole("button", { name: /^Tạo/ })).toBeEnabled());
  const host = screen.getByLabelText(/Chạy trên/) as HTMLSelectElement;
  expect(within(host).getAllByRole("option").map(o => o.textContent)).toEqual(["Máy này", "Debian"]); // the disabled WSL host is not offered
  expect(host.value).toBe("wsl:Debian");
  await submit(r.user);
  expect(lastCreate(api).host_id).toBe("wsl:Debian");
});

test("the Project option and + suspend the draft until Add project closes or returns a project", async () => {
  const api = new FakeApi();
  const { user } = await openDialog({ projectId: "a" }, api);
  await user.selectOptions(screen.getByLabelText(/^Dự án/), "__add");
  expect(useUi.getState().dialog).toEqual({ kind: "addProject", returnTo: "createWorktree" });
  expect(screen.queryByRole("dialog", { hidden: true })).toBeNull();
  act(() => useUi.getState().closeDialog());
  expect(screen.getByLabelText(/^Dự án/)).toHaveValue("a");
  await user.click(screen.getByRole("button", { name: "Thêm dự án" }));
  expect(useUi.getState().dialog).toEqual({ kind: "addProject", returnTo: "createWorktree" });
  // M1's App code reopens the dialog with the new project (`projectsAdded`): the form follows
  act(() => {
    useUi.getState().closeDialog();
    useUi.getState().openCreate({ projectId: "c" });
  });
  expect((screen.getByLabelText(/^Dự án/) as HTMLSelectElement).value).toBe("c");
});

test("the gear closes the dialog and opens Settings on Agents", async () => {
  const { user } = await openDialog();
  await user.click(screen.getByRole("button", { name: /Mở cài đặt agent/ }));
  expect(useUi.getState()).toMatchObject({ view: "settings", settingsSection: "agents" });
  expect(useUi.getState().createDialog).toEqual({ open: false });
});

test("English: the same fields, labelled in English", async () => {
  setLanguage("en");
  const { user } = await openDialog();
  expect(screen.getByRole("dialog", { name: "New session" })).toBeInTheDocument();
  expect(screen.getByRole("tab", { name: "Smart" })).toHaveAttribute("aria-selected", "true");
  expect(screen.getByRole("radio", { name: "Chat" })).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: /Advanced/ }));
  expect(screen.getByLabelText("Parent session")).toBeInTheDocument();
  expect(screen.getByPlaceholderText("feature/my-branch")).toBeInTheDocument();
});

// S-CW-7
test("while the session is being made Create shows it and a second Ctrl+Enter does nothing", async () => {
  const api = new FakeApi();
  const { user } = await openDialog({ projectId: "a" }, api);
  const real = api.sessionCreate.bind(api);
  let started = 0;
  let release = () => {};
  const gate = new Promise<void>(resolve => (release = resolve));
  api.sessionCreate = async input => {
    started++;
    await gate;
    return real(input);
  };
  await user.keyboard("{Control>}{Enter}{Enter}{/Control}");
  expect(started).toBe(1);
  expect(screen.getByRole("button", { name: /Đang tạo/ })).toBeDisabled();
  await act(async () => release());
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(started).toBe(1);
});

// S-CW-1: P7 updates the form width to the shared 480px size.
test("the dialog is a 480 px form modal", async () => {
  await openDialog();
  expect(screen.getByRole("dialog")).toHaveStyle({ width: "480px" });
});

// S-CW-3, S-CW-4: naming uses tabs; session mode uses the shared segmented control.
test("P7 uses naming tabs, segmented session mode and primitive native fields", async () => {
  const { user } = await openDialog();
  const lists = screen.getAllByRole("tablist");
  expect(lists).toHaveLength(1);
  for (const list of lists) expect(list).toHaveClass("tabs", "tabs-sm");
  expect(screen.getByRole("radiogroup")).toHaveClass("settings-segmented");
  expect(screen.getByLabelText(/^Dự án/)).toHaveClass("select");
  expect(nameInput()).toHaveClass("input");
  const smart = screen.getByRole("tab", { name: "Thông minh" });
  smart.focus();
  await user.keyboard("{ArrowRight}");
  expect(screen.getByRole("tab", { name: "Nhánh" })).toHaveFocus();
  expect(screen.getByRole("tab", { name: "Nhánh" })).toHaveAttribute("aria-selected", "true");
});

// S-CW-3; CEO 09:22 #4 and #5: "Tạo từ" has one control (the naming tabs), the base branch is a native select in Advanced,
// the agent select spans the column like every other select, and the Advanced toggle sits on the label edge. M20-T20: the toggle's FILLED box
// sits on that edge (a ghost button draws --fill in the Mac look; pulled 10 px out of the column, the dialog body cut its left side).
test("Tạo từ has one control; the base branch lives in Advanced; widths and edges follow the column", async () => {
  const { user } = await openDialog();
  const label = screen.getByText("Tạo từ").closest(".cw-lab")!;
  expect(within(label as HTMLElement).queryByRole("button")).toBeNull();
  expect(screen.getByText("Nhánh mới tách từ develop. Đổi trong Nâng cao.")).toHaveClass("cw-help");
  expect(screen.queryByRole("combobox", { name: "Nhánh gốc" })).toBeNull();
  await user.click(screen.getByRole("button", { name: /^Nâng cao/ }));
  const base = screen.getByRole("combobox", { name: "Nhánh gốc" });
  expect(base.tagName).toBe("SELECT");
  expect(base).toHaveValue("develop");
  expect(css).not.toContain(".cw-source");
  expect(css).toMatch(/\.cw-agrow\s*\{[^}]*flex-direction:\s*column/);
  expect(/\.cw-adv\s*\{([^}]*)\}/.exec(css)?.[1]).not.toMatch(/margin[\w-]*:\s*(-\d|calc\([^;]*\*\s*-1)/);
  expect(css).toMatch(/\.cw-field > \.cw-tabs\s*\{[^}]*grid-auto-columns:\s*1fr/);
  expect(css).toMatch(/\.cw-submit\s*\{\s*width:\s*224px/);
});
