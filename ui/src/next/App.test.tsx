import { StrictMode } from "react";
import { act, screen, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { renderWithApi } from "../test/render";
import { FakeApi } from "../ipc/fake";
import type { EventName, EventPayload } from "../ipc/api";
import { useUi } from "../state/ui";
import App from "./App";

it("restores the active session and disposes each StrictMode subscription", async () => {
  const api = new FakeApi();
  const first = api.seed.sessions[0]!;
  await api.tabsOpen({ kind: "session", session_id: first.id, target: null });
  const live = new Map<string, number>();
  const on = api.on.bind(api);
  vi.spyOn(api, "on").mockImplementation(<E extends EventName>(event: E, handler: (data: EventPayload[E]) => void) => {
    const off = on(event, handler);
    live.set(event, (live.get(event) ?? 0) + 1);
    return () => { off(); live.set(event, live.get(event)! - 1); };
  });
  const { unmount } = renderWithApi(<StrictMode><App /></StrictMode>, api);
  expect(await screen.findByRole("tab", { name: first.title })).toHaveAttribute("aria-selected", "true");
  expect(live.get("open-session")).toBe(1);
  expect(live.get("window-resync")).toBe(1);
  expect(live.get("settings-changed")).toBe(1);
  expect(document.body.dataset.ui).toBe("next");
  const other = api.seed.sessions[1]!;
  act(() => api.emit("open-session", { id: other.id }));
  await waitFor(() => expect(useUi.getState().currentSessionId).toBe(other.id));
  expect(api.calls.some(c => c.name === "uiSetOpenSession")).toBe(true);
  unmount();
  expect([...live.values()].every(n => n === 0)).toBe(true);
  expect(document.body.dataset.ui).toBeUndefined();
});

it("shows pending startup, retries settings without reloading and confirms quit", async () => {
  const api = new FakeApi();
  let reject!: (reason: Error) => void;
  vi.spyOn(api, "settingsGet").mockImplementationOnce(() => new Promise((_, fail) => { reject = fail; }));
  const { user } = renderWithApi(<App />, api);
  expect(screen.getByRole("status")).toHaveAttribute("aria-busy", "true");
  act(() => reject(new Error("offline")));
  await screen.findByRole("alert");
  await user.click(screen.getByRole("button", { name: /Thử lại|Retry/ }));
  await screen.findByRole("tablist");
  act(() => api.emit("app://quit-requested", { sessions: 1, terminals: 0, uncounted: false }));
  expect(await screen.findByRole("dialog")).toBeVisible();
  await user.keyboard("{Escape}");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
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
