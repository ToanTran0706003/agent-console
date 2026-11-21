// A picture picked in the Files tab opens in the main area as a picture (S-DT-9): fitted to the window first, zoomed with the
// buttons, Ctrl+wheel and Ctrl +, -, 0; an svg is only ever an <img>.
import { act, fireEvent, screen, within } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { useHotkey } from "../../ui/hotkeys";
import { ChatView } from "../chat/ChatView";
import filesCss from "./files.css?raw";
import tokensCss from "../../styles/tokens.css?raw";

const SID = "s-run";
const LOGO = "assets/logo.png"; // the fake's 64 x 40 PNG, 181 bytes
const EVIL_SVG = '<svg xmlns="http://www.w3.org/2000/svg" onload="window.__pwned = 1"><script>window.__pwned = 1</script><circle r="4"/></svg>';
const base64 = (text: string) => btoa(text);

afterEach(() => {
  vi.useRealTimers();
  delete (window as unknown as { __pwned?: number }).__pwned;
  vi.restoreAllMocks();
});

/** What a window that is still on screen asks of its picture: jsdom decodes nothing, so a test says what it "decoded" to. */
function decoded(img: HTMLElement, width: number, height: number) {
  Object.defineProperty(img, "naturalWidth", { configurable: true, value: width });
  Object.defineProperty(img, "naturalHeight", { configurable: true, value: height });
  fireEvent.load(img);
}

async function renderPicture(path: string, api = new FakeApi(), extra: ReactNode = null) {
  const r = renderWithApi(<><ChatView />{extra}</>, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
  });
  act(() => {
    useUi.getState().openSession(SID);
    useUi.getState().openViewer({ kind: "file", sessionId: SID, path });
  });
  return r;
}
const picture = () => screen.findByRole("img", { name: "logo.png" });
const level = () => within(screen.getByRole("group", { name: "Điều khiển ảnh" })).getByRole("status").textContent;

// S-DT-9
test("a picture opens as a picture in the main area, in place of the binary notice", async () => {
  const { container } = await renderPicture(LOGO);
  const img = await picture();
  expect(img.tagName).toBe("IMG");
  expect(img.getAttribute("src")).toMatch(/^blob:/);
  expect(screen.getByRole("region", { name: "Nội dung của logo.png" })).toContainElement(img);
  expect(screen.queryByText(/nhị phân/)).toBeNull();
  expect(screen.getByRole("button", { name: "Quay lại chat" })).toBeInTheDocument();
  expect(container.querySelector(".fv-code, .fv-doc, .fv-refuse")).toBeNull();
});

// S-DT-9
test("the bytes the core sent are what the <img> shows, and the address is let go when the picture closes", async () => {
  const create = vi.spyOn(URL, "createObjectURL");
  const revoke = vi.spyOn(URL, "revokeObjectURL");
  const { unmount } = await renderPicture(LOGO);
  const src = (await picture()).getAttribute("src");
  expect(create).toHaveBeenCalledTimes(1);
  const blob = create.mock.calls[0]![0] as Blob;
  expect(blob.type).toBe("image/png");
  expect(blob.size).toBe(181);
  unmount();
  expect(revoke).toHaveBeenCalledWith(src);
});

// S-DT-9
test("it fits the window first, shows its size in pixels and bytes once it is decoded, and the toggle offers 100%", async () => {
  await renderPicture(LOGO);
  const img = await picture();
  expect(screen.getByText("181 B")).toBeInTheDocument(); // the size is known before the picture decodes
  decoded(img, 64, 40);
  expect(screen.getByText("64 × 40 px · 181 B")).toBeInTheDocument();
  expect(img.style.width).toBe(""); // fitted: the style sheet limits it to the window
  expect(screen.getByRole("button", { name: "100%" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Vừa khung" })).toBeNull();
});

// S-DT-9
test("the buttons zoom in and out around the picture's own size, and the toggle goes between 100% and the fit", async () => {
  const { user } = await renderPicture(LOGO);
  const img = await picture();
  decoded(img, 64, 40);
  await user.click(screen.getByRole("button", { name: "Phóng to" }));
  expect(level()).toBe("125%");
  expect(img.style.width).toBe("80px");
  expect(img.style.height).toBe("50px");
  expect(screen.getByRole("button", { name: "Vừa khung" })).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Thu nhỏ" }));
  await user.click(screen.getByRole("button", { name: "Thu nhỏ" }));
  expect(level()).toBe("80%");
  expect(img.style.width).toBe("51.2px");
  await user.click(screen.getByRole("button", { name: "Vừa khung" }));
  expect(img.style.width).toBe("");
  await user.click(screen.getByRole("button", { name: "100%" }));
  expect(level()).toBe("100%");
  expect(img.style.width).toBe("64px");
});

// S-DT-9
test("zoom stops at 5% and 1600%, and the buttons say so", async () => {
  const { user } = await renderPicture(LOGO);
  decoded(await picture(), 64, 40);
  const zoomOut = screen.getByRole("button", { name: "Thu nhỏ" });
  const zoomIn = screen.getByRole("button", { name: "Phóng to" });
  for (let n = 0; n < 40 && !zoomOut.hasAttribute("disabled"); n++) await user.click(zoomOut);
  expect(zoomOut).toBeDisabled();
  expect(level()).toBe("5%");
  for (let n = 0; n < 40 && !zoomIn.hasAttribute("disabled"); n++) await user.click(zoomIn);
  expect(zoomIn).toBeDisabled();
  expect(level()).toBe("1600%");
});

// S-DT-9
test("Ctrl+wheel zooms and is not left to the browser's page zoom; the wheel alone only scrolls", async () => {
  await renderPicture(LOGO);
  const img = await picture();
  decoded(img, 64, 40);
  const stage = screen.getByRole("region", { name: "Nội dung của logo.png" });
  expect(fireEvent.wheel(stage, { deltaY: -100 })).toBe(true); // not cancelled: it scrolls
  expect(level()).toBe("100%");
  expect(fireEvent.wheel(stage, { deltaY: -100, ctrlKey: true })).toBe(false); // cancelled: it zooms
  expect(level()).toBe("110%");
  expect(img.style.width).toBe("70.4px");
  fireEvent.wheel(stage, { deltaY: 100, ctrlKey: true });
  fireEvent.wheel(stage, { deltaY: 100, ctrlKey: true });
  expect(level()).toBe("91%");
});

// S-DT-9
test("Ctrl + and Ctrl - zoom, and Ctrl 0 goes back to the fit", async () => {
  await renderPicture(LOGO);
  const img = await picture();
  decoded(img, 64, 40);
  fireEvent.keyDown(document.body, { key: "=", code: "Equal", ctrlKey: true });
  expect(level()).toBe("125%");
  fireEvent.keyDown(document.body, { key: "=", code: "Equal", ctrlKey: true });
  expect(level()).toBe("156%");
  fireEvent.keyDown(document.body, { key: "-", code: "Minus", ctrlKey: true });
  expect(level()).toBe("125%");
  fireEvent.keyDown(document.body, { key: "0", code: "Digit0", ctrlKey: true });
  expect(img.style.width).toBe("");
  expect(screen.getByRole("button", { name: "100%" })).toBeInTheDocument();
});

// S-DT-9
test("while a picture is shown Ctrl + - 0 are the picture's, not the interface scale's; after it closes they are the scale's again", async () => {
  const scale = vi.fn();
  function Scale() {
    useHotkey("mod+=", scale, { allowInInput: true });
    return null;
  }
  await renderPicture(LOGO, new FakeApi(), <Scale />);
  decoded(await picture(), 64, 40);
  fireEvent.keyDown(document.body, { key: "=", code: "Equal", ctrlKey: true });
  expect(scale).not.toHaveBeenCalled();
  expect(level()).toBe("125%");
  act(() => useUi.getState().closeViewer());
  fireEvent.keyDown(document.body, { key: "=", code: "Equal", ctrlKey: true });
  expect(scale).toHaveBeenCalledTimes(1);
});

// S-DT-9
test("zooming survives the file being read again when the worktree's status changes, without a new address", async () => {
  vi.useFakeTimers();
  const create = vi.spyOn(URL, "createObjectURL");
  const api = new FakeApi();
  renderWithApi(<ChatView />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useUi.getState().openSession(SID);
    useUi.getState().openViewer({ kind: "file", sessionId: SID, path: LOGO });
    await vi.advanceTimersByTimeAsync(0);
  });
  const img = screen.getByRole("img", { name: "logo.png" });
  decoded(img, 64, 40);
  fireEvent.keyDown(document.body, { key: "=", code: "Equal", ctrlKey: true });
  const reads = api.calls.filter(c => c.name === "filesRead").length;
  act(() =>
    api.emit("transcript-appended", { session_id: SID, item: { seq: 9, at: "", event: { type: "file_changed", id: "x", path: LOGO, kind: "edit", diff: null } } }),
  );
  await act(async () => {
    await vi.advanceTimersByTimeAsync(1000);
  });
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
  });
  vi.useRealTimers();
  expect(api.calls.filter(c => c.name === "filesRead").length).toBeGreaterThan(reads);
  expect(level()).toBe("125%");
  expect(screen.getByRole("img", { name: "logo.png" })).toBe(img);
  expect(create).toHaveBeenCalledTimes(1);
});

// S-DT-9
test("another picture starts fitted again, and the picture's own size is not the last one's", async () => {
  const api = new FakeApi();
  const { user } = await renderPicture(LOGO, api);
  decoded(await picture(), 64, 40);
  await user.click(screen.getByRole("button", { name: "Phóng to" }));
  api.seed.filesBySession[SID]!["assets/other.png"] = api.seed.filesBySession[SID]![LOGO]!;
  act(() => useUi.getState().openViewer({ kind: "file", sessionId: SID, path: "assets/other.png" }));
  const other = await screen.findByRole("img", { name: "other.png" });
  expect(other.style.width).toBe("");
  expect(screen.getByRole("button", { name: "100%" })).toBeInTheDocument();
  expect(screen.queryByText(/64 × 40/)).toBeNull();
});

// S-DT-9
test("an svg is only ever drawn as an <img> from a blob: nothing of it is put in the page and its script never runs", async () => {
  const api = new FakeApi();
  api.seed.filesBySession[SID]!["assets/evil.svg"] = { image: "image/svg+xml", base64: base64(EVIL_SVG) };
  const create = vi.spyOn(URL, "createObjectURL");
  const { container } = await renderPicture("assets/evil.svg", api);
  const img = await screen.findByRole("img", { name: "evil.svg" });
  expect(img.tagName).toBe("IMG");
  expect(img.getAttribute("src")).toMatch(/^blob:/);
  const blob = create.mock.calls[0]![0] as Blob;
  expect(blob.type).toBe("image/svg+xml");
  expect(await blob.text()).toBe(EVIL_SVG); // the bytes are untouched: an <img> cannot run them
  const stage = screen.getByRole("region", { name: "Nội dung của evil.svg" });
  expect(stage.querySelector("svg, script, object, embed, iframe, foreignObject")).toBeNull();
  expect(container.querySelector("script")).toBeNull();
  expect((window as unknown as { __pwned?: number }).__pwned).toBeUndefined();
  expect(container.innerHTML).not.toContain("__pwned");
});

// S-DT-9
test("a picture that is too large says so with its size, in words for a picture; a text file keeps its 1 MB", async () => {
  const api = new FakeApi();
  api.seed.filesBySession[SID]!["assets/huge.png"] = { refuse: "too_large", size: 25 * 1024 * 1024 };
  await renderPicture("assets/huge.png", api);
  expect(await screen.findByText("Ảnh lớn hơn 20 MB (25,0 MB), nên không mở ở đây.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Mở trong VS Code" })).toBeInTheDocument();
  act(() => useUi.getState().openViewer({ kind: "file", sessionId: SID, path: "data/dump.sql" }));
  expect(await screen.findByText(/Tệp lớn hơn 1 MB \(5,0 MB\)/)).toBeInTheDocument();
});

// S-DT-9
test("a picture the browser cannot decode says so and offers VS Code, and no longer takes the zoom keys", async () => {
  const scale = vi.fn();
  function Scale() {
    useHotkey("mod+=", scale, { allowInInput: true });
    return null;
  }
  const api = new FakeApi();
  const { user } = await renderPicture(LOGO, api, <Scale />);
  fireEvent.error(await picture());
  expect(await screen.findByText("Không hiển thị được ảnh này (181 B).")).toBeInTheDocument();
  expect(screen.queryByRole("img", { name: "logo.png" })).toBeNull();
  expect(screen.queryByRole("group", { name: "Điều khiển ảnh" })).toBeNull();
  fireEvent.keyDown(document.body, { key: "=", code: "Equal", ctrlKey: true });
  expect(scale).toHaveBeenCalledTimes(1);
  await user.click(screen.getByRole("button", { name: "Mở trong VS Code" }));
  const root = api.sessions.find(s => s.id === SID)!.cwd;
  expect(api.calls.filter(c => c.name === "openInEditor").map(c => c.args)).toEqual([[`${root}\\assets\\logo.png`]]);
});

// S-DT-9
test("English: the controls, the fit and the size line", async () => {
  setLanguage("en");
  const { user } = await renderPicture(LOGO);
  decoded(await picture(), 64, 40);
  const bar = screen.getByRole("group", { name: "Image controls" });
  expect(within(bar).getByRole("button", { name: "Zoom in" })).toBeInTheDocument();
  expect(within(bar).getByRole("button", { name: "Zoom out" })).toBeInTheDocument();
  expect(within(bar).getByRole("status", { name: "Zoom level" })).toHaveTextContent("100%");
  expect(within(bar).getByText("64 × 40 px · 181 B")).toBeInTheDocument();
  await user.click(within(bar).getByRole("button", { name: "Zoom in" }));
  expect(within(bar).getByRole("button", { name: "Fit to window" })).toBeInTheDocument();
});

// S-DT-9
test("the picture sits on a checkerboard that is drawn from tokens both themes define, so it shows in light and in dark", () => {
  const rule = /\.iv-img\s*\{([^}]*)\}/.exec(filesCss.replace(/\/\*[\s\S]*?\*\//g, ""))?.[1] ?? "";
  expect(rule).toMatch(/background-image:[^;]*(conic|linear|repeating)-gradient/);
  const used = [...rule.matchAll(/var\((--[a-z-]+)\)/g)].map(m => m[1]!);
  expect(used.length).toBeGreaterThan(1);
  expect(rule).not.toMatch(/#[0-9a-f]{3,8}\b|rgba?\(|hsla?\(/i);
  const themes = tokensCss.replace(/\/\*[\s\S]*?\*\//g, "").split(/(?=\[data-theme="dark"\])/);
  const [light, dark] = [themes[0]!, themes.slice(1).join("")];
  for (const token of used) {
    expect(light, `${token} in the light theme`).toContain(`${token}:`);
    expect(dark, `${token} in the dark theme`).toContain(`${token}:`);
  }
});

beforeEach(() => setLanguage("vi"));
