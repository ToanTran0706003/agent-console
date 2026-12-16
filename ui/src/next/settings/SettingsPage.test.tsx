import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage, t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { SettingsPage } from "../Settings";
import { paneEntries, SETTINGS_GROUPS, settingsRegistry, settingsPanes } from "../settingsSections";
import { buildSettingsIndex, searchSettings } from "./filter";
import { useUi } from "../../state/ui";
import { useProjects } from "../../state/projects";
import { PROJECT_COLORS, PROJECT_SWATCHES, projectDisplayColor, projectInk, projectSwatchName } from "../../features/sidebar/colors";
import { ProjectRow } from "../../features/sidebar/ProjectRow";
import sidebarCss from "../../features/sidebar/sidebar.css?raw";
import tokens from "../../styles/tokens.css?raw";
import { SHORTCUTS } from "./shortcuts";

// S-VI-12, S-SE-1
it.each([
  { language: "en", pane: "general", description: "Language, permission prompts, confirmations and opening folders." },
  { language: "vi", pane: "general", description: "Ngôn ngữ, hỏi cấp quyền, xác nhận và mở thư mục." },
  { language: "en", pane: "appearance", description: "Theme, interface scale and layout." },
  { language: "vi", pane: "appearance", description: "Chủ đề, tỉ lệ và bố cục giao diện." },
] as const)("pane description matches its rows: $pane/$language", async ({ language, pane, description }) => {
  setLanguage(language);
  renderWithApi(<SettingsPage initialSection={pane} />);
  expect(await screen.findByText(description)).toBeInTheDocument();
});

// S-VI-12, S-SE-1
it("nav_has_five_groups_in_order", async () => {
  const { container } = renderWithApi(<SettingsPage />, apiWithProjects(["Alpha", "Beta"]));
  await screen.findByRole("button", { name: "Alpha" });
  expect(SETTINGS_GROUPS).toEqual(["start", "app", "agents", "git", "machines", "about", "repositories"]);
  const nav = screen.getByRole("navigation", { name: "Settings" });
  const headings = [...nav.querySelectorAll(".settings-nav-heading")];
  expect(headings.map(node => node.textContent)).toEqual(["app", "agents", "git", "machines", "repositories"].map(group => t(`settings.group.${group}`)));
  for (const heading of headings) expect(heading).toHaveClass("section-label");
  const paneOrder = ["setup-guide", "general", "appearance", "notifications", "shortcuts", "agents", "accounts", "chat", "terminal", "quick-commands", "git", "cleanup", "hosts", "session-search", "stats", "advanced", "about"];
  expect(within(nav).getAllByRole("button").map(button => button.getAttribute("aria-label"))).toEqual([
    ...paneOrder.map(id => t(settingsRegistry.panes.find(pane => pane.id === id)!.titleKey)), "Alpha", "Beta",
  ]);
  const selected = within(nav).getByRole("button", { name: "General" });
  expect(selected).toHaveAttribute("aria-current", "page");
  expect(container.querySelectorAll('.settings-nav-item[aria-current="page"]')).toHaveLength(1);
});

// S-VI-12, S-SE-1
it("no_heading_repeats_its_pane_title", async () => {
  const { container } = renderWithApi(<SettingsPage />);
  await screen.findByLabelText("Permission timeout");
  const repeated: string[] = [];
  for (const pane of settingsPanes(settingsRegistry, useProjects.getState().projects)) {
    await act(async () => { fireEvent.click(screen.getByRole("button", { name: pane.title ?? t(pane.titleKey) })); });
    const title = container.querySelector(".settings-pane-heading h2")!.textContent;
    for (const heading of container.querySelectorAll(".settings-group-heading h3")) {
      if (heading.textContent === title) repeated.push(`${pane.id}: ${title}`);
    }
  }
  expect(repeated).toEqual([]);
});

// S-VI-12, S-SE-1
it("moved_rows_keep_their_stored_value", async () => {
  const api = apiWithProjects(["Alpha", "Beta"]);
  api.seed.settings.language = "system";
  api.seed.settings.appearance = { ...api.seed.settings.appearance, minimize_to_tray_on_close: true, show_git_ignored: false, app_font_family: "Consolas" };
  api.seed.settings.source_control.ledger_model = "haiku";
  const appearance = { ...api.seed.settings.appearance }, sourceControl = structuredClone(api.seed.settings.source_control);
  const projects = structuredClone(api.seed.projects);
  const { user } = renderWithApi(<SettingsPage initialSection="general" />, api);
  const language = await screen.findByLabelText("Language");
  expect(language).toHaveValue("system");
  await user.selectOptions(language, "en");
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ language: "en" }] });
  const tray = screen.getByRole("switch", { name: "Minimize to tray on close" });
  expect(tray).toHaveAttribute("aria-checked", "true");
  api.failNext("settingsSet", "Cannot save tray");
  await user.click(tray);
  expect(await screen.findByRole("alert")).toHaveTextContent("Cannot save tray");
  expect(tray).toHaveAttribute("aria-checked", "true");
  expect(api.seed.settings.appearance).toEqual(appearance);
  await user.click(tray);
  await waitFor(() => expect(api.seed.settings.appearance).toEqual({ ...appearance, minimize_to_tray_on_close: false }));
  expect(screen.queryByRole("alert")).toBeNull();
  await user.click(screen.getByRole("button", { name: "Git" }));
  const ignored = await screen.findByRole("switch", { name: "Show Git-ignored files" });
  expect(ignored).toHaveAttribute("aria-checked", "false");
  await user.click(ignored);
  await waitFor(() => expect(api.seed.settings.appearance).toEqual({ ...appearance, minimize_to_tray_on_close: false, show_git_ignored: true }));
  await user.click(screen.getByRole("button", { name: "Alpha" }));
  const model = await screen.findByRole("textbox", { name: "Model for ledger drafts" });
  expect(model).toHaveValue("haiku");
  expect(model).toHaveAccessibleDescription(/Applies to every project\./);
  api.failNext("settingsSet", "Cannot save ledger model");
  await user.clear(model);
  await user.type(model, "sonnet");
  await user.keyboard("{Enter}");
  expect(await screen.findByRole("alert")).toHaveTextContent("Cannot save ledger model");
  expect(api.seed.settings.source_control).toEqual(sourceControl);
  await user.clear(model);
  await user.type(model, "sonnet");
  await user.tab();
  await waitFor(() => expect(api.seed.settings.source_control).toEqual({ ...sourceControl, ledger_model: "sonnet" }));
  await user.click(screen.getByRole("button", { name: "Beta" }));
  expect(await screen.findByRole("textbox", { name: "Model for ledger drafts" })).toHaveValue("sonnet");
  expect(api.seed.projects).toEqual(projects);
  expect(api.calls.some(call => call.name === "projectUpdate")).toBe(false);
});

// S-VI-12, S-SE-1
it("search_finds_moved_rows_on_their_new_pane", () => {
  const api = apiWithProjects(["Alpha", "Beta"]);
  const panes = settingsPanes(settingsRegistry, api.seed.projects);
  for (const language of ["en", "vi"] as const) {
    setLanguage(language);
    const index = buildSettingsIndex(panes, settingsRegistry, t);
    for (const [query, id, destinations] of [
      [t("settings.language"), "general.language", ["general"]],
      [t("settings.u.tray"), "appearance.tray", ["general"]],
      [t("settings.u.gitIgnored"), "appearance.gitIgnored", ["git"]],
      [t("settings.g1.ledgerModel"), "source_control.ledger_model", ["repo-p0", "repo-p1"]],
    ] as const) {
      expect(searchSettings(query, index).filter(hit => hit.sectionId === id).map(hit => hit.pane), `${language}: ${id}`).toEqual([...destinations]);
    }
  }
});

// S-VI-12, S-SE-1
it("deep_links_still_open_their_rows", async () => {
  const api = apiWithProjects(["Alpha", "Beta"]);
  const { container } = renderWithApi(<SettingsPage />, api);
  await screen.findByRole("button", { name: "Beta" });
  for (const id of ["agents", "accounts", "hosts", "setup-guide", "notifications", "repo-p1"]) {
    await act(async () => { useUi.getState().openSettings(id); });
    const pane = settingsPanes(settingsRegistry, api.seed.projects).find(pane => pane.id === id)!;
    expect(screen.getByRole("button", { name: pane.title ?? t(pane.titleKey) })).toHaveAttribute("aria-current", "page");
  }
  for (const target of [{ pane: "agents", sectionId: "agents.claude.mode" }, { pane: "repo-p1", sectionId: "projects.setup" }]) {
    await act(async () => { useUi.getState().openSettingsTarget(target); });
    const row = container.querySelector(`[data-settings-section="${target.sectionId}"]`)!;
    await waitFor(() => expect(row).toHaveClass("settings-target-highlight"));
    expect(row.contains(document.activeElement)).toBe(true);
  }
});

beforeEach(() => setLanguage("en"));
// S-SE-1
it("changing theme saves immediately", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="appearance" />);
  await user.click(within(await screen.findByRole("radiogroup", { name: "Theme" })).getByRole("radio", { name: "Dark" }));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ theme: "dark" }] });
});
// S-SE-1
it("S-SE-2 search lists matching rows and opens the selected pane", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "notif");
  await user.click(await screen.findByRole("option", { name: /Send test notification/ }));
  expect(await screen.findByRole("button", { name: "Send test notification" })).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("button", { name: "Send test notification" })).toHaveFocus());
  expect(screen.queryByLabelText("Theme")).toBeNull();
});
// S-LG-3
it("ledger_model_setting_saves_and_is_searchable", async () => {
  const { api, user, unmount } = renderWithApi(<SettingsPage />);
  const label = "Model for ledger drafts";
  fireEvent.change(screen.getByRole("combobox", { name: "Search settings" }), { target: { value: label } });
  const results = await screen.findAllByRole("option", { name: new RegExp(label) });
  expect(results).toHaveLength(api.seed.projects.length);
  const result = results[0];
  expect(result, "Search must find the ledger model setting in English").toBeInTheDocument();
  await user.click(result!);
  const input = await screen.findByRole("textbox", { name: label });
  expect(input).toHaveValue("haiku");
  expect(input).toHaveAccessibleDescription("A low-cost model works for ledger drafts. Leave blank to use Claude Code’s default model. Applies to every project.");
  await waitFor(() => expect(input).toHaveFocus());
  await user.clear(input);
  await user.type(input, "sonnet");
  await user.tab();
  await waitFor(() => expect(api.seed.settings.source_control.ledger_model).toBe("sonnet"));
  unmount();

  setLanguage("vi");
  const viView = renderWithApi(<SettingsPage />, api);
  const viLabel = "Model soạn sổ công việc";
  const search = screen.getByRole("combobox", { name: "Tìm cài đặt" });
  for (const keyword of ["ticket", "sổ công việc"]) {
    fireEvent.change(search, { target: { value: keyword } });
    const results = await screen.findAllByRole("option", { name: new RegExp(viLabel) });
    expect(results).toHaveLength(api.seed.projects.length);
    for (const result of results) expect(result).toBeInTheDocument();
  }
  await viView.user.click((await screen.findAllByRole("option", { name: new RegExp(viLabel) }))[0]!);
  const viInput = await screen.findByRole("textbox", { name: viLabel });
  expect(viInput).toHaveValue("sonnet");
  expect(viInput).toHaveAccessibleDescription("Bạn có thể dùng model chi phí thấp. Để trống để dùng model mặc định của Claude Code. Áp dụng cho mọi dự án.");
  await viView.user.clear(viInput);
  await viView.user.keyboard("{Enter}");
  await waitFor(() => expect(api.seed.settings.source_control.ledger_model).toBe(""));
});
// S-SE-1
it("custom_prefix_requires_text", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="git" />);
  // The prefix row is G2's (S-SE-5) since the W0 row was removed; an empty custom prefix is still never saved.
  await user.click(await screen.findByRole("radio", { name: "Custom" }));
  await user.click(screen.getByLabelText("Custom branch prefix"));
  await user.tab();
  expect(api.calls.some(c => c.name === "settingsSet" && "default_branch_prefix" in (c.args[0] as object))).toBe(false);
});
// S-SE-1, S-NT-1
it("Send test notification asks the core for a toast and says so; a refusal is shown, and the button stays usable", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="notifications" />);
  await user.click(await screen.findByRole("button", { name: "Send test notification" }));
  expect(api.calls).toContainEqual({ name: "notifyTest", args: [] });
  expect(await screen.findByRole("status")).toHaveTextContent("Test notification sent");
  api.failNext("notifyTest", "Windows refused the toast");
  await user.click(screen.getByRole("button", { name: "Send test notification" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Windows refused the toast");
  expect(screen.queryByRole("status")).toBeNull();
  expect(screen.getByRole("button", { name: "Send test notification" })).toBeEnabled();
});
// S-NT-1: "Toggles per kind in Settings"
it("the two notification toggles save their own setting", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="notifications" />);
  await user.click(await screen.findByLabelText("Needs permission"));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ notify_permission: false }] });
  expect(api.calls.some(c => c.name === "settingsSet" && "notify_turn_done" in (c.args[0] as object))).toBe(false);
  await user.click(screen.getByLabelText("Turn finished"));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ notify_turn_done: false }] });
});
// S-GL-1: "Switch in the title bar and in Settings"
it("the language chosen in General switches the interface and is saved", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.selectOptions(await screen.findByLabelText("Language"), "vi");
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ language: "vi" }] });
  expect(await screen.findByLabelText("Ngôn ngữ")).toBeInTheDocument();
});
// S-SE-1
it("shortcuts section lists every shortcut", async () => {
  renderWithApi(<SettingsPage initialSection="shortcuts" />);
  for (const { labelKey } of SHORTCUTS) {
    const row = await screen.findByText(t(labelKey));
    expect(row).toBeVisible();
  }
});
// S-SE-1
it("no placeholder rows", async () => {
  const { api, container } = renderWithApi(<SettingsPage />);
  // The import row is conditional on finding Orca, so exercise the populated source.
  api.orcaImport = { detected: true, claude: 0, codex: 0 };
  // The Background choices (fit, fade, soften) exist only once an image is set; the Pause rows only for an animation.
  api.seed.settings.background = { ...api.seed.settings.background, file: "bg-gradient-1.png", source_name: "sunset.png", width: 3840, height: 2160, bytes: 2516582 };
  await screen.findByLabelText("Permission timeout");
  const ids = new Set<string>();
  for (const section of settingsPanes(settingsRegistry, useProjects.getState().projects)) {
    const button = screen.getByRole("button", { name: section.title ?? t(section.titleKey) });
    // This registry walk needs committed rows, not user-event's real timer delays per click.
    // Async act also flushes each pane's FakeApi promises before collecting its rows.
    await act(async () => { fireEvent.click(button); });
    if (section.id === "accounts") await screen.findByRole("switch", { name: "Use accounts already signed in on this computer" });
    // S-SE-8: duration is a real row, conditional on enabling the cache timer.
    if (section.id === "appearance") {
      const toggle = screen.getByRole("switch", { name: "Cache timer" });
      await act(async () => { fireEvent.click(toggle); });
    }
    expect(container.querySelector("[data-row]")).not.toBeNull();
    container.querySelectorAll<HTMLElement>("[data-row]").forEach(el => ids.add(el.dataset.row!));
  }
  // Conditional controls (custom shell, agent effort levels, the Pause rows of an animated background) are covered by their pane's own tests.
  const conditional = new Set(["terminal.shell_path", "worktree.claude.effort", "worktree.codex.effort", "background.paused", "background.pauseInactive"]);
  expect([...ids].sort()).toEqual([...new Set(settingsRegistry.panes.flatMap(p => paneEntries(p, settingsRegistry).map(e => e.id)))].filter(id => !conditional.has(id)).sort());
});
// S-SE-1
it("search finds the provider accounts card", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "Claude accounts");
  await user.keyboard("{Enter}");
  expect(await screen.findByRole("region", { name: "Claude" })).toBeInTheDocument();
  expect(screen.queryByLabelText("Label")).toBeNull();
});
// S-SE-1
it("Ctrl F focuses search and empty results are explicit", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  await user.keyboard("{Control>}f{/Control}");
  expect(screen.getByRole("combobox", { name: "Search settings" })).toHaveFocus();
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "no-such-setting");
  expect(await screen.findByText("No settings match")).toBeInTheDocument();
});
// S-SE-1: "Agents (default agent, default mode, Claude/Codex executable paths with Detect and the version shown)"
it("Agents: the default agent and form save, a path saves when the box is left, and Detect asks for the versions again", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="agents" />);
  await user.selectOptions(await screen.findByLabelText("Default agent"), "codex");
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ default_agent: "codex" }] });
  await user.click(screen.getByRole("radio", { name: "Terminal" }));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ default_mode: "terminal" }] });
  await user.type(screen.getByLabelText("Path for Claude Code"), "C:/tools/claude.exe");
  await user.tab();
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ claude_path: "C:/tools/claude.exe" }] });
  const before = api.calls.filter(c => c.name === "healthCheck").length;
  await user.click(within(screen.getByRole("region", { name: "Claude Code" })).getByRole("button", { name: "Detect again" }));
  expect(api.calls.filter(c => c.name === "healthCheck").length).toBe(before + 1);
});
// S-SE-1 (CEO 00:22): a result shows its pane name only when it differs from the row title
it("search results never repeat the title as the pane name", async () => {
  const { user, container } = renderWithApi(<SettingsPage />);
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "Terminal");
  await screen.findAllByRole("option");
  for (const option of container.querySelectorAll(".settings-search-result")) {
    const small = option.querySelector("small");
    if (small) expect(small.textContent).not.toBe(option.querySelector("b")!.textContent);
  }
});

/** The seed's first project under other names: the nav needs ids, names and colours, nothing else. */
function apiWithProjects(names: string[]) {
  const api = new FakeApi();
  const base = api.seed.projects[0]!;
  api.seed.projects = names.map((name, i) => ({ ...structuredClone(base), id: `p${i}`, name, color: PROJECT_COLORS[i % PROJECT_COLORS.length]!, sort: i }));
  return api;
}

// S-SE-2 (c.10): one nav row per project; its icon is the project's own tile, the same one the sidebar shows
it("a project row in the nav is a tile with the first letter of the project in its sidebar colour, not the folder icon", async () => {
  const names = ["Alpha", "bravo", "Đồ án", "[wip] Shop", "###", "42 Bridge", "Ứng dụng"];
  const letters = ["A", "B", "Đ", "W", "P", "4", "Ứ"];
  const api = apiWithProjects(names);
  const { container } = renderWithApi(<><SettingsPage /><div className="rail">{api.seed.projects.map(p => <ProjectRow key={p.id} project={p} />)}</div></>, api);
  const railTiles = [...container.querySelectorAll(".rail .mono")];
  expect(railTiles).toHaveLength(names.length);
  for (const [i, project] of api.seed.projects.entries()) {
    const row = await screen.findByRole("button", { name: project.name });
    const tile = row.querySelector<HTMLElement>(".mono")!;
    expect(tile.textContent).toBe(letters[i]);
    expect(tile).toHaveAttribute("aria-hidden", "true");
    // M20-T18: the tile wears the colour the sidebar row is drawn with (a legacy stored colour maps to its new swatch)
    expect(tile.getAttribute("data-project-swatch")).toBe(projectSwatchName(projectDisplayColor(project.color)) ?? null);
    expect((railTiles[i] as HTMLElement).style.getPropertyValue("--project-color")).toBe(projectInk(projectDisplayColor(project.color)));
    expect(row.querySelector("svg")).toBeNull();
    // the same project starts with the same letter in the sidebar
    expect(railTiles[i]!.textContent!.startsWith(letters[i]!)).toBe(true);
  }
  // the panes that are not projects keep their icon, and with projects there is no empty line
  expect(screen.getByRole("button", { name: "General" }).querySelector("svg")).not.toBeNull();
  expect(screen.queryByText("No projects added yet.")).toBeNull();
});

// S-SE-2 (c.10)
it.each([["en", "No projects added yet."], ["vi", "Chưa thêm dự án nào."]] as const)("%s with no projects the Projects group stays and says so in one muted line", async (language, text) => {
  setLanguage(language);
  const api = new FakeApi();
  api.seed.projects = [];
  renderWithApi(<SettingsPage />, api);
  // the store has not answered yet: no flash of "none" before the rows arrive
  expect(screen.queryByText(text)).toBeNull();
  const group = await screen.findByRole("group", { name: t("settings.group.repositories") });
  const line = within(group).getByText(text);
  expect(line.tagName).toBe("P");
  expect(line).toHaveClass("settings-description");
  expect(within(group).queryAllByRole("button")).toEqual([]);
  // the first project replaces the line with its row
  act(() => useProjects.getState().setAll(apiWithProjects(["Alpha"]).seed.projects));
  expect(await within(group).findByRole("button", { name: "Alpha" })).toBeInTheDocument();
  expect(within(group).queryByText(text)).toBeNull();
});

// S-SE-2, S-GL-9 (c.10): the tile text is --foreground on a tint of the project colour over --sidebar
it("project tile text meets AA (4.5:1) on every project colour, light and dark", () => {
  const rule = /\.mono\s*\{[^}]*\}/.exec(sidebarCss)![0];
  const tint = Number(/background:\s*color-mix\(in srgb, var\(--project-color, var\(--muted-foreground\)\) (\d+)%, var\(--sidebar\)\)/.exec(rule)![1]) / 100;
  expect(rule).toMatch(/color:\s*var\(--foreground\)/);
  const blocks = [...tokens.matchAll(/([^{}]+)\{([^{}]*)\}/g)];
  const theme = (mode: "light" | "dark") => Object.assign({}, ...blocks.filter(b => b[1]!.includes(":root") || b[1]!.includes(`data-theme="${mode}"`))
    .map(b => Object.fromEntries([...b[2]!.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map(d => [d[1]!, d[2]!.trim()])))) as Record<string, string>;
  const rgb = (hex: string) => [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16));
  const luminance = (c: number[]) => c.map(v => v / 255).map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4).reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i]!, 0);
  for (const mode of ["light", "dark"] as const) {
    const palette = theme(mode);
    const text = luminance(rgb(palette["--foreground"]!)), sidebar = rgb(palette["--sidebar"]!);
    // M20-T18: the tile is tinted with the swatch it is drawn with, whatever the stored colour
    for (const color of PROJECT_SWATCHES) {
      const fill = luminance(rgb(palette[projectInk(color).slice(4, -1)]!).map((c, i) => c * tint + sidebar[i]! * (1 - tint)));
      expect((Math.max(text, fill) + 0.05) / (Math.min(text, fill) + 0.05), `${mode} ${color}`).toBeGreaterThanOrEqual(4.5);
    }
  }
});
