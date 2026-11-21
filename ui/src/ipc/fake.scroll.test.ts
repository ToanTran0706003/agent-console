import { expect, test } from "vitest";
import { FakeApi } from "./fake";
import { defaultSeed } from "./seed";

// S-UB-12
test("fake_session_scroll", async () => {
  const seed = defaultSeed();
  const localId = seed.sessions[0]!.id;
  const id = "019a9c20-1234-7000-8000-12345678abcd";
  seed.hosts.push({ id: "ssh:demo", kind: "ssh", name: "Demo", target: "demo", distro: null, enabled: true, work_root: "/srv/work" });
  seed.sessions.push({ ...seed.sessions[0]!, id, host_id: "ssh:demo", mode: "terminal", team: null,
    cwd: `/srv/work/ac-wt-${id}`, worktree: { id, repo_id: "demo", path: `/srv/work/ac-wt-${id}`, branch: "demo", base_ref: "main" } });
  const api = new FakeApi(seed);
  expect(typeof api.sessionScroll).toBe("function");
  for (const op of ["up", "down", "top", "bottom"] as const) {
    expect(await api.sessionScroll(id, op, 0)).toEqual({ in_copy_mode: true, alternate: false });
  }
  expect(await api.sessionScroll(id, "exit", 999)).toEqual({ in_copy_mode: false, alternate: false });
  await expect(api.sessionClearHistory(id)).resolves.toBeUndefined();
  await expect(api.sessionScroll(localId, "up", 1)).rejects.toThrow(/tmux/);
  await expect(api.sessionClearHistory(localId)).rejects.toThrow(/tmux/);
  await expect(api.sessionScroll("missing", "up", 1)).rejects.toThrow();
  await expect(api.sessionClearHistory("missing")).rejects.toThrow();
  seed.scrollStates = { [id]: { in_copy_mode: false, alternate: true } };
  const alternate = new FakeApi(seed);
  expect(await alternate.sessionScroll(id, "up", 500)).toEqual({ in_copy_mode: false, alternate: true });
  const state = await alternate.sessionScroll(id, "top", 1);
  state.alternate = false;
  expect(await alternate.sessionScroll(id, "down", 1)).toEqual({ in_copy_mode: false, alternate: true });
  seed.scrollStates = { [id]: { in_copy_mode: true, alternate: true } };
  expect(await new FakeApi(seed).sessionScroll(id, "exit", 1)).toEqual({ in_copy_mode: false, alternate: true });
});

// S-UB-12: the same clamp 1..=500 as Rust, and the applied value is what the call records
test("fake_session_scroll_clamps_lines", async () => {
  const seed = defaultSeed();
  const id = "019a9c20-1234-7000-8000-12345678abcd";
  seed.hosts.push({ id: "ssh:demo", kind: "ssh", name: "Demo", target: "demo", distro: null, enabled: true, work_root: "/srv/work" });
  seed.sessions.push({ ...seed.sessions[0]!, id, host_id: "ssh:demo", mode: "terminal", team: null,
    cwd: `/srv/work/ac-wt-${id}`, worktree: { id, repo_id: "demo", path: `/srv/work/ac-wt-${id}`, branch: "demo", base_ref: "main" } });
  const api = new FakeApi(seed);
  for (const op of ["up", "down"] as const) {
    for (const [asked, applied] of [[-5, 1], [0, 1], [1, 1], [499, 499], [500, 500], [501, 500], [100000, 500]] as const) {
      await api.sessionScroll(id, op, asked);
      expect(api.calls.at(-1)).toEqual({ name: "sessionScroll", args: [id, op, applied] });
    }
  }
});
