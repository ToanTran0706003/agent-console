import { expect, test } from "vitest";
import { FakeApi } from "./fake";

// The seed hosts are what the sidebar tests rely on (M1-T06): this computer, and a WSL distro that is not set up.
test("seed hosts: this computer is enabled, Ubuntu is not; detect finds nothing new", async () => {
  const api = new FakeApi();
  expect((await api.hostsList()).map(h => [h.id, h.kind, h.name, h.enabled])).toEqual([
    ["local", "local", "DESKTOP-DEMO", true],
    ["wsl:Ubuntu", "wsl", "Ubuntu", false],
  ]);
  expect(await api.hostsDetect()).toEqual(await api.hostsList());
});

// What the core rejects as an SSH alias or a container name (`hosts::valid_target`, M11-T14): the fake says no to the same.
const BAD_TARGETS = ["-oProxyCommand=x", "a b", "a;b", "a|b", "a&b", "a$b", "a`b", "a'b", 'a"b', "a\nb", "a\n", "a\0b", "a/b", "a\\b", "", "a".repeat(65), "caf\u00e9", ".a"];

// S-VM-8
test("fake_hosts_add_ssh_and_docker", async () => {
  const api = new FakeApi();
  const ssh = await api.hostsAddSsh("build-box");
  expect(ssh).toEqual({ id: "ssh:build-box", kind: "ssh", name: "build-box", distro: null, enabled: true, target: "build-box", work_root: null });
  const docker = await api.hostsAddDocker("web.1");
  expect(docker).toEqual({ id: "docker:web.1", kind: "docker", name: "web.1", distro: null, enabled: true, target: "web.1", work_root: null });
  // what was returned is what the list holds
  const list = await api.hostsList();
  expect(list.map(h => h.id)).toEqual(["local", "wsl:Ubuntu", "ssh:build-box", "docker:web.1"]);
  expect(list.at(-2)).toEqual(ssh);
  expect(list.at(-1)).toEqual(docker);
  // the caller cannot change the stored host through the returned object
  ssh.enabled = false;
  expect((await api.hostsList()).find(h => h.id === "ssh:build-box")?.enabled).toBe(true);
  // the same alias twice is refused, and nothing changes; an alias and a container of one name are two hosts
  await expect(api.hostsAddSsh("build-box")).rejects.toThrow(/already/);
  await expect(api.hostsAddDocker("web.1")).rejects.toThrow(/already/);
  await api.hostsAddDocker("build-box");
  expect((await api.hostsList()).map(h => h.id)).toEqual(["local", "wsl:Ubuntu", "ssh:build-box", "docker:web.1", "docker:build-box"]);
  expect(api.calls.filter(c => c.name === "hostsAddSsh")).toHaveLength(2);
});

// S-VM-8
test("fake_hosts_reject_bad_targets", async () => {
  const api = new FakeApi();
  for (const bad of BAD_TARGETS) {
    await expect(api.hostsAddSsh(bad), JSON.stringify(bad)).rejects.toThrow();
    await expect(api.hostsAddDocker(bad), JSON.stringify(bad)).rejects.toThrow();
  }
  for (const ok of ["ubuntu", "my-box.lan", "user@host", "a", "a".repeat(64)]) {
    await expect(api.hostsAddSsh(ok), ok).resolves.toMatchObject({ id: `ssh:${ok}`, target: ok });
  }
  // a refused alias leaves no host, and its text is not repeated (a control character must not travel back)
  expect((await api.hostsList()).length).toBe(2 + 5);
  const error = await api.hostsAddSsh("a\nb").catch((e: Error) => e.message);
  expect(error).not.toMatch(/[\u0000-\u001f]/);
});

// S-VM-8
test("fake_host_update_enables_and_sets_the_work_folder", async () => {
  const api = new FakeApi();
  await api.hostsAddSsh("box");
  expect(await api.hostUpdate("ssh:box", {})).toMatchObject({ enabled: true, work_root: null });
  expect(await api.hostUpdate("ssh:box", { enabled: false })).toMatchObject({ enabled: false, work_root: null });
  // a key that is left out stays; the value is stored
  const withFolder = await api.hostUpdate("ssh:box", { work_root: "/home/dev/work" });
  expect(withFolder).toMatchObject({ id: "ssh:box", kind: "ssh", enabled: false, work_root: "/home/dev/work", target: "box" });
  expect((await api.hostsList()).find(h => h.id === "ssh:box")).toEqual(withFolder);
  // null clears it
  expect(await api.hostUpdate("ssh:box", { enabled: true, work_root: null })).toMatchObject({ enabled: true, work_root: null });
  // a WSL distro takes a work folder too
  expect(await api.hostUpdate("wsl:Ubuntu", { enabled: true, work_root: "/home/dev/ac" })).toMatchObject({ kind: "wsl", distro: "Ubuntu", enabled: true, work_root: "/home/dev/ac" });
});

// S-VM-8
test("fake_host_update_rejects_bad_folders_and_changes_nothing", async () => {
  const api = new FakeApi();
  await api.hostsAddDocker("ctr");
  await api.hostUpdate("docker:ctr", { work_root: "/srv/ok" });
  const tooLong = `/${"a".repeat(4096)}`;
  for (const bad of ["", "work", "./work", "~", "~/work", "C:\\work", "/", "//", "/./", "/a/../b", "/..", "/a/..", "/a\0b", "/a\nb", "/a\rb", "/a\tb", tooLong]) {
    await expect(api.hostUpdate("docker:ctr", { enabled: false, work_root: bad }), JSON.stringify(bad)).rejects.toThrow();
    const stored = (await api.hostsList()).find(h => h.id === "docker:ctr");
    expect(stored, JSON.stringify(bad)).toMatchObject({ enabled: true, work_root: "/srv/ok" });
  }
  for (const ok of ["/home/dev/work", "/home/dev/work/", "/srv/with space", "/a/..b", "/a/b..", `/${"a".repeat(4095)}`]) {
    await expect(api.hostUpdate("docker:ctr", { work_root: ok }), ok.slice(0, 40)).resolves.toMatchObject({ work_root: ok });
  }
  // this computer has no work folder (clearing nothing is fine), and an unknown host is an error
  await expect(api.hostUpdate("local", { work_root: "/home/x" })).rejects.toThrow();
  await expect(api.hostUpdate("local", { work_root: null })).resolves.toMatchObject({ id: "local", work_root: null });
  await expect(api.hostUpdate("ssh:nope", { enabled: false })).rejects.toThrow(/not found/);
});

// S-VM-8: this computer is always on (the core refuses the same patch); any other host can be switched off.
test("fake_host_update_keeps_this_computer_on", async () => {
  const api = new FakeApi();
  await expect(api.hostUpdate("local", { enabled: false })).rejects.toThrow(/always on/);
  await expect(api.hostUpdate("local", { enabled: false, work_root: null })).rejects.toThrow(/always on/);
  expect((await api.hostsList()).find(h => h.id === "local")?.enabled).toBe(true);
  // switching it on, or leaving it alone, is not a change
  await expect(api.hostUpdate("local", { enabled: true })).resolves.toMatchObject({ id: "local", enabled: true });
  await expect(api.hostUpdate("local", {})).resolves.toMatchObject({ id: "local", enabled: true });
  // a distro or a remote host is the user's to switch off
  await api.hostUpdate("wsl:Ubuntu", { enabled: true });
  await expect(api.hostUpdate("wsl:Ubuntu", { enabled: false })).resolves.toMatchObject({ id: "wsl:Ubuntu", enabled: false });
});

// S-VM-8
test("fake_ssh_aliases", async () => {
  const api = new FakeApi();
  expect(await api.sshAliases()).toEqual(["build-box", "staging"]);
  // a copy: changing the answer does not change the next one
  (await api.sshAliases()).push("x");
  expect(await api.sshAliases()).toEqual(["build-box", "staging"]);
  api.seed.sshAliases = [];
  expect(await api.sshAliases()).toEqual([]);
  expect(api.calls.filter(c => c.name === "sshAliases")).toHaveLength(4);
});
