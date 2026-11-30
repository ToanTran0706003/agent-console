// S-VM-2
import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useSessions } from "../../state/sessions";
import { renderWithApi } from "../../test/render";
import { HostsSection } from "./HostsSection";

beforeEach(() => { vi.useFakeTimers(); vi.spyOn(document, "hidden", "get").mockReturnValue(false); });
afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });
const LOCAL = { id: "local", kind: "local", name: "Desktop", distro: null, enabled: true, target: null, work_root: null } as const;
async function setup(state: "running" | "stopped" | "unreachable" | "unknown" = "running") {
  const api = new FakeApi();
  const local = api.seed.monitorSnapshots[0]!;
  api.seed.monitorSnapshots[1] = { ...local, host_id: "database-id", state, sample: { ...local.sample!, cpu_pct: 37, ram_used_mb: 4096, ram_total_mb: 8192 } };
  const watch = vi.spyOn(api, "monitorWatch");
  const view = renderWithApi(<HostsSection />, api);
  await act(async () => {
    useHosts.setState({ hosts: [
      LOCAL,
      { id: "database-id", kind: "wsl", name: "Ubuntu", distro: "Ubuntu", enabled: true, target: null, work_root: null },
    ] });
    await useSessions.getState().load(api);
  });
  return { api, watch, view };
}
// S-VM-2
test("monitor and registry share the host id, shows CPU/RAM and info opens panel", async () => {
  const { watch } = await setup();
  expect(screen.getByRole("button", { name: /Ubuntu.*phiên/ })).toHaveAccessibleName(/CPU 37%, RAM 50%/);
  expect(watch).toHaveBeenCalledWith("database-id");
  fireEvent.click(screen.getByRole("button", { name: "Thông tin máy Ubuntu" }));
  expect(screen.getByRole("dialog", { name: "Ubuntu" })).toBeInTheDocument();
  await act(async () => { await Promise.resolve(); });
});
// S-VM-2
test.each(["stopped", "unknown", "unreachable"] as const)("%s row has no stale percentages", async state => {
  await setup(state);
  const row = screen.getByRole("button", { name: /Ubuntu.*phiên/ });
  expect(row).not.toHaveTextContent(/%/);
  expect(row.querySelector(".host-meters")).toHaveClass("no-data");
  expect([...row.querySelectorAll<HTMLElement>(".host-meter i")].map(bar => bar.style.width)).toEqual(["0%", "0%"]);
  expect(row).toHaveAccessibleName(`Ubuntu · 0 phiên · ${state === "stopped" ? "đã dừng" : "không có số liệu"}`);
  fireEvent.click(screen.getByRole("button", { name: "Thông tin máy Ubuntu" }));
  if (state === "stopped") expect(within(screen.getByRole("dialog")).getByText("Máy này đã dừng, ứng dụng không tự khởi động nó.")).toBeInTheDocument();
  await act(async () => { await Promise.resolve(); });
});
// S-SB-2
test("one enabled host still shows the Máy chủ section: heading, its row with usage, and the info button", async () => {
  const view = renderWithApi(<HostsSection />);
  await act(async () => {
    useHosts.setState({ hosts: [LOCAL] });
    await useSessions.getState().load(view.api);
  });
  expect(screen.getByText("Máy")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /Máy này.*phiên/ })).toHaveAccessibleName(/CPU \d+%, RAM \d+%/);
  fireEvent.click(screen.getByRole("button", { name: "Thông tin máy này" }));
  expect(screen.getByRole("dialog", { name: "Desktop" })).toBeInTheDocument();
  expect(view.container.querySelector(".host-chip")).toBeNull();
  await act(async () => { await Promise.resolve(); });
});

// S-SB-2
test("two enabled hosts render both rows, each with its own info button", async () => {
  await setup();
  expect(screen.getByText("Máy")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /Máy này.*phiên/ })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /Ubuntu.*phiên/ })).toBeInTheDocument();
  expect(screen.getAllByRole("button", { name: /^Thông tin máy / })).toHaveLength(2);
});

// S-SB-2
test("a disabled host has no row", async () => {
  const { api } = renderWithApi(<HostsSection />);
  await act(async () => {
    useHosts.setState({ hosts: [LOCAL, { ...LOCAL, id: "wsl:Debian", kind: "wsl", name: "Debian", distro: "Debian", enabled: false }] });
    await useSessions.getState().load(api);
  });
  expect(screen.getAllByRole("button", { name: /phiên/ })).toHaveLength(1);
  expect(screen.queryByRole("button", { name: /Debian/ })).toBeNull();
});

// S-VM-7
test("row lease renews only in the viewport, and stops when removed", async () => {
  const observers: { notify: (...shown: boolean[]) => void; target?: Element }[] = [];
  vi.stubGlobal("IntersectionObserver", class {
    entry: typeof observers[number];
    constructor(callback: (entries: { isIntersecting: boolean }[]) => void) {
      this.entry = { notify: (...shown) => callback(shown.map(isIntersecting => ({ isIntersecting }))) };
      observers.push(this.entry);
    }
    observe(target: Element) { this.entry.target = target; }
    disconnect() {}
  });
  try {
    const { watch, view } = await setup();
    expect(watch).not.toHaveBeenCalled();
    const remote = observers.find(observer => observer.target?.textContent?.includes("Ubuntu"))!;
    act(() => remote.notify(true));
    expect(watch).toHaveBeenCalledWith("database-id");
    await act(async () => { await vi.advanceTimersByTimeAsync(20000); });
    expect(watch).toHaveBeenCalledTimes(2);
    expect(watch).not.toHaveBeenCalledWith("local");
    act(() => remote.notify(true, false));
    watch.mockClear();
    await act(async () => { await vi.advanceTimersByTimeAsync(40000); });
    expect(watch).not.toHaveBeenCalled();
    act(() => remote.notify(true));
    expect(watch).toHaveBeenCalledTimes(1);
    view.unmount();
    watch.mockClear();
    await act(async () => { await vi.advanceTimersByTimeAsync(40000); });
    expect(watch).not.toHaveBeenCalled();
  } finally { vi.unstubAllGlobals(); }
});
