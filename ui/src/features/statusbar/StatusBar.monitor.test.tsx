// S-VM-1
import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Alert } from "../../bindings/Alert";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSettings } from "../../state/settings";
import { renderWithApi } from "../../test/render";
import { StatusBar } from "./StatusBar";
import { monitorLevel } from "./MonitorChips";
import { useMonitor, useMonitorPolling, useMonitorWatch } from "../../state/monitor";

beforeEach(() => {
  vi.useFakeTimers();
  vi.spyOn(document, "hidden", "get").mockReturnValue(false);
});
afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });
const flush = () => act(async () => { await Promise.resolve(); });

test("CPU popover preserves a single spike in a long history", async () => {
  const api = new FakeApi();
  const sample = api.seed.monitorSnapshots[0]!.sample!;
  api.seed.monitorHistory.local = Array.from({ length: 720 }, (_, i) => ({ ...sample, cpu_pct: i === 359 ? 100 : 0 }));
  renderWithApi(<StatusBar />, api);
  await flush();
  expect(screen.getByRole("button", { name: /CPU/ }).querySelector("svg")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: /CPU/ }));
  await flush();
  const points = screen.getAllByRole("img")[0]!.querySelector("polyline")!.getAttribute("points")!.split(" ");
  expect(Math.min(...points.map(point => Number(point.split(",")[1])))).toBe(1);
});

test("unmount while hidden resets visibility so remount polls and renews leases", async () => {
  function Consumer() { useMonitorPolling(); useMonitorWatch("wsl:Ubuntu"); return null; }
  const api = new FakeApi();
  const poll = vi.spyOn(api, "monitorSnapshot");
  const watch = vi.spyOn(api, "monitorWatch");
  const view = renderWithApi(<Consumer />, api);
  await flush();
  act(() => api.emit("window-visible", false));
  view.unmount();
  expect(useMonitor.getState().windowVisible).toBe(true);
  poll.mockClear(); watch.mockClear();
  renderWithApi(<Consumer />, api);
  await flush();
  expect(poll).toHaveBeenCalledTimes(1);
  expect(watch).toHaveBeenCalledTimes(1);
});

// S-VM-1
test("popover Details opens this computer's host panel", async () => {
  const api = new FakeApi();
  renderWithApi(<StatusBar />, api);
  await flush();
  fireEvent.click(screen.getByRole("button", { name: /CPU/ }));
  await flush();
  fireEvent.click(screen.getByRole("menuitem", { name: "Chi tiết" }));
  await flush();
  expect(screen.getByRole("dialog", { name: "Máy này" })).toBeInTheDocument();
});
function setup(alerts: Alert[] = [], cpu = 95, freeRam = 1500, freeDisk = 8) {
  const api = new FakeApi();
  const local = api.seed.monitorSnapshots[0]!;
  local.sample = { at_ms: Date.now(), cpu_pct: cpu, ram_used_mb: 32768 - freeRam, ram_total_mb: 32768, swap_used_mb: 0, swap_total_mb: 0 };
  local.disks = [{ mount: "D:", free_gb: freeDisk, total_gb: 512 }, { mount: "C:", free_gb: 999, total_gb: 1024 }];
  local.alerts = alerts;
  api.seed.settings.team.min_free_ram_mb = 2048;
  api.seed.settings.team.min_free_disk_gb = 10;
  api.seed.settings.worktree_root = "D:\\wt";
  return api;
}

test.each(["D:\\wt", "d:\\wt", "\\\\?\\D:\\wt"])("uses the worktree drive at disk index 1 for %s", async root => {
  const api = setup(["low_disk"], 25, 16384, 4);
  api.seed.settings.worktree_root = root;
  api.seed.monitorSnapshots[0]!.disks.reverse();
  renderWithApi(<StatusBar />, api);
  act(() => useSettings.getState().set(api.seed.settings));
  await flush();
  const chip = screen.getByRole("button", { name: /CPU/ });
  expect(chip).toHaveTextContent("Đĩa 4 GB trống");
  expect(chip.querySelector(".monitor-metric.bad")).toHaveTextContent("Đĩa 4 GB trống");
  expect(chip.querySelector("svg.i.s12")).toBeInTheDocument();
});
test.each([null, "\\\\server\\wt", "E:\\wt"])("omits disk metric when root %s has no matching drive", async root => {
  const api = setup(["low_disk"]);
  api.seed.settings.worktree_root = root;
  renderWithApi(<StatusBar />, api);
  act(() => useSettings.getState().set(api.seed.settings));
  await flush();
  const chip = screen.getByRole("button", { name: /CPU/ });
  expect(chip).toHaveTextContent(/CPU.*RAM/);
  expect(chip).not.toHaveTextContent(/Đĩa|Disk/);
  expect(chip.querySelectorAll(".monitor-metric")).toHaveLength(2);
});

test("show polls immediately while a hidden generation is still in flight", async () => {
  const api = setup();
  let finishOld!: (value: typeof api.seed.monitorSnapshots) => void;
  let finishNew!: (value: typeof api.seed.monitorSnapshots) => void;
  const spy = vi.spyOn(api, "monitorSnapshot")
    .mockImplementationOnce(() => new Promise(resolve => { finishOld = resolve; }))
    .mockImplementationOnce(() => new Promise(resolve => { finishNew = resolve; }));
  renderWithApi(<StatusBar />, api);
  act(() => api.emit("window-visible", false));
  act(() => api.emit("window-visible", true));
  expect(spy).toHaveBeenCalledTimes(2);
  await act(async () => { finishOld([]); });
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(spy).toHaveBeenCalledTimes(2);
  await act(async () => { finishNew(api.seed.monitorSnapshots); });
  expect(screen.getByRole("button", { name: /CPU/ })).toBeInTheDocument();
});
// S-VM-1
test("document hidden stops polling until visible and unmount stops it", async () => {
  vi.spyOn(document, "hidden", "get").mockReturnValue(true);
  const api = setup();
  const spy = vi.spyOn(api, "monitorSnapshot");
  const view = renderWithApi(<StatusBar />, api);
  await act(async () => { await vi.advanceTimersByTimeAsync(15000); });
  expect(spy).not.toHaveBeenCalled();
  vi.spyOn(document, "hidden", "get").mockReturnValue(false);
  fireEvent(document, new Event("visibilitychange"));
  await flush();
  expect(spy).toHaveBeenCalledTimes(1);
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(spy).toHaveBeenCalledTimes(2);
  view.unmount();
  await act(async () => { await vi.advanceTimersByTimeAsync(15000); });
  expect(spy).toHaveBeenCalledTimes(2);
});
test("window-visible false pauses polls and document visibility cannot override it", async () => {
  const api = setup();
  const spy = vi.spyOn(api, "monitorSnapshot");
  renderWithApi(<StatusBar />, api);
  await flush();
  act(() => api.emit("window-visible", false));
  spy.mockClear();
  fireEvent(document, new Event("visibilitychange"));
  await act(async () => { await vi.advanceTimersByTimeAsync(15000); });
  expect(spy).not.toHaveBeenCalled();
  act(() => api.emit("window-visible", true));
  await flush();
  expect(spy).toHaveBeenCalledTimes(1);
});
// S-VM-6
test.each([[95, 1500, 8, "warn"], [98, 500, 4, "bad"]] as const)("alert metrics render %s CPU with %s MB and %s GB as %s", async (cpu, ram, disk, level) => {
  const api = setup(["high_cpu", "low_ram", "low_disk"], cpu, ram, disk);
  renderWithApi(<StatusBar />, api);
  act(() => useSettings.getState().set(api.seed.settings));
  await flush();
  const chip = screen.getByRole("button", { name: /CPU/ });
  expect(chip.querySelectorAll(`.monitor-metric.${level}`)).toHaveLength(3);
  expect(chip.querySelector("svg g")?.innerHTML).toContain("M12 9v4M12 17h.01");
  act(() => chip.focus());
  expect(screen.getByRole("tooltip")).toHaveTextContent(/CPU trung bình.*RAM trống.*Đĩa trống/);
});
test("show_monitor false hides the chip and does not poll", async () => {
  const api = setup();
  const spy = vi.spyOn(api, "monitorSnapshot");
  renderWithApi(<StatusBar />, api);
  await flush();
  expect(screen.getByRole("button", { name: /CPU/ })).toBeInTheDocument();
  act(() => useSettings.getState().set({ ...api.seed.settings, statusbar: { ...api.seed.settings.statusbar, show_monitor: false } }));
  await flush();
  spy.mockClear();
  await act(async () => { await vi.advanceTimersByTimeAsync(10000); });
  expect(screen.queryByRole("button", { name: /CPU/ })).toBeNull();
  expect(spy).not.toHaveBeenCalled();
});
test.each(["vi", "en"] as const)("formats local snapshot in %s and loads history only when opened", async language => {
  setLanguage(language);
  const api = setup([], 25, 16384, 180);
  const spy = vi.spyOn(api, "monitorHistory");
  renderWithApi(<StatusBar />, api);
  act(() => useSettings.getState().set(api.seed.settings));
  await flush();
  const chip = screen.getByRole("button", { name: /CPU/ });
  expect(chip).toHaveTextContent(language === "vi" ? "CPU 25% · RAM 16/32 GB · Đĩa 180 GB trống" : "CPU 25% · RAM 16/32 GB · Disk 180 GB free");
  expect(spy).not.toHaveBeenCalled();
  fireEvent.click(chip);
  await flush();
  expect(spy).toHaveBeenCalledWith("local");
  expect(screen.getByRole("menu")).toHaveClass("usage-popover");
  expect(screen.getAllByRole("img")).toHaveLength(2);
  fireEvent.keyDown(document, { key: "Escape" });
  expect(screen.queryByRole("menu")).toBeNull();
  expect(chip).toHaveFocus();
});
test("no snapshot yet leaves the monitor slot empty", async () => {
  const api = setup();
  vi.spyOn(api, "monitorSnapshot").mockReturnValue(new Promise(() => {}));
  renderWithApi(<StatusBar />, api);
  await flush();
  expect(screen.queryByRole("button", { name: /CPU/ })).toBeNull();
});

// S-VM-6
test.each([
  ["high_cpu", true, 97.99, 1000, 5, 2048, 10, "warn"],
  ["high_cpu", true, 98, 1000, 5, 2048, 10, "bad"],
  ["high_cpu", false, 100, 1000, 5, 2048, 10, "ok"],
  ["low_ram", true, 99, 1024, 5, 2048, 10, "warn"],
  ["low_ram", true, 99, 1023, 5, 2048, 10, "bad"],
  ["low_ram", true, 99, 0, 5, 0, 10, "ok"],
  ["low_ram", false, 99, 0, 5, 2048, 10, "ok"],
  ["low_disk", true, 99, 1000, 5, 2048, 10, "warn"],
  ["low_disk", true, 99, 1000, 4.99, 2048, 10, "bad"],
  ["low_disk", true, 99, 1000, 0, 2048, 0, "ok"],
  ["low_disk", false, 99, 1000, 0, 2048, 10, "ok"],
] as const)("%s alert=%s cpu=%s ram=%s disk=%s thresholds=%s/%s => %s", (metric, alert, cpu, ram, disk, ramMin, diskMin, expected) => {
  const api = setup(alert ? [metric] : [], cpu, ram, disk);
  api.seed.settings.team.min_free_ram_mb = ramMin;
  api.seed.settings.team.min_free_disk_gb = diskMin;
  expect(monitorLevel(metric, api.seed.monitorSnapshots[0]!, api.seed.settings.team, api.seed.monitorSnapshots[0]!.disks[0])).toBe(expected);
});
test("multiple consumers share one interval until the last unmount", async () => {
  function Consumer() { useMonitorPolling(); return null; }
  const api = setup();
  const spy = vi.spyOn(api, "monitorSnapshot");
  const view = renderWithApi(<><Consumer /><Consumer /></>, api);
  await flush();
  expect(spy).toHaveBeenCalledTimes(1);
  view.rerender(<Consumer />);
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(spy).toHaveBeenCalledTimes(2);
  view.unmount();
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(spy).toHaveBeenCalledTimes(2);
});
