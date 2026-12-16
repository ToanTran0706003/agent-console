import { act, screen, within } from "@testing-library/react";
import { Profiler } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { setLanguage, t } from "../../i18n";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import * as registry from "../../next/settingsSections";
import { SettingsPage } from "../../next/Settings";
import { Palette } from "./Palette";

beforeEach(() => setLanguage("en"));
afterEach(() => {
  vi.restoreAllMocks();
  setLanguage("vi");
});

function countIndexBuilds() {
  const entries = vi.spyOn(registry, "paneEntries");
  return () => entries.mock.calls.filter(([pane]) => pane.id === "general").length;
}

// S-GL-14
test("index_built_once_per_language", async () => {
  const builds = countIndexBuilds();
  const { api, user, rerender } = renderWithApi(<Palette />);
  await act(async () => useProjects.getState().load(api));
  useSettings.getState().set(api.seed.settings);
  act(() => useUi.getState().setPaletteOpen(true));
  const paletteInput = screen.getByRole("combobox", { name: t("palette.title") });
  await user.type(paletteInput, "notif");
  expect(paletteInput).toHaveValue("notif");
  expect(screen.getAllByRole("option").some(option => option.getAttribute("aria-label")?.includes(t("sidebar.settings")))).toBe(true);
  expect(builds()).toBe(1);
  act(() => useUi.getState().setPaletteOpen(false));

  rerender(<SettingsPage />);
  const settingsInput = screen.getByRole("combobox", { name: t("settings.search") });
  await user.type(settingsInput, "notif");
  expect(settingsInput).toHaveValue("notif");
  expect(within(screen.getByRole("listbox", { name: t("settings.searchResults") })).getAllByRole("option").length).toBeGreaterThan(0);
  expect(builds()).toBe(1);
});

// S-GL-14
test("language_switch_rebuilds_index", async () => {
  const builds = countIndexBuilds();
  const { api, user } = renderWithApi(<Palette />);
  const project = { ...api.seed.projects[0]!, hidden: true };
  useProjects.getState().setAll([project]);
  act(() => useUi.getState().setPaletteOpen(true));
  await user.type(screen.getByRole("combobox"), project.name);

  const projectResult = () => within(screen.getByRole("group", { name: t("sidebar.settings") }));
  expect(projectResult().getByRole("option", { name: /Project A \(hidden\)/ })).toBeInTheDocument();
  act(() => setLanguage("vi"));
  expect(projectResult().getByRole("option", { name: /Project A \(đã ẩn\)/ })).toBeInTheDocument();
  act(() => setLanguage("en"));
  expect(projectResult().getByRole("option", { name: /Project A \(hidden\)/ })).toBeInTheDocument();
  expect(builds()).toBe(2);
});

// S-PA-2
test("palette_ignores_unrelated_session_changes", () => {
  const renders = vi.fn();
  const { api } = renderWithApi(<Profiler id="palette" onRender={renders}><Palette /></Profiler>);
  const session = api.seed.sessions[0]!;
  act(() => {
    useSessions.getState().upsert(session);
    useUi.getState().setPaletteOpen(true);
  });
  const baseline = renders.mock.calls.length;
  act(() => useSessions.getState().upsert({ ...session, cost_usd: (session.cost_usd ?? 0) + 1 }));
  expect(renders).toHaveBeenCalledTimes(baseline);
});

// S-PA-2
test("palette_updates_when_title_changes", async () => {
  const { api, user } = renderWithApi(<Palette />);
  const session = api.seed.sessions[0]!;
  act(() => {
    useSessions.getState().upsert(session);
    useUi.getState().setPaletteOpen(true);
  });
  await user.type(screen.getByRole("combobox"), "renamed");
  act(() => useSessions.getState().upsert({ ...session, title: "Renamed session" }));
  expect(screen.queryByRole("option", { name: /^Renamed session/ })).toBeInTheDocument();
});
