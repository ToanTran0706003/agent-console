import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { defaultSeed } from "../../../../ipc/seed";
import { renderWithApi } from "../../../../test/render";
import { useHosts } from "../../../../state/hosts";
import { SshKeys } from "./SshKeys";

beforeEach(() => setLanguage("vi"));

function setup(edit?: (seed: ReturnType<typeof defaultSeed>) => void) {
  const seed = defaultSeed();
  edit?.(seed);
  const api = new FakeApi(seed);
  const view = renderWithApi(<SshKeys />, api);
  act(() => useHosts.setState({ hosts: seed.hosts }));
  return { ...view, api };
}

async function create(user: ReturnType<typeof setup>["user"], name = "build-box") {
  await user.type(screen.getByRole("textbox", { name: "Tên khoá" }), name);
  await user.type(screen.getByRole("textbox", { name: "Tên gợi nhớ (Host)" }), "build-box");
  await user.type(screen.getByRole("textbox", { name: "Địa chỉ (HostName)" }), "10.0.0.5");
  await user.type(screen.getByRole("textbox", { name: "Người dùng (User)" }), "demo");
  await user.click(screen.getByRole("button", { name: "Tạo khoá" }));
}

// S-UB-14
it("an invalid name is an inline error and creates nothing", async () => {
  const { api, user } = setup();
  const make = vi.spyOn(api, "sshKeyCreate");
  await user.type(screen.getByRole("textbox", { name: "Tên khoá" }), "Build Box");
  const field = screen.getByRole("textbox", { name: "Tên khoá" });
  expect(field).toHaveAttribute("aria-invalid", "true");
  expect(screen.getByText("Chỉ chữ thường, số và dấu gạch ngang, tối đa 32 ký tự")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Tạo khoá" })).toBeDisabled();
  expect(make).not.toHaveBeenCalled();
});

// S-UB-14
it("states the no-passphrase risk before creating", () => {
  setup();
  expect(screen.getByText(/Khoá không có mật khẩu bảo vệ/)).toBeInTheDocument();
});

// S-UB-14
it("a created key shows the public key, fingerprint, install command and config block, each with Copy", async () => {
  const { user } = setup();
  const write = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", { value: { writeText: write }, configurable: true });
  await create(user);
  const key = await screen.findByRole("group", { name: "build-box" });
  expect(within(key).getByText(/SHA256:fake-preview-key/)).toBeInTheDocument();
  for (const label of ["Khoá công khai", "Lệnh cài", "Khối ~/.ssh/config"]) {
    await user.click(within(key).getByRole("button", { name: `Sao chép ${label}` }));
  }
  expect(write).toHaveBeenCalledTimes(3);
  expect(write.mock.calls[0]![0]).toMatch(/^ssh-ed25519 /);
  expect(write.mock.calls[1]![0]).toMatch(/^ssh -- 'demo@10\.0\.0\.5'/);
  expect(write.mock.calls[2]![0]).toMatch(/^Host build-box\n/);
});

// S-UB-14
it("Cài bằng mật khẩu một lần opens the install terminal under the notice", async () => {
  const { api, user } = setup();
  const open = vi.spyOn(api, "sshKeyInstallTerminal");
  await create(user);
  const key = await screen.findByRole("group", { name: "build-box" });
  expect(within(key).getByRole("textbox", { name: "Đăng nhập (user@host)" })).toHaveValue("demo@10.0.0.5");
  await user.click(within(key).getByRole("button", { name: "Cài bằng mật khẩu một lần" }));
  expect(await within(key).findByText("Gõ mật khẩu vào terminal; ứng dụng không lưu mật khẩu")).toBeInTheDocument();
  await waitFor(() => expect(open).toHaveBeenCalledWith("demo@10.0.0.5", "build-box", expect.any(Number), expect.any(Number), expect.any(Function)));
});

// S-UB-14
it("no password field exists anywhere in the pane", async () => {
  const { container, user } = setup();
  await create(user);
  const key = await screen.findByRole("group", { name: "build-box" });
  await user.click(within(key).getByRole("button", { name: "Cài bằng mật khẩu một lần" }));
  await screen.findByText("Gõ mật khẩu vào terminal; ứng dụng không lưu mật khẩu");
  expect(container.querySelector('input[type="password"]')).toBeNull();
  expect(container.querySelector('input[autocomplete*="password"]')).toBeNull();
});

// S-UB-14
it("Kiểm tra runs the preflight of the alias's host", async () => {
  const { api, user } = setup(seed => {
    seed.hosts.push({ id: "ssh:build-box", kind: "ssh", name: "build-box", distro: null, enabled: true, target: "build-box", work_root: "/home/demo/work" });
    seed.sshKeys = [{ name: "build-box", path: "C:/fake-data/ssh/build-box", public_key: "ssh-ed25519 AAAA agent-console", fingerprint: "SHA256:x", install_command: "ssh -- 'demo@h' x", config_snippet: "Host build-box\n", used_by: ["build-box"] }];
  });
  const check = vi.spyOn(api, "hostPreflight");
  const key = await screen.findByRole("group", { name: "build-box" });
  await user.click(within(key).getByRole("button", { name: "Kiểm tra build-box" }));
  await waitFor(() => expect(check).toHaveBeenCalledWith("ssh:build-box"));
});

// S-UB-14
it("deleting takes two presses and names the hosts that use the key", async () => {
  const { api, user } = setup(seed => {
    seed.sshKeys = [{ name: "build-box", path: "C:/fake-data/ssh/build-box", public_key: "ssh-ed25519 AAAA agent-console", fingerprint: "SHA256:x", install_command: "ssh -- 'demo@h' x", config_snippet: "Host build-box\n", used_by: ["build-box", "ci"] }];
  });
  const remove = vi.spyOn(api, "sshKeyDelete");
  const key = await screen.findByRole("group", { name: "build-box" });
  await user.click(within(key).getByRole("button", { name: "Xoá khoá" }));
  expect(remove).not.toHaveBeenCalled();
  expect(within(key).getByRole("status")).toHaveTextContent("build-box, ci sẽ không đăng nhập được bằng khoá này");
  await user.click(within(key).getByRole("button", { name: "Bấm lần nữa để xoá build-box" }));
  await waitFor(() => expect(remove).toHaveBeenCalledWith("build-box"));
  await waitFor(() => expect(screen.queryByRole("group", { name: "build-box" })).not.toBeInTheDocument());
});

// S-UB-14
it("English copy", async () => {
  await act(async () => setLanguage("en"));
  setup();
  expect(screen.getByRole("button", { name: "Create key" })).toBeInTheDocument();
  expect(screen.getByText(/has no passphrase/)).toBeInTheDocument();
});
