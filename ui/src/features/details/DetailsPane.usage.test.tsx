// S-VM-4
import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useMonitor, useMonitorPolling } from "../../state/monitor";
import { useUi } from "../../state/ui";
import { StatusBar } from "../statusbar/StatusBar";
import { useSessions } from "../../state/sessions";
import { renderWithApi } from "../../test/render";
import { DetailsPane } from "./DetailsPane";

beforeEach(() => {
  vi.useFakeTimers();
  vi.spyOn(document, "hidden", "get").mockReturnValue(false);
});
afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });
const flush = () => act(async () => { await Promise.resolve(); });
const value = (label = "Tài nguyên") => screen.getByText(label, { selector: "dt" }).nextElementSibling!;

async function open(api: FakeApi) {
  const view = renderWithApi(<DetailsPane sessionId="s-run" />, api);
  await act(async () => { await useSessions.getState().load(api); useUi.getState().setDetailsTab("details"); });
  return view;
}

// S-VM-4
test.each([[612, "612 MB"], [1023, "1.023 MB"], [1023.6, "1,0 GB"], [1024, "1,0 GB"], [1536, "1,5 GB"]] as const)("local running session formats %s MB with CPU and process count", async (ram, expected) => {
  const api = new FakeApi();
  api.seed.monitorSessions = [{ session_id: "s-run", cpu_pct: 8.5, ram_mb: ram, processes: 7 }];
  await open(api);
  expect(value()).toHaveTextContent(`CPU 9% · RAM ${expected}`);
  expect(value()).not.toHaveTextContent("tiến trình");
  expect(value().querySelector(".dt-value")).toHaveAccessibleName(`CPU 9% · RAM ${expected} · 7 tiến trình`);
});

// S-VM-4
test("English resource labels and one-decimal GB", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.monitorSessions = [{ session_id: "s-run", cpu_pct: 0, ram_mb: 1024, processes: 1 }];
  await open(api);
  expect(value("Resources")).toHaveTextContent(/^CPU 0% · RAM 1.0 GB$/);
  expect(value("Resources").querySelector(".dt-value")).toHaveAccessibleName("CPU 0% · RAM 1.0 GB · 1 process");
});

// S-VM-4
test("remote session shows a dash even if usage is present", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-run")!.host_id = "wsl:Ubuntu";
  await open(api);
  expect(value()).toHaveTextContent(/^—$/);
  expect(value().querySelector(".dt-value")).toHaveClass("empty");
});

// S-VM-4
test("no usage entry shows an unknown value and an ended job clears the previous reading", async () => {
  const api = new FakeApi();
  await open(api);
  expect(value()).toHaveTextContent("612 MB");
  api.seed.monitorSessions = [];
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(value()).toHaveTextContent(/^Chưa có$/);
  expect(value().querySelector(".dt-value")).toHaveClass("empty");
});

// S-VM-4
test("a local session without a job shows an unknown value on open", async () => {
  const api = new FakeApi();
  api.seed.monitorSessions = [];
  await open(api);
  expect(value()).toHaveTextContent(/^Chưa có$/);
  expect(value().querySelector(".dt-value")).toHaveClass("empty");
});

// S-VM-7
test("hidden document never calls monitorSessions until visible; window visibility also pauses it", async () => {
  const hidden = vi.spyOn(document, "hidden", "get").mockReturnValue(true);
  const api = new FakeApi();
  const poll = vi.spyOn(api, "monitorSessions");
  await open(api);
  await act(async () => { await vi.advanceTimersByTimeAsync(15000); });
  expect(poll).not.toHaveBeenCalled();
  hidden.mockReturnValue(false);
  fireEvent(document, new Event("visibilitychange"));
  await flush();
  expect(poll).toHaveBeenCalledTimes(1);
  act(() => api.emit("window-visible", false));
  fireEvent(document, new Event("visibilitychange"));
  await act(async () => { await vi.advanceTimersByTimeAsync(15000); });
  expect(poll).toHaveBeenCalledTimes(1);
  act(() => api.emit("window-visible", true));
  await flush();
  expect(poll).toHaveBeenCalledTimes(2);
});

// S-VM-4, S-VM-7
test("a late hidden-generation result cannot replace the current session usage", async () => {
  const api = new FakeApi();
  let finish!: (usage: typeof api.seed.monitorSessions) => void;
  vi.spyOn(api, "monitorSessions").mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  await open(api);
  act(() => api.emit("window-visible", false));
  act(() => api.emit("window-visible", true));
  await flush();
  expect(value()).toHaveTextContent("612 MB");
  await act(async () => { finish([]); });
  expect(value()).toHaveTextContent("612 MB");
});

// S-VM-4
test("a failed usage poll keeps the last reading and retries on the next tick", async () => {
  const api = new FakeApi();
  await open(api);
  vi.spyOn(api, "monitorSessions").mockRejectedValueOnce(new Error("unavailable"));
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(value()).toHaveTextContent("612 MB");
  api.seed.monitorSessions = [];
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(value()).toHaveTextContent(/^Chưa có$/);
  expect(value().querySelector(".dt-value")).toHaveClass("empty");
});

// S-VM-7
test("Details shares one five-second poll with other consumers and stops after the last unmount", async () => {
  function Consumer() { useMonitorPolling(); return null; }
  const api = new FakeApi();
  const poll = vi.spyOn(api, "monitorSessions");
  const snapshots = vi.spyOn(api, "monitorSnapshot");
  const view = renderWithApi(<><Consumer /><DetailsPane sessionId="s-run" /></>, api);
  await act(async () => { await useSessions.getState().load(api); useUi.getState().setDetailsTab("details"); });
  expect(poll).toHaveBeenCalledTimes(1);
  // Loading the local session adds the first usage consumer and polls immediately.
  const initialSnapshots = snapshots.mock.calls.length;
  view.rerender(<Consumer />);
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(poll).toHaveBeenCalledTimes(1);
  expect(snapshots).toHaveBeenCalledTimes(initialSnapshots + 1);
  view.unmount();
  await act(async () => { await vi.advanceTimersByTimeAsync(10000); });
  expect(poll).toHaveBeenCalledTimes(1);
});

test("chip alone never requests session usage; a later Details consumer requests it immediately", async () => {
  const api = new FakeApi();
  const poll = vi.spyOn(api, "monitorSessions");
  const view = renderWithApi(<StatusBar />, api);
  await flush();
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(poll).not.toHaveBeenCalled();
  view.rerender(<><StatusBar /><DetailsPane sessionId="s-run" /></>);
  await act(async () => { await useSessions.getState().load(api); useUi.getState().setDetailsTab("details"); });
  expect(poll).toHaveBeenCalledTimes(1);
  act(() => useUi.getState().setDetailsTab("changes"));
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(poll).toHaveBeenCalledTimes(1);
  act(() => useUi.getState().setDetailsTab("details"));
  await flush();
  expect(poll).toHaveBeenCalledTimes(2);
});

test("slow session usage does not block current or subsequent snapshots", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "monitorSessions").mockReturnValue(new Promise(() => {}));
  await open(api);
  expect(useMonitor.getState().local).toEqual(api.seed.monitorSnapshots[0]);
  api.seed.monitorSnapshots[0] = { ...api.seed.monitorSnapshots[0]!, uptime_s: 123 };
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(useMonitor.getState().local?.uptime_s).toBe(123);
});

test("snapshot and usage settling together produce one merged store write", async () => {
  const api = new FakeApi();
  const writes = vi.fn();
  const off = useMonitor.subscribe(writes);
  try {
    await open(api);
    writes.mockClear();
    await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
    expect(writes).toHaveBeenCalledTimes(1);
  } finally { off(); }
});
