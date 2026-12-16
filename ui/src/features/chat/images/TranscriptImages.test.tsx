import { act, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { AgentEvent } from "../../../bindings/AgentEvent";
import type { TranscriptItem } from "../../../bindings/TranscriptItem";
import { setLanguage } from "../../../i18n";
import { FakeApi } from "../../../ipc/fake";
import { useSessions } from "../../../state/sessions";
import { useTranscript } from "../../../state/transcript";
import { renderWithApi } from "../../../test/render";
import { Transcript } from "../../../next/Transcript";
import { localSource } from "./ChatPictures";

const PNG = { mime: "image/png", data: "iVBORw0KGgo=", size: 8 };
let seq = 5000;
const item = (event: AgentEvent): TranscriptItem => ({ seq: ++seq, at: "2026-11-25T09:00:00Z", event });
let made = 0;

beforeEach(() => {
  setLanguage("en");
  vi.spyOn(URL, "createObjectURL").mockImplementation(() => `blob:t-${++made}`);
  vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => {});
});
afterEach(() => vi.restoreAllMocks());

async function show(items: TranscriptItem[], api = new FakeApi()) {
  const view = renderWithApi(<Transcript sessionId="s-run" />, api);
  await act(async () => { await useSessions.getState().load(api); });
  act(() => useTranscript.getState().load("s-run", items));
  return view;
}

// S-IMG-2
test("sent_images_show_tiles", async () => {
  const api = new FakeApi();
  api.chatImages.set("C:\\w\\t08-a.png", PNG);
  api.chatImages.set("C:\\w\\t08-b.png", PNG);
  await show([item({ type: "user_message", text: "look", attachments: ["C:\\w\\t08-a.png", "C:\\w\\t08-b.png", "C:\\w\\t08.md"], steered: false })], api);
  expect(await screen.findByRole("img", { name: "t08-a.png" })).toBeInTheDocument();
  expect(await screen.findByRole("img", { name: "t08-b.png" })).toBeInTheDocument();
  expect(await screen.findByText("t08.md")).toBeInTheDocument();
});

// S-IMG-2
test("missing_image_shows_chip_note", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "chatImage").mockRejectedValue(new Error("[image_missing] the picture is gone"));
  await show([item({ type: "user_message", text: "", attachments: ["C:\\w\\t08-gone.png"], steered: false })], api);
  expect(await screen.findByText("· Image no longer available")).toBeInTheDocument();
  expect(screen.getByText("t08-gone.png")).toBeInTheDocument();
});

const read = (id: string, path: string, ok: boolean): TranscriptItem[] => [
  item({ type: "tool_started", id, name: "Read", input: { file_path: path } }),
  item({ type: "tool_finished", id, ok, output_preview: ok ? "" : "no such file" }),
];

// S-IMG-2
test("read_tool_shows_image", async () => {
  const api = new FakeApi();
  api.chatImages.set("C:\\w\\t08-read.png", PNG);
  await show(read("r1", "C:\\w\\t08-read.png", true), api);
  expect(await screen.findByRole("img", { name: "t08-read.png" })).toBeInTheDocument();
  expect(screen.getByRole("button", { expanded: false })).toBeInTheDocument(); // shown without opening the group
});

// S-IMG-2
test("failed_read_shows_nothing", async () => {
  const api = new FakeApi();
  api.chatImages.set("C:\\w\\t08-failed.png", PNG);
  await show(read("r2", "C:\\w\\t08-failed.png", false), api);
  await act(async () => {});
  expect(screen.queryByRole("img", { name: "t08-failed.png" })).toBeNull();
  expect(api.calls.some(c => c.name === "chatImage")).toBe(false);
});

// S-IMG-2
test("local_markdown_image_shown", async () => {
  const api = new FakeApi();
  const cwd = api.seed.sessions.find(s => s.id === "s-run")!.cwd;
  api.chatImages.set("C:\\w\\t08-md.png", PNG);
  api.chatImages.set(`${cwd}\\docs\\t08-rel.png`, PNG);
  await show([item({ type: "assistant_text", id: "m1", text: "![chart](C:\\w\\t08-md.png)\n\n![relative](docs/t08-rel.png)" })], api);
  expect(await screen.findByRole("img", { name: "chart" })).toHaveAttribute("src", expect.stringMatching(/^blob:t-/));
  expect(await screen.findByRole("img", { name: "relative" })).toBeInTheDocument();
});

// S-IMG-2
test("remote_markdown_image_stays_text", async () => {
  const api = new FakeApi();
  await show([item({ type: "assistant_text", id: "m2", text: "![web](https://x.test/a.png) ![plain](http://x.test/b.png) ![inline](data:image/png;base64,AAAA)" })], api);
  expect(await screen.findByText("web")).toBeInTheDocument();
  expect(screen.getByText("plain")).toBeInTheDocument();
  expect(screen.getByText("inline")).toBeInTheDocument();
  expect(screen.queryByRole("img")).toBeNull();
  expect(api.calls.some(c => c.name === "chatImage")).toBe(false);
  expect(localSource("file:///C:/a.png", "C:\\w")).toBeNull();
  expect(localSource("blob:x", "C:\\w")).toBeNull();
  expect(localSource("C:%5Cw%5Ca.png", undefined)).toBe("C:\\w\\a.png");
});

// S-IMG-3: a network path can send the user's Windows sign-in to the host it names; only a network session folder (WSL) may hold one.
test("network_markdown_image_stays_text", () => {
  expect(localSource("\\\\host\\share\\a.png", "C:\\w")).toBeNull();
  expect(localSource("%5C%5Chost%5Cshare%5Ca.png", "C:\\w")).toBeNull();
  expect(localSource("\\\\host\\share\\a.png", undefined)).toBeNull();
  expect(localSource("\\\\wsl.localhost\\Ubuntu\\home\\u\\r\\a.png", "\\\\wsl.localhost\\Ubuntu\\home\\u\\r")).toBe("\\\\wsl.localhost\\Ubuntu\\home\\u\\r\\a.png");
  expect(localSource("\\\\WSL.localhost\\Ubuntu\\home\\u\\r\\a.png", "\\\\wsl.localhost\\Ubuntu\\home\\u\\r\\")).toBe("\\\\WSL.localhost\\Ubuntu\\home\\u\\r\\a.png");
  expect(localSource("\\\\wsl.localhost\\Ubuntu\\home\\u\\rx\\a.png", "\\\\wsl.localhost\\Ubuntu\\home\\u\\r")).toBeNull();
});

// S-IMG-2
test("tiles_keep_size_while_loading", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "chatImage").mockReturnValue(new Promise(() => {}));
  const { container } = await show([item({ type: "user_message", text: "x", attachments: ["C:\\w\\t08-slow.png"], steered: false })], api);
  await waitFor(() => expect(container.querySelector(".img-wait")).not.toBeNull());
  const box = container.querySelector(".img-wait") as HTMLElement;
  expect(box.style.width).toBe("80px");
  expect(box.style.height).toBe("80px");
});
