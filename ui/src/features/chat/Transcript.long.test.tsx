import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useTranscript } from "../../state/transcript";
import { wireStores } from "../../state/wire";
import { renderWithApi } from "../../test/render";
import { Transcript } from "../../next/Transcript";

// Every markdown render is counted: a message whose block did not change must not be parsed again.
const markdown = vi.hoisted(() => ({ renders: 0 }));
vi.mock("react-markdown", async importOriginal => {
  const mod = await importOriginal<typeof import("react-markdown")>();
  const Counted = (props: Parameters<typeof mod.default>[0]) => {
    markdown.renders++;
    return <mod.default {...props} />;
  };
  return { ...mod, default: Counted };
});

let off: (() => void) | undefined;
beforeEach(() => setLanguage("en"));
afterEach(() => {
  off?.();
  off = undefined;
});

/** `n` alternating questions and answers ("question 0", "answer 1", …) in the store of `s-run`. */
function show(n: number) {
  const api = new FakeApi();
  renderWithApi(<Transcript sessionId="s-run" />, api);
  off = wireStores(api);
  const items: TranscriptItem[] = Array.from({ length: n }, (_, i) => ({
    seq: i + 1,
    at: "2026-11-18T09:00:00Z",
    event: i % 2 ? { type: "assistant_text", id: `a${i}`, text: `answer ${i}` } : { type: "user_message", text: `question ${i}`, attachments: [], steered: false },
  }));
  act(() => useTranscript.getState().load("s-run", items));
  return api;
}

// S-CH-2, PERF.md: a 5k-event session took 0.7–0.85 s to open and re-parsed every message on each streamed token
test("a streaming draft re-renders the draft, not every message above it", async () => {
  const api = show(150);
  markdown.renders = 0;
  act(() => api.emit("assistant-delta", { session_id: "s-run", id: "msg_D", delta: "Hel" }));
  act(() => api.emit("assistant-delta", { session_id: "s-run", id: "msg_D", delta: "lo" }));
  expect(await screen.findByText("Hello")).toBeInTheDocument();
  // the draft twice, and the last answer once when the draft joins its run
  expect(markdown.renders).toBeLessThanOrEqual(3);
});

// S-CH-2, PERF.md
test("a long transcript shows its newest 200 blocks and the earlier ones on request", () => {
  show(450);
  expect(screen.getByText("answer 449")).toBeInTheDocument();
  expect(screen.getByText("question 250")).toBeInTheDocument();
  expect(screen.queryByText("answer 249")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Show 200 earlier messages" }));
  expect(screen.getByText("answer 249")).toBeInTheDocument();
  expect(screen.queryByText("answer 49")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Show 50 earlier messages" }));
  expect(screen.getByText("question 0")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /earlier messages/ })).toBeNull();
});

test("the earlier-messages button speaks Vietnamese", () => {
  setLanguage("vi");
  show(201);
  expect(screen.getByRole("button", { name: "Hiện 1 tin cũ hơn" })).toBeInTheDocument();
});
