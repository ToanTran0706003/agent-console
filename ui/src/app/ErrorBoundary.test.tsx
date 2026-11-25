import { act, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../i18n";
import { FakeApi } from "../ipc/fake";
import { useUi } from "../state/ui";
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
  await user.click(screen.getByRole("button", { name: "Reload" }));
  expect(reload).toHaveBeenCalledOnce();
});

// S-GL-12
it("view crashes leave the sidebar usable across Chat, Settings and Split view", async () => {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("navigation", { name: "Sidebar" });
  act(() => useUi.getState().openSession("s-run"));
  expect(await screen.findByText(/Chat render failed/)).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Settings" }));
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

  await user.click(screen.getByRole("button", { name: "Settings" }));
  expect(screen.queryByText(/Chat render failed/)).not.toBeInTheDocument();
  chatFails = false;
  act(() => useUi.getState().closeSettings());

  expect(screen.queryByText("Chat recovered")).toBeInTheDocument();
  expect(screen.queryByText(/Chat render failed/)).not.toBeInTheDocument();
});
