import { afterEach, expect, it, vi } from "vitest";
import { TauriApi } from "./tauri";

afterEach(() => vi.unstubAllGlobals());

// S-SE-15
it("export_diagnostics is invoked with the picked path, resolves with the size in bytes and passes a refusal through", async () => {
  const invoke = vi.fn().mockResolvedValueOnce(48213).mockRejectedValueOnce("The diagnostics file must end in .zip");
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  const api = new TauriApi();

  await expect(api.exportDiagnostics("D:\\Reports\\diag.zip")).resolves.toBe(48213);
  expect(invoke).toHaveBeenCalledWith("export_diagnostics", { path: "D:\\Reports\\diag.zip" }, undefined);
  await expect(api.exportDiagnostics("D:\\Reports\\diag")).rejects.toBe("The diagnostics file must end in .zip");
});
