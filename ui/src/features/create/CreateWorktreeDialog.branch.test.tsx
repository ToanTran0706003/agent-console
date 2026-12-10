// S-CW-10: "Branch for this worktree": when the branch the dialog would use already exists, it offers a new branch or the existing one.
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import type { CreateSessionInput } from "../../bindings/CreateSessionInput";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { CreateWorktreeDialog } from "./CreateWorktreeDialog";
import { defaultProjectWorkflow } from "../../ipc/seed";

// These type into a real form and some take 3 s alone; in the whole suite, with every worker busy, 5 s was not always enough.
vi.setConfig({ testTimeout: 20_000 });

type User = ReturnType<typeof renderWithApi>["user"];

const lastCreate = (api: FakeApi) => api.calls.filter(c => c.name === "sessionCreate").at(-1)!.args[0] as CreateSessionInput;
const created = (api: FakeApi) => api.calls.filter(c => c.name === "sessionCreate").length;
const nameInput = () => screen.getByLabelText(/Tạo từ|Create from/i);
const submit = (user: User) => user.click(screen.getByRole("button", { name: /^(Tạo|Create)/ }));
const tab = (user: User, name: string) => user.click(screen.getByRole("tab", { name }));
const group = () => screen.findByRole("group", { name: /Nhánh cho phiên này|Branch for this session/ });
const noGroup = () => screen.queryByRole("group", { name: /Nhánh cho phiên này|Branch for this session/ });

/** The dialog alone, with the stores `App` would have loaded, open for project `a`, its branches arrived. */
async function openDialog(api = new FakeApi()) {
  cleanup();
  const r = renderWithApi(<CreateWorktreeDialog />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    useUi.getState().openCreate({ projectId: "a" });
  });
  await screen.findByText(/(?:Nhánh mới tách từ|The new branch starts from) develop/);
  return r;
}

/** `api` where a session named `same` was made and deleted without its branch: `demo/same` exists, checked out nowhere. */
async function apiWithLeftBranch() {
  const api = new FakeApi();
  const first = await api.sessionCreate({ project_id: "a", name: "same", agent: "claude", mode: "chat" } as CreateSessionInput);
  await api.sessionDelete(first.id, false);
  api.calls.length = 0;
  return api;
}

test("a name whose branch is taken offers New branch or Existing branch; New is on and Create sends the free name", async () => {
  const { api, user } = await openDialog();
  await tab(user, "Tên");
  await user.type(nameInput(), "Sửa lỗi đơn hàng");
  const box = await group();
  const radios = within(box).getAllByRole("radio");
  expect(radios.map(r => r.getAttribute("aria-checked") ?? String((r as HTMLInputElement).checked))).toEqual(["true", "false"]);
  expect(within(box).getByRole("radio", { name: "Nhánh mới" })).toBeChecked();
  expect(within(box).getByRole("radio", { name: "Nhánh có sẵn" })).not.toBeChecked();
  expect(box).toHaveTextContent("Tạo một nhánh cục bộ mới");
  expect(box).toHaveTextContent("Commit mới sẽ nằm trên nhánh này.");
  expect(box).toHaveTextContent("demo/sua-loi-don-hang"); // says which branch is taken
  expect(within(box).getByLabelText("Tên nhánh mới")).toHaveAttribute("placeholder", "Tên tự động");
  await submit(user);
  expect(lastCreate(api)).toMatchObject({ name: "Sửa lỗi đơn hàng", branch: "demo/sua-loi-don-hang-2" });
});

test("Existing branch checks out the branch a deleted session left behind and keeps the name as the title", async () => {
  const api = await apiWithLeftBranch();
  const { user } = await openDialog(api);
  await tab(user, "Tên");
  await user.type(nameInput(), "same");
  const box = await group();
  await user.click(within(box).getByRole("radio", { name: "Nhánh có sẵn" }));
  expect(within(box).queryByLabelText("Tên nhánh mới")).toBeNull(); // the name field belongs to New branch
  expect(screen.getByRole("button", { name: /^Tạo/ })).toBeEnabled();
  await submit(user);
  expect(lastCreate(api)).toMatchObject({ name: "same", branch: "demo/same" });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(Object.values(useSessions.getState().byId).find(s => s.id.startsWith("new-s-"))).toMatchObject({ title: "same", worktree: { branch: "demo/same" } });
});

test("an existing branch that another worktree has checked out shows git's reason and keeps Create off for that choice", async () => {
  const { api, user } = await openDialog();
  await tab(user, "Tên");
  await user.type(nameInput(), "Sửa lỗi đơn hàng");
  const box = await group();
  const existing = within(box).getByRole("radio", { name: "Nhánh có sẵn" });
  // New branch needs no reason
  expect(box).not.toHaveTextContent("C:\\code\\project-a\\.worktrees\\api\\sua-loi-don-hang");
  await user.click(existing);
  expect(box).toHaveTextContent("C:\\code\\project-a\\.worktrees\\api\\sua-loi-don-hang");
  expect(box).toHaveTextContent(/Nhánh .* đang checkout/);
  expect(existing).toHaveAccessibleDescription(/C:\\code\\project-a\\\.worktrees\\api\\sua-loi-don-hang/);
  const create = screen.getByRole("button", { name: /^Tạo/ });
  expect(create).toBeDisabled();
  await user.keyboard("{Control>}{Enter}{/Control}"); // the shortcut honours it too
  expect(created(api)).toBe(0);
  await user.click(within(box).getByRole("radio", { name: "Nhánh mới" }));
  expect(create).toBeEnabled();
  await submit(user);
  expect(created(api)).toBe(1);
});

test("a branch name typed for New branch is sent as it is; one that exists blocks Create with its reason", async () => {
  const { api, user } = await openDialog();
  await tab(user, "Tên");
  await user.type(nameInput(), "Sửa lỗi đơn hàng");
  const box = await group();
  const field = within(box).getByLabelText("Tên nhánh mới");
  await user.type(field, "feat/login");
  expect(within(box).getByText("Đã có nhánh tên feat/login.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^Tạo/ })).toBeDisabled();
  await user.clear(field);
  await user.type(field, "demo/lam-lai");
  expect(within(box).queryByText(/Đã có nhánh tên/)).toBeNull();
  await submit(user);
  expect(lastCreate(api)).toMatchObject({ name: "Sửa lỗi đơn hàng", branch: "demo/lam-lai" });
});

test("a branch typed in the Branch tab that exists offers the same choice with Existing on; New branches from the base chosen", async () => {
  const { api, user } = await openDialog();
  await tab(user, "Nhánh");
  expect(screen.queryByText(/Nhánh mới tách từ/)).toBeNull(); // the base is for a new branch
  await user.type(nameInput(), "feat/login");
  const box = await group();
  expect(within(box).getByRole("radio", { name: "Nhánh có sẵn" })).toBeChecked();
  await submit(user);
  expect(lastCreate(api)).toMatchObject({ branch: "feat/login" });
  expect(lastCreate(api).name).toBeUndefined();
  // the same again, with New branch: the free name, branched from the chip's base
  const again = await openDialog(api);
  await tab(again.user, "Nhánh");
  await again.user.type(nameInput(), "feat/login");
  const box2 = await group();
  await again.user.click(within(box2).getByRole("radio", { name: "Nhánh mới" }));
  await again.user.click(screen.getByRole("button", { name: /^Nâng cao/ }));
  await again.user.selectOptions(screen.getByRole("combobox", { name: "Nhánh gốc" }), "main");
  await submit(again.user);
  expect(lastCreate(api)).toMatchObject({ branch: "feat/login-2", base_ref: "main" });
});

test("the Smart tab treats a typed branch name the same way", async () => {
  const { api, user } = await openDialog();
  await user.type(nameInput(), "feat/login");
  const box = await group();
  expect(within(box).getByRole("radio", { name: "Nhánh có sẵn" })).toBeChecked();
  await submit(user);
  expect(lastCreate(api)).toMatchObject({ branch: "feat/login" });
});

test("a free branch, an empty form and a folder project show no choice, and the plan is not asked for an empty form", async () => {
  const api = new FakeApi();
  api.seed.projects.push({ id: "f", name: "Notes", root_path: "C:\\notes", kind: "folder", color: "#475569", hidden: false, sort: 9, repos: [], config: { branch_prefix: "git_username", ticket_pattern: null, ledger: null, workflow: defaultProjectWorkflow() } });
  const { user } = await openDialog(api);
  expect(noGroup()).toBeNull();
  await user.type(nameInput(), "một tên chưa có nhánh");
  await waitFor(() => expect(api.calls.some(c => c.name === "sessionBranchPlan")).toBe(true));
  await act(async () => {});
  expect(noGroup()).toBeNull();
  await user.clear(nameInput());
  await user.type(nameInput(), "Sửa lỗi đơn hàng");
  await group();
  await user.clear(nameInput()); // the choice goes with the text
  await waitFor(() => expect(noGroup()).toBeNull());
  await user.type(nameInput(), "Sửa lỗi đơn hàng");
  await group();
  await user.selectOptions(screen.getByLabelText(/^Dự án/), "f"); // a folder has no branch
  await waitFor(() => expect(noGroup()).toBeNull());
});

test("Create pressed before the plan arrived asks first: a taken branch shows the choice instead of an error", async () => {
  const { api, user } = await openDialog();
  await tab(user, "Tên");
  // The name goes in and Create is pressed in one synchronous stretch, so nothing can run between them, not even the 250 ms delay before the plan
  // is asked for, however slow the machine is. With `user.type` and a second `user.keyboard` call a loaded machine let that delay pass: the plan had
  // arrived, Create went ahead and the dialog closed.
  fireEvent.change(nameInput(), { target: { value: "Sửa lỗi đơn hàng" } });
  fireEvent.keyDown(nameInput(), { key: "Enter", ctrlKey: true });
  await group();
  expect(created(api)).toBe(0);
  expect(screen.queryByRole("alert")).toBeNull();
  await submit(user);
  expect(lastCreate(api)).toMatchObject({ branch: "demo/sua-loi-don-hang-2" });
});

test("a plan that cannot be had leaves the form as it was: Create goes ahead and git answers", async () => {
  const api = new FakeApi();
  api.sessionBranchPlan = () => Promise.reject(new Error("git is not installed"));
  const { user } = await openDialog(api);
  await tab(user, "Tên");
  await user.type(nameInput(), "x");
  await submit(user);
  expect(lastCreate(api)).toMatchObject({ name: "x" });
  expect(lastCreate(api).branch).toBeUndefined();
});

test("English: the group, both choices, their help and the name field", async () => {
  setLanguage("en");
  const { user } = await openDialog();
  await tab(user, "Name");
  await user.type(nameInput(), "Sửa lỗi đơn hàng");
  const box = await screen.findByRole("group", { name: "Branch for this session" });
  expect(within(box).getByRole("radio", { name: "New branch" })).toBeChecked();
  expect(box).toHaveTextContent("Create a new local branch");
  expect(box).toHaveTextContent("New commits go on this branch.");
  expect(within(box).getByLabelText("New branch name")).toHaveAttribute("placeholder", "Automatic name");
  await user.click(within(box).getByRole("radio", { name: "Existing branch" }));
  expect(box).toHaveTextContent(/Branch .* is checked out/);
});

// S-CW-10
test("a remote-only branch says it works on a local branch that tracks it", async () => {
  setLanguage("en");
  const { api, user } = await openDialog();
  await tab(user, "Branch");
  await user.type(nameInput(), "origin/feature");
  const box = await screen.findByRole("group", { name: "Branch for this session" });
  const existing = within(box).getByRole("radio", { name: "Existing branch" });
  expect(existing).toBeChecked();
  expect(box).toHaveTextContent("Works on the local branch feature, which tracks origin/feature.");
  expect(box).not.toHaveTextContent("New commits go on this branch.");
  expect(existing).toHaveAccessibleDescription("Works on the local branch feature, which tracks origin/feature.");
  // the footer preview names the branch the session works on, not the remote one
  expect(document.querySelector(".cw-preview .prompt-branch")).toHaveTextContent(/^feature$/);
  await submit(user);
  expect(lastCreate(api)).toMatchObject({ branch: "origin/feature" });
});
