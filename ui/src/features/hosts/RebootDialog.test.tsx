import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Host } from "../../bindings/Host";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { useHosts } from "../../state/hosts";
import { useSessions } from "../../state/sessions";
import { mkSession } from "../../test/factories";
import { HostPanel } from "./HostPanel";
import { RebootBanner, RebootDialog, terminalInputBlocked, useReboots } from "./RebootDialog";

const ssh: Host = { id: "ssh:build-box", kind: "ssh", name: "build-box", distro: null, enabled: true, target: "build-box", work_root: "/home/demo/work" };

beforeEach(() => { useReboots.setState({ byHost: {} }); });
afterEach(() => { vi.restoreAllMocks(); useReboots.setState({ byHost: {} }); });

async function openDialog(api = new FakeApi()) {
  if (!api.seed.hosts.some(h => h.id === ssh.id)) api.seed.hosts.push(ssh);
  const onClose = vi.fn();
  renderWithApi(<RebootDialog host={ssh} onClose={onClose} />, api);
  await screen.findByText("Phiên trên máy");
  return { api, onClose };
}

function typeName(value: string) {
  fireEvent.change(screen.getByLabelText("Gõ tên máy build-box để xác nhận"), { target: { value } });
}
/** Restart is enabled once the name matches and the backup step knows whether a backup is offered. */
async function startButton() {
  const button = screen.getByRole("button", { name: "Khởi động lại" });
  await waitFor(() => expect(button).toBeEnabled());
  return button;
}

// S-UB-7
test.each([
  ["local", { id: "local", kind: "local", name: "Máy này", distro: null, enabled: true, target: null, work_root: null }],
  ["wsl", { id: "wsl:Ubuntu", kind: "wsl", name: "Ubuntu", distro: "Ubuntu", enabled: true, target: null, work_root: null }],
  ["docker", { id: "docker:dev", kind: "docker", name: "dev", distro: null, enabled: true, target: "dev", work_root: null }],
] as const)("not offered for %s hosts", async (_kind, host) => {
  const api = new FakeApi();
  if (!api.seed.hosts.some(h => h.id === host.id)) api.seed.hosts.push(host as Host);
  renderWithApi(<HostPanel hostId={host.id} name={host.name} onClose={() => {}} />, api);
  await act(async () => { useHosts.setState({ hosts: [host as Host] }); });
  expect(screen.queryByRole("button", { name: "Khởi động lại…" })).not.toBeInTheDocument();
});

// S-UB-7
test("offered on an enabled SSH host", async () => {
  const api = new FakeApi();
  api.seed.hosts.push(ssh);
  renderWithApi(<HostPanel hostId={ssh.id} name={ssh.name} onClose={() => {}} />, api);
  await act(async () => { useHosts.setState({ hosts: [ssh] }); });
  fireEvent.click(screen.getByRole("button", { name: "Khởi động lại…" }));
  expect(await screen.findByRole("dialog", { name: "Khởi động lại build-box" })).toBeInTheDocument();
});

// S-UB-7
test("the check list and a wrong name keeps the button disabled", async () => {
  await openDialog();
  expect(screen.getByText("Cần khởi động lại")).toBeInTheDocument();
  expect(screen.getByText("12 (bảo mật: 5)")).toBeInTheDocument();
  const start = screen.getByRole("button", { name: "Khởi động lại" });
  expect(start).toBeDisabled();
  typeName("build-bo");
  expect(start).toBeDisabled();
  typeName("  build-box ");
  expect(await startButton()).toBe(start);
});

// S-UB-7
test("sudo with a password is unavailable, with the sudoers hint and Copy", async () => {
  const api = new FakeApi();
  api.seed.rebootCheck = { ...api.seed.rebootCheck, permission: "sudo_needs_password", sudoersHint: "demo ALL=(root) NOPASSWD: /usr/sbin/reboot" };
  if (!navigator.clipboard) Object.defineProperty(navigator, "clipboard", { value: { writeText: () => Promise.resolve() }, configurable: true });
  const write = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue();
  await openDialog(api);
  expect(screen.getByText(/sudo cần mật khẩu/)).toBeInTheDocument();
  expect(screen.getByText("demo ALL=(root) NOPASSWD: /usr/sbin/reboot")).toBeInTheDocument();
  expect(screen.queryByLabelText("Gõ tên máy build-box để xác nhận")).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Sao chép" }));
  expect(write).toHaveBeenCalledWith("demo ALL=(root) NOPASSWD: /usr/sbin/reboot");
});

// S-UB-8
test("Now takes two presses and names the count", async () => {
  const api = new FakeApi();
  api.seed.sessions.push(mkSession({ id: "r1", host_id: ssh.id, state: "working" }));
  const start = vi.spyOn(api, "rebootStart");
  await openDialog(api);
  // render resets the stores: the session list is read after it, as the app does at start
  await act(async () => { await useSessions.getState().load(api); });
  fireEvent.click(screen.getByRole("radio", { name: "Khởi động lại ngay" }));
  typeName("build-box");
  fireEvent.click(await startButton());
  expect(start).not.toHaveBeenCalled();
  const confirm = await screen.findByRole("button", { name: "Bấm lần nữa: 1 phiên sẽ bị cắt ngang" });
  fireEvent.click(confirm);
  await waitFor(() => expect(start).toHaveBeenCalledWith(ssh.id, "build-box", { Now: { confirmed_cut: 1 } }));
});

// S-UB-8
test("waiting for turns sends the max wait in minutes, then follows to Back", async () => {
  const api = new FakeApi();
  const start = vi.spyOn(api, "rebootStart");
  await openDialog(api);
  fireEvent.change(screen.getByLabelText("Chờ tối đa (phút)"), { target: { value: "45" } });
  typeName("build-box");
  fireEvent.click(await startButton());
  await waitFor(() => expect(start).toHaveBeenCalledWith(ssh.id, "build-box", { AfterTurns: { max_wait_min: 45 } }));
  await act(async () => { await useReboots.getState().poll(api, ssh.id); await useReboots.getState().poll(api, ssh.id); });
  expect(await screen.findByText("Máy đã lên lại.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Xem phiên cần khôi phục" })).toBeInTheDocument();
});

// S-UB-8
test("Huỷ calls rebootCancel", async () => {
  const api = new FakeApi();
  api.seed.rebootPhases = ["waiting"];
  const cancel = vi.spyOn(api, "rebootCancel");
  await openDialog(api);
  typeName("build-box");
  fireEvent.click(await startButton());
  fireEvent.click(await screen.findByRole("button", { name: "Huỷ khởi động lại" }));
  await waitFor(() => expect(cancel).toHaveBeenCalledWith(ssh.id));
});

// S-UB-8
test("asks again after the max wait", async () => {
  useReboots.setState({ byHost: { [ssh.id]: { hostId: ssh.id, phase: "waiting", mode: { AfterTurns: { max_wait_min: 30 } }, working: ["a", "b"], waitedS: 1800, sinceSendS: null, error: null, askedAgain: true } } });
  const api = new FakeApi();
  api.seed.hosts.push(ssh);
  renderWithApi(<RebootDialog host={ssh} onClose={() => {}} />, api);
  expect(await screen.findByText("Đã chờ 30 phút, vẫn còn 2 lượt đang chạy.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Chờ thêm" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Khởi động lại ngay" })).toBeInTheDocument();
});

// S-UB-8
test("the banner on that host's terminals refuses input while the reboot runs", async () => {
  const session = mkSession({ id: "t1", host_id: ssh.id, mode: "terminal" });
  await act(async () => { useSessions.setState({ byId: { t1: session } }); });
  renderWithApi(<RebootBanner hostId={ssh.id} />, new FakeApi());
  expect(screen.queryByRole("status")).not.toBeInTheDocument();
  expect(terminalInputBlocked(ssh.id)).toBe(false);
  act(() => { useReboots.setState({ byHost: { [ssh.id]: { hostId: ssh.id, phase: "following", mode: { AfterTurns: { max_wait_min: 30 } }, working: [], waitedS: 0, sinceSendS: 65, error: null, askedAgain: false } } }); });
  expect(screen.getByRole("status")).toHaveTextContent("Máy đang khởi động lại · 1:05 · tạm không nhận phím");
  expect(terminalInputBlocked(ssh.id)).toBe(true);
  expect(terminalInputBlocked("wsl:Ubuntu")).toBe(false);
});
