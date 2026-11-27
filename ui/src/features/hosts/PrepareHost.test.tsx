import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { Terminal } from "@xterm/xterm";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { useHosts } from "../../state/hosts";
import { useSessions } from "../../state/sessions";
import { HostPanel } from "./HostPanel";

afterEach(() => vi.restoreAllMocks());
async function setup(change?: (api: FakeApi) => void, waitForReport = true) {
  const api = new FakeApi();
  api.seed.hosts.find(h => h.id === "wsl:Ubuntu")!.work_root = "/home/demo/work";
  api.seed.monitorSnapshots.find(h => h.host_id === "wsl:Ubuntu")!.state = "running";
  change?.(api);
  const check = vi.spyOn(api, "provisionCheck");
  const install = vi.spyOn(api, "provisionTerminal");
  const kill = vi.spyOn(api, "ptyKill");
  const result = renderWithApi(<HostPanel hostId="wsl:Ubuntu" name="Ubuntu" onClose={() => {}} />, api);
  await act(async () => { await useHosts.getState().load(api); });
  await result.user.click(screen.getByRole("button", { name: "Chuẩn bị máy" }));
  if (waitForReport) await screen.findByRole("heading", { name: "Cần cho phiên" });
  return { ...result, check, install, kill };
}
async function installNow(user: Awaited<ReturnType<typeof setup>>["user"]) {
  await user.click(screen.getByRole("button", { name: "Cài phần còn thiếu" }));
  await user.click(screen.getByRole("button", { name: "Cài ngay trên Ubuntu" }));
}

// S-OPS-1
it("every item state renders ready, missing and unknown dash", async () => {
  await setup();
  expect(within(screen.getByRole("group", { name: "Git" })).getByText("Sẵn sàng")).toBeVisible();
  expect(within(screen.getByRole("group", { name: "tmux" })).getByText("Thiếu")).toBeVisible();
  expect(within(screen.getByRole("group", { name: "Đăng nhập Claude" })).getByText("—")).toHaveAccessibleName("Chưa rõ");
});
// S-OPS-2
it("only fixable missing keys are offered and sent", async () => {
  const { user, install } = await setup(api => {
    const items = api.seed.provisionReports!["wsl:Ubuntu"]!.items;
    items.find(i => i.key === "git")!.fixable = true; // Ready must still be excluded.
    items.find(i => i.key === "codex")!.fixable = true; // Not in the install allowlist.
    Object.assign(items.find(i => i.key === "work_root")!, { state: "missing", fixable: true });
  });
  await user.click(screen.getByRole("button", { name: "Cài phần còn thiếu" }));
  const confirm = screen.getByRole("alertdialog", { name: "Cài phần còn thiếu trên Ubuntu" });
  expect(confirm).toHaveTextContent("apt-get install --no-upgrade tmux");
  expect(confirm).toHaveTextContent("mkdir -p");
  expect(confirm).not.toHaveTextContent("Codex");
  expect(confirm).toHaveTextContent("tmux: làm mới danh sách gói (apt-get update) rồi cài, không nâng cấp gói đã có.");
  expect(confirm).not.toHaveTextContent("Git"); // only tmux is missing
  expect(install).not.toHaveBeenCalled();
  await user.click(within(confirm).getByRole("button", { name: "Cài ngay trên Ubuntu" }));
  await waitFor(() => expect(install).toHaveBeenCalledWith("wsl:Ubuntu", ["tmux", "work_root"], expect.any(Number), expect.any(Number), expect.any(Function)));
});
// S-OPS-2
it("sudo none offers copy commands and no install button", async () => {
  await setup(api => { api.seed.provisionReports!["wsl:Ubuntu"]!.items.find(i => i.key === "sudo")!.detail = "none"; });
  expect(screen.queryByRole("button", { name: "Cài phần còn thiếu" })).toBeNull();
  expect(screen.getByText("Việc cài cần quyền sudo. Sao chép lệnh và nhờ người có quyền chạy trên máy này.")).toBeVisible();
  expect(screen.getByText("sudo apt-get update && sudo apt-get install --no-upgrade tmux")).toBeVisible();
});
// S-OPS-1
it("Copy writes the exact command and shows feedback", async () => {
  const { user } = await setup();
  const row = within(screen.getByRole("group", { name: "Codex" }));
  await user.click(row.getByRole("button", { name: "Sao chép Codex" }));
  expect(await navigator.clipboard.readText()).toBe("npm install -g @openai/codex");
  expect(row.getByRole("button", { name: "Đã sao chép Codex" })).toBeVisible();
  await waitFor(() => expect(row.getByRole("button", { name: "Sao chép Codex" })).toBeVisible(), { timeout: 3000 });
});
// S-OPS-2
it("no password field anywhere and install terminal notice is shown", async () => {
  const { user, install } = await setup();
  await installNow(user);
  await waitFor(() => expect(install).toHaveBeenCalledTimes(1));
  expect(screen.getByText("Gõ mật khẩu sudo vào terminal bên dưới; ứng dụng không lưu mật khẩu.")).toBeVisible();
  const panel = screen.getByRole("dialog", { name: "Ubuntu" });
  expect(panel.querySelector('input[type="password"], input[name*="password"], input[autocomplete*="password"]')).toBeNull();
  expect(panel.querySelectorAll("input")).toHaveLength(0);
});
// S-OPS-2
it("the check re-runs when the terminal ends and returns focus", async () => {
  const { user, api, check, install } = await setup();
  await installNow(user);
  const key = await install.mock.results[0]!.value;
  const report = api.seed.provisionReports!["wsl:Ubuntu"]!;
  report.ready = true;
  report.items.find(i => i.key === "tmux")!.state = "ready";
  await api.ptyKill(key);
  await waitFor(() => expect(check).toHaveBeenCalledTimes(2), { timeout: 2500 });
  expect(await screen.findByText("Máy đã sẵn sàng cho phiên")).toBeVisible();
  expect(screen.getByRole("region", { name: "Chuẩn bị máy" })).toHaveFocus();
});
// S-OPS-2
it("closing the panel kills the install PTY", async () => {
  const { user, unmount, install, kill } = await setup();
  await installNow(user);
  const key = await install.mock.results[0]!.value;
  unmount();
  await waitFor(() => expect(kill).toHaveBeenCalledExactlyOnceWith(key));
});
// S-OPS-2
it("closing the terminal kills the PTY and rechecks", async () => {
  const { user, install, kill, check } = await setup();
  await installNow(user);
  const key = await install.mock.results[0]!.value;
  await user.click(screen.getByRole("button", { name: "Đóng terminal" }));
  await waitFor(() => expect(kill).toHaveBeenCalledExactlyOnceWith(key));
  await waitFor(() => expect(check).toHaveBeenCalledTimes(2));
});
// S-OPS-2
// S-OPS-8
it("Busy shows the working session names", async () => {
  const { user, install, api } = await setup();
  act(() => useSessions.getState().upsert({ ...api.sessions[0]!, id: "busy-session", title: "API migration" }));
  install.mockRejectedValue(new Error('[host_busy] ops_busy:{"working":["busy-session"],"opRunning":null,"held":false}'));
  await installNow(user);
  const alert = await screen.findByRole("alert");
  expect(alert).toHaveTextContent("API migration");
  await user.click(within(alert).getByRole("button", { name: "Sao chép chi tiết" }));
  expect(await navigator.clipboard.readText()).toContain("[host_busy] ops_busy");
});

// S-OPS-1
it.each(["", "[process] "])("a failed check hides process output with prefix %j and Retry loads the checklist", async prefix => {
  const { user, check } = await setup(api => { api.failNext("provisionCheck", `${prefix}sk-test-SECRET-123`); }, false);
  const alert = await screen.findByRole("alert");
  expect(alert).not.toHaveTextContent("sk-test-SECRET-123");
  await user.click(within(alert).getByRole("button", { name: "Sao chép chi tiết" }));
  expect(await navigator.clipboard.readText()).not.toContain("sk-test-SECRET-123");
  await user.click(screen.getByRole("button", { name: "Thử lại" }));
  expect(await screen.findByRole("heading", { name: "Cần cho phiên" })).toBeVisible();
  expect(check).toHaveBeenCalledTimes(2);
});
// S-OPS-1
it("copy-only quick terminal uses the existing panel terminal", async () => {
  const { api, user } = await setup();
  const quick = vi.spyOn(api, "hostQuickTerminal");
  await user.click(within(screen.getByRole("group", { name: "Codex" })).getByRole("button", { name: "Mở Terminal nhanh · Codex" }));
  await waitFor(() => expect(quick).toHaveBeenCalledExactlyOnceWith("wsl:Ubuntu", 80, 24, expect.any(Function)));
  expect(screen.getByRole("button", { name: "Đóng Terminal nhanh" })).toBeVisible();
});
// S-OPS-2
it("stopped WSL does not run a check or start a distro", async () => {
  const { check, install } = await setup(api => { api.seed.monitorSnapshots.find(h => h.host_id === "wsl:Ubuntu")!.state = "stopped"; }, false);
  expect(await screen.findByText("Khởi động distro trước (Cài đặt › Máy › WSL)")).toBeVisible();
  expect(check).not.toHaveBeenCalled();
  expect(install).not.toHaveBeenCalled();
});
// S-OPS-2
it("a late install PTY is killed once after panel close", async () => {
  const { user, install, kill, unmount } = await setup();
  let resolve!: (key: string) => void;
  install.mockImplementation(() => new Promise(done => { resolve = done; }));
  await installNow(user);
  unmount();
  await act(async () => resolve("late-provision"));
  expect(kill).toHaveBeenCalledExactlyOnceWith("late-provision");
});
// S-OPS-2
it("install focuses the terminal and close restores the install button", async () => {
  vi.spyOn(Terminal.prototype, "open").mockImplementation(function (this: Terminal, parent) {
    const input = document.createElement("textarea");
    parent.appendChild(input);
    Object.defineProperty(this, "textarea", { value: input });
  });
  vi.spyOn(Terminal.prototype, "focus").mockImplementation(function (this: Terminal) { this.textarea?.focus(); });
  const { user } = await setup();
  await installNow(user);
  const input = await screen.findByRole("textbox", { name: /Ctrl\+Tab/ });
  await waitFor(() => expect(input).toHaveFocus());
  await user.click(screen.getByRole("button", { name: "Đóng terminal" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Cài phần còn thiếu" })).toHaveFocus());
});
// S-OPS-1
it("language changes translate the checklist and summary", async () => {
  await setup();
  act(() => setLanguage("en"));
  expect(screen.getByRole("heading", { name: "Needed for sessions" })).toBeVisible();
  expect(within(screen.getByRole("group", { name: "sudo access" })).getByText("You will type your sudo password in the terminal during installation.")).toBeVisible();
});
// S-OPS-2
it("sudo none says nothing about installing when nothing installable is missing", async () => {
  await setup(api => {
    const items = api.seed.provisionReports!["wsl:Ubuntu"]!.items;
    items.find(i => i.key === "sudo")!.detail = "none";
    Object.assign(items.find(i => i.key === "tmux")!, { state: "ready" });
  });
  expect(screen.queryByText("Việc cài cần quyền sudo. Sao chép lệnh và nhờ người có quyền chạy trên máy này.")).toBeNull();
  expect(screen.queryByRole("button", { name: "Cài phần còn thiếu" })).toBeNull();
});
// S-OPS-2
it("only the work folder missing: no apt line in the confirm", async () => {
  const { user } = await setup(api => {
    const items = api.seed.provisionReports!["wsl:Ubuntu"]!.items;
    Object.assign(items.find(i => i.key === "tmux")!, { state: "ready" });
    Object.assign(items.find(i => i.key === "work_root")!, { state: "missing", fixable: true });
  });
  await user.click(screen.getByRole("button", { name: "Cài phần còn thiếu" }));
  const confirm = screen.getByRole("alertdialog", { name: "Cài phần còn thiếu trên Ubuntu" });
  expect(confirm).toHaveTextContent("mkdir -p");
  expect(confirm).not.toHaveTextContent("apt-get");
});
