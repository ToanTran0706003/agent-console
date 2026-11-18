import { afterEach, expect, it, vi } from "vitest";
import { TauriApi } from "./tauri";

afterEach(() => vi.unstubAllGlobals());

// S-SE-3
it("probes available terminal shells without arguments", async () => {
  const shells = { windows_powershell: true, powershell7: false, git_bash: false, cmd: true };
  const invoke = vi.fn().mockResolvedValue(shells);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  expect(await new TauriApi().terminalAvailableShells()).toEqual(shells);
  expect(invoke).toHaveBeenCalledWith("terminal_available_shells", {}, undefined);
});

// S-SE-3
it("kill all invokes the backend and returns its stopped count", async () => {
  const invoke = vi.fn().mockResolvedValue(3);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  expect(await new TauriApi().ptyKillAll()).toBe(3);
  expect(invoke).toHaveBeenCalledWith("pty_kill_all", {}, undefined);
});

// S-SE-10
it("command check forwards the executable and propagates errors", async () => {
  const invoke = vi.fn().mockResolvedValue(false);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  const api = new TauriApi();
  expect(await api.appCommandCheck("C:\\Editor\\app.exe")).toBe(false);
  expect(invoke).toHaveBeenCalledWith("app_command_check", { command: "C:\\Editor\\app.exe" }, undefined);
  invoke.mockRejectedValueOnce("check failed");
  await expect(api.appCommandCheck("code")).rejects.toBe("check failed");
});

// S-SE-5, S-MD-1
it("agentModels invokes the agent-level catalog without a session id", async () => {
  const invoke = vi.fn().mockResolvedValue([]);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  expect(await new TauriApi().agentModels("codex")).toEqual([]);
  expect(invoke).toHaveBeenCalledWith("agent_models", { agent: "codex" }, undefined);
});

// S-SE-12
it("commit suggestions invoke the Rust command with camelCase sessionId and propagate errors", async () => {
  const api = new TauriApi();
  const invoke = vi.fn();
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  invoke.mockResolvedValueOnce("feat: staged changes");
  expect(await api.commitMessageSuggest("session-42")).toBe("feat: staged changes");
  expect(invoke).toHaveBeenCalledWith("commit_message_suggest", { sessionId: "session-42" }, undefined);
  invoke.mockRejectedValueOnce("agent timed out");
  await expect(api.commitMessageSuggest("session-42")).rejects.toBe("agent timed out");
});
