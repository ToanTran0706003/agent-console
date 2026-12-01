import { afterEach, expect, test, vi } from "vitest";
import { TauriApi } from "./tauri";

afterEach(() => vi.unstubAllGlobals());

// S-VI-7, S-VM-13
test("open_at_preserves_host_path_and_position_and_propagates_refusal", async () => {
  const invoke = vi.fn().mockResolvedValueOnce(undefined).mockRejectedValueOnce("[path_missing] refused");
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  const api = new TauriApi();
  await api.openInEditorAt("wsl:Ubuntu", "/home/u/work/a b.ts", 42, 7);
  expect(invoke).toHaveBeenCalledExactlyOnceWith("open_in_editor_at", {
    hostId: "wsl:Ubuntu", path: "/home/u/work/a b.ts", line: 42, column: 7,
  }, undefined);
  await expect(api.openInEditorAt("local", "C:\\work\\a.ts", 3)).rejects.toBe("[path_missing] refused");
  expect(invoke).toHaveBeenLastCalledWith("open_in_editor_at", {
    hostId: "local", path: "C:\\work\\a.ts", line: 3, column: undefined,
  }, undefined);
});
