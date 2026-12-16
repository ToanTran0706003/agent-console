import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { AgentEvent } from "../../../bindings/AgentEvent";
import type { TranscriptItem } from "../../../bindings/TranscriptItem";
import { setLanguage } from "../../../i18n";
import { FakeApi } from "../../../ipc/fake";
import { useSessions } from "../../../state/sessions";
import { useTranscript } from "../../../state/transcript";
import { renderWithApi } from "../../../test/render";
import { Transcript } from "../../../next/Transcript";
import { ImageViewerDialog, picturesOf } from "./ImageViewerDialog";
import { useImageViewer } from "./viewer";

const PNG = { mime: "image/png", data: "iVBORw0KGgo=", size: 8 };
let seq = 9000;
const item = (event: AgentEvent): TranscriptItem => ({ seq: ++seq, at: "2026-11-25T09:00:00Z", event });
const A = "C:\\w\\t09-a.png", B = "C:\\w\\t09-b.png", C = "C:\\w\\t09-c.png";
let made = 0;

beforeEach(() => {
  setLanguage("en");
  vi.spyOn(URL, "createObjectURL").mockImplementation(() => `blob:v-${++made}`);
  vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => {});
});
afterEach(() => {
  vi.restoreAllMocks();
  useImageViewer.getState().close();
});

/** The transcript with three sent pictures (so the cache knows them) and the viewer of that session. */
async function open(path = B, api = new FakeApi()) {
  for (const p of [A, B, C]) api.chatImages.set(p, PNG);
  const view = renderWithApi(<><Transcript sessionId="s-run" /><ImageViewerDialog sessionId="s-run" /></>, api);
  await act(async () => { await useSessions.getState().load(api); });
  act(() => useTranscript.getState().load("s-run", [item({ type: "user_message", text: "look", attachments: [A, B, C], steered: false })]));
  await screen.findByRole("img", { name: "t09-c.png" });
  act(() => useImageViewer.getState().show("s-run", path));
  await screen.findByRole("dialog", { name: path.split("\\").at(-1) });
  return view;
}

// S-IMG-4
test("counter_reads_position", async () => {
  await open(B);
  expect(screen.getByLabelText("Position")).toHaveTextContent("2 / 3");
});

// S-IMG-4
test("arrows_step_through_session_images", async () => {
  await open(B);
  const dialog = screen.getByRole("dialog");
  fireEvent.keyDown(dialog.querySelector(".img-viewer")!, { key: "ArrowRight" });
  expect(await screen.findByRole("dialog", { name: "t09-c.png" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Next picture" })).toBeDisabled();
  fireEvent.keyDown(screen.getByRole("dialog").querySelector(".img-viewer")!, { key: "ArrowLeft" });
  fireEvent.keyDown(screen.getByRole("dialog").querySelector(".img-viewer")!, { key: "ArrowLeft" });
  expect(await screen.findByRole("dialog", { name: "t09-a.png" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Previous picture" })).toBeDisabled();
});

// S-IMG-4
test("escape_closes", async () => {
  await open(A);
  fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(useImageViewer.getState().open).toBeUndefined();
});

// S-IMG-4
test("copy_writes_png", async () => {
  const write = vi.fn().mockResolvedValue(undefined);
  // not vi.stubGlobal: unstubbing would also drop the ResizeObserver the test setup provides
  Object.defineProperty(globalThis, "ClipboardItem", { configurable: true, value: class { constructor(public items: Record<string, Blob>) {} } });
  Object.defineProperty(HTMLImageElement.prototype, "decode", { configurable: true, value: () => Promise.resolve() });
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
  vi.spyOn(HTMLCanvasElement.prototype, "toBlob").mockImplementation(function (done: BlobCallback, type?: string) { done(new Blob(["png"], { type })); });
  await open(A);
  // after the render: user-event puts its own clipboard in place when it sets up
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { write, writeText: vi.fn() } });
  fireEvent.click(screen.getByRole("button", { name: "Copy picture" }));
  await waitFor(() => expect(write).toHaveBeenCalledOnce());
  const [[clip]] = write.mock.calls[0] as [[{ items: Record<string, Blob> }]];
  expect(Object.keys(clip.items)).toEqual(["image/png"]);
  Reflect.deleteProperty(globalThis, "ClipboardItem");
});

// S-IMG-4
test("open_and_reveal_call_core", async () => {
  const api = new FakeApi();
  await open(C, api);
  fireEvent.click(screen.getByRole("button", { name: "Open with default app" }));
  fireEvent.click(screen.getByRole("button", { name: "Show in folder" }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "revealFile", args: ["s-run", C] }));
  expect(api.calls).toContainEqual({ name: "openFile", args: ["s-run", C] });
});

// S-IMG-4
test("pictures follow the transcript and leave out failed reads", () => {
  const items = [
    item({ type: "user_message", text: "", attachments: [A], steered: false }),
    item({ type: "tool_started", id: "r1", name: "Read", input: { file_path: B } }),
    item({ type: "tool_finished", id: "r1", ok: false, output_preview: "" }),
    item({ type: "assistant_text", id: "m", text: "![x](docs/c.png) ![y](https://x.test/y.png)" }),
  ];
  expect(picturesOf(items, "C:\\w")).toEqual([A, "C:\\w\\docs\\c.png"]);
});
