import { beforeEach, expect, test, vi } from "vitest";
import { setLanguage, t } from "../../i18n";
import { defaultSeed } from "../../ipc/seed";
import { useUi } from "../../state/ui";
import { buildResults, buildTabResults, fold, registerPaletteSource, type PaletteData } from "./search";
import { buildSettingsIndex, searchSettings } from "../settings/filter";
import { settingsPanes, settingsRegistry } from "../settings/registry";

beforeEach(() => setLanguage("en"));

function data(): PaletteData {
  const seed = defaultSeed();
  return {
    sessions: seed.sessions,
    projects: seed.projects,
    actions: [{ id: "action", title: "Notifications", badge: "Settings", run: vi.fn() }],
    onCreate: vi.fn(),
  };
}

// S-PA-2
test("fold_matches_composed_decomposed_and_d_bar", () => {
  expect(fold("Đơn hàng")).toBe("don hang");
  expect(fold("Đơn hàng".normalize("NFD"))).toBe("don hang");
  expect(fold("ĐƠN HÀNG")).toBe("don hang");
});

test("empty_query_shows_recent_projects_actions", () => {
  const g = buildResults("", data(), t);
  expect(g.map(x => x.id)).toEqual(["recent", "projects", "actions", "settings"]);
  expect(g[0]!.items.map(i => i.id)).toEqual(["s-perm", "s-wait", "s-a2", "s-start", "s-run", "s-stalled"]);
});

// S-PA-2
test("query_matches_branch_and_ticket_and_puts_create_last", () => {
  const d = data();
  const base = d.sessions[0]!;
  d.sessions = [
    { ...base, id: "ticket", title: "Ticket session", ticket: "STT-69", worktree: null },
    { ...base, id: "branch", title: "Branch session", ticket: null, worktree: { ...base.worktree!, branch: "feat/stt-69" } },
  ];
  const g = buildResults("stt-69", d, t);
  expect(g.at(-1)!.id).toBe("create");
  expect(g[0]!.id).toBe("sessions");
  expect(g[0]!.items.map(i => i.id)).toEqual(["ticket", "branch"]);
});

test("create_row_runs_onCreate_with_trimmed_query", () => {
  const onCreate = vi.fn();
  const row = buildResults("  triton ", { ...data(), onCreate }, t).at(-1)!.items[0]!;
  expect(row.title).toBe(t("palette.create", { name: "triton" }));
  row.run();
  expect(onCreate).toHaveBeenCalledWith("triton");
});

test("caps_sessions_at_8_when_searching", () => {
  const d = data();
  d.sessions = Array.from({ length: 20 }, (_, i) => ({ ...d.sessions[0]!, id: `s-${i}`, title: `matching ${i}` }));
  expect(buildResults("matching", d, t)[0]!.items).toHaveLength(8);
});

// S-SH-6: a keystroke scans 5,000 titles locally, including the last one.
test("omnibox_filters_five_thousand_sessions_in_a_frame", () => {
  const base = data().sessions[0]!;
  const sessions = Array.from({ length: 5_000 }, (_, i) => ({ ...base, id: `s-${i}`, title: `Đơn hàng ${i}` }));
  const find = () => buildTabResults("don hang 4999", sessions, [], t);
  expect(find().flatMap(group => group.items.map(item => item.id))).toEqual(["s-4999"]);
  const times = Array.from({ length: 7 }, () => {
    const start = performance.now();
    find();
    return performance.now() - start;
  }).sort((a, b) => a - b);
  expect(times[3]).toBeLessThan(16);
});

// S-PA-2
test("search_matches_folded_title_project_name_and_action", () => {
  const d = data();
  d.projects[0]!.name = "Đơn hàng";
  expect(buildResults("DON HANG", d, t).find(g => g.id === "sessions")!.items.map(i => i.id)).toContain("s-run");
  expect(buildResults("don hang".normalize("NFD"), d, t).find(g => g.id === "projects")!.items[0]!.id).toBe("a");
  expect(buildResults("NOTIF", d, t).find(g => g.id === "actions")!.items[0]!.id).toBe("action");
  expect(buildResults("toi uu truy van", d, t)[0]!.items[0]!.id).toBe("s-run");
});

test("limits_empty_groups_and_excludes_hidden_projects", () => {
  const d = data();
  d.projects = Array.from({ length: 10 }, (_, i) => ({ ...d.projects[0]!, id: `p-${i}`, name: `Project ${i}`, hidden: i === 0 }));
  d.actions = Array.from({ length: 12 }, (_, i) => ({ ...d.actions[0]!, id: `a-${i}`, title: `Action ${i}` }));
  expect(buildResults(" ", d, t).filter(g => g.id !== "settings").map(g => g.items.length)).toEqual([6, 6, 8]);
  expect(buildResults("project", d, t).find(g => g.id === "projects")!.items).toHaveLength(9);
  expect(buildResults("action", d, t).find(g => g.id === "actions")!.items).toHaveLength(8);
  expect(buildResults("unmatched", d, t).map(g => g.id)).toEqual(["create"]);
  expect(buildResults("", { ...d, sessions: [], projects: [], actions: [] }, t).map(g => g.id)).toEqual(["settings"]);
});

// S-SE-2
test("S-SE-2 palette settings results use the sidebar index and preserve row targets", () => {
  const d = data();
  const expected = searchSettings("font", buildSettingsIndex(settingsPanes(settingsRegistry, d.projects), settingsRegistry, t));
  const results = buildResults("font", d, t).find(group => group.id === "settings")!.items;
  expect(results.map(result => result.id)).toEqual(expected.map(result => `settings-${result.id}`));
  results[0]!.run();
  expect(useUi.getState().settingsTarget).toEqual({ pane: expected[0]!.pane, sectionId: expected[0]!.sectionId });
});

// S-SE-2
test("S-SE-2 palette sources can register results and unregister without editing the palette", () => {
  const d = data();
  const source = vi.fn(() => [{ id: "package-source", label: "Package", items: [{ id: "package-item", title: "Package result", badge: "", run: vi.fn() }] }]);
  const unregister = registerPaletteSource(source);
  try {
    expect(buildResults("package", d, t).find(group => group.id === "package-source")?.items[0]?.id).toBe("package-item");
    expect(source).toHaveBeenCalledWith("package", d, t);
  } finally { unregister(); }
  expect(buildResults("package", d, t).some(group => group.id === "package-source")).toBe(false);
});
