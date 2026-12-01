import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import type { BackgroundError } from "../../bindings/BackgroundError";
import { computeAccessibleName } from "dom-accessibility-api";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { BackgroundSettings as Block } from "../../bindings/BackgroundSettings";
import { setLanguage, t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSettings } from "../../state/settings";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { formatSize } from "../files/tree";
import { SettingsPage } from "../settings/SettingsPage";
import { BackgroundLayer } from "./BackgroundLayer";
import css from "./background-settings.css?raw";
import { dropFirstFrame, firstFrame } from "./firstFrame";

// The Settings thumbnail of an animation is its still first frame (made by firstFrame.ts, tested on its own).
vi.mock("./firstFrame", () => ({
  firstFrame: vi.fn(async (file: string) => `blob:still-${file}`),
  dropFirstFrame: vi.fn(),
}));

// the names the FakeApi gives its own imports: bg-<fixture>-<n>.<ext>, the fixture picks the data URL of backgroundUrl
const STILL = "bg-gradient-1.png";
const ANIMATED = "bg-anim-1.gif";
const still: Block = {
  file: STILL, source_name: "sunset.png", animated: false, width: 3840, height: 2160, bytes: 2516582,
  fit: "cover", dim: 40, blur: false, paused: false, pause_inactive: true, panel_transparency: 0,
};
const animated: Block = { ...still, file: ANIMATED, source_name: "rain.gif", animated: true, width: 1280, height: 720, bytes: 8000000 };
const SERVER_OWNED = ["file", "source_name", "animated", "width", "height", "bytes"] as const;

function setup(background?: Partial<Block>, language: "en" | "vi" = "en", layer = true) {
  setLanguage(language);
  const api = new FakeApi();
  if (background) api.seed.settings.background = { ...api.seed.settings.background, ...background };
  return renderWithApi(<>{layer && <BackgroundLayer />}<SettingsPage initialSection="appearance" /></>, api);
}
const imageRow = () => document.querySelector<HTMLElement>('[data-row="background.image"]')!;
const row = (id: string) => document.querySelector<HTMLElement>(`[data-row="background.${id}"]`)!;
const rowIds = () => [...document.querySelectorAll("[data-settings-row]")].map(r => r.getAttribute("data-row")!).filter(id => id.startsWith("background."));
const ready = () => screen.findByRole("button", { name: /^(Choose image\.\.\.|Choose another\.\.\.|Chọn ảnh\.\.\.|Chọn ảnh khác\.\.\.)$/ });
const patches = (api: FakeApi) => api.calls.filter(call => call.name === "settingsSet").map(call => (call.args[0] as { background: Block }).background);

beforeEach(() => {
  vi.stubGlobal("Image", class { src = ""; decode = async () => {}; });
  vi.mocked(firstFrame).mockClear();
  vi.mocked(dropFirstFrame).mockClear();
});

describe("background layer slider ownership", () => {
  // S-BG-3 S-BG-5
  it.each([
    ["dim", "dim", "--bg-dim", 55, 70, 25],
    ["panel", "panel_transparency", "--bg-panel-less", 10, 30, 20],
  ] as const)("keeps the newest %s draft across a late save reply and releases it after saving", async (id, field, variable, older, newer, external) => {
    const { api } = setup(still, "en", true);
    await ready();
    await waitFor(() => expect(document.documentElement).toHaveAttribute("data-bg", "on"));
    const slider = within(row(id)).getByRole("slider");
    const real = api.settingsSet.bind(api);
    let finish!: () => void;
    const held = new Promise<void>(resolve => { finish = resolve; });
    vi.spyOn(api, "settingsSet").mockImplementationOnce(async patch => { await held; return real(patch); });
    fireEvent.change(slider, { target: { value: String(older) } });
    fireEvent.pointerUp(slider);
    fireEvent.change(slider, { target: { value: String(newer) } });
    await act(async () => finish());
    expect(slider).toHaveValue(String(newer));
    expect(document.documentElement.style.getPropertyValue(variable)).toBe(`${newer}%`);
    fireEvent.pointerUp(slider);
    await waitFor(() => expect(api.seed.settings.background[field]).toBe(newer));
    expect(document.documentElement.style.getPropertyValue(variable)).toBe(`${newer}%`);
    act(() => useSettings.getState().set({ ...api.seed.settings, background: { ...api.seed.settings.background, [field]: external } }));
    expect(slider).toHaveValue(String(external));
    expect(document.documentElement.style.getPropertyValue(variable)).toBe(`${external}%`);
  });
});
afterEach(() => {
  vi.unstubAllGlobals();
  document.documentElement.style.removeProperty("--bg-dim");
  document.documentElement.style.removeProperty("--bg-panel-less");
});

describe("the empty group", () => {
  // S-BG-3
  it("is the second group of Appearance and holds one Image row: Choose image..., the limits, a reserved thumbnail slot", async () => {
    setup();
    const choose = await ready();
    expect(choose).toHaveTextContent("Choose image...");
    expect(choose).toHaveClass("btn", "btn-outline", "btn-sm", "bg-choose");
    expect([...document.querySelectorAll("h3[data-settings-group-heading]")].map(h => h.textContent)[0]).toBe("Background");
    expect(rowIds()).toEqual(["background.image"]);
    expect(within(imageRow()).getByText(t("settings.bg.limits"))).toBeInTheDocument();
    expect(imageRow().querySelector(".bg-thumb")).not.toBeNull();
    expect(imageRow().querySelector("img")).toBeNull();
    expect(within(imageRow()).queryByRole("button", { name: "Remove" })).toBeNull();
    expect(within(imageRow()).queryByRole("status")).toBeNull();
    expect(within(imageRow()).queryByRole("alert")).toBeNull();
  });

  // S-BG-3
  it("is Vietnamese in vi, with the decimal comma of the language", async () => {
    setup(still, "vi");
    expect(await ready()).toHaveTextContent("Chọn ảnh...");
    expect([...document.querySelectorAll("h3[data-settings-group-heading]")].map(h => h.textContent)[0]).toBe("Ảnh nền");
    expect(within(imageRow()).getByRole("status")).toHaveTextContent("sunset.png · 3840 x 2160 · 2,4 MB");
    expect(within(imageRow()).getByRole("img", { name: "Xem trước ảnh nền" })).toBeInTheDocument();
    expect(within(row("fit")).getByText("Vị trí ảnh")).toBeInTheDocument();
    expect(within(row("fit")).getByRole("radio", { name: "Vừa khung" })).toBeInTheDocument();
    expect(within(row("dim")).getByText("Làm nhạt ảnh")).toBeInTheDocument();
    expect(within(row("blur")).getByText("Làm nhoè ảnh")).toBeInTheDocument();
    expect(within(imageRow()).getByRole("button", { name: "Xoá" })).toBeInTheDocument();
    // no key leaks through as text
    expect(document.body.textContent).not.toMatch(/settings\.bg\./);
  });
});

describe("choosing an image", () => {
  // S-BG-3
  it("copies it, then shows the thumbnail, the info line, the dependent rows and says so", async () => {
    const { api, user } = setup();
    api.nextPickedImage = "C:\\Users\\An\\Pictures\\sunset.png";
    await user.click(await ready());
    const thumb = await within(imageRow()).findByRole("img", { name: "Preview of the background image" });
    const block = api.seed.settings.background;
    expect(block.file).not.toBe("");
    expect(block.source_name).toBeTruthy();
    expect(api.calls.filter(call => call.name === "backgroundImport")).toEqual([{ name: "backgroundImport", args: ["C:\\Users\\An\\Pictures\\sunset.png"] }]);
    expect(thumb).toHaveAttribute("src", api.backgroundUrl(block.file));
    expect(thumb).toHaveAttribute("decoding", "async");
    expect(within(imageRow()).getByRole("status")).toHaveTextContent(`${block.source_name} · ${block.width} x ${block.height} · ${formatSize(block.bytes, "en")}`);
    expect(rowIds()).toEqual(["background.image", "background.fit", "background.dim", "background.panel", "background.blur"]);
    expect(within(imageRow()).getByRole("button", { name: "Remove" })).toBeEnabled();
    expect(within(imageRow()).queryByText(t("settings.bg.limits"))).toBeNull();
    expect(useFlash.getState().text).toBe("Background set.");
    expect(screen.getByRole("button", { name: "Choose image..." })).toHaveFocus();
  });

  // S-BG-3
  it("with the keyboard: Enter on the button starts the import", async () => {
    const { api, user } = setup();
    api.nextPickedImage = "C:\\Pictures\\sunset.png";
    (await ready()).focus();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(api.seed.settings.background.file).not.toBe(""));
  });

  // S-BG-3
  it("a cancelled dialog changes nothing and shows nothing", async () => {
    const { api, user } = setup();
    api.nextPickedImage = null;
    await user.click(await ready());
    await act(async () => {});
    expect(api.calls.some(call => call.name === "pickImage")).toBe(true);
    expect(api.calls.some(call => call.name === "backgroundImport")).toBe(false);
    expect(rowIds()).toEqual(["background.image"]);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(useFlash.getState().text).toBeNull();
    expect(screen.getByRole("button", { name: "Choose image..." })).toBeEnabled();
  });

  // S-BG-3
  it("while it copies both buttons are disabled, the button is aria-busy and reads Copying...", async () => {
    const { api, user } = setup(still);
    api.nextPickedImage = "C:\\Pictures\\other.png";
    const real = api.backgroundImport.bind(api);
    let finish!: () => void;
    vi.spyOn(api, "backgroundImport").mockImplementation(path => new Promise(resolve => { finish = () => resolve(real(path)); }));
    await user.click(await ready());
    const busy = await screen.findByRole("button", { name: "Copying..." });
    expect(busy).toBeDisabled();
    expect(busy).toHaveAttribute("aria-busy", "true");
    expect(within(imageRow()).getByRole("button", { name: "Remove" })).toBeDisabled();
    await act(async () => finish());
    const done = await screen.findByRole("button", { name: "Choose image..." });
    expect(done).toBeEnabled();
    expect(done).not.toHaveAttribute("aria-busy", "true");
    expect(within(imageRow()).getByRole("button", { name: "Remove" })).toBeEnabled();
  });

  // S-BG-3
  it("does not take the focus back when the user moved on to another control while it copied", async () => {
    const { api, user } = setup(still);
    api.nextPickedImage = "C:\\Pictures\\other.png";
    const real = api.backgroundImport.bind(api);
    let finish!: () => void;
    vi.spyOn(api, "backgroundImport").mockImplementation(path => new Promise(resolve => { finish = () => resolve(real(path)); }));
    await user.click(await ready());
    await screen.findByRole("button", { name: "Copying..." });
    act(() => within(row("fit")).getByRole("radio", { name: "Tile" }).focus());
    await act(async () => finish());
    expect(await screen.findByRole("button", { name: "Choose image..." })).toBeEnabled();
    expect(within(row("fit")).getByRole("radio", { name: "Tile" })).toHaveFocus();
  });

  // S-BG-3
  it("gives the focus back to Choose when it was lost while the button was disabled", async () => {
    const { api, user } = setup(still);
    api.nextPickedImage = "C:\\Pictures\\other.png";
    const real = api.backgroundImport.bind(api);
    let finish!: () => void;
    vi.spyOn(api, "backgroundImport").mockImplementation(path => new Promise(resolve => { finish = () => resolve(real(path)); }));
    await user.click(await ready());
    // a browser drops the focus of a button that gets disabled
    act(() => (document.activeElement as HTMLElement).blur());
    expect(document.body).toHaveFocus();
    await act(async () => finish());
    expect(await screen.findByRole("button", { name: "Choose image..." })).toHaveFocus();
  });

  // S-BG-3
  it("a second click while the dialog is still open opens nothing more and imports once", async () => {
    const { api, user } = setup();
    let answer!: (path: string | null) => void;
    const pick = vi.spyOn(api, "pickImage").mockImplementation(() => new Promise(resolve => { answer = resolve; }));
    const choose = await ready();
    await user.click(choose);
    await user.click(choose);
    expect(pick).toHaveBeenCalledTimes(1);
    await act(async () => answer("C:\\Pictures\\once.png"));
    await waitFor(() => expect(api.seed.settings.background.file).not.toBe(""));
    expect(api.calls.filter(call => call.name === "backgroundImport")).toHaveLength(1);
    expect(pick).toHaveBeenCalledTimes(1);
  });
});

describe("a refused file", () => {
  const base = { message: "raw detail", limit: null, actual: null, width: null, height: null };
  const MB = 1048576;
  const cases: [string, Partial<BackgroundError>, string, string][] = [
    ["too_big", { kind: "too_big", limit: 20 * MB, actual: 24 * MB }, "This file is too big: 24 MB, the limit is 20 MB.", "Tệp quá lớn: 24 MB, giới hạn là 20 MB."],
    ["too_big with a fraction", { kind: "too_big", limit: 20 * MB, actual: 24.5 * MB }, "This file is too big: 24.5 MB, the limit is 20 MB.", "Tệp quá lớn: 24,5 MB, giới hạn là 20 MB."],
    ["too_many_pixels", { kind: "too_many_pixels", limit: 8294400, actual: 24000000, width: 6000, height: 4000 }, "This image is 6000 x 4000 (24 megapixels). The limit is 8.3 megapixels. Resize it and try again.", "Ảnh này là 6000 x 4000 (24 megapixel). Giới hạn là 8,3 megapixel. Hãy thu nhỏ rồi thử lại."],
    ["too_many_pixels, a wide strip", { kind: "too_many_pixels", limit: 8294400, actual: 3686400, width: 10000, height: 368 }, "This image is 10000 x 368 (3.7 megapixels). The limit is 8.3 megapixels.", "Ảnh này là 10000 x 368 (3,7 megapixel). Giới hạn là 8,3 megapixel."],
    ["unsupported", { kind: "unsupported" }, "This is not a supported image. Use PNG, JPG, WebP, AVIF, GIF or APNG.", "Đây không phải ảnh được hỗ trợ. Hãy dùng PNG, JPG, WebP, AVIF, GIF hoặc APNG."],
    ["corrupt", { kind: "corrupt" }, "The image looks damaged and cannot be read.", "Ảnh có vẻ bị hỏng nên không đọc được."],
    ["not_found", { kind: "not_found" }, "The file was not found. It may have been moved or deleted.", "Không tìm thấy tệp. Có thể tệp đã bị di chuyển hoặc xoá."],
    ["invalid", { kind: "invalid" }, "That path cannot be used.", "Không dùng được đường dẫn này."],
    ["io", { kind: "io", message: "disk full" }, "Couldn\'t copy the file", "Không sao chép được tệp"],
    ["save", { kind: "save", message: "database is locked" }, "Couldn't save the new background", "Đã sao chép ảnh nhưng không lưu được cài đặt"],
  ];

  // S-BG-3
  it.each(["en", "vi"] as const)("shows each kind translated, with its numbers, under the Image row; the old wallpaper stays (%s)", async language => {
    const { api, user } = setup(still, language);
    const before = structuredClone(api.seed.settings.background);
    const chooseName = language === "en" ? "Choose another..." : "Chọn ảnh khác...";
    api.nextPickedImage = "C:\\Pictures\\bad.png";
    await ready();
    for (const [name, error, enText, viText] of cases) {
      rejectNext(api, { ...base, ...error });
      await user.click(await ready());
      const alert = await within(imageRow()).findByRole("alert");
      expect(alert, name).toHaveTextContent(language === "en" ? enText : viText);
      if (error.message && (name === "io" || name === "save")) expect(within(alert).getByText(error.message)).not.toBeVisible();
      expect(alert.querySelector("svg"), name).not.toBeNull();
      expect(alert.closest(".settings-control"), name).toBe(imageRow().querySelector(".settings-control"));
      expect(screen.getByRole("button", { name: chooseName }), name).toBeEnabled();
      expect(api.seed.settings.background, name).toEqual(before);
      expect(within(imageRow()).getByRole("img")).toHaveAttribute("src", api.backgroundUrl(STILL));
      expect(useFlash.getState().text, name).toBeNull();
    }
  });

  // the spy goes on the instance, one rejection at a time
  function rejectNext(api: FakeApi, error: object) {
    vi.spyOn(api, "backgroundImport").mockRejectedValueOnce(error);
  }

  // S-BG-3
  it("reads the real FakeApi errors too: a file that is too big and one with too many pixels", async () => {
    const { api, user } = setup();
    api.nextPickedImage = "C:\\Pictures\\too-big.png";
    await user.click(await ready());
    expect(await within(imageRow()).findByRole("alert")).toHaveTextContent("This file is too big: 24 MB, the limit is 20 MB.");
    api.nextPickedImage = "C:\\Pictures\\huge.png";
    await user.click(screen.getByRole("button", { name: "Choose another..." }));
    await waitFor(() => expect(within(imageRow()).getByRole("alert")).toHaveTextContent("This image is 6000 x 4000 (24 megapixels)."));
    expect(rowIds()).toEqual(["background.image"]);
    expect(api.seed.settings.background.file).toBe("");
  });

  // S-BG-3
  it("shows the raw detail of anything that is not a background error, and a retry clears it", async () => {
    const { api, user } = setup();
    api.nextPickedImage = "C:\\Pictures\\a.png";
    api.failNext("backgroundImport", "the core is gone");
    await user.click(await ready());
    const alert = within(await within(imageRow()).findByRole("alert"));
    expect(alert.getByText("Something went wrong")).toBeVisible();
    expect(alert.getByText("the core is gone")).not.toBeVisible();
    await user.click(alert.getByText("Details", { selector: "summary" }));
    expect(alert.getByText("the core is gone")).toBeVisible();
    api.failNext("pickImage", "no dialog");
    await user.click(screen.getByRole("button", { name: "Choose another..." }));
    const retryError = within(await within(imageRow()).findByRole("alert"));
    expect(retryError.getByText("Something went wrong")).toBeVisible();
    expect(retryError.getByText("no dialog")).not.toBeVisible();
    await user.click(screen.getByRole("button", { name: "Choose another..." }));
    await waitFor(() => expect(within(imageRow()).queryByRole("alert")).toBeNull());
    expect(api.seed.settings.background.file).not.toBe("");
  });

  // S-BG-3
  it("a saved image the webview cannot decode says so and can be replaced or removed", async () => {
    const { api, user } = setup(still);
    await ready();
    const thumb = await within(imageRow()).findByRole("img");
    fireEvent.error(thumb);
    expect(await within(imageRow()).findByRole("alert")).toHaveTextContent("The saved image cannot be shown by the app. Choose another image or remove it.");
    expect(screen.getByRole("button", { name: "Choose another..." })).toBeEnabled();
    await user.click(within(imageRow()).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(rowIds()).toEqual(["background.image"]));
    expect(within(imageRow()).queryByRole("alert")).toBeNull();
    expect(api.seed.settings.background.file).toBe("");
  });
});

describe("Remove", () => {
  // S-BG-3
  it("clears the wallpaper, keeps the other choices, says so and gives the focus back to Choose", async () => {
    const { api, user } = setup({ ...still, fit: "tile", dim: 25 });
    await ready();
    await user.click(await within(imageRow()).findByRole("button", { name: "Remove" }));
    await waitFor(() => expect(rowIds()).toEqual(["background.image"]));
    expect(api.calls.map(call => call.name)).toContain("backgroundClear");
    expect(api.seed.settings.background).toMatchObject({ file: "", fit: "tile", dim: 25 });
    expect(useFlash.getState().text).toBe("Background removed.");
    expect(vi.mocked(dropFirstFrame)).toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Choose image..." })).toHaveFocus();
    expect(within(imageRow()).getByText(t("settings.bg.limits"))).toBeInTheDocument();
  });

  // S-BG-3
  it("is a quiet destructive button: ghost, small, colour and icon and text", async () => {
    setup(still);
    await ready();
    const remove = await within(imageRow()).findByRole("button", { name: "Remove" });
    expect(remove).toHaveClass("btn", "btn-ghost", "btn-sm", "bg-remove");
    expect(remove.querySelector("svg")).not.toBeNull();
    expect(remove).toHaveTextContent("Remove");
    expect(remove).not.toHaveAttribute("title");
  });

  // S-BG-3
  it("a failed removal keeps the wallpaper and reports the reason", async () => {
    const { api, user } = setup(still);
    api.failNext("backgroundClear", "the file is locked");
    await ready();
    await user.click(await within(imageRow()).findByRole("button", { name: "Remove" }));
    const alert = within(await within(imageRow()).findByRole("alert"));
    expect(alert.getByText("Something went wrong")).toBeVisible();
    expect(alert.getByText("the file is locked")).not.toBeVisible();
    expect(api.seed.settings.background.file).toBe(STILL);
    expect(rowIds()).toContain("background.fit");
  });
});

describe("saving the choices", () => {
  // S-BG-3
  it("Fit, Soften, Pause animation and Pause when inactive each write the whole block, merged from the latest stored one", async () => {
    const { api, user } = setup(animated);
    await ready();
    const before = structuredClone(api.seed.settings.background);
    expect(Object.keys(before)).toHaveLength(12);
    await user.click(within(row("fit")).getByRole("radio", { name: "Tile" }));
    await waitFor(() => expect(patches(api)).toHaveLength(1));
    expect(patches(api)[0]).toEqual({ ...before, fit: "tile" });
    // another window changed the stored block meanwhile: the next write starts from it
    act(() => useSettings.getState().set({ ...api.seed.settings, background: { ...api.seed.settings.background, dim: 33 } }));
    await user.click(screen.getByRole("switch", { name: "Pause animation" }));
    await waitFor(() => expect(patches(api)).toHaveLength(2));
    expect(patches(api)[1]).toEqual({ ...before, fit: "tile", dim: 33, paused: true });
    await user.click(screen.getByRole("switch", { name: "Pause when the window is not active" }));
    await waitFor(() => expect(patches(api)).toHaveLength(3));
    expect(patches(api)[2]).toMatchObject({ fit: "tile", paused: true, pause_inactive: false });
    for (const patch of patches(api)) {
      expect(Object.keys(patch).sort()).toEqual(Object.keys(before).sort());
      // the six server-owned fields are only ever echoed from the stored block, never edited here
      for (const key of SERVER_OWNED) expect(patch[key], key).toEqual(before[key]);
    }
  });

  // S-BG-3
  it("two quick changes are saved in order, the second on top of the first: neither is lost", async () => {
    const { api, user } = setup(animated);
    await ready();
    const real = api.settingsSet.bind(api);
    let release!: () => void;
    const held = new Promise<void>(resolve => { release = resolve; });
    vi.spyOn(api, "settingsSet").mockImplementationOnce(async patch => { await held; return real(patch); });
    await user.click(within(row("fit")).getByRole("radio", { name: "Tile" }));
    await user.click(screen.getByRole("switch", { name: "Pause animation" }));
    expect(patches(api)).toHaveLength(0);
    await act(async () => release());
    await waitFor(() => expect(patches(api)).toHaveLength(2));
    expect(patches(api)[0]).toEqual({ ...animated, fit: "tile" });
    expect(patches(api)[1]).toEqual({ ...animated, fit: "tile", paused: true });
    expect(api.seed.settings.background).toMatchObject({ fit: "tile", paused: true });
  });

  // S-BG-3
  it("Soften saves on a still image and the choice shows in the switch", async () => {
    const { api, user } = setup(still);
    const blur = await screen.findByRole("switch", { name: "Soften picture" });
    expect(blur).toBeEnabled();
    expect(blur).toHaveAttribute("aria-checked", "false");
    await user.click(blur);
    await waitFor(() => expect(api.seed.settings.background.blur).toBe(true));
    expect(blur).toHaveAttribute("aria-checked", "true");
    expect(patches(api)).toHaveLength(1);
  });

  // S-BG-3
  it("shows a failed save under its row and keeps the saved value", async () => {
    const { api, user } = setup(still);
    const tile = await screen.findByRole("radio", { name: "Tile" });
    api.failNext("settingsSet", "Cannot save fit");
    await user.click(tile);
    expect(await within(row("fit")).findByRole("alert")).toHaveTextContent("Cannot save fit");
    expect(screen.getByRole("radio", { name: "Fill" })).toHaveAttribute("aria-checked", "true");
    expect(api.seed.settings.background.fit).toBe("cover");
  });

  // S-BG-3
  it("Fit moves with the arrow keys like every segmented control", async () => {
    const { api, user } = setup(still);
    (await screen.findByRole("radio", { name: "Fill" })).focus();
    await user.keyboard("{ArrowRight}");
    await waitFor(() => expect(api.seed.settings.background.fit).toBe("contain"));
    expect(screen.getByRole("radio", { name: "Fit" })).toHaveFocus();
  });
});

describe("Fade", () => {
  const dim = () => within(row("dim"));

  // S-BG-3
  it("is a 0 to 80 slider with its value shown, a label and a description", async () => {
    setup(still);
    await ready();
    const slider = await dim().findByRole("slider", { name: "Dim the image" });
    expect(slider).toHaveAttribute("min", "0");
    expect(slider).toHaveAttribute("max", "80");
    expect(slider).toHaveAttribute("step", "1");
    expect(slider).toHaveValue("40");
    expect(slider).toHaveClass("bg-slider");
    expect(slider).toHaveAccessibleDescription(t("settings.bg.dimDescription"));
    const output = row("dim").querySelector("output")!;
    expect(output).toHaveTextContent("40%");
    expect(output).toHaveClass("bg-slider-value");
    expect(output).toHaveAttribute("for", "background.dim");
  });

  // S-BG-3
  it("previews while it is dragged without saving, and writes the whole block on release", async () => {
    const { api } = setup(still);
    await ready();
    const slider = await dim().findByRole("slider", { name: "Dim the image" });
    fireEvent.change(slider, { target: { value: "55" } });
    expect(row("dim").querySelector("output")).toHaveTextContent("55%");
    expect(document.documentElement.style.getPropertyValue("--bg-dim")).toBe("55%");
    await act(async () => {});
    expect(patches(api)).toHaveLength(0);
    fireEvent.pointerUp(slider);
    await waitFor(() => expect(patches(api)).toHaveLength(1));
    expect(patches(api)[0]).toEqual({ ...still, dim: 55 });
    expect(api.seed.settings.background.dim).toBe(55);
    fireEvent.blur(slider);
    fireEvent.keyUp(slider, { key: "Tab" });
    await act(async () => {});
    expect(patches(api)).toHaveLength(1);
  });

  // S-BG-3
  it.each([["key release", (slider: HTMLElement) => fireEvent.keyUp(slider, { key: "ArrowRight" })], ["blur", (slider: HTMLElement) => fireEvent.blur(slider)]])("also commits on %s", async (_how, release) => {
    const { api } = setup(still);
    await ready();
    const slider = await dim().findByRole("slider", { name: "Dim the image" });
    fireEvent.change(slider, { target: { value: "41" } });
    release(slider);
    await waitFor(() => expect(api.seed.settings.background.dim).toBe(41));
    expect(patches(api)).toHaveLength(1);
  });

  // S-BG-3
  it("falls back to the saved value, in the control and in the preview, when the save fails", async () => {
    const { api } = setup(still);
    await ready();
    const slider = await dim().findByRole("slider", { name: "Dim the image" });
    api.failNext("settingsSet", "disk is full");
    fireEvent.change(slider, { target: { value: "70" } });
    fireEvent.pointerUp(slider);
    expect(await dim().findByRole("alert")).toHaveTextContent("disk is full");
    expect(slider).toHaveValue("40");
    expect(document.documentElement.style.getPropertyValue("--bg-dim")).toBe("40%");
  });

  // S-BG-3
  it("keeps a drag that is newer than a save when the reply to that save lands in the middle of it", async () => {
    const { api } = setup(still);
    await ready();
    const slider = await dim().findByRole("slider", { name: "Dim the image" });
    const real = api.settingsSet.bind(api);
    let answer!: () => void;
    const held = new Promise<void>(resolve => { answer = resolve; });
    vi.spyOn(api, "settingsSet").mockImplementationOnce(async patch => { await held; return real(patch); });
    fireEvent.change(slider, { target: { value: "55" } });
    fireEvent.pointerUp(slider);
    fireEvent.change(slider, { target: { value: "70" } });
    await act(async () => answer());
    await waitFor(() => expect(api.seed.settings.background.dim).toBe(55));
    expect(slider).toHaveValue("70");
    expect(row("dim").querySelector("output")).toHaveTextContent("70%");
    expect(document.documentElement.style.getPropertyValue("--bg-dim")).toBe("70%");
    fireEvent.pointerUp(slider);
    await waitFor(() => expect(api.seed.settings.background.dim).toBe(70));
    expect(patches(api).map(patch => patch.dim)).toEqual([55, 70]);
    expect(slider).toHaveValue("70");
  });

  // S-BG-3
  it("keeps the newest value when two saves are on their way and the first one is answered", async () => {
    const { api } = setup(still);
    await ready();
    const slider = await dim().findByRole("slider", { name: "Dim the image" });
    const real = api.settingsSet.bind(api);
    const answers: (() => void)[] = [];
    vi.spyOn(api, "settingsSet").mockImplementation(async patch => { await new Promise<void>(resolve => answers.push(resolve)); return real(patch); });
    fireEvent.change(slider, { target: { value: "55" } });
    fireEvent.pointerUp(slider);
    fireEvent.change(slider, { target: { value: "70" } });
    fireEvent.pointerUp(slider);
    // the saves go one after the other: the second one starts when the first is answered
    await waitFor(() => expect(answers).toHaveLength(1));
    await act(async () => answers[0]!());
    expect(slider).toHaveValue("70");
    expect(row("dim").querySelector("output")).toHaveTextContent("70%");
    await waitFor(() => expect(answers).toHaveLength(2));
    await act(async () => answers[1]!());
    await waitFor(() => expect(api.seed.settings.background.dim).toBe(70));
    expect(slider).toHaveValue("70");
    expect(patches(api).map(patch => patch.dim)).toEqual([55, 70]);
  });

  // S-BG-3
  it("when the save of an older value fails, the drag that came after it stays and can still be saved", async () => {
    const { api } = setup(still);
    await ready();
    const slider = await dim().findByRole("slider", { name: "Dim the image" });
    let refuse!: () => void;
    const held = new Promise<void>(resolve => { refuse = resolve; });
    vi.spyOn(api, "settingsSet").mockImplementationOnce(async () => { await held; throw new Error("disk is full"); });
    fireEvent.change(slider, { target: { value: "55" } });
    fireEvent.pointerUp(slider);
    fireEvent.change(slider, { target: { value: "70" } });
    await act(async () => refuse());
    expect(await dim().findByRole("alert")).toHaveTextContent("disk is full");
    expect(slider).toHaveValue("70");
    expect(document.documentElement.style.getPropertyValue("--bg-dim")).toBe("70%");
    // the refused value is not stored: dragging back to it is a change that has to be saved
    fireEvent.change(slider, { target: { value: "55" } });
    fireEvent.pointerUp(slider);
    await waitFor(() => expect(api.seed.settings.background.dim).toBe(55));
    await waitFor(() => expect(dim().queryByRole("alert")).toBeNull());
    expect(slider).toHaveValue("55");
  });

  // S-BG-3
  it("when the older of two saves is refused and the newer one is stored, nothing is saved twice", async () => {
    const { api } = setup(still);
    await ready();
    const slider = await dim().findByRole("slider", { name: "Dim the image" });
    let refuse!: () => void;
    const held = new Promise<void>(resolve => { refuse = resolve; });
    vi.spyOn(api, "settingsSet").mockImplementationOnce(async () => { await held; throw new Error("disk is full"); });
    fireEvent.change(slider, { target: { value: "55" } });
    fireEvent.pointerUp(slider);
    fireEvent.change(slider, { target: { value: "70" } });
    fireEvent.pointerUp(slider);
    await act(async () => refuse());
    await waitFor(() => expect(api.seed.settings.background.dim).toBe(70));
    await waitFor(() => expect(dim().queryByRole("alert")).toBeNull());
    expect(slider).toHaveValue("70");
    fireEvent.blur(slider);
    await act(async () => {});
    expect(patches(api).map(patch => patch.dim)).toEqual([70]);
  });

  // S-BG-3
  it("leaves no stale preview behind when it goes away mid-drag", async () => {
    const { rerender } = setup(still);
    await ready();
    const slider = await dim().findByRole("slider", { name: "Dim the image" });
    fireEvent.change(slider, { target: { value: "62" } });
    expect(document.documentElement.style.getPropertyValue("--bg-dim")).toBe("62%");
    rerender(<BackgroundLayer />);
    expect(document.documentElement.style.getPropertyValue("--bg-dim")).toBe("40%");
  });

  // S-BG-3
  it("follows a change of the stored value made elsewhere", async () => {
    const { api } = setup(still);
    await ready();
    const slider = await dim().findByRole("slider", { name: "Dim the image" });
    act(() => useSettings.getState().set({ ...api.seed.settings, background: { ...still, dim: 10 } }));
    expect(slider).toHaveValue("10");
    expect(row("dim").querySelector("output")).toHaveTextContent("10%");
  });
});

describe("Panel transparency", () => {
  // S-BG-5
  it("previews 0 to 30, announces the live warning, and commits a complete block only on release", async () => {
    const { api } = setup(still);
    await ready();
    const panel = within(row("panel"));
    const slider = panel.getByRole("slider", { name: "Panel transparency" });
    expect(slider).toHaveAttribute("min", "0");
    expect(slider).toHaveAttribute("max", "30");
    expect(slider).toHaveAttribute("step", "1");
    expect(slider).toHaveClass("bg-slider");
    expect(panel.queryByRole("status")).toBeNull();
    for (const value of [1, 15, 30]) {
      fireEvent.change(slider, { target: { value: String(value) } });
      expect(panel.getByRole("status")).toHaveClass("bg-warning");
      expect(panel.getByRole("status")).not.toHaveClass("settings-error");
      expect(panel.queryByRole("alert")).toBeNull();
    }
    fireEvent.change(slider, { target: { value: "15" } });
    expect(document.documentElement.style.getPropertyValue("--bg-panel-less")).toBe("15%");
    expect(row("panel").querySelector("output")).toHaveTextContent("15%");
    const warning = panel.getByRole("status");
    expect(warning).toHaveClass("bg-warning");
    expect(warning.querySelector("svg")).not.toBeNull();
    expect(warning).toHaveTextContent("Text may be hard to read over very bright or very dark parts of the picture.");
    expect(slider).toHaveAccessibleDescription(`${t("settings.bg.panelDescription")} ${t("settings.bg.panelWarning")}`);
    expect(patches(api)).toHaveLength(0);
    fireEvent.pointerUp(slider);
    await waitFor(() => expect(patches(api)).toEqual([{ ...still, panel_transparency: 15 }]));
    fireEvent.change(slider, { target: { value: "0" } });
    expect(panel.queryByRole("status")).toBeNull();
    expect(row("panel").querySelectorAll(".settings-label p")).toHaveLength(1);
    fireEvent.blur(slider);
    await waitFor(() => expect(api.seed.settings.background.panel_transparency).toBe(0));
  });

  // S-BG-5
  it.each([false, true])("keeps a newer drag after an older save settles (rejected=%s)", async rejected => {
    const { api, rerender } = setup(still);
    await ready();
    const slider = within(row("panel")).getByRole("slider");
    const real = api.settingsSet.bind(api);
    let finish!: () => void;
    const held = new Promise<void>(resolve => { finish = resolve; });
    vi.spyOn(api, "settingsSet").mockImplementationOnce(async patch => { await held; if (rejected) throw new Error("disk full"); return real(patch); });
    fireEvent.change(slider, { target: { value: "10" } }); fireEvent.pointerUp(slider);
    fireEvent.change(slider, { target: { value: "30" } });
    await act(async () => finish());
    expect(slider).toHaveValue("30");
    expect(document.documentElement.style.getPropertyValue("--bg-panel-less")).toBe("30%");
    fireEvent.keyUp(slider, { key: "ArrowRight" });
    await waitFor(() => expect(api.seed.settings.background.panel_transparency).toBe(30));
    fireEvent.change(slider, { target: { value: "5" } });
    rerender(<BackgroundLayer />);
    expect(document.documentElement.style.getPropertyValue("--bg-panel-less")).toBe("30%");
  });

  // S-BG-5
  it("restores a refused value and follows external changes", async () => {
    const { api } = setup(still, "vi");
    await ready();
    const slider = within(row("panel")).getByRole("slider");
    api.failNext("settingsSet", "disk full");
    fireEvent.change(slider, { target: { value: "15" } }); fireEvent.pointerUp(slider);
    expect(await within(row("panel")).findByRole("alert")).toHaveTextContent("disk full");
    expect(slider).toHaveValue("0");
    act(() => useSettings.getState().set({ ...api.seed.settings, background: { ...still, panel_transparency: 20 } }));
    expect(slider).toHaveValue("20");
    expect(within(row("panel")).getByRole("status")).toHaveTextContent("Chữ có thể khó đọc ở những vùng rất sáng hoặc rất tối của ảnh.");
  });

  // S-BG-5
  it.each(["-100", "100", "invalid"])("commits only a legal value for input %s", async value => {
    const { api } = setup(still);
    await ready();
    const slider = within(row("panel")).getByRole("slider");
    fireEvent.change(slider, { target: { value } });
    fireEvent.pointerUp(slider);
    await act(async () => {});
    const saved = api.seed.settings.background.panel_transparency;
    expect(saved).toBeGreaterThanOrEqual(0);
    expect(saved).toBeLessThanOrEqual(30);
    expect(Number.isInteger(saved)).toBe(true);
    expect(slider).toHaveValue(String(saved));
  });

  // S-BG-5
  it.each([false, true])("keeps the newer of two queued saves when the older is refused=%s", async refused => {
    const { api } = setup(still);
    await ready();
    const slider = within(row("panel")).getByRole("slider");
    const real = api.settingsSet.bind(api);
    let finish!: () => void;
    const held = new Promise<void>(resolve => { finish = resolve; });
    vi.spyOn(api, "settingsSet").mockImplementationOnce(async patch => { await held; if (refused) throw new Error("disk full"); return real(patch); });
    fireEvent.change(slider, { target: { value: "10" } }); fireEvent.pointerUp(slider);
    fireEvent.change(slider, { target: { value: "30" } }); fireEvent.pointerUp(slider);
    await act(async () => finish());
    await waitFor(() => expect(api.seed.settings.background.panel_transparency).toBe(30));
    expect(slider).toHaveValue("30");
    fireEvent.blur(slider);
    await act(async () => {});
    expect(patches(api).map(patch => patch.panel_transparency)).toEqual(refused ? [30] : [10, 30]);
  });
});

describe("an animated image", () => {
  // S-BG-6
  it("shows its still first frame as the thumbnail, never the moving file, and says it is animated", async () => {
    const { api } = setup(animated);
    await ready();
    const thumb = await within(imageRow()).findByRole("img", { name: "Preview of the background image" });
    expect(thumb).toHaveAttribute("src", `blob:still-${ANIMATED}`);
    expect(vi.mocked(firstFrame)).toHaveBeenCalledWith(ANIMATED, api.backgroundUrl(ANIMATED));
    for (const img of document.querySelectorAll("img")) expect(img.getAttribute("src")).not.toBe(api.backgroundUrl(ANIMATED));
    expect(within(imageRow()).getByRole("status")).toHaveTextContent(`rain.gif · 1280 x 720 · ${formatSize(8000000, "en")} · animated`);
  });

  // S-BG-6
  it("warns that flashing animations can be harmful, and asks nothing of a still", async () => {
    setup(animated);
    await ready();
    expect(within(imageRow()).getByText(t("settings.bg.flash"))).toBeInTheDocument();
    expect(within(imageRow()).queryByText(t("settings.bg.limits"))).toBeNull();
  });

  // S-BG-6
  it("shows the Pause rows only for an animation, with Pause when inactive on by default; Soften is disabled with a reason", async () => {
    setup(animated);
    await ready();
    expect(rowIds()).toEqual(["background.image", "background.fit", "background.dim", "background.panel", "background.blur", "background.paused", "background.pauseInactive"]);
    expect(screen.getByRole("switch", { name: "Pause animation" })).toHaveAttribute("aria-checked", "false");
    expect(screen.getByRole("switch", { name: "Pause when the window is not active" })).toHaveAttribute("aria-checked", "true");
    const blur = screen.getByRole("switch", { name: "Soften picture" });
    expect(blur).toBeDisabled();
    expect(blur).toHaveAttribute("aria-checked", "false");
    expect(within(row("blur")).getByText("Not available for animations.")).toBeInTheDocument();
  });

  // S-BG-6
  it("shows an animation that was softened as off: the setting is ignored for it", async () => {
    setup({ ...animated, blur: true });
    expect(await screen.findByRole("switch", { name: "Soften picture" })).toHaveAttribute("aria-checked", "false");
  });

  // S-BG-6
  it("keeps a placeholder tile, and no error, when the still cannot be made", async () => {
    vi.mocked(firstFrame).mockResolvedValueOnce(null);
    setup(animated, "en", false);
    await ready();
    await act(async () => {});
    expect(imageRow().querySelector(".bg-thumb")).not.toBeNull();
    expect(imageRow().querySelector("img")).toBeNull();
    expect(within(imageRow()).queryByRole("alert")).toBeNull();
  });

  // S-BG-6
  it("forgets the still when the wallpaper stops being an animation", async () => {
    const { api, user } = setup(animated);
    await ready();
    api.nextPickedImage = "C:\\Pictures\\photo.png";
    await user.click(screen.getByRole("button", { name: "Choose image..." }));
    await waitFor(() => expect(rowIds()).not.toContain("background.paused"));
    expect(vi.mocked(dropFirstFrame)).toHaveBeenCalled();
    expect(await within(imageRow()).findByRole("img")).toHaveAttribute("src", api.backgroundUrl(api.seed.settings.background.file));
  });
});

describe("what the system says", () => {
  function stubMedia(initial: string[]) {
    const matching = new Set(initial);
    const listeners = new Map<string, Set<() => void>>();
    vi.stubGlobal("matchMedia", (query: string) => ({
      get matches() { return matching.has(query); }, media: query,
      addEventListener: (_type: string, listener: () => void) => { (listeners.get(query) ?? listeners.set(query, new Set()).get(query)!).add(listener); },
      removeEventListener: (_type: string, listener: () => void) => { listeners.get(query)?.delete(listener); },
    }));
    return { flip: (query: string, on: boolean) => act(() => { if (on) matching.add(query); else matching.delete(query); listeners.get(query)?.forEach(listener => listener()); }), listeners };
  }

  // S-BG-3
  it("says under Pause animation that reduced motion has paused it, and follows the system live", async () => {
    const media = stubMedia([]);
    setup(animated);
    await ready();
    expect(within(row("paused")).queryByText(t("settings.bg.reducedMotion"))).toBeNull();
    media.flip("(prefers-reduced-motion: reduce)", true);
    expect(within(row("paused")).getByText(t("settings.bg.reducedMotion"))).toBeInTheDocument();
    media.flip("(prefers-reduced-motion: reduce)", false);
    expect(within(row("paused")).queryByText(t("settings.bg.reducedMotion"))).toBeNull();
  });

  // S-BG-3
  it("says under Image that Windows high contrast hides the background, and follows the system live", async () => {
    const media = stubMedia(["(forced-colors: active)"]);
    setup(still);
    await ready();
    expect(within(imageRow()).getByText(t("settings.bg.highContrast"))).toBeInTheDocument();
    media.flip("(forced-colors: active)", false);
    expect(within(imageRow()).queryByText(t("settings.bg.highContrast"))).toBeNull();
  });

  // S-BG-3
  it("says nothing about either when the system asks for neither, and leaves no listener behind", async () => {
    const media = stubMedia([]);
    const { unmount } = setup(animated);
    await ready();
    expect(screen.queryByText(t("settings.bg.reducedMotion"))).toBeNull();
    expect(screen.queryByText(t("settings.bg.highContrast"))).toBeNull();
    unmount();
    expect([...media.listeners.values()].every(set => set.size === 0)).toBe(true);
  });
});

describe("every state", () => {
  // S-BG-3
  it("gives every row a description, every control a visible label and no native tooltip", async () => {
    setup(animated);
    await ready();
    expect(rowIds()).toHaveLength(7);
    for (const id of rowIds()) {
      const element = document.querySelector(`[data-row="${id}"]`)!;
      expect(element.querySelector(":scope > .settings-label .settings-description")?.textContent, id).toBeTruthy();
      expect(element.querySelector(":scope > .settings-label > label")?.textContent, id).toBeTruthy();
      for (const control of element.querySelectorAll("button, input, [role=switch], [role=radio]")) expect(computeAccessibleName(control).trim(), `${id}: ${control.outerHTML.slice(0, 80)}`).not.toBe("");
      expect(element.querySelector("[title]"), id).toBeNull();
    }
  });

  // S-BG-3
  it("keeps every button small (SettingsConsistency) and the thumbnail alt non-empty", async () => {
    setup(still);
    await ready();
    for (const button of document.querySelectorAll('[data-row^="background."] button.btn')) expect(button.className).toMatch(/\bbtn-(sm|xs|icon-sm|icon-xs)\b/);
    expect(within(imageRow()).getByRole("img")).toHaveAttribute("alt", "Preview of the background image");
  });
});

describe("background-settings.css", () => {
  const rules = [...css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^}]*)\}/g)].map(([, selector, body]) => ({ selector: selector!.trim(), body: body! }));
  const body = (selector: string) => rules.find(rule => rule.selector.split(",").map(s => s.trim()).includes(selector))?.body ?? "";

  // S-BG-3
  it("wraps Fit options within the shared 270px control column", () => {
    const fit = '.settings-field[data-row="background.fit"]';
    expect(body(fit)).toMatch(/flex-wrap:\s*wrap/);
    expect(body(`${fit} > .settings-label`)).toMatch(/flex-basis:\s*calc\(100% - 270px - var\(--space-4\)\)/);
    expect(body(`${fit} > .settings-control`)).toMatch(/min-width:\s*0/);
    expect(body(`${fit} > .settings-control`)).toMatch(/max-width:\s*100%/);
    const options = body(`${fit} .settings-control > .settings-segmented`);
    expect(options).toMatch(/flex:\s*none/);
    expect(options).toMatch(/width:\s*100%/);
    expect(options).toMatch(/max-width:\s*100%/);
    expect(options).toMatch(/flex-wrap:\s*wrap/);
    expect(options).toMatch(/height:\s*auto/);
    expect(options).toMatch(/min-height:\s*var\(--h-field\)/);
    expect(options).not.toMatch(/padding\s*:/);
  });

  // S-BG-3
  it.each(["vi", "en"] as const)("matches the responsive selectors to the rendered Fit row in %s only", async language => {
    setup(still, language);
    await ready();
    const fitRules = rules.filter(rule => rule.selector.includes('data-row="background.fit"'));
    expect(fitRules.length).toBeGreaterThanOrEqual(4);
    for (const rule of fitRules) {
      const elements = [...document.querySelectorAll(rule.selector)];
      expect(elements.length, rule.selector).toBeGreaterThan(0);
      for (const element of elements) expect(element.closest("[data-settings-row]")).toBe(row("fit"));
    }
    expect(within(row("fit")).getAllByRole("radio")).toHaveLength(4);
  });

  // S-BG-3
  it("is on the design scale, with a thumbnail slot of a reserved size", () => {
    expect(css.split("\n")[0]).toBe("/* @scale-checked */");
    expect(body(".bg-thumb")).toMatch(/width:\s*96px/);
    expect(body(".bg-thumb")).toMatch(/height:\s*54px/);
    expect(body(".bg-thumb")).toMatch(/flex:\s*none/);
  });

  // S-BG-3
  it("holds the two slider rules once, and top-aligns the Fade row so the thumb stays under the pointer", () => {
    expect(body(".bg-slider")).toMatch(/min-width:\s*0/);
    expect(body(".bg-slider")).toMatch(/flex:\s*1/);
    expect(body(".bg-slider")).toMatch(/accent-color:\s*var\(--primary\)/);
    expect(body(".bg-slider-value")).toMatch(/width:\s*40px/);
    expect(body(".bg-slider-value")).toMatch(/text-align:\s*right/);
    expect(body(".bg-slider-value")).toMatch(/font-variant-numeric:\s*tabular-nums/);
    expect(body('.settings-field[data-row="background.dim"]')).toMatch(/align-items:\s*flex-start/);
    expect(body('.settings-field[data-row="background.panel"]')).toMatch(/align-items:\s*flex-start/);
    expect(body(".bg-warning")).toMatch(/color:\s*var\(--status-warning-text\)/);
    expect(body(".bg-warning")).toMatch(/gap:\s*var\(--space-1\)/);
  });

  // S-BG-3
  it("clips text with overflow-x: clip, never overflow: hidden; the Remove text is a --destructive-text and its icon a --destructive mark", () => {
    expect(css).not.toMatch(/overflow(-x|-y)?:\s*hidden/);
    expect(body(".bg-remove")).toMatch(/color:\s*var\(--destructive-text\)/);
    expect(body(".bg-remove .i")).toMatch(/color:\s*var\(--destructive\)/);
    expect(rules.filter(rule => rule.selector.endsWith(".settings-control") && /(?:^|[;\s])(width|flex|flex-basis)\s*:/.test(rule.body))).toEqual([]);
    expect(css).not.toMatch(/\.settings-description[^{,]*\{[^}]*white-space:\s*nowrap/);
  });
});

// S-VI-1, S-BG-3: the empty image slot is an inset field, while Choose is a field-height outline action.
it("empty_background_tile_uses_the_field_style", async () => {
  setup({ file: "" }, "en", false);
  await ready();
  expect(within(imageRow()).getByRole("button", { name: "Choose image..." })).toHaveClass("btn-outline", "bg-choose");
  expect(css).toMatch(/\.bg-thumb\s*\{[^}]*border:\s*1px solid var\(--input\);[^}]*border-radius:\s*6px;[^}]*background:\s*var\(--background\)/);
  expect(css).toMatch(/\.bg-choose\s*\{[^}]*height:\s*var\(--h-field\)/);
});
