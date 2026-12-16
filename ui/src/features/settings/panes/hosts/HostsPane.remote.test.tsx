import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage, t } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { defaultSeed } from "../../../../ipc/seed";
import { renderWithApi } from "../../../../test/render";
import { HostsSection } from "./index";
import { SettingsPage } from "../../../../next/Settings";

beforeEach(() => setLanguage("en"));

// S-VI-12
it("settings_wsl_link_is_disabled_without_wsl_evidence", async () => {
  const seed = defaultSeed();
  seed.hosts = seed.hosts.filter(host => host.kind !== "wsl");
  seed.localHostInfo.wsl_version = null;
  seed.localHostInfo.wslconfig = null;
  const { api } = renderHosts(new FakeApi(seed));
  await screen.findByText(seed.hosts[0]!.name, { exact: true });
  await waitFor(() => expect(api.calls.some(call => call.name === "hostInfo")).toBe(true));
  expect(screen.getByRole("button", { name: "Manage WSL distros" })).toBeDisabled();
});

// S-VI-12
it("settings_hosts_has_no_management_tools", async () => {
  const { api } = renderHosts();
  await screen.findByRole("group", { name: "Ubuntu" });
  expect(screen.getByRole("button", { name: "Manage SSH keys" })).toBeVisible();
  expect(screen.getByRole("button", { name: "Manage WSL distros" })).toBeVisible();
  expect(screen.getByRole("button", { name: "Manage backups" })).toBeVisible();
  expect(screen.queryByRole("button", { name: "Save folder" })).toBeNull();
  expect(api.calls.some(call => ["backupList", "sshKeyList", "wslDistros"].includes(call.name))).toBe(false);
});

// S-VI-12
it("all_host_rows_use_the_same_enabled_control_and_local_stays_enabled", async () => {
  const { api } = renderHosts();
  await screen.findByRole("group", { name: "Ubuntu" });
  const local = api.seed.hosts.find(host => host.kind === "local")!;
  const row = screen.getByText(local.name, { exact: true }).closest<HTMLElement>("[data-settings-row]")!;
  expect(within(row).getByRole("checkbox", { name: "Enabled" })).toBeChecked();
  expect(within(row).getByRole("checkbox", { name: "Enabled" })).toBeDisabled();
  expect(within(screen.getByRole("group", { name: "Ubuntu" })).getByRole("checkbox", { name: "Enabled" })).not.toBeDisabled();
});

// S-VI-12
it("folder_control_is_not_a_registry_row_and_keeps_accessible_feedback", async () => {
  const { user } = renderHosts();
  const folder = within(await screen.findByRole("group", { name: "Ubuntu" })).getByRole("textbox", { name: "Work folder" });
  expect(folder.closest("[data-settings-row]")).not.toHaveAttribute("data-row");
  expect(folder).toHaveAccessibleDescription(t("vm21.workFolderDescription"));
  await user.clear(folder);
  await user.type(folder, "relative");
  await user.tab();
  expect(folder).toHaveAttribute("aria-invalid", "true");
  expect(await screen.findByRole("alert")).toHaveTextContent(t("settings.look17.invalidFolder"));
  expect(folder).toHaveAccessibleDescription(`${t("vm21.workFolderDescription")} ${t("settings.look17.invalidFolder")}`);
});

// S-VI-12
it("folder_pending_save_keeps_focus_and_ignores_duplicate_enter_and_blur", async () => {
  const api = new FakeApi();
  const update = api.hostUpdate.bind(api);
  let finish!: () => Promise<void>;
  const save = vi.spyOn(api, "hostUpdate").mockImplementationOnce((id, patch) => new Promise(resolve => {
    finish = async () => resolve(await update(id, patch));
  }));
  const { user } = renderHosts(api);
  const folder = within(await screen.findByRole("group", { name: "Ubuntu" })).getByRole("textbox", { name: "Work folder" });
  await user.clear(folder);
  await user.type(folder, "/work\\kept");
  await user.keyboard("{Enter}");
  expect(save).toHaveBeenCalledTimes(1);
  expect(folder).toHaveFocus();
  expect(folder).not.toBeDisabled();
  await user.keyboard("{Enter}");
  fireEvent.blur(folder);
  expect(save).toHaveBeenCalledTimes(1);
  await act(async () => finish());
  await waitFor(() => expect(api.seed.hosts.find(host => host.id === "wsl:Ubuntu")!.work_root).toBe("/work\\kept"));
});

// S-VI-12
it("folder_refused_blur_keeps_focus_away_and_allows_explicit_enter_retry", async () => {
  const { api, user } = renderHosts();
  const host = api.seed.hosts.find(host => host.id === "wsl:Ubuntu")!;
  const old = host.work_root;
  const folder = within(await screen.findByRole("group", { name: "Ubuntu" })).getByRole("textbox", { name: "Work folder" });
  await user.clear(folder);
  await user.type(folder, "/work/retry-blur");
  api.failNext("hostUpdate", "Folder refused on blur");
  await user.tab();
  expect(await screen.findByRole("alert")).toHaveTextContent("Folder refused on blur");
  expect(folder).toHaveValue("/work/retry-blur");
  expect(folder).not.toHaveFocus();
  expect(host.work_root).toBe(old);
  const opener = screen.getByRole("button", { name: "Manage SSH keys" });
  await user.click(opener);
  expect(await screen.findByRole("tab", { name: "SSH keys" })).toHaveAttribute("aria-selected", "true");
  await user.keyboard("{Escape}");
  expect(opener).toHaveFocus();
  await user.click(folder);
  await user.keyboard("{Enter}");
  await waitFor(() => expect(api.seed.hosts.find(host => host.id === "wsl:Ubuntu")!.work_root).toBe("/work/retry-blur"));
});

// S-VI-12
it.each([
  ["en", "Work folder", "The work folder must be a full path that starts with /, for example /home/you/projects, without “..”."],
  ["vi", "Thư mục làm việc", "Thư mục làm việc phải là đường dẫn đầy đủ bắt đầu bằng /, ví dụ /home/ban/du-an, và không chứa “..”."],
] as const)("invalid_folder_uses_plain_instructions_in_%s", async (language, label, message) => {
  setLanguage(language);
  renderHosts();
  const folder = within(await screen.findByRole("group", { name: "Ubuntu" })).getByRole("textbox", { name: label });
  fireEvent.change(folder, { target: { value: "relative" } });
  fireEvent.blur(folder);
  expect(await screen.findByText(message)).toBeVisible();
});

// S-VI-12
it("settings_wsl_link_does_not_claim_not_detected_while_probe_is_pending", async () => {
  const seed = defaultSeed();
  seed.hosts = seed.hosts.filter(host => host.kind !== "wsl");
  const api = new FakeApi(seed);
  let finish!: () => void;
  vi.spyOn(api, "hostInfo").mockImplementationOnce(() => new Promise(resolve => {
    finish = () => resolve(seed.localHostInfo);
  }));
  renderHosts(api);
  await screen.findByText(seed.hosts[0]!.name, { exact: true });
  expect(screen.getByRole("button", { name: "Manage WSL distros" })).toBeDisabled();
  expect(screen.queryByText("WSL has not been detected on this computer.")).toBeNull();
  await act(async () => finish());
  await waitFor(() => expect(screen.getByRole("button", { name: "Manage WSL distros" })).not.toBeDisabled());
});

// S-VI-12
it("folder_saves_on_blur_when_valid", async () => {
  const { api, user } = renderHosts();
  const row = within(await screen.findByRole("group", { name: "Ubuntu" }));
  const folder = row.getByRole("textbox", { name: "Work folder" });
  await user.clear(folder);
  await user.type(folder, "/home/fixture/new-work");
  await user.tab();
  await waitFor(() => expect(api.calls).toContainEqual({ name: "hostUpdate", args: ["wsl:Ubuntu", { work_root: "/home/fixture/new-work" }] }));
  const writes = () => api.calls.filter(call => call.name === "hostUpdate");
  const count = writes().length;
  await user.click(folder);
  await user.keyboard("{Enter}");
  await user.tab();
  expect(writes()).toHaveLength(count);
  for (const invalid of ["/", "//", "/.", "relative", "/home/../etc", "/home/\u0001", "/home/\u0085", "/" + "é".repeat(2048)]) {
    fireEvent.change(folder, { target: { value: invalid } });
    fireEvent.blur(folder);
    expect(folder).toHaveAttribute("aria-invalid", "true");
    expect(writes()).toHaveLength(count);
  }
  fireEvent.change(folder, { target: { value: "/home/retry" } });
  api.failNext("hostUpdate", "Folder refused");
  await user.click(folder);
  await user.keyboard("{Enter}");
  expect(await screen.findByRole("alert")).toHaveTextContent("Folder refused");
  expect(folder).toHaveValue("/home/retry");
  expect(api.seed.hosts.find(host => host.id === "wsl:Ubuntu")!.work_root).toBe("/home/fixture/new-work");
  await user.keyboard("{Enter}");
  await waitFor(() => expect(api.seed.hosts.find(host => host.id === "wsl:Ubuntu")!.work_root).toBe("/home/retry"));
  await user.clear(folder);
  await user.keyboard("{Enter}");
  await waitFor(() => expect(api.seed.hosts.find(host => host.id === "wsl:Ubuntu")!.work_root).toBeNull());
});

// S-VI-12
it.each([
  ["double slash", "//work"], ["dot segment", "/./work"], ["backslash", "/work\\kept"],
  ["4096 UTF-8 bytes", "/" + "é".repeat(2047) + "a"],
])("folder_accepts_backend_valid_absolute_path: %s", async (_case, value) => {
  const { api } = renderHosts();
  const folder = within(await screen.findByRole("group", { name: "Ubuntu" })).getByRole("textbox", { name: "Work folder" });
  fireEvent.change(folder, { target: { value } });
  fireEvent.blur(folder);
  await waitFor(() => expect(api.seed.hosts.find(host => host.id === "wsl:Ubuntu")!.work_root).toBe(value));
});

// S-VI-12
it.each([
  ["Manage SSH keys", "SSH keys"],
  ["Manage WSL distros", "WSL distros"],
  ["Manage backups", "Backups"],
])("settings_link_opens_the_tab: %s", async (link, tab) => {
  const { user } = renderWithApi(<SettingsPage initialSection="hosts" />);
  const opener = await screen.findByRole("button", { name: link });
  await user.click(opener);
  expect(await screen.findByRole("tab", { name: tab })).toHaveAttribute("aria-selected", "true");
  await user.keyboard("{Escape}");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(opener).toHaveFocus();
  expect(screen.getByRole("heading", { name: "Hosts" })).toBeVisible();
});

function renderHosts(api = new FakeApi()) {
  return renderWithApi(<HostsSection visible={() => true} />, api);
}

it.each([
  ["en", "Add SSH host", "Experimental"],
  ["vi", "Thêm máy chủ SSH", "Thử nghiệm"],
] as const)("labels remote host setup as experimental in %s", async (language, sshButton, experimental) => {
  setLanguage(language);
  renderHosts();
  const wsl = await screen.findByRole("group", { name: "Ubuntu" });
  const addRow = screen.getByRole("button", { name: sshButton }).closest<HTMLElement>("[data-settings-row]")!;
  expect(within(addRow).getByText(experimental, { exact: false })).toBeVisible();
  expect(within(wsl).getByText(experimental, { exact: false })).toBeVisible();
});

// S-VM-8
it("enables a detected WSL distro and saves its work folder", async () => {
  const seed = defaultSeed();
  seed.hosts.find(host => host.id === "wsl:Ubuntu")!.enabled = false;
  seed.hosts.find(host => host.id === "wsl:Ubuntu")!.work_root = null;
  const { api, user } = renderHosts(new FakeApi(seed));
  const row = within(await screen.findByRole("group", { name: "Ubuntu" }));
  await user.click(row.getByRole("checkbox", { name: "Enabled" }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "hostUpdate", args: ["wsl:Ubuntu", { enabled: true }] }));
  const folder = row.getByRole("textbox", { name: "Work folder" });
  await user.type(folder, "/home/fixture/work");
  await user.tab();
  await waitFor(() => expect(api.calls).toContainEqual({ name: "hostUpdate", args: ["wsl:Ubuntu", { work_root: "/home/fixture/work" }] }));
});

// S-VM-8
it("adds an SSH alias and offers only running Docker containers", async () => {
  const seed = defaultSeed();
  seed.localHostInfo.docker = { engine_cpus: null, engine_mem_mb: null, containers: [{ name: "web-fixture", cpu_limit: null, mem_limit_mb: null }] };
  const { api, user } = renderHosts(new FakeApi(seed));
  await user.click(screen.getByRole("button", { name: "Add SSH host" }));
  await user.selectOptions(await screen.findByRole("combobox", { name: "SSH alias" }), "build-box");
  await user.click(screen.getByRole("button", { name: "Add host" }));
  expect(await screen.findByRole("group", { name: "build-box" })).toBeInTheDocument();
  expect(api.calls).toContainEqual({ name: "hostsAddSsh", args: ["build-box"] });

  await user.click(screen.getByRole("button", { name: "Add Docker container" }));
  const select = await screen.findByRole("combobox", { name: "Running container" });
  expect(within(select).queryByRole("option", { name: "stopped-fixture" })).toBeNull();
  await user.selectOptions(select, "web-fixture");
  await user.click(screen.getByRole("button", { name: "Add host" }));
  expect(api.calls).toContainEqual({ name: "hostsAddDocker", args: ["web-fixture"] });
});

// S-VM-9
it("runs preflight on click and displays why a host is unready", async () => {
  const fixtureApi = new FakeApi();
  fixtureApi.seed.hosts.find(host => host.id === "wsl:Ubuntu")!.work_root = null;
  const { api, user } = renderHosts(fixtureApi);
  const row = within(await screen.findByRole("group", { name: "Ubuntu" }));
  expect(api.calls.some(call => call.name === "hostPreflight")).toBe(false);
  await user.click(row.getByRole("button", { name: "Check host" }));
  expect(await row.findByText("Set a work folder first.")).toBeInTheDocument();
  expect(api.calls).toContainEqual({ name: "hostPreflight", args: ["wsl:Ubuntu"] });
});

// S-VM-8
it("removes a configured host from the list", async () => {
  const api = new FakeApi();
  const host = await api.hostsAddSsh("build-box");
  const { user } = renderHosts(api);
  const row = within(await screen.findByRole("group", { name: "build-box" }));
  await user.click(row.getByRole("button", { name: "Remove host" }));
  await waitFor(() => expect(screen.queryByRole("group", { name: "build-box" })).toBeNull());
  expect(api.calls).toContainEqual({ name: "hostRemove", args: [host.id] });
});
