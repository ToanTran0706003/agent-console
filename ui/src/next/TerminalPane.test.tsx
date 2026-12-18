import css from "./NewSession.css?raw";
import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { previewFake } from "../ipc/preview";
import { renderWithApi } from "../test/render";
import App from "./App";

it("shows a shell glyph without an agent mark on plain terminals", async () => {
  const api = previewFake("three-terminals");
  api.seed.settings.language = "en";
  renderWithApi(<App />, api);
  const shell = await screen.findByRole("tab", { name: "Shell" });
  const mark = shell.querySelector(".tab-mark")!;
  expect(mark.querySelector('svg[aria-hidden="true"] path[d="m4 17 6-6-6-6"]')).toBeInTheDocument();
  expect(within(shell).queryByRole("img", { name: /Claude|Codex/ })).toBeNull();
  const agent = screen.getAllByRole("tab").find(tab => tab !== shell)!;
  expect(within(agent).getByRole("img", { name: /Claude|Codex/ })).toBeVisible();
});

it("shows an unavailable saved host and keeps reconnect disabled", async () => {
  const api = previewFake("three-terminals");
  api.seed.settings.language = "en";
  const shell = api.seed.sessions.find(s => s.title === "Shell")!;
  api.seed.hosts.find(h => h.id === shell.host_id)!.enabled = false;
  shell.state = "disconnected";
  renderWithApi(<App />, api);
  expect(await screen.findByText("Machine unavailable.")).toBeVisible();
  expect(screen.getByRole("button", { name: "Reconnect" })).toBeDisabled();
  expect(api.calls.some(c => c.name === "sessionReconnect")).toBe(false);
});

it("never restarts a missing target and starts fresh only after explicit exit confirmation", async () => {
  const api = previewFake("three-terminals");
  api.seed.settings.language = "en";
  const open = vi.spyOn(api, "ptyOpen");
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("tab", { name: "Shell" });
  const s = api.seed.sessions.find(x => x.title === "Shell")!;
  act(() => {
    s.state = "disconnected";
    api.emit("session-changed", structuredClone(s));
  });
  api.failNext("sessionReconnect", "[remote_tmux_terminal_missing] missing");
  await user.click(await screen.findByRole("button", { name: "Reconnect" }));
  expect(await screen.findByRole("alert")).toHaveTextContent(/target/i);
  expect(open.mock.calls.some(call => call[4])).toBe(false);
  act(() => api.ptyExit(s.id, 0));
  await user.click(await screen.findByRole("button", { name: "Start fresh" }));
  await user.click(screen.getByRole("button", { name: "Cancel" }));
  expect(open.mock.calls.some(call => call[4])).toBe(false);
  await user.click(screen.getByRole("button", { name: "Start fresh" }));
  await user.click(screen.getByRole("button", { name: "Confirm restart" }));
  await waitFor(() => expect(open.mock.calls.some(call => call[0] === s.id && call[4])).toBe(true));
});

it.each([
  { code: 7, message: "Exited · code 7" },
  { code: null, message: "Terminal exited" },
  { code: 0, message: "Exited · code 0" },
])("shows the untouched terminal tab's exit banner for code $code", async ({ code, message }) => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  await api.tabsOpen({ kind: "session", session_id: "s-a1", target: null });
  const open = vi.spyOn(api, "termOpen");
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("tab", { name: "Sửa lỗi đơn hàng" });
  await user.click(screen.getByRole("button", { name: "New tab" }));
  await user.click(screen.getByRole("menuitem", { name: "New terminal" }));
  await user.click(await screen.findByRole("button", { name: "Open shell" }));
  await waitFor(() => expect(open).toHaveBeenCalled());
  const [tabId] = open.mock.calls[0]!;
  act(() => api.emit("term-ended", { tab_id: tabId, code }));
  const banner = within((await screen.findByText("Restart")).closest('[role="status"]')!);
  expect(banner.getByText(message)).toBeVisible();
  expect(banner.getByRole("button", { name: "Close" })).toBeVisible();
  expect(banner.getByRole("button", { name: "Restart" })).toBeVisible();
});

it("checks for running work before closing a local shell and keeps it on cancel", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  api.seed.settings.general.confirm_close_running = true;
  await api.tabsOpen({ kind: "session", session_id: "s-a1", target: null });
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("tab", { name: "Sửa lỗi đơn hàng" });
  await user.click(screen.getByRole("button", { name: "New tab" }));
  await user.click(screen.getByRole("menuitem", { name: "New terminal" }));
  await user.click(await screen.findByRole("button", { name: "Open shell" }));
  await waitFor(() => expect(api.calls.some(c => c.name === "termOpen")).toBe(true));
  vi.spyOn(api, "termRunningWork").mockResolvedValue(true);
  await user.click(screen.getByTitle(/Close Terminal 1/));
  await user.click(await screen.findByRole("button", { name: "Cancel" }));
  expect(screen.getByRole("tab", { name: "Terminal 1" })).toBeVisible();
  expect(api.calls.some(c => c.name === "sessionCreate")).toBe(false);
});

it("keeps the full path on a separate end-preserving label and matches the viewport to the pane", async () => {
  const api = previewFake("three-terminals");
  api.seed.settings.language = "en";
  renderWithApi(<App />, api);
  const shell = api.seed.sessions.find(s => s.title === "Shell")!;
  const path = (await screen.findByText(shell.cwd, { selector: ".terminal-line code bdi" })).closest("code");
  expect(path).toHaveAttribute("title", shell.cwd);
  expect(path?.closest(".terminal-line")?.querySelector("span")).toHaveTextContent("build-box");
  expect(css).toMatch(/@container [^{]+\{\s*[^{}]*\.terminal-origin\s*\{\s*display: none/);
  expect(css).toMatch(/\.terminal-line code\s*\{[^}]*min-width: min\(100%, \d+ch\)/);
  expect(css).toMatch(/\.term-host\s*\{[^}]*margin: var\(--space-2\)/);
  expect(css).toMatch(/\.xterm-viewport\s*\{[^}]*background: var\(--pane\)/);
});

it("drops an outdated reconnect failure after automatic recovery and focuses only the active session", async () => {
  const api = previewFake("three-terminals");
  api.seed.settings.language = "en";
  const focus = vi.spyOn(api, "sessionFocus");
  const open = vi.spyOn(api, "ptyOpen");
  let reject!: (error: Error) => void;
  vi.spyOn(api, "sessionReconnect").mockImplementation(() => new Promise((_, fail) => { reject = fail; }));
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("tab", { name: "Shell" });
  const shell = api.seed.sessions.find(x => x.title === "Shell")!;
  act(() => api.emit("session-changed", Object.assign({}, shell, { state: "disconnected" as const, reconnect: { attempt: 1, next_in_s: 3 } })));
  await user.click(await screen.findByRole("button", { name: "Reconnect" }));
  act(() => api.emit("session-changed", structuredClone(shell)));
  await waitFor(() => expect(open).toHaveBeenCalledTimes(2));
  await act(async () => reject(new Error("[remote_tmux_terminal_missing] stale")));
  expect(screen.queryByRole("alert")).toBeNull();
  expect(focus).toHaveBeenLastCalledWith(shell.id);
  await user.click(screen.getByRole("tab", { name: "Claude" }));
  expect(focus).toHaveBeenLastCalledWith(api.seed.sessions.find(s => s.title === "Claude")!.id);
  expect(open.mock.calls.some(call => call[4])).toBe(false);
});
