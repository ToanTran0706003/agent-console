import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { dropFirstFrame, firstFrame } from "./firstFrame";

// The engine pieces jsdom lacks are stubbed: fetch, createImageBitmap, the canvas and the object URLs.
const realCreate = URL.createObjectURL, realRevoke = URL.revokeObjectURL;
let made: string[], revoked: string[], bitmaps: { width: number; height: number; close: ReturnType<typeof vi.fn> }[];
let drawImage: ReturnType<typeof vi.fn>, toBlob: ReturnType<typeof vi.fn>;

function stubEngine({ fetchImpl, bitmapImpl, context = true, blob = true }: {
  fetchImpl?: () => Promise<unknown>; bitmapImpl?: () => Promise<unknown>; context?: boolean; blob?: boolean;
} = {}) {
  vi.stubGlobal("fetch", vi.fn(fetchImpl ?? (async () => ({ ok: true, status: 200, blob: async () => new Blob(["frames"]) }))));
  vi.stubGlobal("createImageBitmap", vi.fn(bitmapImpl ?? (async () => {
    const bitmap = { width: 64, height: 32, close: vi.fn() };
    bitmaps.push(bitmap);
    return bitmap;
  })));
  drawImage = vi.fn();
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue((context ? { drawImage } : null) as never);
  toBlob = vi.fn((callback: BlobCallback) => callback(blob ? new Blob(["still"], { type: "image/webp" }) : null));
  vi.spyOn(HTMLCanvasElement.prototype, "toBlob").mockImplementation(toBlob as never);
}

beforeEach(() => {
  made = []; revoked = []; bitmaps = [];
  Object.defineProperty(URL, "createObjectURL", { configurable: true, writable: true, value: vi.fn(() => { const url = `blob:still-${made.length + 1}`; made.push(url); return url; }) });
  Object.defineProperty(URL, "revokeObjectURL", { configurable: true, writable: true, value: vi.fn((url: string) => { revoked.push(url); }) });
  stubEngine();
});
afterEach(() => {
  dropFirstFrame();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  Object.defineProperty(URL, "createObjectURL", { configurable: true, writable: true, value: realCreate });
  Object.defineProperty(URL, "revokeObjectURL", { configurable: true, writable: true, value: realRevoke });
});

// S-BG-6
it("makes the still first frame once per file name and shares it between callers", async () => {
  const [a, b] = await Promise.all([firstFrame("bg-a.gif", "http://acbg.localhost/bg-a.gif"), firstFrame("bg-a.gif", "http://acbg.localhost/bg-a.gif")]);
  expect(a).toBe("blob:still-1");
  expect(b).toBe(a);
  expect(await firstFrame("bg-a.gif", "http://acbg.localhost/bg-a.gif")).toBe(a);
  expect(fetch).toHaveBeenCalledTimes(1);
  expect(fetch).toHaveBeenCalledWith("http://acbg.localhost/bg-a.gif");
  expect(createImageBitmap).toHaveBeenCalledTimes(1);
  expect(drawImage).toHaveBeenCalledTimes(1);
  expect(drawImage).toHaveBeenCalledWith(bitmaps[0], 0, 0);
  expect(toBlob).toHaveBeenCalledWith(expect.any(Function), "image/webp", 0.85);
  expect(made).toEqual(["blob:still-1"]);
  expect(revoked).toEqual([]);
});

// S-BG-6
it("closes the bitmap as soon as the frame is drawn, and sizes the canvas from it", async () => {
  const canvases: HTMLCanvasElement[] = [];
  const create = document.createElement.bind(document);
  vi.spyOn(document, "createElement").mockImplementation(((tag: string) => { const el = create(tag); if (tag === "canvas") canvases.push(el as HTMLCanvasElement); return el; }) as typeof document.createElement);
  await firstFrame("bg-a.gif", "http://acbg.localhost/bg-a.gif");
  expect(bitmaps).toHaveLength(1);
  expect(bitmaps[0]!.close).toHaveBeenCalledTimes(1);
  expect(canvases).toHaveLength(1);
  expect([canvases[0]!.width, canvases[0]!.height]).toEqual([64, 32]);
});

// S-BG-6
it("revokes the previous still when another file is asked for, and on drop; a dropped file is made again", async () => {
  expect(await firstFrame("bg-a.gif", "u-a")).toBe("blob:still-1");
  expect(await firstFrame("bg-b.gif", "u-b")).toBe("blob:still-2");
  expect(revoked).toEqual(["blob:still-1"]);
  dropFirstFrame();
  expect(revoked).toEqual(["blob:still-1", "blob:still-2"]);
  dropFirstFrame(); // idempotent
  expect(revoked).toHaveLength(2);
  expect(await firstFrame("bg-b.gif", "u-b")).toBe("blob:still-3");
  expect(fetch).toHaveBeenCalledTimes(3);
});

// S-BG-6
it.each([
  ["the fetch fails", { fetchImpl: () => Promise.reject(new Error("net")) }],
  ["the server answers 404", { fetchImpl: async () => ({ ok: false, status: 404, blob: async () => new Blob() }) }],
  ["the engine cannot decode the bytes", { bitmapImpl: () => Promise.reject(new Error("decode")) }],
  ["there is no 2d canvas", { context: false }],
  ["the canvas cannot encode", { blob: false }],
])("returns null, logs once and does not retry when %s", async (_cause, options) => {
  stubEngine(options);
  const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
  expect(await firstFrame("bg-a.gif", "u-a")).toBeNull();
  expect(await firstFrame("bg-a.gif", "u-a")).toBeNull();
  expect(warn).toHaveBeenCalledTimes(1);
  expect(fetch).toHaveBeenCalledTimes(1);
  expect(made).toEqual([]);
  for (const bitmap of bitmaps) expect(bitmap.close).toHaveBeenCalledTimes(1);
});

// S-BG-6
it("gives null, and no object URL behind, for a file that was replaced while its frame was being made", async () => {
  let release!: () => void;
  stubEngine({ fetchImpl: () => new Promise(resolve => { release = () => resolve({ ok: true, status: 200, blob: async () => new Blob(["frames"]) }); }) });
  const slow = firstFrame("bg-a.gif", "u-a");
  stubEngine();
  expect(await firstFrame("bg-b.gif", "u-b")).toBe("blob:still-1");
  release();
  expect(await slow).toBeNull();
  expect(made).toEqual(["blob:still-1"]);
  expect(revoked).toEqual([]);
});
