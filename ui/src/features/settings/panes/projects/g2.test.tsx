import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi as mock } from "vitest";
import { en, setLanguage, vi } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { useSettings } from "../../../../state/settings";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../SettingsPage";
import { settingsRegistry } from "../../registry";
import css from "./projects.css?raw";

beforeEach(() => setLanguage("en"));
const writes = (api: FakeApi) => api.calls.filter(c => c.name === "settingsSet");

// S-SE-5
describe("S-SE-5 worktree and project settings", () => {
  it("checks prefix feedback live, saves only valid prefixes and refreshes the backend preview", async () => {
    const { api, user } = renderWithApi(<SettingsPage initialSection="git" />);
    await screen.findByRole("radiogroup", { name: "Branch prefix" });
    expect(await screen.findByText("Branches will be named demo/fix-login")).toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "Custom" }));
    const input = screen.getByRole("textbox", { name: "Custom branch prefix" });
    fireEvent.change(input, { target: { value: "bad prefix" } });
    expect(await screen.findByRole("alert")).toHaveTextContent(/prefix/i);
    fireEvent.blur(input);
    expect(writes(api)).toHaveLength(0);
    fireEvent.change(input, { target: { value: "team" } });
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    fireEvent.blur(input);
    await waitFor(() => expect(api.seed.settings.default_branch_prefix).toEqual({ custom: "team" }));
    expect(await screen.findByText("Branches will be named team/fix-login")).toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "None" }));
    expect(await screen.findByText("Branches will be named fix-login")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Custom branch prefix" })).toBeNull();
  });

  it("writes whole worktree blocks and retains adjacent changes while IPC is slow", async () => {
    const api = new FakeApi();
    const before = structuredClone(api.seed.settings.worktree);
    const real = api.settingsSet.bind(api);
    let release = () => {};
    const gate = new Promise<void>(resolve => { release = resolve; });
    mock.spyOn(api, "settingsSet").mockImplementation(async patch => { await gate; return real(patch); });
    const { user } = renderWithApi(<SettingsPage initialSection="git" />, api);
    await user.click(await screen.findByRole("switch", { name: "Keep local main up to date before creating" }));
    await user.click(screen.getByRole("switch", { name: "Group worktrees by project" }));
    await act(async () => release());
    await waitFor(() => expect(api.seed.settings.worktree).toEqual({ ...before, refresh_local_base: true, nest_by_project: false }));
    expect(writes(api).at(-1)?.args).toEqual([{ worktree: { ...before, refresh_local_base: true, nest_by_project: false } }]);
    const root = screen.getByRole("textbox", { name: "Worktree location" });
    expect(root).toHaveAttribute("placeholder");
    fireEvent.change(root, { target: { value: "D:\\worktrees" } });
    fireEvent.blur(root);
    await waitFor(() => expect(api.seed.settings.worktree_root).toBe("D:\\worktrees"));
  });

  it("a slow custom prefix check cannot overwrite a newer None choice", async () => {
    const api = new FakeApi();
    const real = api.branchPrefixCheck.bind(api);
    let release = () => {};
    const gate = new Promise<null>(resolve => { release = () => resolve(null); });
    mock.spyOn(api, "branchPrefixCheck").mockImplementation(prefix => prefix === "team" ? gate : real(prefix));
    const { user } = renderWithApi(<SettingsPage initialSection="git" />, api);
    await user.click(await screen.findByRole("radio", { name: "Custom" }));
    const input = screen.getByRole("textbox", { name: "Custom branch prefix" });
    fireEvent.change(input, { target: { value: "team" } });
    fireEvent.blur(input);
    await user.click(screen.getByRole("radio", { name: "None" }));
    await waitFor(() => expect(api.seed.settings.default_branch_prefix).toBe("none"));
    await act(async () => release());
    expect(api.seed.settings.default_branch_prefix).toBe("none");
  });

  it("uses the real agent catalog for model and effort defaults and validates idle minutes", async () => {
    const api = new FakeApi();
    api.seed.modelsBySession = Object.fromEntries(api.seed.sessions.map(s => [s.id, [{ value: "test-model", display_name: "Catalog model", is_default: true, supported_efforts: ["low", "high"], default_effort: "low" }]]));
    const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
    const model = await screen.findByRole("combobox", { name: "Claude Code default model" });
    expect(within(model).getByRole("option", { name: "Catalog model" })).toBeInTheDocument();
    await user.selectOptions(model, "test-model");
    await user.selectOptions(screen.getByRole("combobox", { name: "Claude Code default effort" }), "high");
    await waitFor(() => expect(api.seed.settings.worktree.default_effort.claude).toBe("high"));
    expect(api.seed.settings.worktree.default_model.claude).toBe("test-model");
    await user.click(screen.getByRole("switch", { name: "Resume running sessions after restart" }));
    await user.selectOptions(screen.getByRole("combobox", { name: "Put idle sessions to sleep after" }), "custom");
    const minutes = screen.getByRole("spinbutton", { name: "Idle minutes" });
    for (const value of ["0", "1441", "5.5", ""]) {
      fireEvent.change(minutes, { target: { value } }); fireEvent.blur(minutes);
      expect(await screen.findByRole("alert")).toHaveTextContent("1–1440");
      expect(api.seed.settings.worktree.idle_sleep_minutes).toBeNull();
    }
    fireEvent.change(minutes, { target: { value: "45" } }); fireEvent.blur(minutes);
    await waitFor(() => expect(api.seed.settings.worktree.idle_sleep_minutes).toBe(45));
    await user.selectOptions(screen.getByRole("combobox", { name: "Put idle sessions to sleep after" }), "off");
    await waitFor(() => expect(api.seed.settings.worktree.idle_sleep_minutes).toBeNull());
  });

  it("accepts and saves one idle minute with the core input bounds", async () => {
    const { api, user } = renderWithApi(<SettingsPage initialSection="agents" />);
    await user.selectOptions(await screen.findByRole("combobox", { name: "Put idle sessions to sleep after" }), "custom");
    const minutes = screen.getByRole("spinbutton", { name: "Idle minutes" });
    fireEvent.change(minutes, { target: { value: "1" } });
    fireEvent.blur(minutes);
    await waitFor(() => expect(api.seed.settings.worktree.idle_sleep_minutes).toBe(1));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(minutes).toHaveAttribute("min", "1");
    expect(minutes).toHaveAttribute("max", "1440");
  });

  it("shows the core idle minute range in both languages", () => {
    expect(en["settings.g2.idleInvalid"]).toBe("Enter a whole number of minutes in 1–1440.");
    expect(vi["settings.g2.idleInvalid"]).toBe("Nhập số phút nguyên trong khoảng 1–1440.");
  });

  it("lists real branches and saves workflow without changing other project config", async () => {
    const api = new FakeApi();
    const before = structuredClone(api.seed.projects[0]!.config);
    mock.spyOn(api, "repoBranches").mockResolvedValue(["origin/trunk", "release/next"]);
    const { user } = renderWithApi(<SettingsPage initialSection="projects" />, api);
    const base = await screen.findByRole("combobox", { name: "Base branch" });
    expect(await within(base).findByRole("option", { name: "release/next" })).toBeInTheDocument();
    expect(within(base).queryByRole("option", { name: "main" })).toBeNull();
    await user.selectOptions(base, "release/next");
    await waitFor(() => expect(api.seed.projects[0]!.config.workflow.base_ref).toBe("release/next"));
    expect(api.calls.filter(c => c.name === "projectUpdate").at(-1)?.args).toEqual(["a", { config: { ...before, workflow: { ...before.workflow, base_ref: "release/next" } } }]);
    const script = screen.getByRole("textbox", { name: "Setup script" });
    fireEvent.change(script, { target: { value: "npm ci" } }); fireEvent.blur(script);
    await user.click(screen.getByRole("radio", { name: "Ask" }));
    await user.click(screen.getByRole("switch", { name: "Wait for setup before the agent starts" }));
    await waitFor(() => expect(api.seed.projects[0]!.config.workflow).toMatchObject({ setup_script: "npm ci", setup_policy: "ask", wait_for_setup: true, base_ref: "release/next" }));
  });

  it.each(["/absolute", "C:\\absolute", "C:relative", "\\\\server\\share", "../outside", "a/../../outside"])("rejects unsafe shared path %s", async path => {
    const { api } = renderWithApi(<SettingsPage initialSection="projects" />);
    const input = await screen.findByRole("textbox", { name: "Add shared path" });
    fireEvent.change(input, { target: { value: path } });
    fireEvent.click(screen.getByRole("button", { name: "Add path" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("relative");
    expect(api.calls.filter(c => c.name === "projectUpdate")).toHaveLength(0);
  });

  it("adds/removes relative path chips and refuses more than 32", async () => {
    const api = new FakeApi();
    api.seed.projects[0]!.config.workflow.linked_paths = Array.from({ length: 31 }, (_, n) => `dir${n}`);
    const { user } = renderWithApi(<SettingsPage initialSection="projects" />, api);
    const input = await screen.findByRole("textbox", { name: "Add shared path" });
    fireEvent.change(input, { target: { value: "config/.env" } });
    await user.click(screen.getByRole("button", { name: "Add path" }));
    await waitFor(() => expect(api.seed.projects[0]!.config.workflow.linked_paths).toHaveLength(32));
    fireEvent.change(input, { target: { value: "one-more" } });
    fireEvent.click(screen.getByRole("button", { name: "Add path" }));
    expect(api.seed.projects[0]!.config.workflow.linked_paths).toHaveLength(32);
    await user.click(screen.getByRole("button", { name: "Remove config/.env" }));
    await waitFor(() => expect(api.seed.projects[0]!.config.workflow.linked_paths).toHaveLength(31));
  });

  it("every G2 entry has bilingual copy, keywords and row descriptions", async () => {
    const entries = [...settingsRegistry.panes.flatMap(p => p.entries), ...settingsRegistry.contributions.flatMap(c => c.entries)].filter(e => e.titleKey.startsWith("settings.g2.") || e.descKey?.startsWith("settings.g2."));
    expect(entries.length).toBeGreaterThanOrEqual(24);
    for (const entry of entries) {
      expect(en[entry.titleKey], entry.id).toBeTruthy(); expect(vi[entry.titleKey], entry.id).toBeTruthy();
      expect(entry.descKey, entry.id).toBeTruthy();
      expect(entry.keywords?.some(k => /[à-ỹ]/i.test(k)), entry.id).toBe(true);
      expect(entry.keywords?.some(k => /^[a-z ]+$/i.test(k)), entry.id).toBe(true);
    }
    const { container } = renderWithApi(<SettingsPage initialSection="projects" />);
    await screen.findByLabelText("Base branch");
    for (const row of container.querySelectorAll("#settings-project-panel [data-settings-row]")) expect(row.querySelector(".settings-description")).not.toBeNull();
    expect(useSettings.getState().settings).not.toBeNull();
  });

  it("C1 keeps the control column and previews fixed, with truncation", () => {
    // the column is the row primitive's (280, 240 under 1000 px, tabular numbers): the pane does not size it (Settings audit, finding 1)
    expect(css).not.toMatch(/\.g2-settings \.settings-control\s*\{/);
    // the preview fills that column whatever the branch name, and cuts with an ellipsis
    expect(css).toMatch(/\.g2-preview\s*\{[^}]*width: 100%/);
    expect(css).toContain("text-overflow: ellipsis");
    expect(css.startsWith("/* @scale-checked */")).toBe(true);
  });

  it("retains the persisted block and workflow after a rejected save", async () => {
    const { api, user, rerender } = renderWithApi(<SettingsPage initialSection="git" />);
    const toggle = await screen.findByRole("switch", { name: "Group worktrees by project" });
    api.failNext("settingsSet", "disk full");
    await user.click(toggle);
    expect(await screen.findByRole("alert")).toHaveTextContent("disk full");
    expect(toggle).toHaveAttribute("aria-checked", "true");
    rerender(<SettingsPage initialSection="projects" />);
    const before = structuredClone(api.seed.projects[0]!.config);
    const base = await screen.findByRole("combobox", { name: "Base branch" });
    await within(base).findByRole("option", { name: "develop" });
    api.failNext("projectUpdate", "workflow refused");
    await user.selectOptions(base, "develop");
    expect(await screen.findByRole("alert")).toHaveTextContent("workflow refused");
    expect(api.seed.projects[0]!.config).toEqual(before);
    expect(base).toHaveValue("");
  });

  it("keeps icon, script and trust changes when project saves overlap", async () => {
    const api = new FakeApi();
    const before = structuredClone(api.seed.projects[0]!.config);
    const real = api.projectUpdate.bind(api);
    let release = () => {};
    const gate = new Promise<void>(resolve => { release = resolve; });
    mock.spyOn(api, "projectUpdate").mockImplementation(async (id, patch) => { await gate; return real(id, patch); });
    const { user } = renderWithApi(<SettingsPage initialSection="projects" />, api);
    await user.click(await screen.findByRole("button", { name: "Code" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Archive script" }), { target: { value: "echo archive" } });
    fireEvent.blur(screen.getByRole("textbox", { name: "Archive script" }));
    await user.selectOptions(screen.getByRole("combobox", { name: "Workspace trust" }), "untrusted");
    await act(async () => release());
    await waitFor(() => expect(api.seed.projects[0]!.config).toEqual({ ...before, workflow: { ...before.workflow, icon: "code", archive_script: "echo archive", trust_workspace: false } }));
  });
});
