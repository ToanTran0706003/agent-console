import { expect, it, vi } from "vitest";
import { setLanguage } from "../i18n";
import { FakeApi } from "./fake";
import { TauriApi } from "./tauri";
import { describeError } from "./errorText";

const png = { mime: "image/png", data: "iVBORw0KGgo=", size: 8 };

// S-IMG-3
it("fake shows a known picture and refuses any other path", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.chatImages.set("C:\\w\\a.png", png);
  expect(await api.chatImage("s1", "C:\\w\\a.png")).toEqual(png);
  const error = await api.chatImage("s1", "C:\\secret.png").catch(e => e);
  expect(describeError(error)).toMatchObject({ code: "image_refused", title: "This image cannot be shown." });
  expect(api.calls.filter(c => c.name === "chatImage").map(c => c.args)).toEqual([["s1", "C:\\w\\a.png"], ["s1", "C:\\secret.png"]]);
});

// S-IMG-3
it("tauri asks the core with the session and the path", async () => {
  const invoke = vi.fn().mockResolvedValueOnce(png);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  expect(await new TauriApi().chatImage("s1", "C:\\w\\a.png")).toEqual(png);
  expect(invoke).toHaveBeenCalledExactlyOnceWith("chat_image", { sessionId: "s1", path: "C:\\w\\a.png" }, undefined);
  vi.unstubAllGlobals();
});
