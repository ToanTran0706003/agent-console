import { act, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../i18n";
import { FakeApi } from "../ipc/fake";
import { useUi } from "../state/ui";
import { useTranscript } from "../state/transcript";
import { Transcript } from "../features/chat/Transcript";
import { renderWithApi } from "../test/render";
import App from "./App";
import { ErrorBoundary } from "./ErrorBoundary";

let chatFails: boolean;
vi.mock("../features/chat/ChatView", () => ({ ChatView: () => {
  if (chatFails) throw new Error("Chat render failed");
  return <div>Chat recovered</div>;
} }));
vi.mock("../features/grid/SplitView", () => ({ SplitView: () => { throw new Error("Split render failed"); } }));
vi.mock("../features/settings/SettingsPage", () => ({ SettingsPage: () => { throw new Error("Settings render failed"); } }));
vi.mock("../features/chat/MessageBubble", async importOriginal => {
  const actual = await importOriginal<typeof import("../features/chat/MessageBubble")>();
  return { ...actual, MessageBubble: (props: Parameters<typeof actual.MessageBubble>[0]) => {
    if (props.text === "broken row") throw new Error("Row render failed");
    return <actual.MessageBubble {...props} />;
  } };
});

beforeEach(() => {
  chatFails = true;
  setLanguage("en");
  vi.spyOn(console, "error").mockImplementation(() => {});
});
afterEach(() => { vi.restoreAllMocks(); vi.unstubAllGlobals(); });

function Broken(): never { throw new Error("Render exploded"); }

// S-GL-12
it("shows a recoverable panel, logs and copies the error details", async () => {
  const { user } = renderWithApi(<ErrorBoundary><Broken /></ErrorBoundary>);
  expect(screen.getByRole("alert")).toHaveTextContent("Render exploded");
  expect(screen.getByRole("heading", { name: "Something went wrong" })).toBeInTheDocument();
  expect(console.error).toHaveBeenCalledWith(expect.any(String), expect.any(Error), expect.anything());
  const copy = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue();
  await user.click(screen.getByRole("button", { name: "Copy details" }));
  expect(copy).toHaveBeenCalledWith(expect.stringContaining("Error: Render exploded"));
  const copied = copy.mock.calls[0]?.[0] ?? "";
  expect(copied).toMatch(/^Something went wrong\n\nError: Render exploded/);
  expect(copied.match(/\bBroken\b/g)?.length).toBeGreaterThanOrEqual(2);
});

// S-GL-12
it("Reload calls location.reload", async () => {
  const reload = vi.fn();
  vi.stubGlobal("location", { reload });
  const { user } = renderWithApi(<ErrorBoundary><Broken /></ErrorBoundary>);
  await user.click(screen.getByRole("button", { name: "Reload window" }));
  expect(reload).toHaveBeenCalledOnce();
});

// S-RS-19
it("row_failure_stays_in_its_row", () => {
  renderWithApi(<ErrorBoundary><Transcript sessionId="s-run" /></ErrorBoundary>);
  act(() => useTranscript.getState().load("s-run", [
    { seq: 1, at: "2026-11-28T05:00:00Z", event: { type: "assistant_text", id: "bad", text: "broken row" } },
    { seq: 2, at: "2026-11-28T05:00:01Z", event: { type: "user_message", text: "healthy row", attachments: [], steered: false } },
  ]));
  expect(screen.getByText("healthy row")).toBeInTheDocument();
  expect(screen.getByRole("heading", { name: "This item couldn't be shown." })).toHaveProperty("tagName", "H3");
  expect(screen.getByRole("button", { name: "Copy details" })).toBeInTheDocument();
});

// S-RS-19
it("chat_failure_clears_when_another_session_opens", async () => {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  renderWithApi(<App />, api);
  await screen.findByRole("navigation", { name: "Sidebar" });
  act(() => useUi.getState().openSession("s-run"));
  expect(await screen.findByText(/Chat render failed/)).toBeInTheDocument();
  chatFails = false;
  act(() => useUi.getState().openSession("s-wait"));
  expect(screen.getByText("Chat recovered")).toBeInTheDocument();
  expect(screen.queryByText(/Chat render failed/)).not.toBeInTheDocument();
});

// S-RS-19
it("inline_retry_renders_again", async () => {
  let broken = true;
  function Part() { if (broken) throw new Error("Part render failed"); return <div>Part recovered</div>; }
  const { user } = renderWithApi(<><div>Healthy neighbour</div><ErrorBoundary fallback="inline"><Part /></ErrorBoundary></>);
  expect(screen.getByRole("heading", { name: "This part couldn't be shown." })).toHaveProperty("tagName", "H3");
  const retry = screen.getByRole("button", { name: "Try again" });
  expect(retry).toHaveFocus();
  expect(screen.getByText("Healthy neighbour")).toBeInTheDocument();
  broken = false;
  await user.click(retry);
  expect(screen.getByText("Part recovered")).toBeInTheDocument();
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
});

// S-RS-19: reset keys recover failed views without remounting healthy children or taking focus elsewhere.
it("healthy_reset_key_preserves_children_and_inline_error_preserves_outside_focus", async () => {
  let broken = false;
  function Part() { return broken ? <Broken /> : <div>Healthy part</div>; }
  const view = (resetKey: string) => <>
    <ErrorBoundary resetKey={resetKey}><textarea aria-label="healthy input" /></ErrorBoundary>
    <ErrorBoundary fallback="inline"><Part /></ErrorBoundary>
  </>;
  const { rerender } = renderWithApi(view("a"));
  const input = screen.getByRole("textbox", { name: "healthy input" });
  input.focus();
  rerender(view("b"));
  expect(screen.getByRole("textbox")).toBe(input);
  expect(input).toHaveFocus();
  broken = true;
  rerender(view("b"));
  expect(screen.getByRole("button", { name: "Try again" })).toBeInTheDocument();
  expect(input).toHaveFocus();
});

// S-GL-12
it("view crashes leave the sidebar usable across Chat, Settings and Split view", async () => {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("navigation", { name: "Sidebar" });
  act(() => useUi.getState().openSession("s-run"));
  expect(await screen.findByText(/Chat render failed/)).toBeInTheDocument();
  await user.click(within(screen.getByRole("navigation", { name: "Sidebar" })).getByRole("button", { name: "Settings" }));
  expect(await screen.findByText(/Settings render failed/)).toBeInTheDocument();
  expect(screen.queryByText(/Chat render failed/)).not.toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Split view" }));
  expect(await screen.findByText(/Split render failed/)).toBeInTheDocument();
  expect(screen.queryByText(/Chat render failed/)).not.toBeInTheDocument();
  expect(screen.getByRole("navigation", { name: "Sidebar" })).toBeInTheDocument();
});

// S-GL-12
it("retries_chat_render_after_returning_from_settings", async () => {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("navigation", { name: "Sidebar" });
  act(() => useUi.getState().openSession("s-run"));
  expect(await screen.findByText(/Chat render failed/)).toBeInTheDocument();

  await user.click(within(screen.getByRole("navigation", { name: "Sidebar" })).getByRole("button", { name: "Settings" }));
  expect(screen.queryByText(/Chat render failed/)).not.toBeInTheDocument();
  chatFails = false;
  act(() => useUi.getState().closeSettings());

  expect(screen.queryByText("Chat recovered")).toBeInTheDocument();
  expect(screen.queryByText(/Chat render failed/)).not.toBeInTheDocument();
});
