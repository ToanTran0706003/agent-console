import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { renderWithApi } from "../../../../test/render";
import { PROJECT_SWATCHES, projectInk } from "../../../../features/sidebar/colors";
import settingsCss from "../../../../features/settings/settings.css?raw";
import { SettingsPage } from "../../../Settings";

beforeEach(() => setLanguage("en"));
const updates = (api: FakeApi) => api.calls.filter(c => c.name === "projectUpdate");
const config = (api: FakeApi, id = "a") => api.seed.projects.find(p => p.id === id)!.config;
const JIRA = String.raw`\b[A-Z][A-Z0-9]{1,9}-\d+\b`;
const GITHUB = String.raw`#\d+`;

// S-VI-12, M20-T18: the Settings picker offers the same seven choices as the sidebar menu.
it("project_pickers_offer_no_colour_and_six_swatches: Settings › project", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="projects" />);
  const group = await screen.findByRole("group", { name: "Color" });
  expect(within(group).getAllByRole("button").map(b => b.getAttribute("aria-label"))).toEqual(["No color", ...PROJECT_SWATCHES.map((_, i) => `Color ${i + 1}`)]);
  // Project A stores a legacy amber: its nearest swatch is the pressed one, and rendering wrote nothing.
  expect(within(group).getByRole("button", { name: "Color 6" })).toHaveAttribute("aria-pressed", "true");
  expect(within(group).getAllByRole("button").filter(b => b.getAttribute("aria-pressed") === "true")).toHaveLength(1);
  for (const [i, swatch] of PROJECT_SWATCHES.entries()) {
    const button = within(group).getByRole("button", { name: `Color ${i + 1}` });
    const color = button.getAttribute("data-project-swatch");
    expect(settingsCss).toContain(`[data-project-swatch="${color}"] { --project-color: ${projectInk(swatch)}; }`);
  }
  expect(settingsCss).toContain(".settings-swatch[data-project-swatch] { background-color: var(--project-color); }");
  expect(updates(api)).toEqual([]);
  expect(api.seed.projects[0]!.color).toBe("#b45309");
  await user.click(within(group).getByRole("button", { name: "Color 2" }));
  await waitFor(() => expect(api.seed.projects[0]!.color).toBe(PROJECT_SWATCHES[1]));
  expect(within(group).getByRole("button", { name: "Color 2" })).toHaveAttribute("aria-pressed", "true");
  await user.click(within(group).getByRole("button", { name: "No color" }));
  await waitFor(() => expect(api.seed.projects[0]!.color).toBe(""));
  expect(within(group).getByRole("button", { name: "No color" })).toHaveAttribute("aria-pressed", "true");
  expect(updates(api).map(c => c.args[1])).toEqual([{ color: PROJECT_SWATCHES[1] }, { color: "" }]);
});

it("the project that has no colour starts with No color pressed, in Vietnamese too", async () => {
  setLanguage("vi");
  renderWithApi(<SettingsPage initialSection="repo-c" />);
  const group = await screen.findByRole("group", { name: "Màu" });
  expect(within(group).getByRole("button", { name: "Không màu" })).toHaveAttribute("aria-pressed", "true");
  expect(within(group).getAllByRole("button").filter(b => b.getAttribute("aria-pressed") === "true")).toHaveLength(1);
});

// S-VI-12, M20-T18: the nav tile of a project is drawn through the same helper as the sidebar row.
it("every_project_colour_goes_through_the_helper: the Settings nav tile and the picker show swatches only", async () => {
  const { container } = renderWithApi(<SettingsPage initialSection="projects" />);
  await screen.findByRole("group", { name: "Color" });
  const tiles = [...container.querySelectorAll<HTMLElement>(".settings-nav-item > .mono")];
  expect(tiles.map(tile => tile.getAttribute("data-project-swatch"))).toEqual(["mauve", "indigo", null]);
  expect(container.innerHTML).not.toMatch(/#b45309|#2563eb|#4d7c5f/i);
});

// S-VI-12, M20-T18: ABC-123 and #123 fill a validated pattern; the regex is asked for only under Custom.
it("ticket_presets_fill_the_pattern: a preset saves its pattern, and the regex field exists only under Custom", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="projects" />);
  const kind = await screen.findByRole("combobox", { name: "Ticket pattern" });
  expect([...kind.querySelectorAll("option")].map(o => o.textContent)).toEqual(["Off", "ABC-123 (Jira, Linear)", "#123 (GitHub)", "Custom"]);
  expect(kind).toHaveValue("none");
  expect(screen.queryByRole("textbox", { name: "Regular expression" })).toBeNull();
  const before = structuredClone(config(api));
  await user.selectOptions(kind, "jira");
  await waitFor(() => expect(config(api).ticket_pattern).toBe(JIRA));
  // Everything else in the project's config is exactly as it was.
  expect(config(api)).toEqual({ ...before, ticket_pattern: JIRA });
  expect(kind).toHaveValue("jira");
  expect(screen.queryByRole("textbox", { name: "Regular expression" })).toBeNull();
  const jira = new RegExp(JIRA);
  expect("fix ABC-123 now".match(jira)?.[0]).toBe("ABC-123");
  expect("PROJ2-45: login".match(jira)?.[0]).toBe("PROJ2-45");
  expect(jira.test("abc-123")).toBe(false);
  expect(jira.test("A-1")).toBe(false);
  await user.selectOptions(kind, "github");
  await waitFor(() => expect(config(api).ticket_pattern).toBe(GITHUB));
  expect("see #42 for more".match(new RegExp(GITHUB))?.[0]).toBe("#42");
  await user.selectOptions(kind, "none");
  await waitFor(() => expect(config(api).ticket_pattern).toBeNull());
  expect(config(api)).toEqual(before);
  expect(updates(api)).toHaveLength(3);
});

it("an unknown stored pattern loads under Custom exactly as stored, and an edit saves on Enter exactly as typed", async () => {
  const api = new FakeApi();
  api.seed.projects[0]!.config.ticket_pattern = String.raw`STT-\d+`;
  const { user } = renderWithApi(<SettingsPage initialSection="projects" />, api);
  const kind = await screen.findByRole("combobox", { name: "Ticket pattern" });
  expect(kind).toHaveValue("custom");
  const box = screen.getByRole("textbox", { name: "Regular expression" });
  expect(box).toHaveValue(String.raw`STT-\d+`);
  expect(updates(api)).toEqual([]);
  fireEvent.change(box, { target: { value: "AC-[0-9]+" } });
  fireEvent.keyDown(box, { key: "Enter" });
  await waitFor(() => expect(config(api).ticket_pattern).toBe("AC-[0-9]+"));
  expect(kind).toHaveValue("custom");
  // Choosing a preset replaces the text; going back to Custom shows that preset's regex to edit, and writes nothing.
  await user.selectOptions(kind, "github");
  await waitFor(() => expect(config(api).ticket_pattern).toBe(GITHUB));
  const writes = updates(api).length;
  await user.selectOptions(kind, "custom");
  expect(screen.getByRole("textbox", { name: "Regular expression" })).toHaveValue(GITHUB);
  expect(updates(api)).toHaveLength(writes);
});

it("a refused custom pattern keeps its draft and the core's message, and the next Enter retries", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="projects" />);
  await user.selectOptions(await screen.findByRole("combobox", { name: "Ticket pattern" }), "custom");
  const box = screen.getByRole("textbox", { name: "Regular expression" });
  api.failNext("projectUpdate", "Invalid ticket pattern: unclosed group");
  fireEvent.change(box, { target: { value: String.raw`TICKET-(\d+` } });
  fireEvent.keyDown(box, { key: "Enter" });
  expect(await screen.findByText("Invalid ticket pattern: unclosed group")).toBeInTheDocument();
  expect(box).toHaveValue(String.raw`TICKET-(\d+`);
  expect(config(api).ticket_pattern).toBeNull();
  fireEvent.change(box, { target: { value: String.raw`TICKET-\d+` } });
  fireEvent.keyDown(box, { key: "Enter" });
  await waitFor(() => expect(config(api).ticket_pattern).toBe(String.raw`TICKET-\d+`));
  await waitFor(() => expect(screen.queryByText("Invalid ticket pattern: unclosed group")).toBeNull());
});

// S-VI-12, M20-T18: "Kế thừa" says what it inherits, and the stored value stays the project's own null.
it.each([
  [true, "Inherit: trust"],
  [false, "Inherit: don't trust"],
] as const)("trust_inherit_names_the_global_value: global trust %s reads %s", async (global, label) => {
  const api = new FakeApi();
  api.seed.settings.agents_launch = { ...api.seed.settings.agents_launch, trust_workspace: global };
  const { user } = renderWithApi(<SettingsPage initialSection="projects" />, api);
  const select = await screen.findByRole("combobox", { name: "Workspace trust" });
  await waitFor(() => expect(within(select).getByRole("option", { name: label })).toBeInTheDocument());
  expect(select).toHaveValue("inherit");
  await user.selectOptions(select, "trust");
  await waitFor(() => expect(config(api).workflow.trust_workspace).toBe(true));
  await user.selectOptions(select, "inherit");
  await waitFor(() => expect(config(api).workflow.trust_workspace).toBeNull());
  expect(within(select).getByRole("option", { name: label })).toBeInTheDocument();
});

it("trust_inherit_names_the_global_value: in Vietnamese", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  api.seed.settings.agents_launch = { ...api.seed.settings.agents_launch, trust_workspace: false };
  renderWithApi(<SettingsPage initialSection="projects" />, api);
  const select = await screen.findByRole("combobox", { name: "Độ tin cậy của thư mục làm việc" });
  await waitFor(() => expect(within(select).getByRole("option", { name: "Kế thừa: không tin cậy" })).toBeInTheDocument());
});

// S-VI-12, M20-T18: no card of a project's page is untitled.
it.each([
  ["en", ["Project", "Worktrees", "Scripts", "Sharing and trust", "Ledger"]],
  ["vi", ["Dự án", "Worktree", "Script", "Chia sẻ và tin cậy", "Sổ công việc"]],
] as const)("project_cards_have_headings: %s", async (language, titles) => {
  setLanguage(language);
  const { container } = renderWithApi(<SettingsPage initialSection="projects" />);
  await waitFor(() => expect(container.querySelector("#settings-project-panel [data-settings-group]")).not.toBeNull());
  await act(async () => { await new Promise(resolve => setTimeout(resolve, 30)); });
  const groups = [...container.querySelectorAll("#settings-project-panel [data-settings-group]")];
  expect(groups.map(group => group.querySelector("[data-settings-group-heading]")?.textContent ?? null)).toEqual(titles);
});
