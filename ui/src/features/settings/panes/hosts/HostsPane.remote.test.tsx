import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { defaultSeed } from "../../../../ipc/seed";
import { renderWithApi } from "../../../../test/render";
import { HostsSection } from "./index";

beforeEach(() => setLanguage("en"));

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
  await user.click(row.getByRole("button", { name: "Save folder" }));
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
