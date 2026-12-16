import { act, screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { FakeApi } from "../../../../ipc/fake";
import { useProjects } from "../../../../state/projects";
import { useSessions } from "../../../../state/sessions";
import { useSettings } from "../../../../state/settings";
import { useUi } from "../../../../state/ui";
import { mkSession } from "../../../../test/factories";
import { renderWithApi } from "../../../../test/render";
import { SessionCard } from "../../../../features/sidebar/SessionCard";
import { Sidebar } from "../../../../features/sidebar/Sidebar";
import css from "../../../../features/sidebar/cards.css?raw";

// S-SE-8
it.each([300, 3600])("counts down Claude chat idle cache for %s seconds without resetting on metadata, then hides at zero or next turn", ttl => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date("2026-11-18T00:00:00Z"));
  const session = mkSession({ state: "working", updated_at: new Date().toISOString() });
  const card = (s = session) => <SessionCard session={s} layout="compact" onOpen={vi.fn()} onContextMenu={vi.fn()} />;
  const { api, rerender, unmount } = renderWithApi(card());
  try {
    act(() => useSettings.getState().set({ ...api.seed.settings, appearance: { ...api.seed.settings.appearance, cache_timer: true, cache_timer_ttl_secs: ttl } }));
    expect(document.querySelector(".cache-timer")).toBeNull();
    const idle = { ...session, state: "waiting_input" as const };
    rerender(card(idle));
    expect(document.querySelector(".cache-timer")).toHaveTextContent(ttl === 300 ? "05:00" : "60:00");
    act(() => vi.advanceTimersByTime(1000));
    expect(document.querySelector(".cache-timer")).toHaveTextContent(ttl === 300 ? "04:59" : "59:59");
    rerender(card({ ...idle, note: "Edited", updated_at: new Date().toISOString() }));
    expect(document.querySelector(".cache-timer")).toHaveTextContent(ttl === 300 ? "04:59" : "59:59");
    rerender(card({ ...session, updated_at: new Date().toISOString() }));
    expect(document.querySelector(".cache-timer")).toBeNull();
    rerender(card({ ...idle, updated_at: new Date().toISOString() }));
    act(() => vi.advanceTimersByTime(ttl * 1000));
    expect(document.querySelector(".cache-timer")).toBeNull();
    unmount();
  } finally { unmount(); vi.useRealTimers(); }
});

// S-SE-8
it.each([{ agent: "codex" as const }, { mode: "terminal" as const }, { state: "done" as const }, { updated_at: "invalid" }])("never shows cache countdown for ineligible sessions %j", partial => {
  const { api } = renderWithApi(<SessionCard session={mkSession({ ...partial, updated_at: partial.updated_at ?? new Date().toISOString() })} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  act(() => useSettings.getState().set({ ...api.seed.settings, appearance: { ...api.seed.settings.appearance, cache_timer: true } }));
  expect(document.querySelector(".cache-timer")).toBeNull();
});

// S-SE-8
it("pins sessions once and optionally repeats them in their original groups", async () => {
  const api = new FakeApi();
  api.seed.sessions = [mkSession({ id: "pinned", title: "Pinned session", pinned: true })];
  const { container } = renderWithApi(<Sidebar />, api);
  await act(async () => {
    await useProjects.getState().load(api);
    await useSessions.getState().load(api);
    useSettings.getState().set(api.seed.settings);
    useUi.setState({ openProjects: new Set(["a"]) });
  });
  expect(screen.getByRole("region", { name: "Đã ghim" })).toBeInTheDocument();
  expect(container.querySelectorAll('[data-session-id="pinned"]')).toHaveLength(1);
  act(() => useSettings.getState().set({ ...api.seed.settings, appearance: { ...api.seed.settings.appearance, show_pinned_in_groups: true } }));
  expect(container.querySelectorAll('[data-session-id="pinned"]')).toHaveLength(2);
  expect(within(screen.getByRole("region", { name: "Đã ghim" })).getByRole("button", { name: /Pinned session/ })).toBeInTheDocument();
});

// S-SE-8
it("keeps project counts inclusive of pinned sessions and honours per-project finished visibility", async () => {
  const api = new FakeApi();
  api.seed.sessions = [mkSession({ id: "pinned", pinned: true, state: "needs_permission" })];
  renderWithApi(<Sidebar />, api);
  await act(async () => {
    await useProjects.getState().load(api);
    await useSessions.getState().load(api);
    useSettings.getState().set(api.seed.settings);
  });
  expect(screen.getByRole("button", { name: /^Project A/ })).toHaveAccessibleName(/1 phiên.*1 cần bạn/);
  act(() => useSessions.getState().upsert({ ...api.seed.sessions[0]!, state: "done" }));
  expect(screen.queryByRole("region", { name: "Đã ghim" })).toBeNull();
  act(() => useUi.setState({ showDoneProjects: new Set(["a"]) }));
  expect(within(screen.getByRole("region", { name: "Đã ghim" })).getByRole("button", { name: /triton/ })).toBeInTheDocument();
});

// S-SE-8
it("reserves a fixed tabular countdown box on the design scale", () => {
  expect(css).toMatch(/\.cache-timer\s*\{[^}]*width:\s*5ch/s);
  expect(css).toMatch(/\.cache-timer\s*\{[^}]*font-variant-numeric:\s*tabular-nums/s);
});
