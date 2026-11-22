import { expect, test, vi } from "vitest";
import type { Session } from "../bindings/Session";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

// S-UB-13
test("fake_monitor_reopen_and_reconnect_stop", async () => {
  const seed = defaultSeed();
  const session = seed.sessions[0]!;
  Object.assign(session, { state: "disconnected", reconnect: { attempt: 2, next_in_s: 30 } });
  const api = new FakeApi(seed);
  const changed = vi.fn();
  api.on("session-changed", changed);
  await api.sessionReconnectStop(session.id);
  expect(api.sessions.find(s => s.id === session.id)?.reconnect).toBeNull();
  expect(changed).toHaveBeenCalledWith(expect.objectContaining({ id: session.id, reconnect: null }));
  const remote = seed.hosts.find(h => h.kind !== "local")!;
  seed.monitorSnapshots.push({ ...seed.monitorSnapshots[0]!, host_id: remote.id, state: "no_data" });
  const remoteApi = new FakeApi(seed);
  await remoteApi.monitorReopen(remote.id);
  expect((await remoteApi.monitorSnapshot()).some(s => s.host_id === remote.id)).toBe(false);
  expect(remoteApi.calls).toContainEqual({ name: "monitorReopen", args: [remote.id] });
  await expect(api.sessionReconnectStop("missing")).rejects.toThrow();
});

// S-VM-11: listing/viewing an offline terminal is separate from explicit reconnect.
test("fake_session_reconnect", async () => {
  const seed = defaultSeed();
  const id = "019a9c20-1234-7000-8000-12345678abcd";
  const terminal: Session = {
    ...seed.sessions[0]!, id, host_id: "ssh:fixture", agent: "blank",
    mode: "terminal", state: "disconnected", cwd: `/srv/work/ac-wt-${id}`,
    worktree: { id, repo_id: "a-api", path: `/srv/work/ac-wt-${id}`, branch: "fixture", base_ref: "main" },
    account_id: null, parent_id: null, team: null,
  };
  seed.hosts.push({ id: terminal.host_id, kind: "ssh", name: "Fixture", target: "fixture", distro: null, enabled: true, work_root: "/srv/work" });
  seed.sessions.push(terminal);
  seed.transcripts[id] = [];
  const sessionCount = seed.sessions.length;
  const api = new FakeApi(seed);
  const changed = vi.fn();
  api.on("session-changed", changed);
  expect((await api.sessionsList()).find(s => s.id === id)?.state).toBe("disconnected");
  await api.sessionOpen(id);
  // Opening marks read and may announce metadata, but must preserve offline state.
  expect(api.sessions.find(s => s.id === id)?.state).toBe("disconnected");
  expect(changed.mock.calls.every(([s]) => s.state === "disconnected")).toBe(true);
  changed.mockClear();
  expect(typeof api.sessionReconnect).toBe("function");

  await api.ptyOpen(id, 80, 24, () => {});
  expect(api.sessions.find(s => s.id === id)?.state).toBe("disconnected");
  expect(await api.ptyList()).not.toContainEqual(expect.objectContaining({ id }));

  await expect(new FakeApi(seed).sessionWake(id)).rejects.toThrow();

  await expect(api.sessionReconnect(id)).resolves.toBeUndefined();
  expect(await api.ptyList()).toContainEqual(expect.objectContaining({ id }));
  expect(api.calls.filter(c => c.name === "sessionReconnect")).toEqual([{ name: "sessionReconnect", args: [id] }]);
  expect(changed).toHaveBeenCalledWith(expect.objectContaining({ id, mode: "terminal", host_id: terminal.host_id }));
  expect(api.sessions.find(s => s.id === id)?.state).not.toBe("disconnected");
  expect(api.sessions).toHaveLength(sessionCount);
  expect(api.calls.some(c => ["sessionCreate", "sessionDelete", "sessionWake", "hostQuickTerminal"].includes(c.name))).toBe(false);
  await api.ptyKill(id);
  await api.ptyOpen(id, 80, 24, () => {});
  expect(await api.ptyList()).not.toContainEqual(expect.objectContaining({ id }));
});

test.each(["exited", "error"] as const)("explicit remote restart from %s", async state => {
  const seed = defaultSeed();
  const terminal = seed.sessions[0]!;
  Object.assign(terminal, { mode: "terminal", host_id: "ssh:fixture", state });
  seed.hosts.push({ id: terminal.host_id, kind: "ssh", name: "Fixture", target: "fixture", distro: null, enabled: true, work_root: "/srv/work" });
  const api = new FakeApi(seed);
  const output = vi.fn();
  await api.ptyOpen(terminal.id, 80, 24, output);
  expect(await api.ptyList()).not.toContainEqual(expect.objectContaining({ id: terminal.id }));
  await api.ptyOpen(terminal.id, 80, 24, output, true);
  expect(await api.ptyList()).toContainEqual(expect.objectContaining({ id: terminal.id }));
  expect(api.sessions.find(s => s.id === terminal.id)?.state).toBe("waiting_input");
  expect(output).toHaveBeenCalled();
  await expect(api.ptyOpen(terminal.id, 80, 24, output, true)).rejects.toThrow();
});

test.each(["disconnected", "sleeping", "waiting_input"] as const)("remote restart refuses %s", async state => {
  const seed = defaultSeed();
  const terminal = seed.sessions[0]!;
  Object.assign(terminal, { mode: "terminal", host_id: "ssh:fixture", state });
  seed.hosts.push({ id: terminal.host_id, kind: "ssh", name: "Fixture", target: "fixture", distro: null, enabled: true, work_root: "/srv/work" });
  const api = new FakeApi(seed);
  await expect(api.ptyOpen(terminal.id, 80, 24, () => {}, true)).rejects.toThrow();
  expect(await api.ptyList()).not.toContainEqual(expect.objectContaining({ id: terminal.id }));
});
