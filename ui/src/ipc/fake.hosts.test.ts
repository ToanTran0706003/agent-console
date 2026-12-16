import { useHosts } from "../state/hosts";
import { expect, test } from "vitest";
import { FakeApi } from "./fake";

// The seed hosts include an enabled WSL app host (S-OPS-3).
test("seed hosts: this computer and Ubuntu are enabled; detect finds nothing new", async () => {
  const api = new FakeApi();
  expect((await api.hostsList()).map(h => [h.id, h.kind, h.name, h.enabled])).toEqual([
    ["local", "local", "DESKTOP-DEMO", true],
    ["wsl:Ubuntu", "wsl", "Ubuntu", true],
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

// S-VM-9
// The shape of ARCHITECTURE §13.2, and the core's answers that need no process: an unknown host is an error, this computer
// has no preflight, a host with no work folder is not asked.
test("fake_host_preflight_shape", async () => {
  const api = new FakeApi();
  await api.hostsAddSsh("box");
  const failed = (reason: string) => ({
    ok: false, reachable: false, git: null, claude: null, codex: null,
    signed_in: { claude: null, codex: null }, tmux: null, free_disk_gb: null, reason,
  });
  expect(await api.hostPreflight("ssh:box")).toEqual(failed("no_work_root"));
  expect(await api.hostPreflight("local")).toEqual(failed("local_host"));
  await expect(api.hostPreflight("ssh:nope")).rejects.toThrow(/not found/);

  await api.hostUpdate("ssh:box", { work_root: "/home/dev/work" });
  const p = await api.hostPreflight("ssh:box");
  // every field of the type, and no other
  expect(Object.keys(p).sort()).toEqual(["claude", "codex", "free_disk_gb", "git", "ok", "reachable", "reason", "signed_in", "tmux"]);
  expect(Object.keys(p.signed_in).sort()).toEqual(["claude", "codex"]);
  expect(p.ok).toBe(true);
  expect(p.reachable).toBe(true);
  expect(p.reason).toBeNull();
  expect(typeof p.git).toBe("string");
  expect(typeof p.tmux).toBe("string");
  expect(typeof p.free_disk_gb).toBe("number");
  // The demo host has Claude signed in and no native Codex CLI.
  expect(p.claude).toEqual(expect.any(String));
  expect(p.codex).toBeNull();
  expect(p.signed_in).toEqual({ claude: true, codex: null });

  // a copy: changing the answer does not change the next one
  p.git = "x";
  expect((await api.hostPreflight("ssh:box")).git).not.toBe("x");
  // the seed is what a test changes to see another answer
  api.seed.hostPreflight = { ...api.seed.hostPreflight, ok: false, reason: "no_git", git: null };
  expect(await api.hostPreflight("ssh:box")).toMatchObject({ ok: false, reason: "no_git", git: null });
  expect(api.calls.filter(c => c.name === "hostPreflight")).toHaveLength(6);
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

// S-VM-12
// The listening ports of a remote host: the shape of ARCHITECTURE §13.2, sorted by port with one row each, and the core's answers
// that need no process (an unknown host and this computer are errors).
test("fake_host_ports_shape", async () => {
  const api = new FakeApi();
  await api.hostsAddSsh("box");
  const ports = await api.hostPorts("ssh:box");
  expect(ports.length).toBeGreaterThan(0);
  for (const p of ports) {
    expect(Object.keys(p).sort()).toEqual(["address", "port", "process"]);
    expect(Number.isInteger(p.port) && p.port >= 1 && p.port <= 65535).toBe(true);
    expect(typeof p.address).toBe("string");
    expect(p.process).toBeNull();
  }
  const numbers = ports.map(p => p.port);
  expect(numbers).toEqual([...new Set(numbers)].sort((a, b) => a - b));
  await expect(api.hostPorts("ssh:nope")).rejects.toThrow(/not found/);
  await expect(api.hostPorts("local")).rejects.toThrow(/remote/);
  // a copy: changing the answer does not change the next one
  ports.pop();
  expect(await api.hostPorts("ssh:box")).toHaveLength(numbers.length);
  expect(api.calls.filter(c => c.name === "hostPorts")).toHaveLength(4);
});

// S-VM-12
// "Mở" opens http://localhost:<port>. For SSH that is a local port on 127.0.0.1, the same one for the same remote port until the
// forward is stopped; for WSL the port itself; for Docker a published port only.
test("fake_port_forward_loopback", async () => {
  const api = new FakeApi();
  await api.hostsAddSsh("box");
  await api.hostsAddDocker("web.1");
  const isPort = (n: number) => Number.isInteger(n) && n >= 1 && n <= 65535;

  // SSH: a local port, the same one for the same remote port, another one for another remote port
  const a = await api.portForward("ssh:box", 8080);
  expect(isPort(a)).toBe(true);
  expect(await api.portForward("ssh:box", 8080)).toBe(a);
  const b = await api.portForward("ssh:box", 3000);
  expect(isPort(b)).toBe(true);
  expect(b).not.toBe(a);
  // stop resolves, also for a forward that is not there and for a host that is not there; the next forward is a new one
  await expect(api.portForwardStop("ssh:box", 8080)).resolves.toBeUndefined();
  await expect(api.portForwardStop("ssh:box", 8080)).resolves.toBeUndefined();
  await expect(api.portForwardStop("ssh:nope", 1)).resolves.toBeUndefined();
  expect(await api.portForward("ssh:box", 8080)).not.toBe(a);
  expect(await api.portForward("ssh:box", 3000)).toBe(b);

  // WSL: directly, the same number (the seed distro is switched off, like one that was only detected: switch it on first).
  // Docker: only a port that the container publishes
  await api.hostUpdate("wsl:Ubuntu", { enabled: true });
  expect(await api.portForward("wsl:Ubuntu", 5173)).toBe(5173);
  const published = (await api.hostPorts("docker:web.1"))[0]?.port ?? 0;
  expect(published).toBeGreaterThan(0);
  expect(await api.portForward("docker:web.1", published)).toBe(published);
  await expect(api.portForward("docker:web.1", 1)).rejects.toThrow(/publish/);

  // unknown host, this computer, and what is no port
  await expect(api.portForward("ssh:nope", 80)).rejects.toThrow(/not found/);
  await expect(api.portForward("local", 80)).rejects.toThrow(/remote/);
  for (const bad of [0, -1, 65536, 1.5, Number.NaN]) {
    await expect(api.portForward("ssh:box", bad), String(bad)).rejects.toThrow(/port/);
  }

  // a host that is switched off is refused, and switching it off ends its forwards: the next forward is a new one
  await api.hostUpdate("ssh:box", { enabled: false });
  await expect(api.portForward("ssh:box", 3000)).rejects.toThrow(/switched off/);
  await expect(api.hostPorts("ssh:box")).rejects.toThrow(/switched off/);
  await api.hostUpdate("ssh:box", { enabled: true });
  expect(await api.portForward("ssh:box", 3000)).not.toBe(b);
  expect(api.calls.filter(c => c.name === "portForwardStop")).toHaveLength(3);
});

// S-VM-13
// "Mở trong VS Code": the core's refusals that need no process (an unknown host, this computer, a host that is switched off, no
// work folder, a path that is not the work folder or under it) and a resolved promise for everything else. Nothing is opened.
test("fake_host_open_vscode", async () => {
  const api = new FakeApi();
  await api.hostsAddSsh("box");
  await api.hostsAddDocker("web.1");

  // no work folder yet: there is nothing for the path to be under
  await expect(api.hostOpenVscode("ssh:box", "/srv/w")).rejects.toThrow(/work folder/);
  await api.hostUpdate("ssh:box", { work_root: "/srv/w" });

  // the work folder itself and what is under it, compared as normalized segments
  for (const ok of ["/srv/w", "/srv/w/", "/srv/w/a", "/srv/w//a/./b/", "/srv/w/a b", "/srv/w/w", "/srv/w/..b"]) {
    await expect(api.hostOpenVscode("ssh:box", ok), ok).resolves.toBeUndefined();
  }
  // next to it, above it
  for (const outside of ["/srv/w2", "/srv/w2/a", "/srv/ww", "/srv/W", "/srv/./w2", "/srv", "/etc/passwd"]) {
    await expect(api.hostOpenVscode("ssh:box", outside), outside).rejects.toThrow(/work folder/);
  }
  // not an absolute path of the host, a `..`, a control character, too long
  for (const bad of ["", "srv/w/a", "./srv/w", "~", "~/w", "$HOME/w", "C:\\srv\\w", "/", "//", "/srv/w/..", "/srv/w/../w2", "/srv/w/a\nb", "/srv/w/a\0b", "/srv/w/\u007f", `/srv/w/${"a".repeat(4090)}`]) {
    await expect(api.hostOpenVscode("ssh:box", bad), JSON.stringify(bad.slice(0, 40))).rejects.toThrow(/absolute/);
  }
  // the text never repeats the path (a control character must not travel back)
  const error = await api.hostOpenVscode("ssh:box", "/srv/zzpath\n").catch((e: Error) => e.message);
  expect(error).not.toMatch(/zzpath|[\u0000-\u001f]/);

  // an unknown host, this computer, a host that is switched off
  await expect(api.hostOpenVscode("ssh:nope", "/srv/w")).rejects.toThrow(/not found/);
  await expect(api.hostOpenVscode("local", "/srv/w")).rejects.toThrow(/remote/);
  await api.hostUpdate("ssh:box", { enabled: false });
  await expect(api.hostOpenVscode("ssh:box", "/srv/w")).rejects.toThrow(/switched off/);
  await api.hostUpdate("ssh:box", { enabled: true });
  await expect(api.hostOpenVscode("ssh:box", "/srv/w")).resolves.toBeUndefined();

  // A disabled WSL distro and a container are hosts too.
  await api.hostUpdate("wsl:Ubuntu", { enabled: false });
  await expect(api.hostOpenVscode("wsl:Ubuntu", "/home/dev/ac")).rejects.toThrow(/switched off/);
  await api.hostUpdate("wsl:Ubuntu", { enabled: true, work_root: "/home/dev/ac" });
  await expect(api.hostOpenVscode("wsl:Ubuntu", "/home/dev/ac/proj")).resolves.toBeUndefined();
  await api.hostUpdate("docker:web.1", { work_root: "/workspace" });
  await expect(api.hostOpenVscode("docker:web.1", "/workspace")).resolves.toBeUndefined();

  // every call is a command of its own, with the host and the path as they were given
  expect(api.calls.at(-1)).toEqual({ name: "hostOpenVscode", args: ["docker:web.1", "/workspace"] });
});

// S-VM-13: persisted rows are revalidated, independently of public host-add validation.
test.each([
  ["ssh", "user@-box"],
  ["docker", "user@box"],
] as const)("fake_host_open_vscode_refuses_persisted_%s_name", async (kind, target) => {
  const api = new FakeApi();
  api.seed.hosts.push({
    id: "synthetic-host", kind, name: "synthetic", distro: null,
    enabled: true, target, work_root: "/srv/w",
  });
  await expect(api.hostOpenVscode("synthetic-host", "/srv/w")).rejects.toThrow();
});

test("SSH enrollment requires explicit trust and a ready save, never records the selected path", async () => {
  const api = new FakeApi();
  const draft = { kind: "direct", address: "Box.test.", user: "Dev", port: 22, name: "Test", key_path: "C:/fixture/key" } as const;
  expect(typeof api.sshCheckStart).toBe("function");
  const start = await api.sshCheckStart(draft);
  if (start.kind !== "next") throw new Error("expected a port check");
  const step = (action: "advance" | "confirm" | "save") => api.sshCheckStep(start.id, action, false);
  expect(await step("advance")).toMatchObject({ kind: "next", step: "fingerprint" });
  expect(await step("advance")).toMatchObject({ kind: "trust", address: "box.test" });
  expect(await step("confirm")).toMatchObject({ kind: "next", step: "login" });
  expect(await step("advance")).toMatchObject({ kind: "next", step: "system" });
  expect(await step("advance")).toMatchObject({ kind: "next", step: "tools" });
  expect(await step("advance")).toMatchObject({ kind: "ready" });
  expect((await api.hostsList()).some(h => h.kind === "ssh")).toBe(false);
  const result = await step("save");
  expect(result).toMatchObject({ kind: "saved", host: { ssh_checked: true, target: null } });
  await useHosts.getState().load(api);
  expect(useHosts.getState().hosts).toContainEqual(expect.objectContaining({
    name: draft.name, kind: "ssh", enabled: true, ssh_checked: true, target: null,
  }));
  expect(JSON.stringify(result)).not.toContain(draft.key_path);
  expect(await step("save")).toMatchObject({ kind: "failed", problem: "stale" });
  expect(await api.sshCheckStart({ ...draft, name: "another" })).toMatchObject({ kind: "existing" });
});

test("SSH aliases require the same classification when saved", async () => {
  const api = new FakeApi();
  api.seed.sshAliases.push("bastion");
  api.sshConfiguredRoutes.add("bastion");
  const draft = { kind: "alias", alias: "bastion" } as const;
  const start = await api.sshCheckStart(draft);
  if (start.kind !== "configured_route") throw new Error("expected configured route");
  api.sshConfiguredRoutes.clear();
  expect(await api.sshCheckStep(start.id, "save_route", false)).toMatchObject({ kind: "failed", problem: "stale" });
  api.sshConfiguredRoutes.add("bastion");
  const next = await api.sshCheckStart(draft);
  if (next.kind !== "configured_route") throw new Error("expected configured route");
  expect(await api.sshCheckStep(next.id, "save_route", false)).toMatchObject({ kind: "saved", host: { ssh_checked: false } });
});

test("SSH encrypted drafts pause for explicit load and cannot resume after cancel", async () => {
  const api = new FakeApi();
  const draft = { kind: "direct", address: "box.invalid", user: "dev", port: 22, name: "Fixture", key_path: "C:/fixture/key" } as const;
  api.sshEncryptedKeys.add(draft.key_path);
  const start = await api.sshCheckStart(draft);
  if (start.kind !== "next") throw new Error("expected a port check");
  for (const action of ["advance", "advance", "confirm"] as const) await api.sshCheckStep(start.id, action, false);
  expect(await api.sshCheckStep(start.id, "advance", false)).toMatchObject({ kind: "needs_agent" });
  expect(await api.sshCheckStep(start.id, "load_key", true)).toMatchObject({ kind: "next", step: "system" });
  await api.sshCheckCancel(start.id);
  expect(await api.sshCheckStep(start.id, "advance", false)).toMatchObject({ kind: "failed", problem: "stale" });
  expect(JSON.stringify(api.calls)).not.toContain(draft.key_path);
});

test("SSH fake recognizes an alias for an already checked endpoint", async () => {
  const api = new FakeApi();
  api.seed.sshAliases.push("box");
  const draft = { kind: "direct", address: "box", user: "dev", port: 22, name: "Fixture", key_path: "C:/fixture/key" } as const;
  const start = await api.sshCheckStart(draft);
  if (start.kind !== "next") throw new Error("expected a port check");
  for (const action of ["advance", "advance", "confirm", "advance", "advance", "advance", "save"] as const) {
    await api.sshCheckStep(start.id, action, false);
  }
  expect(await api.sshCheckStart({ kind: "alias", alias: "box" })).toMatchObject({ kind: "existing" });
});

test("recreating FakeApi with a saved seed preserves tuples and shared pins, never pending checks", async () => {
  const api = new FakeApi();
  const draft = { kind: "direct", address: "fixture.test", user: "first", port: 2222, name: "Fixture", key_path: "fixture/key" } as const;
  const start = await api.sshCheckStart(draft);
  if (start.kind !== "next") throw new Error("missing start");
  for (const action of ["advance","advance","confirm","advance","advance","advance"] as const)
    await api.sshCheckStep(start.id, action, false);
  const saved = await api.sshCheckStep(start.id, "save", false);
  if (saved.kind !== "saved") throw new Error("missing saved host");
  const second = { ...draft, name: "Second", user: "second" };
  const pending = await api.sshCheckStart(second);
  if (pending.kind !== "next") throw new Error("missing pending check");
  const reopened = new FakeApi(api.seed);
  expect(await reopened.sshCheckStart(draft)).toEqual({ kind: "existing", host: saved.host });
  expect(await reopened.sshCheckStep(pending.id, "advance", false)).toMatchObject({ kind: "failed", problem: "stale" });
  const other = await reopened.sshCheckStart(second);
  if (other.kind !== "next") throw new Error("missing second start");
  await reopened.sshCheckStep(other.id, "advance", false);
  expect(await reopened.sshCheckStep(other.id, "advance", false)).toMatchObject({ kind: "next", step: "login" });
  expect(JSON.stringify([api.calls, reopened.calls, saved])).not.toContain(draft.key_path);
  await reopened.sshCheckCancel(other.id);
  await api.sshCheckCancel(pending.id);
  expect(await new FakeApi().sshCheckStart(draft)).toMatchObject({ kind: "next" });
});
