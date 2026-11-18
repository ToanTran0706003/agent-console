import { expect, test, vi } from "vitest";
import { FakeApi } from "./fake";
import { backgroundErrorTitleKey, isBackgroundError } from "./backgroundError";
import { en, vi as vietnamese, setLanguage, t } from "../i18n";
import { TauriApi } from "./tauri";
import { BACKGROUND_CHECKER, BACKGROUND_GRADIENT, BACKGROUND_ANIMATED } from "../test/backgroundFixtures";

// S-BG-3
test("image picker logs, keeps configured results and rotates demo fixtures", async () => {
  const api = new FakeApi();
  const paths = await Promise.all([api.pickImage(), api.pickImage(), api.pickImage(), api.pickImage()]);
  expect(new Set(paths.slice(0, 3)).size).toBe(3);
  expect(paths[3]).toBe(paths[0]);
  api.nextPickedImage = null;
  expect(await api.pickImage()).toBeNull();
  api.nextPickedImage = "C:\\photos\\a.png";
  expect(await api.pickImage()).toBe(api.nextPickedImage);
  expect(await api.pickImage()).toBe(api.nextPickedImage);
  expect(api.calls.at(-1)).toEqual({ name: "pickImage", args: [] });
});

// S-BG-1
test.each([
  ["too-big.png", "too_big", { limit: 20 * 1024 ** 2, actual: 24 * 1024 ** 2 }],
  ["huge.png", "too_many_pixels", { width: 6000, height: 4000, actual: 24000000, limit: 3840 * 2160 }],
  ["note.txt", "unsupported", {}], ["broken.png", "corrupt", {}], ["missing.png", "not_found", {}],
])("import rejects %s without changing settings or emitting", async (path, kind, numbers) => {
  const api = new FakeApi();
  const old = await api.backgroundImport("old.png");
  const seen = vi.fn();
  api.on("settings-changed", seen);
  await expect(api.backgroundImport(path)).rejects.toMatchObject({ kind, message: expect.any(String), ...numbers });
  expect(await api.settingsGet()).toEqual(old);
  expect(seen).not.toHaveBeenCalled();
});

// S-BG-1 S-BG-3
test.each([["photo.png", false], ["checker.png", false], ["movie.gif", true], ["anim.webp", true]])("import %s saves metadata and emits settings", async (name, animated) => {
  const api = new FakeApi();
  const seen = vi.fn();
  api.on("settings-changed", seen);
  const settings = await api.backgroundImport(`C:\\photos\\${name}`);
  expect(settings.background).toMatchObject({ source_name: name, animated, width: animated ? 1280 : 1920, height: animated ? 720 : 1080, dim: 40 });
  expect(settings.background.file).toMatch(/^bg-[a-z0-9-]+\.(png|gif)$/);
  expect(settings.background.bytes).toBeGreaterThan(0);
  expect(seen).toHaveBeenCalledExactlyOnceWith(settings);
  const second = await api.backgroundImport(name);
  expect(second.background.file).not.toBe(settings.background.file);
  settings.background.dim = 0;
  expect((await api.settingsGet()).background.dim).toBe(40);
});

// S-BG-1 S-BG-3
test("settingsSet cannot forge or erase the six server fields; clear preserves user controls", async () => {
  const api = new FakeApi();
  const original = (await api.backgroundImport("photo.png")).background;
  const controls = { fit: "tile" as const, dim: 23, panel_transparency: 15, blur: true, paused: true, pause_inactive: false };
  for (const server of [
    { file: "forged.gif", source_name: "forged", animated: true, width: 1, height: 2, bytes: 3 },
    { file: "", source_name: "", animated: false, width: 0, height: 0, bytes: 0 },
  ]) {
    expect((await api.settingsSet({ background: { ...original, ...server, ...controls } })).background).toEqual({ ...original, ...controls });
  }
  const seen = vi.fn();
  api.on("settings-changed", seen);
  const cleared = await api.backgroundClear();
  expect(cleared.background).toEqual({ file: "", source_name: "", animated: false, width: 0, height: 0, bytes: 0, ...controls });
  expect(seen).toHaveBeenCalledExactlyOnceWith(cleared);
  expect(await api.backgroundClear()).toEqual(cleared);
  expect((await api.settingsSet({ background: original })).background.file).toBe("");
});

// S-BG-1
test("failNext rejects once and leaves wallpaper unchanged", async () => {
  const api = new FakeApi();
  const original = await api.backgroundImport("photo.png");
  for (const method of ["backgroundImport", "backgroundClear", "pickImage"] as const) {
    api.failNext(method, "injected failure");
    await expect(method === "backgroundImport" ? api.backgroundImport("anim.gif") : api[method]()).rejects.toThrow("injected failure");
    expect(await api.settingsGet()).toEqual(original);
  }
  await expect(api.backgroundImport("anim.gif")).resolves.toMatchObject({ background: { animated: true } });
});

// S-BG-1
test("backgroundUrl is synchronous and stable for each imported fixture", async () => {
  const api = new FakeApi();
  const urls: string[] = [];
  for (const path of ["gradient.png", "checker.png", "anim.gif"]) {
    const { background } = await api.backgroundImport(path);
    const url = api.backgroundUrl(background.file);
    expect(url).toMatch(/^data:image\/(png|gif);base64,/);
    expect(api.backgroundUrl(background.file)).toBe(url);
    urls.push(url);
  }
  expect(new Set(urls).size).toBe(3);
});

// S-BG-8
test("window-visible delivers boolean payload and supports unsubscribe", () => {
  const api = new FakeApi();
  const seen = vi.fn();
  const off = api.on("window-visible", seen);
  api.emit("window-visible", false);
  expect(seen).toHaveBeenCalledExactlyOnceWith(false);
  off();
  api.emit("window-visible", true);
  expect(seen).toHaveBeenCalledTimes(1);
});

// S-BG-3
test("background errors validate structured fields and map to bilingual messages", () => {
  const base = { message: "detail", limit: null, actual: null, width: null, height: null };
  for (const kind of ["invalid", "not_found", "unsupported", "corrupt", "too_big", "too_many_pixels", "io", "save"]) {
    expect(isBackgroundError({ ...base, kind })).toBe(true);
    const key = backgroundErrorTitleKey(kind);
    expect(key).toBe(`settings.bg.error.${kind}`);
    expect(en[key]).toBeTruthy();
    expect(vietnamese[key]).toBeTruthy();
  }
  for (const invalid of [null, "failed", {}, { ...base, kind: "future" }, { ...base, kind: "io", width: "1" }, { ...base, kind: "io", limit: NaN }, { ...base, kind: "io", actual: undefined }]) {
    expect(isBackgroundError(invalid)).toBe(false);
  }
  for (const kind of ["future", "toString", "__proto__"]) expect(backgroundErrorTitleKey(kind)).toBe("settings.bg.error.unknown");
  for (const language of ["en", "vi"] as const) {
    setLanguage(language);
    const message = t(backgroundErrorTitleKey("too_big"), { actual: 24, limit: 20 });
    expect(message).toContain("24");
    expect(message).toContain("20");
    expect(t(backgroundErrorTitleKey("io"), { detail: "Access denied" })).toContain("Access denied");
  }
  setLanguage("vi");
});

// S-BG-1 S-BG-2 S-BG-3
test("Tauri background bridge uses exact command names, image filters and synchronous acbg URL", async () => {
  const api = new TauriApi();
  const settings = await new FakeApi().settingsGet();
  const invoke = vi.fn().mockResolvedValue(settings);
  const convertFileSrc = vi.fn().mockReturnValue("http://acbg.localhost/bg-checker-1.png");
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke, convertFileSrc });
  try {
    expect(await api.backgroundImport("C:\\photos\\a.png")).toEqual(settings);
    expect(invoke).toHaveBeenLastCalledWith("background_import", { path: "C:\\photos\\a.png" }, undefined);
    expect(await api.backgroundClear()).toEqual(settings);
    expect(invoke).toHaveBeenLastCalledWith("background_clear", {}, undefined);
    const error = { kind: "io", message: "Denied", limit: null, actual: null, width: null, height: null };
    invoke.mockRejectedValueOnce(error);
    await expect(api.backgroundImport("C:\\photos\\a.png")).rejects.toBe(error);
    invoke.mockResolvedValueOnce(null);
    expect(await api.pickImage()).toBeNull();
    expect(invoke).toHaveBeenLastCalledWith("plugin:dialog|open", { options: {
      multiple: false, directory: false,
      filters: [{ name: t("settings.bg.imageFilter"), extensions: ["png", "jpg", "jpeg", "webp", "avif", "gif", "apng"] }],
    } }, undefined);
    expect(api.backgroundUrl("bg-checker-1.png")).toBe("http://acbg.localhost/bg-checker-1.png");
    expect(convertFileSrc).toHaveBeenCalledExactlyOnceWith("bg-checker-1.png", "acbg");
  } finally {
    vi.unstubAllGlobals();
  }
});

// S-BG-1
test("fixtures contain small PNGs and a looping GIF with two different frames", () => {
  for (const [url, size] of [[BACKGROUND_CHECKER, 64], [BACKGROUND_GRADIENT, 16]] as const) {
    const bytes = Uint8Array.from(atob(url.split(",")[1]!), char => char.charCodeAt(0));
    expect([...bytes.slice(0, 8)]).toEqual([137, 80, 78, 71, 13, 10, 26, 10]);
    const view = new DataView(bytes.buffer);
    expect(view.getUint32(16)).toBe(size);
    expect(view.getUint32(20)).toBe(size);
    expect(bytes.length).toBeLessThan(1024);
  }
  const gif = atob(BACKGROUND_ANIMATED.split(",")[1]!);
  expect(gif.startsWith("GIF89a")).toBe(true);
  expect(gif).toContain("NETSCAPE2.0");
  const frames = gif.split("\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00").slice(1);
  expect(frames).toHaveLength(2);
  expect(frames[0]!.slice(0, 4)).not.toBe(frames[1]!.slice(0, 4));
});
