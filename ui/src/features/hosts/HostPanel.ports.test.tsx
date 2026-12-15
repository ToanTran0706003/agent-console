// S-VM-12, S-VM-13
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { StrictMode } from "react";
import { Terminal } from "@xterm/xterm";
import { afterEach, expect, test, vi } from "vitest";
import type { Host } from "../../bindings/Host";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { renderWithApi } from "../../test/render";
import { HostPanel } from "./HostPanel";
import { useMonitor } from "../../state/monitor";

// New action labels assumed: Mở (or a name containing the port), Mở trong VS Code, Terminal nhanh.
// No xterm layout assertion: Quick Terminal is checked at Api.hostQuickTerminal's launch boundary.
afterEach(() => vi.restoreAllMocks());
const hosts: Host[] = [
  { id: "wsl:Ubuntu-22.04", kind: "wsl", name: "Shared display name", distro: "Ubuntu-22.04", target: null, enabled: true, work_root: "/home/dev/worktrees" },
  { id: "docker:published-web", kind: "docker", name: "Shared display name", distro: null, target: "published-web", enabled: true, work_root: "/workspace/worktrees" },
  { id: "ssh:build-box", kind: "ssh", name: "Shared display name", distro: null, target: "build-box", enabled: true, work_root: "/srv/build/worktrees" },
];

async function openPanel(host: Host, state: "running" | "stopped" = "running") {
  const api = new FakeApi();
  // Same display name, different ids/roots: actions must never look a host up by its label.
  api.seed.hosts.push(...hosts.map(row => row.id === host.id ? { ...host } : { ...row }));
  api.seed.monitorSnapshots = [{ ...api.seed.monitorSnapshots[0]!, host_id: host.id, state }];
  // For Docker this is the published HOST port, not the container's private port 3000.
  api.seed.hostPorts = [{ port: 18080, address: "0.0.0.0", process: null }];
  const ports = vi.spyOn(api, "hostPorts");
  const forward = vi.spyOn(api, "portForward");
  const urls = vi.spyOn(api, "openUrl");
  const vscode = vi.spyOn(api, "hostOpenVscode");
  const quick = vi.spyOn(api, "hostQuickTerminal");
  const result = renderWithApi(<HostPanel hostId={host.id} name={host.name} onClose={() => {}} />, api);
  await act(async () => { await useHosts.getState().load(api); });
  await screen.findByText(state === "stopped" ? "Máy này đã dừng, ứng dụng không tự khởi động nó." : "Ổ đĩa (trống / tổng)");
  return { ...result, ports, forward, urls, vscode, quick };
}

// S-VM-12
test.each(hosts)("$kind opens its listed port on localhost using the actual host id", async host => {
  const { user, ports, forward, urls } = await openPanel(host);
  if (host.kind === "ssh") forward.mockResolvedValue(54321);
  await waitFor(() => expect(ports).toHaveBeenCalledWith(host.id));
  const dialog = screen.getByRole("dialog", { name: host.name });
  const panel = within(dialog);
  await waitFor(() => expect(dialog).toHaveTextContent("18080"));
  expect(panel.queryByText(/3000/)).toBeNull();
  const open = panel.queryByRole("button", { name: /18080/ }) ?? panel.getByRole("button", { name: "Mở" });
  await user.click(open);
  const localPort = host.kind === "ssh" ? 54321 : 18080;
  await waitFor(() => expect(urls).toHaveBeenCalledWith(expect.stringMatching(new RegExp(`^http://localhost:${localPort}/?$`))));
  if (host.kind === "ssh") expect(forward).toHaveBeenCalledWith(host.id, 18080);
  expect(urls).toHaveBeenCalledTimes(1);
});

// S-VM-13
test.each(hosts)("$kind opens VS Code using this host's saved POSIX work root", async host => {
  const { user, vscode } = await openPanel(host);
  await user.click(await screen.findByRole("button", { name: "Mở trong VS Code" }));
  await waitFor(() => expect(vscode).toHaveBeenCalledWith(host.id, host.work_root));
  expect(vscode).toHaveBeenCalledTimes(1);
});

// S-VM-13
test("Quick Terminal launches only on explicit action with the actual host id and usable dimensions", async () => {
  const host = hosts[2]!;
  const { user, quick } = await openPanel(host);
  expect(quick).not.toHaveBeenCalled();
  await user.click(await screen.findByRole("button", { name: "Terminal nhanh" }));
  await waitFor(() => expect(quick).toHaveBeenCalledWith(host.id, expect.any(Number), expect.any(Number), expect.any(Function)));
  expect(quick).toHaveBeenCalledTimes(1);
  const [, cols, rows] = quick.mock.calls[0]!;
  expect(Number.isInteger(cols) && cols > 0).toBe(true);
  expect(Number.isInteger(rows) && rows > 0).toBe(true);
});

// S-VM-12, S-VM-13: stopped WSL must never be started by a panel action or a port read.
test.each([
  { label: "stopped WSL", host: hosts[0]!, state: "stopped" as const },
  { label: "disabled WSL with a stale running snapshot", host: { ...hosts[0]!, enabled: false }, state: "running" as const },
  { label: "disabled SSH with a stale running snapshot", host: { ...hosts[2]!, enabled: false }, state: "running" as const },
])("$label offers no enabled remote action", async ({ host, state }) => {
  const { user, ports, forward, urls, vscode, quick } = await openPanel(host, state);
  for (const button of screen.queryAllByRole("button", { name: /^(Mở|Terminal nhanh)|18080/ })) {
    expect(button).toBeDisabled();
    await user.click(button);
  }
  expect(ports).not.toHaveBeenCalled();
  expect(forward).not.toHaveBeenCalled();
  expect(urls).not.toHaveBeenCalled();
  expect(vscode).not.toHaveBeenCalled();
  expect(quick).not.toHaveBeenCalled();
});

test("enabled Docker works without a monitor snapshot and revalidates publication", async () => {
  const host = hosts[1]!;
  const { user, ports, forward, urls } = await openPanel(host);
  act(() => useMonitor.setState({ snapshots: {} }));
  await waitFor(() => expect(ports).toHaveBeenCalledWith(host.id));
  forward.mockResolvedValue(0);
  await user.click(await screen.findByRole("button", { name: /18080/ }));
  expect(forward).toHaveBeenCalledWith(host.id, 18080);
  expect(urls).not.toHaveBeenCalled();
  expect(await screen.findByRole("alert")).toBeVisible();
});

test("disabling a host during forwarding prevents a stale URL open", async () => {
  const host = hosts[2]!;
  const { user, forward, urls } = await openPanel(host);
  let release!: (port: number) => void;
  forward.mockImplementation(() => new Promise(resolve => { release = resolve; }));
  await user.click(await screen.findByRole("button", { name: /18080/ }));
  act(() => useHosts.setState(s => ({ hosts: s.hosts.map(h => h.id === host.id ? { ...h, enabled: false } : h) })));
  await act(async () => release(54321));
  expect(urls).not.toHaveBeenCalled();
});

test("closing Quick Terminal kills a late PTY exactly once", async () => {
  const { user, api, quick } = await openPanel(hosts[2]!);
  let release!: (id: string) => void;
  quick.mockImplementation(() => new Promise(resolve => { release = resolve; }));
  const kill = vi.spyOn(api, "ptyKill").mockResolvedValue(undefined);
  await user.click(screen.getByRole("button", { name: "Terminal nhanh" }));
  await waitFor(() => expect(quick).toHaveBeenCalledTimes(1));
  await user.click(screen.getByRole("button", { name: "Đóng Terminal nhanh" }));
  await act(async () => release("late-pty"));
  expect(kill).toHaveBeenCalledExactlyOnceWith("late-pty");
});

test("StrictMode launches only one Quick Terminal", async () => {
  const api = new FakeApi();
  const host = hosts[2]!;
  api.seed.hosts.push(host);
  api.seed.monitorSnapshots = [{ ...api.seed.monitorSnapshots[0]!, host_id: host.id, state: "running" }];
  const quick = vi.spyOn(api, "hostQuickTerminal");
  const { user } = renderWithApi(<StrictMode><HostPanel hostId={host.id} name={host.name} onClose={() => {}} /></StrictMode>, api);
  await act(async () => { await useHosts.getState().load(api); });
  await user.click(await screen.findByRole("button", { name: "Terminal nhanh" }));
  await waitFor(() => expect(quick).toHaveBeenCalledTimes(1));
});

test("Quick Terminal labels the xterm input, retains Esc/Tab and lets Ctrl+Tab leave both ways", async () => {
  let handleKey!: (event: KeyboardEvent) => boolean;
  vi.spyOn(Terminal.prototype, "attachCustomKeyEventHandler").mockImplementation(handler => { handleKey = handler; });
  vi.spyOn(Terminal.prototype, "open").mockImplementation(function (this: Terminal, parent) {
    const input = document.createElement("textarea");
    parent.appendChild(input);
    Object.defineProperty(this, "textarea", { value: input });
  });
  vi.spyOn(Terminal.prototype, "focus").mockImplementation(function (this: Terminal) { this.textarea?.focus(); });
  const host = hosts[2]!;
  const { user, rerender } = await openPanel(host);
  const close = vi.fn();
  rerender(<HostPanel hostId={host.id} name={host.name} onClose={close} />);
  await screen.findByRole("button", { name: /18080/ });
  await user.click(screen.getByRole("button", { name: "Terminal nhanh" }));
  const input = await screen.findByRole("textbox", { name: /Ctrl\+Tab/ });
  await waitFor(() => expect(input).toHaveFocus());
  expect(fireEvent.keyDown(input, { key: "Escape" })).toBe(true);
  expect(close).not.toHaveBeenCalled();
  expect(handleKey(new KeyboardEvent("keydown", { key: "Tab", cancelable: true }))).toBe(true);
  const next = new KeyboardEvent("keydown", { key: "Tab", ctrlKey: true, cancelable: true });
  expect(handleKey(next)).toBe(false);
  expect(next.defaultPrevented).toBe(true);
  expect(screen.getByRole("button", { name: /18080/ })).toHaveFocus();
  input.focus();
  expect(handleKey(new KeyboardEvent("keydown", { key: "Tab", ctrlKey: true, shiftKey: true, cancelable: true }))).toBe(false);
  expect(screen.getByRole("button", { name: "Đóng Terminal nhanh" })).toHaveFocus();
});

test("SSH sign-in belongs to the chosen machine and refreshes after Quick Terminal closes", async () => {
  const host = hosts[2]!;
  const { api, user, quick } = await openPanel(host);
  const report = structuredClone(api.seed.provisionReports!["wsl:Ubuntu"]!);
  report.hostId = host.id;
  api.seed.provisionReports![host.id] = report;
  report.items.find(i => i.key === "claude")!.state = "ready";
  const signIn = report.items.find(i => i.key === "claude_signed_in")!;
  signIn.state = "missing";
  const check = vi.spyOn(api, "provisionCheck");
  await user.click(screen.getByRole("button", { name: "Chuẩn bị máy" }));
  expect(await screen.findByText(/Đăng nhập trên Shared display name/)).toBeVisible();
  const row = (agent: string) => within(screen.getByRole("group", { name: `Đăng nhập ${agent}` }));
  expect(row("Claude").getByText("Chưa đăng nhập")).toBeVisible();
  expect(row("Codex").queryByRole("button")).toBeNull();
  expect(quick).not.toHaveBeenCalled();
  await user.click(row("Claude").getByRole("button", { name: /Mở Terminal nhanh/ }));
  await waitFor(() => expect(quick).toHaveBeenCalledExactlyOnceWith(host.id, 80, 24, expect.any(Function)));
  signIn.state = "ready";
  await user.click(screen.getByRole("button", { name: "Đóng Terminal nhanh" }));
  await waitFor(() => expect(check).toHaveBeenCalledTimes(2));
  expect(row("Claude").getByText("Sẵn sàng")).toBeVisible();
  signIn.state = "unknown";
  await user.click(screen.getByRole("button", { name: "Kiểm tra lại đăng nhập" }));
  expect(await row("Claude").findByText(/Không thể xác nhận/)).toBeVisible();
  expect(quick).toHaveBeenCalledTimes(1);
});

test("SSH without a work folder cannot open a sign-in terminal", async () => {
  const host = { ...hosts[2]!, work_root: null };
  const { api, user, quick } = await openPanel(host);
  const report = structuredClone(api.seed.provisionReports!["wsl:Ubuntu"]!);
  report.hostId = host.id;
  api.seed.provisionReports![host.id] = report;
  report.items.find(i => i.key === "claude")!.state = "ready";
  await user.click(screen.getByRole("button", { name: "Chuẩn bị máy" }));
  const row = within(await screen.findByRole("group", { name: "Đăng nhập Claude" }));
  expect(row.queryByRole("button", { name: /Terminal nhanh/ })).toBeNull();
  expect(screen.getByRole("button", { name: "Terminal nhanh" })).toBeDisabled();
  expect(quick).not.toHaveBeenCalled();
});
