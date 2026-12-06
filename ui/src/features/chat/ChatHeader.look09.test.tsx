// S-VI-10, S-CH-1, S-DT-2
import { act, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useMonitor } from "../../state/monitor";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { DetailsToggle } from "../bar/DetailsToggle";
import { ChatHeader } from "./ChatHeader";
import css from "./chat.css?raw";

beforeEach(() => setLanguage("en"));
afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });

test("header_ghosts_are_borderless_except_in_forced_colours", () => {
  expect(css).toMatch(/\.ch \.btn-ghost\s*\{\s*border-color: transparent;/);
  expect(css).toMatch(/@media \(forced-colors: active\)\s*\{\s*\.ch \.btn-ghost\s*\{\s*border-color: ButtonText;/);
});

test("vscode_button_opens_remote_worktree_through_the_host", async () => {
  const worktree = mkWorktree({ path: "/srv/worktrees/task" });
  const session = mkSession({ host_id: "ssh:box", worktree });
  const { api, user } = renderWithApi(<ChatHeader session={session} />);
  act(() => useHosts.setState({ hosts: [{ id: "ssh:box", kind: "ssh", name: "Build", target: "box", distro: null, work_root: "/srv/worktrees", enabled: true }] }));
  act(() => useMonitor.setState({ snapshots: { "ssh:box": { ...api.seed.monitorSnapshots[0]!, host_id: "ssh:box", state: "running" } } }));
  await user.click(screen.getByRole("button", { name: "VS Code" }));
  expect(api.calls).toContainEqual({ name: "hostOpenVscode", args: ["ssh:box", worktree.path] });
  expect(api.calls.some(c => c.name === "openInEditor")).toBe(false);
});

test("five_ports_at_960_keep_one_inline_and_all_ports_reachable", async () => {
  const previous = window.innerWidth;
  Object.defineProperty(window, "innerWidth", { configurable: true, value: 960 });
  try {
    const api = new FakeApi();
    const session = mkSession();
    const ports = [3000, 4173, 5173, 8000, 8080];
    vi.spyOn(api, "devServers").mockResolvedValue(ports.map(port => ({ hostId: session.host_id, sessionId: session.id, port, address: "127.0.0.1", pid: 1, program: null })));
    const { user, container } = renderWithApi(<ChatHeader session={session} />, api);
    const more = await screen.findByRole("button", { name: "4 more ports" });
    expect(more).toHaveTextContent("+4");
    expect(container.querySelectorAll(".ch-dev")).toHaveLength(1);
    for (const port of ports) {
      await user.click(more);
      await user.click(screen.getByRole("menuitem", { name: `:${port}` }));
      expect(api.calls).toContainEqual({ name: "openUrl", args: [`http://localhost:${port}`] });
    }
  } finally { Object.defineProperty(window, "innerWidth", { configurable: true, value: previous }); }
});

test("header_opens_vs_code", async () => {
  const worktree = mkWorktree();
  const { api, user } = renderWithApi(<ChatHeader session={mkSession({ worktree, cwd: "C:\\wrong-folder" })} />);
  await user.click(screen.getByRole("button", { name: "VS Code" }));
  expect(api.calls).toContainEqual({ name: "openInEditor", args: [worktree.path] });
});

test("header_editor_failure_is_reported", async () => {
  const api = new FakeApi();
  api.failNext("openInEditor", "[vs_code_cli_missing] VS Code unavailable");
  const { user } = renderWithApi(<ChatHeader session={mkSession({ worktree: mkWorktree() })} />, api);
  await user.click(screen.getByRole("button", { name: "VS Code" }));
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ code: "vs_code_cli_missing", detail: "VS Code unavailable" }));
});

test("header_lists_this_sessions_dev_servers_and_forwards_ssh", async () => {
  const api = new FakeApi();
  const session = mkSession({ id: "header-session", host_id: "ssh:box" });
  vi.spyOn(api, "devServers").mockResolvedValue([
    { hostId: session.host_id, port: 5173, address: "127.0.0.1", pid: 1, program: "vite", sessionId: session.id },
    { hostId: session.host_id, port: 8080, address: "127.0.0.1", pid: 2, program: "node", sessionId: "another" },
  ]);
  vi.spyOn(api, "portForward").mockResolvedValue(45173);
  const open = vi.spyOn(api, "openUrl").mockResolvedValue(undefined);
  const { user } = renderWithApi(<ChatHeader session={session} />, api);
  act(() => useHosts.setState({ hosts: [{ id: "ssh:box", kind: "ssh", name: "Build", target: "box", distro: null, work_root: "/srv/worktrees", enabled: true }] }));
  await user.click(await screen.findByRole("button", { name: /5173/ }));
  expect(api.portForward).toHaveBeenCalledWith("ssh:box", 5173);
  expect(open).toHaveBeenCalledExactlyOnceWith("http://localhost:45173");
  expect(screen.queryByRole("button", { name: /8080/ })).toBeNull();
});

test("no_dev_server_no_link", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "devServers").mockResolvedValue([]);
  const { container } = renderWithApi(<ChatHeader session={mkSession()} />, api);
  await act(async () => {});
  expect(container.querySelector(".ch-dev")).toBeNull();
});

// S-VI-10, S-DT-2: the title-bar toggle opens Changes and preserves a picked tab.
test("details_opens_on_changes_and_preserves_a_picked_tab", async () => {
  const session = mkSession();
  const { user } = renderWithApi(<DetailsToggle />);
  act(() => { useSessions.getState().upsert(session); useUi.getState().openSession(session.id); });
  await user.click(screen.getByRole("button", { name: "Details" }));
  expect(useUi.getState()).toMatchObject({ detailsOpen: true, detailsTab: "changes" });
  act(() => useUi.getState().setDetailsTab("files"));
  await user.click(screen.getByRole("button", { name: "Details" }));
  await user.click(screen.getByRole("button", { name: "Details" }));
  expect(useUi.getState()).toMatchObject({ detailsOpen: true, detailsTab: "files" });
});

test.each(["en", "vi"] as const)("need_text_in_header_%s", async language => {
  setLanguage(language);
  vi.useFakeTimers();
  vi.setSystemTime(new Date("2026-11-30T10:00:12Z"));
  const session = mkSession({ state: "needs_permission", updated_at: "2026-11-30T10:00:00Z" });
  const { rerender, unmount } = renderWithApi(<ChatHeader session={session} />);
  expect(screen.getByRole("status")).toHaveTextContent(language === "vi" ? "Cần bạn" : "Needs you");
  expect(screen.getByRole("timer")).toHaveTextContent(language === "vi" ? "đã chờ 0:12" : "waiting 0:12");
  expect(screen.getByRole("timer")).toHaveAttribute("aria-live", "off");
  await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
  expect(screen.getByRole("timer")).toHaveTextContent("0:13");
  rerender(<ChatHeader session={{ ...session, state: "working" }} />);
  expect(screen.queryByRole("timer")).toBeNull();
  unmount();
  expect(vi.getTimerCount()).toBe(0);
});

test.each([
  ["2026-11-30T10:01:00Z", "0:00"],
  ["2026-11-30T08:59:00Z", "1:01:12"],
  ["invalid", "0:00"],
])("need_wait_time_%s", async (updated_at, text) => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date("2026-11-30T10:00:12Z"));
  const { unmount } = renderWithApi(<ChatHeader session={mkSession({ state: "needs_permission", updated_at })} />);
  expect(screen.getByRole("timer")).toHaveTextContent(`waiting ${text}`);
  unmount();
  expect(vi.getTimerCount()).toBe(0);
});

// S-VI-10, S-CH-1: one header row keeps metadata in the interface font with tabular figures.
test("header_has_one_row_of_glyph_title_and_data_agent_model", () => {
  const { container } = renderWithApi(<ChatHeader session={mkSession({ model: "sonnet-test" })} />);
  expect(container.querySelector(".cst")).toHaveTextContent(/Claude.*sonnet-test/);
  expect(css).toMatch(/\.th\s*\{[^}]*font-size:\s*14px/);
  expect(css).toMatch(/\.th\s*\{[^}]*letter-spacing:\s*-\.005em/);
  expect(css).toMatch(/\.cst\s*\{[^}]*font-variant-numeric:\s*tabular-nums/);
  expect(css).toMatch(/\.cst\s*\{[^}]*font-family:\s*var\(--font-data\)/);
  expect(css).toMatch(/@media\s*\(max-width:\s*1279px\)/);
  expect(css).toMatch(/\.ch\s*\{[^}]*height:\s*48px/);
});
