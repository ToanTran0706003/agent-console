import { act, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { defaultSeed } from "../../ipc/seed";
import { useHosts } from "../../state/hosts";
import { renderWithApi } from "../../test/render";
import { HostPanel } from "./HostPanel";

beforeEach(() => setLanguage("en"));

// S-VI-12
it.each([
  ["local", "version", true, false],
  ["local", "host", true, false],
  ["local", "none", false, false],
  ["local", "config only", false, false],
  ["wsl", "version", false, true],
  ["ssh", "version", false, true],
  ["docker", "version", false, false],
] as const)("host_panel_has_ssh_wsl_backup_tabs: %s / %s", async (kind, evidence, hasWsl, hasDisk) => {
  const seed = defaultSeed();
  if (evidence !== "version") seed.localHostInfo.wsl_version = null;
  if (evidence === "none" || evidence === "config only") {
    seed.hosts = seed.hosts.filter(host => host.kind !== "wsl");
    seed.localHostInfo.wslconfig = null;
  }
  if (evidence === "config only") seed.localHostInfo.wslconfig = { memory_mb: 4096, processors: null, swap_mb: null, networking_mode: null, localhost_forwarding: null };
  const local = seed.hosts.find(host => host.kind === "local")!;
  const host = kind === "local" ? local : {
    ...local, id: `${kind}:fixture`, kind, name: `${kind} fixture`, work_root: "/work",
  };
  if (kind !== "local") seed.hosts.push(host);
  const api = new FakeApi(seed);
  const { user } = renderWithApi(<HostPanel hostId={host.id} name={host.name} onClose={() => {}} />, api);
  act(() => useHosts.setState({ hosts: seed.hosts }));
  await waitFor(() => expect(api.calls.some(call => call.name === "monitorHistory")).toBe(true));
  if (kind === "local") await screen.findByText(seed.localHostInfo.os);
  expect(!!screen.queryByRole("tab", { name: "Disk" })).toBe(hasDisk);
  expect(!!screen.queryByRole("tab", { name: "SSH keys" })).toBe(kind === "local");
  expect(!!screen.queryByRole("tab", { name: "WSL distros" })).toBe(hasWsl);
  expect(!!screen.queryByRole("tab", { name: "Backups" })).toBe(kind === "local");
  expect(api.calls.some(call => call.name === "backupList")).toBe(false);
  if (kind === "local") {
    await user.click(screen.getByRole("tab", { name: "Backups" }));
    await waitFor(() => expect(api.calls.some(call => call.name === "backupList")).toBe(true));
    expect(screen.getByRole("tab", { name: "Backups" })).toHaveAttribute("aria-selected", "true");
  }
});

// S-VI-12
it.each(["local", "wsl", "ssh", "docker"] as const)("host_panel_local_is_as_wide_as_the_settings_column: %s", async kind => {
  const seed = defaultSeed();
  const local = seed.hosts.find(host => host.kind === "local")!;
  const host = kind === "local" ? local : { ...local, id: `${kind}:fixture`, kind, name: `${kind} fixture` };
  if (kind !== "local") seed.hosts.push(host);
  const api = new FakeApi(seed);
  renderWithApi(<HostPanel hostId={host.id} name={host.name} onClose={() => {}} />, api);
  act(() => useHosts.setState({ hosts: seed.hosts }));
  await waitFor(() => expect(screen.getByRole("dialog")).toHaveStyle({ width: kind === "local" ? "720px" : "520px" }));
});
