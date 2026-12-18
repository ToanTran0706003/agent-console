import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { UsageSnapshot } from "../bindings/UsageSnapshot";
import { previewFake } from "../ipc/preview";
import { useSettings } from "../state/settings";
import { renderWithApi } from "../test/render";
import App from "./App";

const readings: UsageSnapshot[] = [
  { provider: "claude", account_id: "system:claude", window: "five_hour", used_percent: 62, resets_at: null },
  { provider: "codex", account_id: "system:codex", window: "five_hour", used_percent: 27, resets_at: null },
];
function statusPreview() {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  api.seed.settings.statusbar = { usage_display: "used", show_claude: true, show_codex: true, show_monitor: false };
  api.seed.usage = structuredClone(readings);
  return api;
}
const viewport = Object.getOwnPropertyDescriptor(window, "innerWidth")!;
afterEach(() => Object.defineProperty(window, "innerWidth", viewport));

it("status_bar_follows_appearance_switches", async () => {
  const api = statusPreview();
  api.seed.settings.statusbar.show_claude = false;
  renderWithApi(<App />, api);

  const bar = within(await screen.findByRole("contentinfo"));
  const codex = await bar.findByRole("button", { name: /Codex/ });
  expect(codex).toHaveTextContent("27%");
  expect(bar.queryByRole("button", { name: /Claude/ })).toBeNull();

  act(() => useSettings.getState().set({
    ...api.seed.settings, statusbar: { ...api.seed.settings.statusbar, usage_display: "remaining" },
  }));
  expect(codex).toHaveTextContent("73%");
});

it("opens Accounts when usage is empty", async () => {
  const api = statusPreview();
  api.seed.usage = [];
  const { user } = renderWithApi(<App />, api);
  const bar = within(await screen.findByRole("contentinfo", { name: "Status bar" }));
  await user.click(await bar.findByRole("button", { name: "Connect an account" }));
  expect(await screen.findByRole("dialog", { name: "AI provider accounts" })).toBeVisible();
});

it("updates a usage segment when the account reading changes", async () => {
  const api = statusPreview();
  renderWithApi(<App />, api);
  const bar = within(await screen.findByRole("contentinfo", { name: "Status bar" }));
  const codex = await bar.findByRole("button", { name: /Codex/ });
  expect(codex).toHaveTextContent("27%");
  act(() => api.emit("usage-changed", { ...readings[1]!, used_percent: 91 }));
  expect(codex).toHaveTextContent("91%");
});

it("folds provider usage into an accessible menu when the footer is narrow", async () => {
  const api = statusPreview();
  const { user } = renderWithApi(<App />, api);
  const bar = within(await screen.findByRole("contentinfo", { name: "Status bar" }));
  expect(await bar.findByRole("button", { name: /Codex/ })).toBeVisible();
  Object.defineProperty(window, "innerWidth", { configurable: true, value: 520 });
  fireEvent(window, new Event("resize"));
  expect(bar.queryByRole("button", { name: /Codex/ })).toBeNull();
  const trigger = bar.getByRole("button", { name: "Usage" });
  await user.click(trigger);
  const menu = within(screen.getByRole("menu", { name: "Usage" }));
  expect(menu.getByRole("menuitem", { name: /Claude.*62%/ })).toBeVisible();
  expect(menu.getByRole("menuitem", { name: /Codex.*27%/ })).toBeVisible();
  await user.keyboard("{Escape}");
  expect(trigger).toHaveFocus();
  await user.click(trigger);
  await user.click(screen.getByRole("menuitem", { name: /Codex.*27%/ }));
  expect(await screen.findByRole("progressbar", { name: /27%/ })).toBeVisible();
});

it("shows the needs-you count only on the Activity rail button", async () => {
  const api = statusPreview();
  renderWithApi(<App />, api);
  const bar = within(await screen.findByRole("contentinfo", { name: "Status bar" }));
  expect(bar.queryByRole("button", { name: "3 awaiting you" })).toBeNull();
  const rail = within(screen.getByRole("navigation", { name: "Destinations" }));
  expect(rail.getByRole("button", { name: "Activity" })).toHaveAccessibleDescription("3 awaiting you");
  expect(rail.getByRole("button", { name: "Activity" })).toHaveTextContent("3");
});

it("uses the shared machine monitor only while the Appearance switch is on", async () => {
  const api = statusPreview();
  const read = vi.spyOn(api, "monitorSnapshot");
  renderWithApi(<App />, api);
  const bar = within(await screen.findByRole("contentinfo", { name: "Status bar" }));
  await bar.findByRole("button", { name: /Codex/ });
  expect(bar.queryByRole("button", { name: /CPU/ })).toBeNull();
  expect(read).not.toHaveBeenCalled();
  act(() => useSettings.getState().set({
    ...api.seed.settings, statusbar: { ...api.seed.settings.statusbar, show_monitor: true },
  }));
  expect(await bar.findByRole("button", { name: /CPU/ })).toBeVisible();
  expect(read).toHaveBeenCalledTimes(1);
});

it("sets the awake mode explicitly and reads ports from the selected host", async () => {
  const api = statusPreview();
  await api.tabsOpen({ kind: "session", session_id: "s-run", target: null });
  api.seed.devServers = [{ hostId: "local", port: 1420, address: "127.0.0.1", pid: 1, program: "vite", sessionId: "s-run" }];
  const { user } = renderWithApi(<App />, api);
  const bar = within(await screen.findByRole("contentinfo", { name: "Status bar" }));
  await user.click(await bar.findByRole("button", { name: "Keep awake: Auto" }));
  await user.click(screen.getByRole("menuitemradio", { name: "Off" }));
  expect(await bar.findByRole("button", { name: "Keep awake: Off" })).toBeVisible();

  const port = await bar.findByRole("button", { name: /Listening ports.*1/i });
  await user.click(port);
  await user.click(screen.getByRole("menuitem", { name: /Open 1420/ }));
  expect(api.calls.some(call => call.name === "openUrl" && call.args[0] === "http://localhost:1420")).toBe(true);
});
