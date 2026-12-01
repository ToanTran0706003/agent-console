import { afterEach, expect, test, vi } from "vitest";
import { TauriApi } from "./tauri";
afterEach(() => vi.unstubAllGlobals());
// S-VI-17
 test("fonts_installed_invokes_command", async () => {
  const list = [{ family: "Consolas", monospace: true, vietnamese: true }];
  const invoke = vi.fn().mockResolvedValueOnce(list).mockRejectedValueOnce("Font read refused");
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  const api = new TauriApi();
  expect(await api.fontsInstalled()).toEqual(list);
  expect(invoke).toHaveBeenCalledExactlyOnceWith("fonts_installed", {}, undefined);
  await expect(api.fontsInstalled()).rejects.toBe("Font read refused");
 });