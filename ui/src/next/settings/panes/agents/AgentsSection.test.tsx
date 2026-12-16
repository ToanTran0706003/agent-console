import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage, t } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../../Settings";
import { buildSettingsIndex, searchSettings } from "../../../../features/settings/filter";
import { pane } from "./index";
import css from "./agents.css?raw";
import { useUi } from "../../../../state/ui";

beforeEach(() => setLanguage("en"));

// S-VI-12: each CLI owns its controls; shared preferences follow both cards.
it.each(["en", "vi"] as const)("one_card_per_cli_in_order (%s)", async language => {
  setLanguage(language);
  const api = new FakeApi();
  api.seed.settings.worktree.default_effort = { claude: "high", codex: "high" };
  const { container } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  await screen.findByText("2.1.0");
  const cards = [...container.querySelectorAll<HTMLElement>("[data-agent-card]")];
  expect(cards.map(card => card.dataset.agentCard)).toEqual(["claude", "codex"]);
  for (const [index, agent] of ["claude", "codex"].entries()) {
    const card = cards[index]!;
    expect(within(card).getByRole("heading", { name: agent === "claude" ? "Claude Code" : "Codex" })).toBeInTheDocument();
    expect(within(card).getByText(language === "en" ? "Installed" : "Đã cài")).toBeInTheDocument();
    expect(within(card).getByRole("button", { name: language === "en" ? "Detect again" : "Dò lại" })).toBeEnabled();
    expect([...card.querySelectorAll("[data-settings-row]")].map(row => row.getAttribute("data-settings-section"))).toEqual([
      `agents.${agent}.mode`, `worktree.${agent}.model`, `worktree.${agent}.effort`, `agents.${agent}`, `agents_launch.${agent}.args`, `agents_launch.${agent}.env`,
    ]);
    expect([...card.querySelectorAll(".settings-label > label")].map(label => label.textContent)).toEqual(language === "en"
      ? ["Permission mode", "Default model", "Reasoning effort", "Path", "Arguments", "Environment variables"]
      : ["Chế độ quyền", "Model mặc định", "Mức suy luận", "Đường dẫn", "Tham số", "Biến môi trường"]);
  }
  const shared = screen.getByRole("heading", { name: language === "en" ? "All agents" : "Mọi agent" }).closest("[data-settings-group]")!;
  for (const id of ["agents.mode", "agents.default", "general.awake", "source_control.auto_name_session", "agents_launch.trust_workspace", "worktree.resume", "worktree.idle"]) {
    expect(shared.querySelector(`[data-settings-section="${id}"]`), id).not.toBeNull();
  }
  expect(shared.querySelectorAll('[data-settings-section$=".model"], [data-settings-section$=".effort"]')).toHaveLength(0);
});

// S-VI-12: raw CLI output remains available without repeating the CLI name in the header.
it.each([
  ["2.1.0 (Claude Code)", "2.1.0"],
  ["codex-cli 0.5.0", "0.5.0"],
  ["Claude Code 2.1.0", "2.1.0"],
  ["Claude Code 2.1.0-alpha.1+build.4", "2.1.0-alpha.1+build.4"],
  ["development build", "development build"],
])("card_header_shows_version_number (%s)", async (raw, version) => {
  const api = new FakeApi();
  api.health.claude = raw;
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  const card = await screen.findByRole("region", { name: "Claude Code" });
  const shown = await within(card).findByText(version);
  expect(shown).toHaveClass("agents-version");
  expect(shown).not.toHaveClass("mono");
  await user.hover(shown);
  expect(await screen.findByRole("tooltip")).toHaveTextContent(raw);
});

// S-VI-12: a default path has no reset action; custom paths retain it.
it("reset_hidden_when_default", async () => {
  const api = new FakeApi();
  api.seed.settings.claude_path = null;
  api.seed.settings.codex_path = "C:\\tools\\codex.exe";
  renderWithApi(<SettingsPage initialSection="agents" />, api);
  const claude = await screen.findByLabelText("Path for Claude Code");
  const codex = screen.getByLabelText("Path for Codex");
  expect(within(claude.closest("[data-settings-row]") as HTMLElement).queryByRole("button", { name: "Reset" })).toBeNull();
  expect(claude.parentElement?.querySelector(".agents-reset-slot")).toBeNull();
  expect(within(codex.closest("[data-settings-row]") as HTMLElement).getByRole("button", { name: "Reset" })).toBeEnabled();
});

// S-VI-12: headings group related controls instead of repeating a single row.
it("no_single_row_group_named_like_its_row", async () => {
  const { container } = renderWithApi(<SettingsPage initialSection="agents" />);
  await screen.findByLabelText("Default agent");
  for (const group of container.querySelectorAll("[data-settings-group]")) {
    const labels = group.querySelectorAll(".settings-label > label");
    if (labels.length === 1) expect(group.querySelector("[data-settings-group-heading]")?.textContent).not.toBe(labels[0]!.textContent);
  }
});

// S-VI-12: the existing deep link focuses the mode inside its new card.
it("deep_link_agents_claude_mode_still_lands", async () => {
  const { container } = renderWithApi(<SettingsPage initialSection="general" />);
  await screen.findByRole("heading", { name: "General", level: 2 });
  act(() => useUi.getState().openSettingsTarget({ pane: "agents", sectionId: "agents.claude.mode" }));
  const mode = await screen.findByLabelText("Claude Code permission mode");
  await waitFor(() => expect(mode).toHaveFocus());
  expect(mode.closest("[data-agent-card]")).toHaveAttribute("data-agent-card", "claude");
  expect(container.querySelectorAll('[data-settings-section="agents.claude.mode"]')).toHaveLength(1);
});

// S-VI-12 / S-SE-3: delayed whole-block writes from both cards and trust must serialize.
it("launch_writes_from_both_cards_do_not_overwrite", async () => {
  const api = new FakeApi();
  const { container, user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  await screen.findByLabelText("Default agent");
  const claude = container.querySelector<HTMLInputElement>('[id="agents_launch.claude.args"]')!;
  const codex = container.querySelector<HTMLInputElement>('[id="agents_launch.codex.args"]')!;
  const persist = api.settingsSet.bind(api);
  let release!: () => void;
  const pending = new Promise<void>(resolve => { release = resolve; });
  const write = vi.spyOn(api, "settingsSet").mockImplementationOnce(async patch => { await pending; return persist(patch); });
  await user.type(claude, "--verbose{Tab}");
  await waitFor(() => expect(write).toHaveBeenCalledTimes(1));
  await user.type(codex, "--quiet{Tab}");
  await user.click(screen.getByRole("switch", { name: "Trust workspace" }));
  expect(write).toHaveBeenCalledTimes(1);
  await act(async () => release());
  await waitFor(() => expect(api.seed.settings.agents_launch).toEqual({
    claude: { args: "--verbose", env: [] }, codex: { args: "--quiet", env: [] }, trust_workspace: false,
  }));
  expect(write).toHaveBeenCalledTimes(3);
  expect(claude.closest("[data-agent-card]")).toHaveAttribute("data-agent-card", "claude");
  expect(codex.closest("[data-agent-card]")).toHaveAttribute("data-agent-card", "codex");
});

// S-VI-12 / S-GL-11: voice control can use the visible label in either language.
it.each(["vi", "en"] as const)("every_cli_control_name_contains_its_visible_label (%s)", async language => {
  setLanguage(language);
  const api = new FakeApi();
  api.seed.settings.worktree.default_effort = { claude: "high", codex: "high" };
  const { container } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  await screen.findByLabelText(language === "en" ? "Default agent" : "Agent mặc định");
  const cards = container.querySelectorAll("[data-agent-card]");
  expect(cards).toHaveLength(2);
  for (const card of cards) {
    const rows = card.querySelectorAll("[data-settings-row]");
    expect(rows).toHaveLength(6);
    for (const row of rows) {
      const label = row.querySelector(".settings-label > label")!.textContent!;
      const control = row.querySelector("input, select, textarea")!;
      expect(control).toHaveAccessibleName(new RegExp(label, "i"));
    }
  }
});

// S-SE-4
it("offers Blank after Claude and Codex and saves it from a Claude default", async () => {
  const api = new FakeApi();
  api.seed.settings.default_agent = "claude";
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  const select = await screen.findByLabelText("Default agent");
  expect(within(select).getAllByRole("option").map(option => option.getAttribute("value"))).toEqual(["claude", "codex", "blank"]);
  await user.selectOptions(select, "blank");
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ default_agent: "blank" }] });
});

// S-SE-4
it("renders both CLI cards then All agents, with a searchable anchor and description on every row", async () => {
  const api = new FakeApi();
  api.seed.settings.worktree.default_effort = { claude: "high", codex: "high" };
  const { container } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  await screen.findByLabelText("Default agent");
  expect([...container.querySelectorAll("[data-settings-group-heading]")].map(node => node.textContent)).toEqual([
    "All agents",
  ]);
  for (const entry of pane.entries) {
    if (!entry.id.startsWith("agents_launch.")) expect(entry.descKey, entry.id).toBeTruthy();
    expect(entry.keywords?.length, entry.id).toBeGreaterThan(0);
    const row = container.querySelector(`[data-settings-section="${entry.id}"]`);
    expect(row, entry.id).not.toBeNull();
    expect(row?.querySelector(".settings-description"), entry.id).not.toBeNull();
  }
  expect(screen.getByRole("radiogroup", { name: "Open agents as" })).toBeInTheDocument();
  expect(screen.getByLabelText("Claude Code permission mode")).toHaveClass("select");
});

// S-SE-4
it("detects with healthCheck on mount and again on demand, keeping the button busy until the result arrives", async () => {
  const api = new FakeApi();
  api.health.claude = "Claude Code initial";
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  await screen.findByLabelText("Default agent");
  await waitFor(() => expect(api.calls.filter(call => call.name === "healthCheck")).toHaveLength(1));
  expect(await screen.findByText("Claude Code initial")).toBeInTheDocument();
  let finish!: (value: typeof api.health) => void;
  const detect = vi.spyOn(api, "healthCheck").mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  const button = within(screen.getByRole("region", { name: "Claude Code" })).getByRole("button", { name: "Detect again" });
  await user.click(button);
  expect(detect).toHaveBeenCalledTimes(1);
  expect(button).toBeDisabled();
  expect(button).toHaveAttribute("aria-busy", "true");
  expect(screen.getAllByRole("button", { name: "Detect again" })).toHaveLength(2);
  for (const other of screen.getAllByRole("button", { name: "Detect again" })) expect(other).toBeDisabled();
  expect(button).toHaveClass("btn", "btn-outline", "btn-sm");
  await act(async () => finish({ ...api.health, claude: "Claude Code updated" }));
  expect(await screen.findByText("Claude Code updated")).toBeInTheDocument();
  expect(button).toBeEnabled();
  expect(button).toHaveAttribute("aria-busy", "false");
});

// S-SE-4
it("an undetected agent reads Not installed and offers its install docs through the allow-listed opener", async () => {
  const api = new FakeApi();
  api.health.claude = null;
  api.health.codex = null;
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  expect(await screen.findAllByText("Not installed")).toHaveLength(2);
  await user.click(screen.getByRole("button", { name: "Install Claude Code" }));
  await user.click(screen.getByRole("button", { name: "Install Codex" }));
  expect(api.calls.filter(c => c.name === "openDocsUrl").map(c => c.args[0])).toEqual([
    "https://docs.anthropic.com/en/docs/claude-code/setup", "https://github.com/openai/codex",
  ]);
  expect(screen.queryByRole("link")).toBeNull();
});

// S-SE-4
it("resets either executable path to null and keeps editing and blur-to-save working", async () => {
  const api = new FakeApi();
  api.seed.settings.claude_path = "C:\\tools\\claude.exe";
  api.seed.settings.codex_path = "C:\\tools\\codex.exe";
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  const claude = await screen.findByLabelText("Path for Claude Code");
  const codex = screen.getByLabelText("Path for Codex");
  await user.click(within(claude.closest("[data-settings-row]") as HTMLElement).getByRole("button", { name: "Reset" }));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ claude_path: null }] });
  expect(claude).toHaveValue("");
  await user.click(within(codex.closest("[data-settings-row]") as HTMLElement).getByRole("button", { name: "Reset" }));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ codex_path: null }] });
  await user.type(claude, "C:\\custom\\claude.exe");
  await user.tab();
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ claude_path: "C:\\custom\\claude.exe" }] });
});

// S-SE-4
it("writes only the corresponding top-level key when defaults and keep-awake change", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="agents" />);
  await screen.findByLabelText("Default agent");
  await user.click(screen.getByRole("radio", { name: "Terminal" }));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ default_mode: "terminal" }] });
  await user.selectOptions(screen.getByLabelText("Default agent"), "codex");
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ default_agent: "codex" }] });
  const awake = screen.getByLabelText("Keep computer awake");
  expect(within(awake).getByRole("option", { name: "While agents run" })).toHaveValue("auto");
  for (const keep_awake of ["on", "off", "auto"]) {
    await user.selectOptions(awake, keep_awake);
    expect(api.calls.filter(call => call.name === "settingsSet").at(-1)).toEqual({ name: "settingsSet", args: [{ keep_awake }] });
  }
});

// S-SE-4
it.each(["en", "vi"] as const)("indexes every row's copy and bilingual awake keywords in %s", language => {
  setLanguage(language);
  const index = buildSettingsIndex([pane], { panes: [pane], contributions: [] }, t);
  for (const query of ["awake", "thức"]) {
    expect(searchSettings(query, index).map(result => result.sectionId)).toContain("general.awake");
  }
  for (const entry of pane.entries) {
    expect(t(entry.titleKey)).not.toBe(entry.titleKey);
    if (entry.descKey) expect(t(entry.descKey)).toBeTruthy();
  }
});

// S-SE-4
it("reports a detection error and allows retry without replacing a known version with Not found", async () => {
  const api = new FakeApi();
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  await screen.findByText("2.1.0");
  api.failNext("healthCheck", "Probe failed");
  await user.click(within(screen.getByRole("region", { name: "Claude Code" })).getByRole("button", { name: "Detect again" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Probe failed");
  expect(screen.getByText("2.1.0")).toBeInTheDocument();
  await user.click(within(screen.getByRole("region", { name: "Codex" })).getByRole("button", { name: "Detect again" }));
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
});

// S-SE-4
it("keeps detection and version boxes stable as their content changes (C1)", () => {
  expect(css).not.toMatch(/\.agents-detect\s*\{[^}]*width:\s*156px/);
  expect(css).toMatch(/\.agents-installation\s*\{[^}]*flex:\s*1/);
  expect(css).toMatch(/\.agents-version\s*\{[^}]*width:\s*100%/);
  expect(css).toContain("text-overflow: ellipsis");
  expect(css).toContain("white-space: nowrap");
  expect(css).toContain("font-variant-numeric: tabular-nums");
  expect(css).toMatch(/\.agents-version\s*\{[^}]*display:\s*block/);
  expect(css).toMatch(/\.agents-version\s*\{[^}]*font-family:\s*var\(--font-mono\)/);
  expect(css).toMatch(/\.agents-version\s*\{[^}]*font-weight:\s*400/);
  expect(css.startsWith("/* @scale-checked */")).toBe(true);
});

// S-VI-12: a failed explicit probe belongs beside the card's own Detect button.
it("detect_error_shows_in_the_card_that_asked", async () => {
  const api = new FakeApi();
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  await screen.findByText("2.1.0");
  const claude = screen.getByRole("region", { name: "Claude Code" });
  const codex = screen.getByRole("region", { name: "Codex" });
  api.failNext("healthCheck", "Codex probe failed");
  await user.click(within(codex).getByRole("button", { name: "Detect again" }));
  const first = await screen.findByRole("alert");
  expect(first).toHaveTextContent("Codex probe failed");
  expect(first.closest("[data-agent-card]")).toBe(codex);
  expect(first.previousElementSibling).toHaveClass("agents-card-header");
  expect(within(claude).queryByRole("alert")).toBeNull();
  api.failNext("healthCheck", "Claude probe failed");
  await user.click(within(claude).getByRole("button", { name: "Detect again" }));
  const second = await screen.findByRole("alert");
  expect(second).toHaveTextContent("Claude probe failed");
  expect(second.closest("[data-agent-card]")).toBe(claude);
  expect(second.previousElementSibling).toHaveClass("agents-card-header");
  expect(within(codex).queryByRole("alert")).toBeNull();
  expect(screen.getAllByRole("alert")).toHaveLength(1);
  await user.click(within(claude).getByRole("button", { name: "Detect again" }));
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  expect(screen.getByText("2.1.0")).toBeInTheDocument();
});

// S-SE-4
it("first-detection failure leaves unknown agents neutral and allows retry", async () => {
  const api = new FakeApi();
  api.failNext("healthCheck", "Probe failed");
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  await screen.findByRole("alert");
  const initialError = screen.getByRole("alert");
  expect(screen.getAllByRole("alert")).toHaveLength(1);
  expect(initialError.closest("[data-agent-card]")).toBeNull();
  expect(initialError.nextElementSibling).toHaveAttribute("data-agent-card", "claude");
  expect(screen.queryAllByText("Detecting…")).toHaveLength(0);
  expect(screen.queryAllByText("Not found")).toHaveLength(0);
  expect(screen.queryAllByText("Installed")).toHaveLength(0);
  expect(screen.queryByRole("link", { name: /Install/ })).toBeNull();
  await user.click(within(screen.getByRole("region", { name: "Claude Code" })).getByRole("button", { name: "Detect again" }));
  expect(await screen.findByText("2.1.0")).toBeInTheDocument();
});

// S-VI-12: code-like values in both agent cards use mono without changing ordinary controls.
it("agent_technical_fields_are_mono", async () => {
  const { container } = renderWithApi(<SettingsPage initialSection="agents" />);
  await screen.findByText("2.1.0");
  for (const agent of ["claude", "codex"]) {
    for (const id of [`agents.${agent}`, `agents_launch.${agent}.args`, `agents_launch.${agent}.env`]) {
      expect(container.querySelector(`[id="${id}"]`), id).toHaveClass("input-mono");
    }
  }
  expect(screen.getByRole("combobox", { name: "Default agent" })).not.toHaveClass("input-mono");
});
