import { afterEach, expect, test, vi } from "vitest";
import { TauriApi } from "./tauri";
afterEach(() => vi.unstubAllGlobals());

test("SSH enrollment passes no caller identity, credential or command", async () => {
  const invoke = vi.fn().mockResolvedValue(null);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  const api = new TauriApi();
  const draft = { kind: "alias", alias: "fixture" } as const;
  await api.sshCheckStart(draft);
  await api.sshCheckStep("check", "load_key", true);
  await api.sshCheckCancel("check");
  await api.sshHostLoadKey("host", false);
  expect(invoke.mock.calls).toEqual([
    ["ssh_check_start", { draft }, undefined],
    ["ssh_check_step", { id: "check", action: "load_key", remember: true }, undefined],
    ["ssh_check_cancel", { id: "check" }, undefined],
    ["ssh_host_load_key", { hostId: "host", remember: false }, undefined],
  ]);
});
