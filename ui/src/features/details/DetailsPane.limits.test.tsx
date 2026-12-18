// S-UB-11
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { TeamView } from "../../bindings/TeamView";
import { FakeApi } from "../../ipc/fake";
import { teamSeed } from "../../ipc/seed";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useWatchdog } from "../hosts/Watchdog";
import { SessionCard } from "../sidebar/SessionCard";
import { TeamHeader } from "../team/TeamHeader";
import { DetailsPane } from "./DetailsPane";

beforeEach(() => { useWatchdog.setState({ reports: {} }); });
afterEach(() => { vi.restoreAllMocks(); useWatchdog.setState({ reports: {} }); });

async function details(api = new FakeApi()) {
  renderWithApi(<DetailsPane sessionId="s-run" />, api);
  await act(async () => { await useSessions.getState().load(api); useUi.getState().setDetailsTab("details"); });
  return within(await screen.findByRole("group", { name: "Giới hạn tài nguyên" }));
}

// S-UB-11
test("session limits: empty means off, a value is saved in MB and %", async () => {
  const api = new FakeApi();
  const save = vi.spyOn(api, "sessionSetLimits");
  const box = await details(api);
  expect(box.getByText("RAM tắt · CPU tắt")).toBeInTheDocument();
  fireEvent.click(box.getByRole("button", { name: "Sửa giới hạn" }));
  fireEvent.change(box.getByLabelText("Giới hạn RAM (MB)"), { target: { value: "4096" } });
  fireEvent.click(box.getByRole("button", { name: "Lưu" }));
  await waitFor(() => expect(save).toHaveBeenCalledWith("s-run", { ram_mb: 4096, cpu_pct: null }));
  expect(await box.findByText("RAM 4.096 MB · CPU tắt")).toBeInTheDocument();
  expect(box.getByText("Vượt giới hạn chỉ cảnh báo, không dừng hay đóng băng phiên.")).toBeInTheDocument();
});

// S-UB-11
test.each(["abc", "-5", "1.5"])("an invalid limit %s keeps Lưu disabled", async value => {
  const box = await details();
  fireEvent.click(box.getByRole("button", { name: "Sửa giới hạn" }));
  fireEvent.change(box.getByLabelText("Giới hạn CPU (%)"), { target: { value } });
  expect(box.getByRole("button", { name: "Lưu" })).toBeDisabled();
});

// S-UB-11
test("the lead's team limit sums the team and is saved with teamSetLimits", async () => {
  const api = new FakeApi(teamSeed());
  const save = vi.spyOn(api, "teamSetLimits");
  const view: TeamView = { lead_id: "team-lead", roster_state: "current", queued: [], spawn_requests: [], running: 1, per_session_limit: 4, tokens_used: 0, token_budget: 0, budget_custom: false, paused: false };
  renderWithApi(<TeamHeader view={view} />, api);
  await act(async () => { await useSessions.getState().load(api); });
  const box = within(screen.getByRole("group", { name: "Giới hạn cả nhóm (trưởng nhóm và các worker)" }));
  fireEvent.click(box.getByRole("button", { name: "Sửa giới hạn" }));
  fireEvent.change(box.getByLabelText("Giới hạn CPU (%)"), { target: { value: "300" } });
  fireEvent.click(box.getByRole("button", { name: "Lưu" }));
  await waitFor(() => expect(save).toHaveBeenCalledWith("team-lead", { ram_mb: null, cpu_pct: 300 }));
});

// S-UB-11
test("the card shows an amber chip while the session is over its limit, and drops it after", async () => {
  const api = new FakeApi();
  const host = { id: "ssh:box", kind: "ssh" as const, name: "box", distro: null, enabled: true, target: "box", work_root: "/w" };
  api.seed.hosts.push(host);
  api.seed.watchdogReport = { ok: true, procs: [], owner: [], skipped: 0, findings: [{ rule: "SessionCpu", pids: [9], sessionId: "c1", firstSeenMs: 0 }] };
  renderWithApi(<SessionCard session={mkSession({ id: "c1", host_id: host.id, limits: { ram_mb: null, cpu_pct: 200 } })} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />, api);
  const chip = await screen.findByText("Vượt giới hạn CPU");
  expect(chip).toHaveClass("wlimit");
  expect(screen.queryByText("Vượt giới hạn RAM")).not.toBeInTheDocument();
  api.seed.watchdogReport = { ...api.seed.watchdogReport, findings: [] };
  await act(async () => { await useWatchdog.getState().poll(api, host.id); });
  expect(screen.queryByText("Vượt giới hạn CPU")).not.toBeInTheDocument();
});

// S-UB-11
test("a card without limits never asks for the watchdog report", () => {
  const api = new FakeApi();
  const read = vi.spyOn(api, "watchdogReport");
  renderWithApi(<SessionCard session={mkSession({ id: "c2" })} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />, api);
  expect(read).not.toHaveBeenCalled();
});
