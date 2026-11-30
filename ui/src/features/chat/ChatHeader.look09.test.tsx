// S-VI-10, S-CH-1, S-DT-2
import { act, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useUi } from "../../state/ui";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { ChatHeader } from "./ChatHeader";
import css from "./chat.css?raw";

beforeEach(() => setLanguage("en"));
afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });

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

test("details_opens_on_changes_and_preserves_a_picked_tab", async () => {
  const { user } = renderWithApi(<ChatHeader session={mkSession()} />);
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

test("header_has_one_row_of_glyph_title_and_mono_agent_model", () => {
  const { container } = renderWithApi(<ChatHeader session={mkSession({ model: "sonnet-test" })} />);
  expect(container.querySelector(".cst")).toHaveTextContent(/Claude.*sonnet-test/);
  expect(css).toMatch(/\.th\s*\{[^}]*font-size:\s*14px/);
  expect(css).toMatch(/\.cst\s*\{[^}]*font-family:\s*var\(--font-mono\)/);
  expect(css).toMatch(/@media\s*\(max-width:\s*1279px\)/);
  expect(css).toMatch(/\.ch\s*\{[^}]*height:\s*48px/);
});
