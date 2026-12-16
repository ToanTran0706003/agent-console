import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi as mock } from "vitest";
import { en, setLanguage, vi } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { useSettings } from "../../../../state/settings";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../../Settings";
import { settingsRegistry } from "../../../../features/settings/registry";
import css from "./projects.css?raw";
import type { AgentModel } from "../../../../bindings/AgentModel";

beforeEach(() => setLanguage("en"));
const writes = (api: FakeApi) => api.calls.filter(c => c.name === "settingsSet");

// S-SE-5: discoveries refresh the open pane without interrupting its model control.
it("refreshes models after events, ignores stale replies and unsubscribes on unmount", async () => {
  const api = new FakeApi();
  api.seed.sessions = [];
  const catalog = mock.spyOn(api, "agentModels").mockResolvedValue([]);
  const { unmount } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  const model = await screen.findByRole("combobox", { name: "Claude Code default model" });
  await waitFor(() => expect(model).toBeEnabled());
  const pending: ((models: AgentModel[]) => void)[] = [];
  catalog.mockImplementation(agent => agent === "claude" ? new Promise(resolve => pending.push(resolve)) : Promise.resolve([]));
  act(() => api.emit("models-changed", { session_id: "session", models: [] }));
  expect(catalog).toHaveBeenCalledTimes(4);
  expect(model).toBeEnabled();
  expect(model).toHaveAttribute("aria-busy", "false");
  expect(within(model).getByRole("option", { name: "Agent default" })).toBeInTheDocument();
  act(() => api.emit("models-changed", { session_id: "session", models: [] }));
  const discovered: AgentModel = { value: "discovered", display_name: "Discovered model", is_default: false, supported_efforts: [], default_effort: null };
  await act(async () => pending[1]!([discovered]));
  expect(within(model).getByRole("option", { name: "Discovered model" })).toBeInTheDocument();
  await act(async () => pending[0]!([]));
  expect(within(model).getByRole("option", { name: "Discovered model" })).toBeInTheDocument();
  unmount();
  catalog.mockClear();
  act(() => api.emit("models-changed", { session_id: "session", models: [] }));
  expect(catalog).not.toHaveBeenCalled();
});

// S-SE-5: a keyboard retry returns focus to the usable model control.
it("focuses the model select after keyboard Retry settles", async () => {
  const api = new FakeApi();
  api.seed.sessions = [];
  const real = api.agentModels.bind(api);
  mock.spyOn(api, "agentModels").mockRejectedValueOnce(new Error("catalog unavailable")).mockImplementation(real);
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  const retry = await screen.findByRole("button", { name: "Retry model list" });
  retry.focus();
  expect(retry).toHaveFocus();
  await user.keyboard("{Enter}");
  const model = screen.getByRole("combobox", { name: "Claude Code default model" });
  await waitFor(() => expect(model).toBeEnabled());
  await waitFor(() => expect(model).toHaveFocus()); // the focus is a passive effect of the commit that enables the select
});

// S-SE-4 S-SE-5: defaults use agent catalogs without a live session; cache lasts for this pane.
it("loads each agent catalog offline once and saves catalog model and effort defaults", async () => {
  const api = new FakeApi();
  api.seed.sessions = [];
  const catalog = mock.spyOn(api, "agentModels").mockImplementation(async agent => [{ value: `${agent}-model`, display_name: `${agent} catalog`, supported_efforts: ["high"], default_effort: "high", is_default: true }]);
  const live = mock.spyOn(api, "sessionModels");
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  const model = await screen.findByRole("combobox", { name: "Claude Code default model" });
  await within(model).findByRole("option", { name: "claude catalog" });
  expect(await within(screen.getByRole("combobox", { name: "Codex default model" })).findByRole("option", { name: "codex catalog" })).toBeInTheDocument();
  await waitFor(() => expect(model).toBeEnabled()); // enabled one commit after its options land; user-event ignores a disabled select
  await user.selectOptions(model, "claude-model");
  await user.selectOptions(await screen.findByRole("combobox", { name: "Reasoning effort for Claude Code" }), "high");
  await waitFor(() => expect(api.seed.settings.worktree.default_effort.claude).toBe("high"));
  expect(api.seed.settings.worktree.default_model.claude).toBe("claude-model");
  expect(catalog.mock.calls).toEqual([["claude"], ["codex"]]);
  expect(live).not.toHaveBeenCalled();
});

// S-SE-4 S-SE-5: loading preserves the same model control and saved selection (C1).
it("keeps a disabled model control while loading then marks saved models outside the list", async () => {
  const api = new FakeApi();
  api.seed.sessions = [];
  api.seed.settings.worktree.default_model.claude = "saved-model";
  let release = () => {};
  const gate = new Promise<[]>(resolve => { release = () => resolve([]); });
  mock.spyOn(api, "agentModels").mockReturnValue(gate);
  renderWithApi(<SettingsPage initialSection="agents" />, api);
  const model = await screen.findByRole("combobox", { name: "Claude Code default model" });
  expect(model).toBeDisabled();
  expect(model).toHaveValue("saved-model");
  expect(model).toHaveAttribute("aria-busy", "true");
  await act(async () => release());
  expect(model).toBeEnabled();
  expect(model).toHaveValue("saved-model");
  expect(within(model).getByRole("option", { selected: true })).toHaveTextContent("saved-model (not in the list)");
});

// S-SE-4 S-SE-5: catalog errors offer an independent retry with icon and text.
it("retries a failed agent catalog without reloading the other agent", async () => {
  const api = new FakeApi();
  api.seed.sessions = [];
  const real = api.agentModels.bind(api);
  const catalog = mock.spyOn(api, "agentModels").mockRejectedValueOnce(new Error("catalog unavailable")).mockImplementation(real);
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  const alert = await screen.findByRole("alert");
  expect(alert).toHaveTextContent("catalog unavailable");
  expect(alert.querySelector("svg")).not.toBeNull();
  await user.click(screen.getByRole("button", { name: "Retry model list" }));
  await waitFor(() => expect(screen.queryByText("catalog unavailable")).toBeNull());
  expect(await screen.findByRole("option", { name: "Sonnet" })).toBeInTheDocument();
  expect(catalog.mock.calls).toEqual([["claude"], ["codex"], ["claude"]]);
});

// S-SE-4 S-SE-5: an empty catalog always permits the agent default and clearing a saved model.
it("falls back to agent default with an empty catalog without writing settings on load", async () => {
  const api = new FakeApi();
  api.seed.sessions = [];
  api.seed.settings.worktree.default_model.claude = "old-model";
  mock.spyOn(api, "agentModels").mockResolvedValue([]);
  const { user } = renderWithApi(<SettingsPage initialSection="agents" />, api);
  const codex = await screen.findByRole("combobox", { name: "Codex default model" });
  await waitFor(() => expect(codex).toBeEnabled());
  expect(codex).toHaveValue("");
  expect(within(codex).getAllByRole("option")).toHaveLength(1);
  expect(writes(api)).toHaveLength(0);
  const claude = screen.getByRole("combobox", { name: "Claude Code default model" });
  await waitFor(() => expect(claude).toBeEnabled()); // disabled until its own catalog settles; user-event ignores a disabled select
  await user.selectOptions(claude, "");
  await waitFor(() => expect(api.seed.settings.worktree.default_model.claude).toBeNull());
});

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
    expect(await within(model).findByRole("option", { name: "Catalog model" })).toBeInTheDocument();
    await waitFor(() => expect(model).toBeEnabled()); // enabled one commit after its options land; user-event ignores a disabled select
    await user.selectOptions(model, "test-model");
    await user.selectOptions(await screen.findByRole("combobox", { name: "Reasoning effort for Claude Code" }), "high");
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
