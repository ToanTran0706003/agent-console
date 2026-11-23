import { expect, test } from "vitest";
import { FakeApi } from "./fake";

// S-UB-14
test("fake_ssh_key_create", async () => {
  const api = new FakeApi();
  const key = await api.sshKeyCreate("work", "box", "host.example", "user");
  expect(key.name).toBe("work");
  expect(key.public_key).toMatch(/^ssh-ed25519 /);
  expect(key.fingerprint).toMatch(/^SHA256:/);
  await expect(api.sshKeyCreate("work", "box", "host.example", "user")).rejects.toThrow();
  await expect(api.sshKeyCreate("../bad", "box", "host", "user")).rejects.toThrow();
  await expect(api.sshKeyCreate("bad\n", "box", "host", "user")).rejects.toThrow();
  await expect(api.sshKeyCreate("bad", "box\n", "host", "user")).rejects.toThrow();
  expect(await api.sshKeyList()).toEqual([key]);
  await api.sshKeyDelete("work");
  expect(await api.sshKeyList()).toEqual([]);
});

// S-UB-14
test("password_never_logged", async () => {
  const api = new FakeApi();
  await api.sshKeyCreate("work", "box", "host", "user");
  const output: string[] = [];
  const terminal = await api.sshKeyInstallTerminal("user@host:2222", "work", 80, 24, data => output.push(data));
  await expect(api.sshKeyInstallTerminal("user@host\n", "work", 80, 24, () => {})).rejects.toThrow();
  await api.ptyWrite(terminal, "secret-password\r");
  await api.ptyResize(terminal, 100, 30);
  expect(JSON.stringify(api.calls)).not.toContain("secret-password");
  expect(output.join("")).not.toContain("secret-password");
  await api.ptyKill(terminal);
  expect((await api.ptyList()).some(p => p.id === terminal)).toBe(false);
});
