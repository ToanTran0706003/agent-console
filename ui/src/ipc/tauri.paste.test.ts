import { afterEach, expect, it, vi } from "vitest";
import { TauriApi } from "./tauri";

afterEach(() => vi.unstubAllGlobals());

// S-CH-4
it("reads clipboard attachments through Tauri without command arguments", async () => {
  const api = new TauriApi();
  const paths = ["C:\\w\\notes.txt", "C:\\w\\assets"];
  const invoke = vi.fn().mockResolvedValueOnce(paths);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });

  expect(await api.attachmentsFromClipboard()).toEqual(paths);
  expect(invoke).toHaveBeenCalledExactlyOnceWith("attachments_from_clipboard", {}, undefined);
});

// S-CH-4
it("passes through a clipboard command rejection", async () => {
  const api = new TauriApi();
  const invoke = vi.fn().mockRejectedValueOnce("the clipboard is busy");
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });

  await expect(api.attachmentsFromClipboard()).rejects.toBe("the clipboard is busy");
});
