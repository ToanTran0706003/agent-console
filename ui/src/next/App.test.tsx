import { StrictMode } from "react";
import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { renderWithApi } from "../test/render";
import { FakeApi } from "../ipc/fake";
import type { EventName, EventPayload } from "../ipc/api";
import { currentApi } from "../ipc/context";
import { useUi } from "../state/ui";
import App from "./App";

it("restores the active session and disposes each StrictMode subscription", async () => {
  const api = new FakeApi();
  api.seed.appInfo.unclean_exit = { version: "0.2.9", started_at: "2026-12-09T08:00:00Z" };
  const first = api.seed.sessions[0]!;
  await api.tabsOpen({ kind: "session", session_id: first.id, target: null });
  const deliveryList = vi.spyOn(api, "deliveryList");
  const live = new Map<string, number>();
  const on = api.on.bind(api);
  vi.spyOn(api, "on").mockImplementation(<E extends EventName>(event: E, handler: (data: EventPayload[E]) => void) => {
    const off = on(event, handler);
    live.set(event, (live.get(event) ?? 0) + 1);
    return () => { off(); live.set(event, live.get(event)! - 1); };
  });
  const { unmount } = renderWithApi(<StrictMode><App /></StrictMode>, api);
  expect(await screen.findByRole("tab", { name: first.title })).toHaveAttribute("aria-selected", "true");
  expect(screen.getAllByText(/không đóng bình thường|did not close normally/)).toHaveLength(1);
  expect(api.calls.filter(c => c.name === "appQuitPending")).toHaveLength(1);
  expect(live.get("open-session")).toBe(1);
  expect(live.get("window-resync")).toBe(1);
  expect(live.get("settings-changed")).toBe(1);
  expect(document.body.dataset.ui).toBe("next");
  expect(document.querySelector("footer")).not.toHaveTextContent(/Giao diện cũ|Old UI/);
  const reads = api.calls.filter(c => c.name === "sessionsList").length;
  const deliveries = deliveryList.mock.calls.length;
  act(() => api.emit("window-resync", null));
  await waitFor(() => expect(deliveryList).toHaveBeenCalledTimes(deliveries + 1));
  expect(api.calls.some(c => c.name === "deliveryRetry" || c.name === "sessionSend")).toBe(false);
  await waitFor(() => expect(api.calls.filter(c => c.name === "sessionsList")).toHaveLength(reads + 1));
  const other = api.seed.sessions[1]!;
  act(() => api.emit("open-session", { id: other.id }));
  await waitFor(() => expect(useUi.getState().currentSessionId).toBe(other.id));
  expect(api.calls.some(c => c.name === "uiSetOpenSession")).toBe(true);
  unmount();
  expect([...live.values()].every(n => n === 0)).toBe(true);
  expect(document.body.dataset.ui).toBeUndefined();
});

it("starts with a warning and blocks settings writes until Retry reads saved data", async () => {
  const api = new FakeApi();
  let reject!: (reason: Error) => void;
  vi.spyOn(api, "settingsGet").mockImplementationOnce(() => new Promise((_, fail) => { reject = fail; }));
  const { user } = renderWithApi(<App />, api);
  expect(screen.getByRole("status")).toHaveAttribute("aria-busy", "true");
  act(() => reject(new Error("{broken")));
  await screen.findByRole("tablist");
  expect(screen.queryByText(/\{broken/)).toBeNull();
  act(() => useUi.getState().setTheme("dark"));
  await expect(currentApi().settingsSet({ onboarding_done: true })).rejects.toThrow();
  expect(api.calls.filter(c => c.name === "settingsSet")).toEqual([]);
  await user.click(await screen.findByRole("button", { name: /Thử đọc lại|Retry load/ }));
  await waitFor(() => expect(api.seed.settings.theme).toBe("dark"));
  expect(screen.queryByRole("button", { name: /Thử đọc lại|Retry load/ })).toBeNull();

  act(() => api.emit("app://quit-requested", { sessions: 1, terminals: 0, kept_local_terminals: 0, kept_remote_terminals: 0, uncounted: false }));
  expect(await screen.findByRole("dialog")).toBeVisible();
  await user.keyboard("{Escape}");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(api.calls.some(c => c.name === "appQuitCancel")).toBe(true);
  act(() => api.emit("app://quit-requested", { sessions: 0, terminals: 1, kept_local_terminals: 0, kept_remote_terminals: 0, uncounted: false }));
  await user.click(await screen.findByRole("button", { name: /^(Thoát|Quit)$/ }));
  expect(api.calls.filter(c => c.name === "appQuit")).toEqual([{ name: "appQuit", args: [true] }]);
});

it("explains the foreign Windows sign-in refusal and quits when dismissed", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "settingsGet").mockRejectedValue(new Error("[host_unavailable] foreign_logon"));
  const { user } = renderWithApi(<App />, api);
  const dialog = await screen.findByRole("alertdialog", { name: /another Windows sign-in|phiên đăng nhập Windows khác/ });
  expect(screen.queryByRole("tablist")).toBeNull();
  await user.click(within(dialog).getByRole("button", { name: /^(Thoát|Quit)$/ }));
  expect(api.calls.filter(c => c.name === "appQuit")).toEqual([{ name: "appQuit", args: [true] }]);
});

it("recovers a failed project list and leaves an empty root", async () => {
  const api = new FakeApi();
  api.seed.projects = [];
  api.seed.sessions = [];
  vi.spyOn(api, "projectsList").mockRejectedValueOnce(new Error("offline"));
  const { user } = renderWithApi(<App />, api);
  await user.click(await screen.findByRole("button", { name: "Thử lại" }));
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  expect(screen.getAllByRole("tablist")).toHaveLength(1);
  expect(screen.queryByRole("tab")).toBeNull();
});

it("offers refresh instead of pointing to absent sessions in an empty workspace", async () => {
  const api = new FakeApi();
  api.seed.sessions = [];
  api.seed.projects = [];
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("tablist");
  expect(screen.getByRole("tabpanel")).toHaveTextContent("Chưa có phiên");
  await user.click(screen.getByRole("button", { name: "Làm mới" }));
  for (const name of ["projectsList", "sessionsList"])
    expect(api.calls.filter(call => call.name === name)).toHaveLength(2);
});
