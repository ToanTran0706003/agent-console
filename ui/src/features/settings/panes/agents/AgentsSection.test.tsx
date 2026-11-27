import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage, t } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../SettingsPage";
import { buildSettingsIndex, searchSettings } from "../../filter";
import { pane } from "./index";
import css from "./agents.css?raw";

beforeEach(() => setLanguage("en"));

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
it("renders the Agents groups in order (single-row settings share one untitled group), with a searchable anchor and description on every row", async () => {
  const { container } = renderWithApi(<SettingsPage initialSection="agents" />);
  await screen.findByLabelText("Default agent");
  expect([...container.querySelectorAll("[data-settings-group-heading]")].map(node => node.textContent)).toEqual([
    // S-SE-12 adds session naming and S-SE-5 new-session defaults through pane contributions.
    "Permission mode", "Installed", "Executable paths", "Keep computer awake", "Session names", "Launch environment", "New sessions",
  ]);
  for (const entry of pane.entries) {
    expect(entry.descKey, entry.id).toBeTruthy();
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
  const button = screen.getByRole("button", { name: "Detect again" });
  await user.click(button);
  expect(detect).toHaveBeenCalledTimes(1);
  expect(button).toBeDisabled();
  expect(button).toHaveAttribute("aria-busy", "true");
  expect(button).toHaveClass("btn", "btn-outline", "btn-sm");
  await act(async () => finish({ ...api.health, claude: "Claude Code updated" }));
  expect(await screen.findByText("Claude Code updated")).toBeInTheDocument();
  expect(button).toBeEnabled();
  expect(button).toHaveAttribute("aria-busy", "false");
});

// S-SE-4
it("an undetected agent reads Not found and offers its install docs through the allow-listed opener", async () => {
  const api = new FakeApi();
  api.health.claude = null;
  api.health.codex = null;
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  expect(await screen.findAllByText("Not found")).toHaveLength(2);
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
  const claude = await screen.findByLabelText("Claude executable");
  const codex = screen.getByLabelText("Codex executable");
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
    expect(entry.descKey && t(entry.descKey)).toBeTruthy();
  }
});

// S-SE-4
it("reports a detection error and allows retry without replacing a known version with Not found", async () => {
  const api = new FakeApi();
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  await screen.findByText("Claude Code 2.1.0");
  api.failNext("healthCheck", "Probe failed");
  await user.click(screen.getByRole("button", { name: "Detect again" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Probe failed");
  expect(screen.getByText("Claude Code 2.1.0")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Detect again" }));
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
});

// S-SE-4
it("keeps detection and version boxes stable as their content changes (C1)", () => {
  expect(css).toMatch(/\.agents-detect\s*\{[^}]*width:\s*156px/);
  expect(css).toMatch(/\.agents-installation\s*\{[^}]*width:\s*100%/);
  expect(css).toMatch(/\.agents-version\s*\{[^}]*width:\s*100%/);
  expect(css).toContain("text-overflow: ellipsis");
  expect(css).toContain("white-space: nowrap");
  expect(css).toContain("font-variant-numeric: tabular-nums");
  expect(css.startsWith("/* @scale-checked */")).toBe(true);
});

// S-SE-4
it("first-detection failure leaves unknown agents neutral and allows retry", async () => {
  const api = new FakeApi();
  api.failNext("healthCheck", "Probe failed");
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  await screen.findByRole("alert");
  expect(screen.queryAllByText("Detecting…")).toHaveLength(0);
  expect(screen.queryAllByText("Not found")).toHaveLength(0);
  expect(screen.queryByRole("link", { name: /Install/ })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Detect again" }));
  expect(await screen.findByText("Claude Code 2.1.0")).toBeInTheDocument();
});
