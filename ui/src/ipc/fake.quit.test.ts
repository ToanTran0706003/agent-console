import { expect, test, vi } from "vitest";
import { FakeApi } from "./fake";

async function setConfirmQuit(api: FakeApi, confirm: boolean) {
  const { general } = await api.settingsGet();
  await api.settingsSet({ general: { ...general, confirm_close_running: confirm } });
}

// S-SE-10
test("fake_quit_pending_cancel_and_force", async () => {
  const api = new FakeApi();
  for (const session of api.sessions) session.state = "waiting_input";
  const chat = api.sessions.find(session => session.mode === "chat")!;
  const terminal = api.sessions.find(session => session.mode === "terminal")!;
  chat.state = "needs_permission";
  terminal.state = "working";
  await api.ptyOpen(terminal.id, 80, 24, () => {});
  await setConfirmQuit(api, true);
  const asked = vi.fn();
  const unsubscribe = api.on("app://quit-requested", asked);
  const work = { sessions: 1, terminals: 1, kept_local_terminals: 0, kept_remote_terminals: 0, uncounted: false };

  expect(await api.appQuitPending()).toBeNull();
  await api.appQuit(false);
  expect(await api.appQuitPending()).toBeNull();
  expect(asked).not.toHaveBeenCalled();
  await vi.waitFor(() => expect(asked).toHaveBeenCalledExactlyOnceWith(work));
  expect(await api.appQuitPending()).toEqual(work);
  await api.appQuitCancel();
  expect(await api.appQuitPending()).toBeNull();

  await api.appQuit(false);
  await vi.waitFor(() => expect(asked).toHaveBeenCalledTimes(2));
  expect(await api.appQuitPending()).toEqual(work);
  await api.appQuit(true);
  expect(await api.appQuitPending()).toBeNull();
  await api.appQuit(false);
  expect(await api.appQuitPending()).toBeNull();
  expect(asked).toHaveBeenCalledTimes(2);
  unsubscribe();

  const repeated = new FakeApi();
  repeated.sessions.find(session => session.mode === "chat")!.state = "working";
  await setConfirmQuit(repeated, true);
  const repeatedAsk = vi.fn();
  repeated.on("app://quit-requested", repeatedAsk);
  await repeated.appQuit(false);
  await repeated.appQuit(false);
  expect(await repeated.appQuitPending()).toBeNull();
  await vi.waitFor(() => expect(repeatedAsk).toHaveBeenCalledTimes(1));
  expect(await repeated.appQuitPending()).not.toBeNull();
  await repeated.appQuit(false);
  expect(await repeated.appQuitPending()).toBeNull();

  const disabled = new FakeApi();
  disabled.sessions.find(session => session.mode === "chat")!.state = "working";
  await setConfirmQuit(disabled, false);
  await disabled.appQuit(false);
  expect(await disabled.appQuitPending()).toBeNull();
});

test("m34_kept_quit_counts_only_stopping_work", async () => {
  const api = new FakeApi();
  for (const session of api.sessions) session.state = "waiting_input";
  const terminal = api.sessions.find(session => session.mode === "terminal" && session.host_id === "local")!;
  await api.settingsSet({ terminal: { ...api.seed.settings.terminal, keep_terminals_running: true } });
  await api.ptyOpen(terminal.id, 80, 24, () => {});
  await setConfirmQuit(api, true);
  await api.appQuit(false);
  await vi.waitFor(async () => expect(await api.appQuitPending()).toEqual({ sessions: 0, terminals: 0, kept_local_terminals: 1, kept_remote_terminals: 0, uncounted: false }));
  await api.appQuitCancel();
  expect(await api.ptyList()).toHaveLength(1);
  await api.appQuit(true);
  expect(await api.ptyList()).toHaveLength(1);
});
