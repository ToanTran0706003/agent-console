import { expect, it, vi } from "vitest";
import type { CreateSessionInput } from "../../../../bindings/CreateSessionInput";
import { FakeApi } from "../../../../ipc/fake";
import { TauriApi } from "../../../../ipc/tauri";

// S-SE-5
it("S-SE-5 prefix validation rejects each forbidden character and previews global/project prefixes", async () => {
  const api = new FakeApi();
  for (const char of [...Array.from({ length: 33 }, (_, n) => String.fromCharCode(n)), "\x7f", ..."~^:?*[\\"]) expect(await api.branchPrefixCheck(`a${char}b`)).not.toBeNull();
  expect(await api.branchPrefixCheck("")).not.toBeNull();
  for (const prefix of ["team", "nhóm", "team/sub", "release-2026"]) expect(await api.branchPrefixCheck(prefix)).toBeNull();
  api.seed.settings.default_branch_prefix = { custom: "team" };
  expect(await api.branchNamePreview(null)).toBe("team/fix-login");
  api.seed.projects[0]!.config.branch_prefix = "none";
  expect(await api.branchNamePreview("a")).toBe("fix-login");
});

// S-SE-5
it("S-SE-5 IPC uses the backend command names and normalizes omitted setup to null", async () => {
  const invoke = vi.fn().mockResolvedValue(null);
  const original = Object.getOwnPropertyDescriptor(window, "__TAURI_INTERNALS__");
  Object.defineProperty(window, "__TAURI_INTERNALS__", { value: { invoke }, configurable: true });
  try {
  const api = new TauriApi();
  await api.branchPrefixCheck("team");
  expect(invoke).toHaveBeenLastCalledWith("branch_prefix_check", { prefix: "team" }, undefined);
  await api.branchNamePreview(null);
  expect(invoke).toHaveBeenLastCalledWith("branch_name_preview", { projectId: null }, undefined);
  for (const run_setup of [undefined, true, false]) {
    const input = { project_id: "a", agent: "claude", mode: "chat", ...(run_setup === undefined ? {} : { run_setup }) } as CreateSessionInput;
    await api.sessionCreate(input);
    expect(invoke).toHaveBeenLastCalledWith("session_create", { input: { ...input, run_setup: run_setup ?? null } }, undefined);
  }
  } finally {
    if (original) Object.defineProperty(window, "__TAURI_INTERNALS__", original);
    else Reflect.deleteProperty(window, "__TAURI_INTERNALS__");
  }
});
