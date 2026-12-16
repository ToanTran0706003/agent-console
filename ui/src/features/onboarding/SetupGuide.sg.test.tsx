import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { setLanguage, t } from "../../i18n";
import type { SwitchReview } from "../../bindings/SwitchReview";
import { FakeApi } from "../../ipc/fake";
import { previewFake } from "../../ipc/preview";
import { statusKey, useAccounts } from "../../state/accounts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { Sidebar } from "../sidebar/Sidebar";
import { buildSettingsIndex, searchSettings } from "../../next/settings/filter";
import { settingsPanes, settingsRegistry } from "../../next/settingsSections";
import { SettingsPage } from "../../next/Settings";
import guideCss from "../../next/settings/panes/setup-guide/setup-guide.css?raw";

test.each(["hover", "active"])("S-GL current setup step keeps its %s feedback", state => {
  expect(guideCss.split("\n")[0]).toBe("/* @scale-checked */");
  const selector = `.setup-guide-step[aria-current="step"]:${state}`;
  const rule = guideCss.split(selector)[1]?.match(/^\s*\{([^}]+)\}/)?.[1];
  expect(rule?.match(/background:\s*([^;]+);/)?.[1]).toBe(`var(--${state === "hover" ? "hover" : "active"}-fill)`);
});

beforeEach(() => { setLanguage("en"); localStorage.clear(); });

// S-SE-2
test("notify completion requires the master switch and both notification flags", async () => {
  const { api } = await guide();
  for (const [enabled, permission, turn, done] of [[false, true, true, false], [true, true, true, true], [true, false, true, false], [true, true, false, false]] as const) {
    act(() => useSettings.getState().set({ ...api.seed.settings, notifications: { ...api.seed.settings.notifications, enabled }, notify_permission: permission, notify_turn_done: turn }));
    expect(screen.getByRole("button", { name: "Turn on notifications" })).toHaveAttribute("data-complete", String(done));
  }
});

// S-SE-3, S-SE-3a, S-SE-3b
test("default agent tiles show detection, save selection and session mode", async () => {
  const api = new FakeApi();
  api.seed.appInfo.codex_version = null;
  const { user } = await guide(api);
  await user.click(screen.getByRole("button", { name: "Choose your default agent" }));
  const group = screen.getByRole("radiogroup", { name: "Choose your default agent" });
  const selection = (agent: string) => within(group).getByRole("radio", { name: new RegExp(agent) }).querySelector(".setup-guide-agent-selection");
  expect(selection("Claude")).toHaveTextContent("Selected");
  expect(selection("Claude")).toHaveAttribute("aria-hidden", "false");
  expect(selection("Codex")).toHaveTextContent("Selected");
  expect(selection("Codex")).toHaveAttribute("aria-hidden", "true");
  const claude = within(group).getByRole("radio", { name: /Claude/ });
  const codex = within(group).getByRole("radio", { name: /Codex/ });
  expect(within(claude).getByText(api.seed.appInfo.claude_version!)).toBeInTheDocument();
  expect(within(codex).getByText("Not found on PATH yet")).toBeInTheDocument();
  expect(claude).toHaveAccessibleName("Claude Code");
  expect(codex).toHaveAccessibleName("Codex");
  expect(claude).toHaveAccessibleDescription(expect.stringContaining(api.seed.appInfo.claude_version!));
  expect(codex).toHaveAccessibleDescription(expect.stringContaining("Not found on PATH yet"));
  await user.click(within(group).getByRole("radio", { name: /Codex/ }));
  await waitFor(() => expect(api.calls.some(c => c.name === "settingsSet" && (c.args[0] as { default_agent?: string }).default_agent === "codex")).toBe(true));
  expect(within(group).getByRole("radio", { name: /Codex/ })).toHaveAttribute("aria-checked", "true");
  expect(selection("Claude")).toHaveAttribute("aria-hidden", "true");
  expect(selection("Codex")).toHaveAttribute("aria-hidden", "false");
  const agentStep = screen.getByRole("button", { name: "Choose your default agent" });
  expect(agentStep).toHaveAttribute("data-complete", "false");
  act(() => useAccounts.setState({ appInfo: { ...api.seed.appInfo, codex_version: "codex 1.2.3" } }));
  expect(within(group).getByText("codex 1.2.3")).toBeInTheDocument();
  expect(agentStep).toHaveAttribute("data-complete", "true");
  const mode = screen.getByRole("radiogroup", { name: t("settings.a.openAs") });
  expect(screen.getByText(t("settings.a.openAs"))).toHaveAttribute("aria-hidden", "true");
  await user.click(within(mode).getByRole("radio", { name: t("create.modeTerminal") }));
  await waitFor(() => expect(api.calls.some(c => c.name === "settingsSet" && (c.args[0] as { default_mode?: string }).default_mode === "terminal")).toBe(true));
  expect(within(mode).getByRole("radio", { name: t("create.modeTerminal") })).toHaveAttribute("aria-checked", "true");
  act(() => useAccounts.setState({ appInfo: { ...api.seed.appInfo, codex_version: null } }));
  const install = within(group).getByRole("button", { name: "How to install" });
  expect(install.closest('[role="radio"]')).toBeNull();
  expect(install.closest(".setup-guide-agent-option")).toContainElement(within(group).getByRole("radio", { name: /Codex/ }));
  expect(install.closest(".setup-guide-agent-option")).toContainElement(within(codex).getByText("Not found on PATH yet"));
  install.focus();
  expect(install).toHaveFocus();
  await user.keyboard("{Enter}");
  expect(api.calls.some(c => c.name === "openDocsUrl" && c.args[0] === "https://github.com/openai/codex")).toBe(true);
  api.failNext("openDocsUrl", "cannot open docs");
  await user.click(install);
  expect(await screen.findByRole("alert")).toHaveTextContent("cannot open docs");
  act(() => useAccounts.setState({ appInfo: { ...api.seed.appInfo, codex_version: "codex 1.2.3" } }));
  expect(within(group).queryByRole("button", { name: "How to install" })).toBeNull();
});

// S-SE-3a, S-SE-3b
test("agent tile layout overrides shared button sizing and preserves padded rows and high contrast borders", () => {
  const rule = (selector: string) => guideCss.slice(guideCss.indexOf(`${selector} {`)).split("}")[0] ?? "";
  const tile = rule(".setup-guide-agents .setup-guide-agent-tile");
  expect(tile).toMatch(/height: auto;/);
  expect([...tile.matchAll(/(?:^|;)\s*height:\s*([^;]+);/g)].map(m => m[1]?.trim())).toEqual(["auto"]);
  expect(tile).toMatch(/padding: var\(--space-[34]\);/);
  expect(tile).toContain("justify-content: flex-start");
  expect(tile).toContain("align-items: flex-start");
  expect(tile).toContain("text-align: left");
  expect(tile).toContain("white-space: normal");
  expect(rule(".setup-guide-agents")).toContain("align-items: stretch");
  expect(rule(".setup-guide-agent-option")).toContain("grid-template-rows: subgrid");
  expect(rule(".setup-guide-agents .setup-guide-agent-option .setup-guide-agent-tile[aria-checked=\"true\"]")).toContain("border-color: var(--selection-mark)");
  expect(rule(".setup-guide-agents .setup-guide-agent-tile:focus-visible")).toContain("outline: 2px solid var(--ring)");
  expect(guideCss).toMatch(/@media \(forced-colors: active\)[\s\S]*border-color: CanvasText;[\s\S]*border-color: Highlight;/);
});

// S-SE-3a, S-SE-3b
test("automatically opened agent panel stays focused after selection and allows saving Terminal", async () => {
  const api = new FakeApi();
  api.seed.settings.default_agent = "blank";
  const { user } = await guide(api);
  expect(step(0)).toHaveAttribute("data-complete", "true");
  expect(step(1)).toHaveAttribute("data-complete", "true");
  expect(step(2)).toHaveAttribute("aria-current", "step");
  const codex = screen.getByRole("radio", { name: /Codex/ });
  await user.click(codex);
  await waitFor(() => expect(step(2)).toHaveAttribute("data-complete", "true"));
  expect(screen.getByRole("radiogroup", { name: "Choose your default agent" })).toBeInTheDocument();
  expect(codex).toHaveFocus();
  const terminal = within(screen.getByRole("radiogroup", { name: t("settings.a.openAs") })).getByRole("radio", { name: t("create.modeTerminal") });
  await user.click(terminal);
  await waitFor(() => expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ default_mode: "terminal" }] }));
  expect(terminal).toHaveAttribute("aria-checked", "true");
  await user.click(step(3));
  expect(step(3)).toHaveAttribute("aria-current", "step");
});

// S-SE-3a, S-SE-3b
test("agent tiles support arrow focus and Enter or Space selection, including save errors", async () => {
  const { api, user } = await guide();
  await user.click(screen.getByRole("button", { name: "Choose your default agent" }));
  const group = screen.getByRole("radiogroup", { name: "Choose your default agent" });
  const claude = within(group).getByRole("radio", { name: /Claude/ });
  const codex = within(group).getByRole("radio", { name: /Codex/ });
  claude.focus();
  await user.keyboard("{ArrowRight}");
  expect(codex).toHaveFocus();
  expect(api.calls.some(c => c.name === "settingsSet")).toBe(false);
  await user.keyboard("{Enter}");
  await waitFor(() => expect(codex).toHaveAttribute("aria-checked", "true"));
  await user.keyboard("{ArrowDown}");
  expect(claude).toHaveFocus();
  api.failNext("settingsSet", "save failed");
  await user.keyboard(" ");
  expect(await screen.findByRole("alert")).toHaveTextContent("save failed");
  expect(codex).toHaveAttribute("aria-checked", "true");
  await user.keyboard(" ");
  await waitFor(() => expect(claude).toHaveAttribute("aria-checked", "true"));
});

// S-SE-3
test("agent completion follows the saved agent and live detection only", async () => {
  const { api, user } = await guide();
  const agentStep = screen.getByRole("button", { name: "Choose your default agent" });
  for (const [agent, claude, codex, done] of [["blank", "c", "x", false], ["claude", null, "x", false], ["claude", "c", null, true], ["codex", "c", null, false], ["codex", null, "x", true]] as const) {
    act(() => {
      useSettings.getState().set({ ...api.seed.settings, default_agent: agent });
      useAccounts.setState({ appInfo: { ...api.seed.appInfo, claude_version: claude, codex_version: codex } });
    });
    expect(agentStep).toHaveAttribute("data-complete", String(done));
  }
  act(() => setLanguage("vi"));
  await user.click(screen.getByRole("button", { name: t("sg.agent.title") }));
  expect(screen.getByText("Chưa tìm thấy trên PATH")).toBeInTheDocument();
});

const stepNames = ["Install the tools", "Sign in to an agent", "Choose your default agent", "Add your first project", "Turn on notifications", "Prepare new worktrees automatically", "Run two sessions at once"];
const step = (index: number) => screen.getByRole("button", { name: stepNames[index]! });

async function guide(api = new FakeApi()) {
  const result = renderWithApi(<SettingsPage initialSection="setup-guide" />, api);
  await screen.findByRole("heading", { name: "Get started", level: 2 });
  await waitFor(() => {
    const { health, appInfo, status } = useAccounts.getState();
    expect(health).not.toBeNull(); expect(appInfo).not.toBeNull();
    for (const provider of ["claude", "codex"] as const) if (health?.[provider] !== null) {
      expect(status[statusKey(provider, null)]).toBeDefined();
      expect(status[statusKey(provider, null)]).not.toBe("checking");
    }
  });
  return result;
}

// S-SE-1, S-SE-2
test("setup guide is pinned first, remains searchable in both languages, and uses app interpolation", async () => {
  const { user } = await guide();
  const nav = screen.getByRole("navigation", { name: "Settings" });
  expect(within(nav).getAllByRole("button")[0]).toHaveAccessibleName("Get started");
  expect(within(nav).getAllByRole("button")[0]?.closest('[role="group"]')).toBeNull();
  expect(screen.getByText("The steps that make Termplex useful from day one.")).toBeInTheDocument();
  for (const language of ["vi", "en"] as const) {
    act(() => setLanguage(language));
    const index = buildSettingsIndex(settingsPanes(settingsRegistry, []), settingsRegistry, t);
    for (const query of ["bắt đầu", "hướng dẫn", "get started", "setup guide", "onboarding"])
      expect(searchSettings(query, index).some(result => result.pane === "setup-guide")).toBe(true);
  }
  act(() => setLanguage("vi"));
  await user.click(screen.getByRole("button", { name: "Thêm dự án đầu tiên" }));
  expect(screen.getByRole("heading", { name: "Thêm dự án đầu tiên", level: 3 })).toBeInTheDocument();
});

// S-OB-3, S-SE-1
test("seven steps derive completion live, ignore hidden projects and non-default logins, and never persist progress", async () => {
  const { api } = await guide();
  act(() => {
    useAccounts.setState({ appInfo: { ...api.seed.appInfo, git_version: null, claude_version: null }, status: {} });
    useProjects.getState().setAll(api.seed.projects.map(p => ({ ...p, hidden: true })));
    useSettings.getState().set({ ...api.seed.settings, notify_permission: true, notify_turn_done: false });
    useSessions.setState({ byId: { a: mkSession({ id: "a", worktree: mkWorktree() }), b: mkSession({ id: "b" }) } });
  });
  expect(stepNames.map((_, i) => step(i).dataset.complete)).toEqual(Array(7).fill("false"));
  act(() => {
    useAccounts.setState({ appInfo: { ...api.seed.appInfo, claude_version: null },
      list: [{ id: "other", provider: "claude", label: "other", config_dir: "/other", is_default: false }],
      status: { [statusKey("claude", "/other")]: { state: "logged_in", method: "account", email: "other@example.com", plan: null } } });
    useProjects.getState().setAll(api.seed.projects.map((p, i) => ({ ...p, hidden: i !== 0,
      config: { ...p.config, workflow: { ...p.config.workflow, setup_script: " \n " } } })));
  });
  expect(step(0)).toHaveAttribute("data-complete", "true");
  expect(step(1)).toHaveAttribute("data-complete", "false");
  expect(step(3)).toHaveAttribute("data-complete", "true");
  expect(step(5)).toHaveAttribute("data-complete", "false");
  act(() => {
    useAccounts.setState({ appInfo: api.seed.appInfo, status: { "codex|": { state: "logged_in", method: "account", email: "ada@example.com", plan: null } } });
    useProjects.getState().setAll(api.seed.projects.map(p => ({ ...p, config: { ...p.config, workflow: { ...p.config.workflow, setup_script: "npm ci" } } })));
    useSettings.getState().set({ ...api.seed.settings, notify_permission: true, notify_turn_done: true });
    useSessions.getState().upsert(mkSession({ id: "b", worktree: mkWorktree({ id: "wt2" }) }));
  });
  expect(stepNames.map((_, i) => step(i).dataset.complete)).toEqual(Array(7).fill("true"));
  expect(screen.getByText("You're all set.")).toBeInTheDocument();
  expect(api.calls.some(c => c.name === "settingsSet")).toBe(false);
  expect(localStorage.length).toBe(0);
});

// S-OB-3
test("tools share onboarding rows, recheck versions, and open install help", async () => {
  const api = new FakeApi();
  api.seed.appInfo.claude_version = null;
  api.seed.appInfo.codex_version = null;
  api.health.claude = null; api.health.codex = null;
  const { user } = await guide(api);
  expect(step(0)).toHaveAttribute("aria-current", "step");
  await user.click(step(0));
  const tools = screen.getByRole("list", { name: "Tools" });
  expect(within(tools).getAllByRole("listitem")).toHaveLength(3);
  await user.click(within(within(tools).getByRole("listitem", { name: "Claude Code" })).getByRole("button", { name: "How to install" }));
  expect(api.calls.some(c => c.name === "openDocsUrl")).toBe(true);
  api.health.claude = "new Claude"; api.seed.appInfo.claude_version = "new Claude";
  await user.click(screen.getByRole("button", { name: "Check again" }));
  expect(await within(tools).findByText("new Claude")).toBeInTheDocument();
  expect(step(0)).toHaveAttribute("data-complete", "true");
});

// S-OB-3
test("sign-in panel shows the new Claude default only after switch review", async () => {
  const api = new FakeApi(); api.seed.auth = {};
  const reviews: SwitchReview[] = [];
  api.on("account-switch-review", review => reviews.push(review));
  const { user } = await guide(api);
  expect(step(1)).toHaveAttribute("aria-current", "step");
  await user.click(step(1));
  const claude = screen.getByRole("region", { name: "Claude" });
  expect(within(claude).getByText("Not signed in")).toBeInTheDocument();
  await user.click(within(claude).getByRole("button", { name: "Sign in" }));
  await act(async () => api.finishLogin({ as: { state: "logged_in", method: "account", email: "new@example.com", plan: null } }));
  expect(reviews).toHaveLength(1);
  expect(reviews[0]).toMatchObject({ provider: "claude", previous_id: null, target_id: api.seed.accounts[0]!.id });
  expect(api.seed.accounts[0]!.is_default).toBe(false);
  expect(within(claude).getByText("Not signed in")).toBeInTheDocument();
  expect(step(1)).toHaveAttribute("data-complete", "false");
  await act(async () => {
    await api.accountSwitchConfirm(reviews[0]!.review.id, true);
    useAccounts.getState().set(await api.accountsList());
  });
  expect(api.seed.accounts[0]!.is_default).toBe(true);
  expect(await within(claude).findByText("new@example.com")).toBeInTheDocument();
  expect(step(1)).toHaveAttribute("data-complete", "true");
});

// S-SE-2, S-CW-1
test("panels route to existing add-project, notification, setup-script and create actions", async () => {
  const { api, user } = await guide();
  await user.click(step(3));
  await user.click(screen.getByRole("button", { name: "Add project" }));
  expect(useUi.getState().dialog).toEqual({ kind: "addProject" });
  act(() => useUi.getState().closeDialog());
  await user.click(step(6));
  await user.click(screen.getByRole("button", { name: "New session" }));
  expect(useUi.getState().createDialog.open).toBe(true);
  act(() => useUi.getState().closeCreate());
  await user.click(step(5));
  await user.click(screen.getByRole("button", { name: "Open project settings" }));
  await waitFor(() => expect(useUi.getState().settingsSection).toBe(`repo-${api.seed.projects[0]!.id}`));
  await waitFor(() => expect(document.querySelector('[data-settings-section="projects.setup"]')).toHaveClass("settings-target-highlight"));
  act(() => useUi.getState().openSettings("setup-guide"));
  await screen.findByRole("heading", { name: "Get started", level: 2 });
  await user.click(step(4));
  await user.click(screen.getByRole("button", { name: "Open Notifications" }));
  expect(await screen.findByRole("switch", { name: "Needs permission" })).toBeInTheDocument();
});

// S-SE-1, S-GL-6
test("empty state has a project prerequisite and rail supports Up/Down then Enter", async () => {
  const api = new FakeApi(); api.seed.projects = []; api.seed.sessions = [];
  const { user } = await guide(api);
  expect(step(3)).toHaveAttribute("aria-current", "step");
  step(3).focus();
  await user.keyboard("{ArrowDown}{Enter}");
  expect(step(4)).toHaveFocus();
  expect(step(4)).toHaveAttribute("aria-current", "step");
  await user.keyboard("{ArrowUp}{Enter}");
  expect(step(3)).toHaveFocus();
  await user.click(step(5));
  expect(screen.getByText("Add a project first")).toBeInTheDocument();
});

// S-SH-2, S-SE-1
test("sidebar entry opens settings, dismisses per machine, and pane remains reachable", async () => {
  const { api, user, unmount } = renderWithApi(<Sidebar />);
  expect(screen.getByRole("button", { name: "Get started · 0/7" })).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Get started · 0/7" }));
  expect(useUi.getState().settingsSection).toBe("setup-guide");
  await user.click(screen.getByRole("button", { name: "Hide" }));
  expect(localStorage.getItem("ac.setupGuide.dismissed")).toBe("true");
  expect(screen.queryByRole("button", { name: /Get started ·/ })).toBeNull();
  unmount();
  renderWithApi(<SettingsPage initialSection="setup-guide" />, api);
  expect(await screen.findByRole("heading", { name: "Get started", level: 2 })).toBeInTheDocument();
});

// S-SH-2
test("collapsed entry is ring-only, updates live, and disappears when complete", async () => {
  const { api } = renderWithApi(<Sidebar />);
  act(() => useUi.setState({ sidebarCollapsed: true }));
  const entry = screen.getByRole("button", { name: "Get started · 0/7" });
  expect(entry).toHaveClass("btn-icon");
  expect(entry.querySelector("svg")).toHaveAttribute("width", "16");
  expect(entry.textContent).toBe("");
  act(() => {
    useAccounts.setState({ appInfo: api.seed.appInfo, status: api.seed.auth });
    useSettings.getState().set(api.seed.settings);
    useProjects.getState().setAll(api.seed.projects.map(p => ({ ...p, config: { ...p.config, workflow: { ...p.config.workflow, setup_script: "echo ready" } } })));
    useSessions.setState({ byId: Object.fromEntries(api.seed.sessions.map(s => [s.id, s])) });
  });
  expect(screen.queryByRole("button", { name: /Get started ·/ })).toBeNull();
  expect(localStorage.getItem("ac.setupGuide.dismissed")).toBeNull();
});

// S-SH-2
test("storage unavailable does not break dismissal or opening the app", async () => {
  const getter = Object.getOwnPropertyDescriptor(window, "localStorage")!;
  Object.defineProperty(window, "localStorage", { configurable: true, get() { throw new Error("denied"); } });
  try {
    const { user } = renderWithApi(<Sidebar />);
    await user.click(screen.getByRole("button", { name: "Hide" }));
    expect(screen.queryByRole("button", { name: /Get started ·/ })).toBeNull();
  } finally { Object.defineProperty(window, "localStorage", getter); }
});

// S-OB-3
test("fresh browser preview represents a partially configured machine", () => {
  const api = previewFake("fresh");
  expect(api.seed.projects).toEqual([]);
  expect(api.seed.sessions).toEqual([]);
  expect(api.seed.appInfo.git_version).toBeTruthy();
  expect(api.seed.appInfo.claude_version).toBeNull();
  expect(Object.values(api.seed.auth).some(s => s.state === "logged_in")).toBe(false);
});

// S-SH-2, S-OB-3
test("sidebar resolves existing default logins without requiring the guide to be opened", async () => {
  const { api } = renderWithApi(<Sidebar />);
  act(() => {
    useAccounts.setState({ appInfo: api.seed.appInfo });
    useSettings.getState().set(api.seed.settings);
    useProjects.getState().setAll(api.seed.projects);
    useSessions.setState({ byId: Object.fromEntries(api.seed.sessions.map(s => [s.id, s])) });
  });
  expect(await screen.findByRole("button", { name: "Get started · 6/7" })).toBeInTheDocument();
});

// S-SE-1, S-GL-6
test("guide layout uses pane width, fixed rail and count boxes, tokens and shared focus primitives", async () => {
  expect(guideCss.startsWith("/* @scale-checked */")).toBe(true);
  expect(guideCss).toMatch(/@container \(min-width: 56\.25rem\)/);
  expect(guideCss).toContain("grid-template-columns: 256px minmax(0, 1fr)");
  expect(guideCss).toMatch(/\.setup-guide-count\s*\{[^}]*width: 32px/);
  expect(guideCss).toContain("font-variant-numeric: tabular-nums");
  expect(guideCss).toMatch(/\.setup-guide-agent-selection\s*\{[^}]*min-block-size: 16px/);
  expect(guideCss).toContain('.setup-guide-agent-selection[aria-hidden="true"] { visibility: hidden; }');
  expect(guideCss).not.toMatch(/var\(--(?:canvas|surface|bg2|blue|acc|bub|badge|line|text|sub|faint)\)|#[\da-f]{3,8}\b|\.btn[\s.:{]|\.menu[\s.:{]/i);
  const { container } = await guide();
  for (let i = 0; i < stepNames.length; i++) expect(step(i)).toHaveClass("btn", "btn-ghost");
  expect(within(screen.getByRole("region", { name: "Setup" })).getAllByRole("button")).toHaveLength(6);
  expect(within(screen.getByRole("region", { name: "Milestones" })).getAllByRole("button")).toHaveLength(1);
  expect(container.querySelector('[title]')).toBeNull();
});
