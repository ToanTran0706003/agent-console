import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../../i18n";
import { FakeApi } from "../../../ipc/fake";
import { useHosts } from "../../../state/hosts";
import { useProjects } from "../../../state/projects";
import { useSessions } from "../../../state/sessions";
import { useSettings } from "../../../state/settings";
import { useUnsent } from "../../../state/unsent";
import { renderWithApi } from "../../../test/render";
import { ChatView } from "../../../next/ChatView";
import { ImageCache } from "./useChatImage";
import { useImageViewer } from "./viewer";

const PNG = { mime: "image/png", data: "iVBORw0KGgo=", size: 8 };
const pasted = "C:\\Users\\demo\\AppData\\Roaming\\com.agentconsole.app\\pasted\\shot.png";
let made = 0;
const revoked: string[] = [];

beforeEach(() => {
  setLanguage("en");
  made = 0;
  revoked.length = 0;
  vi.spyOn(URL, "createObjectURL").mockImplementation(() => `blob:img-${++made}`);
  vi.spyOn(URL, "revokeObjectURL").mockImplementation(url => { revoked.push(url); });
});
afterEach(() => {
  vi.restoreAllMocks();
  useImageViewer.getState().close();
});

async function renderWith(attachments: string[], api = new FakeApi()) {
  api.chatImages.set(pasted, PNG);
  const view = renderWithApi(<ChatView sessionId="s-wait" />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
  });
  act(() => useUnsent.getState().set("s-wait", { text: "", attachments }));
  return view;
}

// S-IMG-1
test("pasted_image_shows_thumbnail", async () => {
  const { api } = await renderWith([pasted]);
  const image = await screen.findByRole("img", { name: "shot.png" });
  expect(image).toHaveAttribute("src", expect.stringMatching(/^blob:img-/));
  expect(api.calls).toContainEqual({ name: "chatImage", args: ["s-wait", pasted] });
});

// S-IMG-1
test("non_image_keeps_chip", async () => {
  await renderWith(["C:\\w\\notes.txt"]);
  expect(await screen.findByText("notes.txt")).toBeInTheDocument();
  await waitFor(() => expect(screen.queryByRole("img", { name: "notes.txt" })).toBeNull());
});

// S-IMG-1
test("refused_keeps_chip", async () => {
  await renderWith(["C:\\secret\\photo.png"]);
  expect(await screen.findByText("photo.png")).toBeInTheDocument();
  await act(async () => {});
  expect(screen.queryByRole("img", { name: "photo.png" })).toBeNull();
});

// S-IMG-1
test("remove_from_thumbnail", async () => {
  await renderWith([pasted, "C:\\w\\notes.txt"]);
  await screen.findByRole("img", { name: "shot.png" });
  fireEvent.click(screen.getByRole("button", { name: "Remove shot.png" }));
  expect(useUnsent.getState().bySession["s-wait"]?.attachments).toEqual(["C:\\w\\notes.txt"]);
});

// S-IMG-1
test("click_opens_viewer", async () => {
  await renderWith([pasted]);
  await screen.findByRole("img", { name: "shot.png" });
  fireEvent.click(screen.getByRole("button", { name: "Open shot.png" }));
  expect(useImageViewer.getState().open).toEqual({ sessionId: "s-wait", path: pasted });
});

// S-IMG-3
test("cache_evicts_oldest_offscreen", async () => {
  const cache = new ImageCache(2, 20);
  const load = () => Promise.resolve(PNG);
  const a = cache.use("a", load);
  a.pins = 1; // on screen
  cache.use("b", load);
  await act(async () => {});
  cache.use("c", load);
  await act(async () => {});
  expect(cache.get("a")).toBeDefined();
  expect(cache.get("b")).toBeUndefined();
  expect(cache.get("c")).toBeDefined();
  expect(revoked).toEqual(["blob:img-2"]);
  cache.use("d", () => Promise.resolve({ ...PNG, size: 30 }));
  await act(async () => {});
  expect(cache.get("d")).toBeUndefined(); // over the byte limit and not on screen
  expect(cache.get("a")).toBeDefined();
});
