import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { setLanguage, t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { CreateWorktreeDialog } from "./CreateWorktreeDialog";

async function open(api = new FakeApi()) {
  api.seed.settings.worktree_root = "C:\\worktrees";
  api.seed.settings.worktree.nest_by_project = false;
  api.seed.appInfo.claude_version = "2.1.7 (Claude Code)";
  api.seed.appInfo.codex_version = "codex-cli 0.71.0";
  const view = renderWithApi(<CreateWorktreeDialog />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    setLanguage("en");
    useUi.getState().openCreate({ projectId: "a" });
  });
  await screen.findByRole("combobox", { name: "Agent" });
  return { ...view, api };
}

// S-VI-5
test("create_shows_where_the_session_lives", async () => {
  const { user, api } = await open();
  const preview = () => document.querySelector(".cw-preview .prompt-line")!;
  expect(preview()).not.toBeNull();
  expect(preview().querySelector(".prompt-location")).toHaveAccessibleName("This computer · worktrees\\…");
  expect(preview().querySelector(".prompt-branch")).toBeNull();
  const branchPlan = vi.spyOn(api, "sessionBranchPlan").mockResolvedValue({ branch: "server/chosen", exists: false, checked_out_at: null, free_name: "server/chosen", local_branch: null });
  await user.click(screen.getByRole("tab", { name: "Name" }));
  await user.type(screen.getByLabelText(new RegExp(t("create.from"))), "new name");
  await waitFor(() => expect(preview()).toHaveTextContent("server/chosen"));
  expect(branchPlan).toHaveBeenCalled();
  branchPlan.mockResolvedValue({ branch: "fix/from-core", exists: false, checked_out_at: null, free_name: "fix/from-core", local_branch: null });
  await user.click(screen.getByRole("tab", { name: "Branch" }));
  await user.clear(screen.getByLabelText(new RegExp(t("create.from"))));
  expect(preview().querySelector(".prompt-branch")).toBeNull();
  await user.type(screen.getByLabelText(new RegExp(t("create.from"))), "fix/typed");
  await waitFor(() => expect(preview()).toHaveTextContent("fix/from-core"));
  await user.selectOptions(screen.getByRole("combobox", { name: "Run on" }), "wsl:Ubuntu");
  expect(preview().querySelector(".prompt-location")).toHaveAccessibleName("Ubuntu · work/…");
  expect(preview()).not.toHaveTextContent("worktrees");
  // Merely opening or changing the preview never starts a remote host or agent.
  expect(api.calls.filter(c => ["hostPreflight", "sessionCreate"].includes(c.name))).toHaveLength(0);
});

// S-VI-5: root priority and grouping match the existing worktree settings, never a predicted unique leaf.
test("preview follows project root overrides, relative roots, nesting and settings defaults", async () => {
  const { api } = await open();
  const dir = () => document.querySelector(".cw-preview .prompt-dir")!.getAttribute("title");
  const project = useProjects.getState().projects[0]!;
  const repoPath = project.repos[0]?.path;
  if (!repoPath) throw new Error("Expected a seeded local repository");
  const separator = repoPath.includes("\\") ? "\\" : "/";
  act(() => useProjects.setState({ projects: useProjects.getState().projects.map(p => p.id === project.id
    ? { ...p, config: { ...p.config, workflow: { ...p.config.workflow, worktree_root: "custom" } } } : p) }));
  expect(dir()).toBe(`${repoPath}${separator}custom${separator}…`);
  act(() => useSettings.getState().set({ ...api.seed.settings, worktree: { ...api.seed.settings.worktree, nest_by_project: true } }));
  const leaf = repoPath.split(/[\\/]/).at(-1);
  expect(dir()).toBe(`${repoPath}${separator}custom${separator}${leaf}${separator}…`);
  act(() => {
    useProjects.setState({ projects: api.seed.projects });
    useSettings.getState().set({ ...api.seed.settings, worktree_root: null });
  });
  const parent = repoPath.replace(/[\\/][^\\/]+$/, "");
  expect(dir()).toBe(`${parent}${separator}.worktrees${separator}…`);
});

// S-VI-5
test("folder preview uses its exact folder without an unknown leaf", async () => {
  const api = new FakeApi();
  api.seed.projects[0]!.kind = "folder";
  api.seed.projects[0]!.root_path = "C:\\notes";
  api.seed.projects[0]!.repos = [];
  const { user } = await open(api);
  const preview = document.querySelector(".cw-preview .prompt-line")!;
  expect(preview).not.toBeNull();
  expect(preview.querySelector(".prompt-location")).toHaveAccessibleName("This computer · C:\\notes");
  expect(preview).not.toHaveTextContent("…");
  expect(preview.querySelector(".prompt-dir")).toHaveAttribute("title", "C:\\notes");
  await user.selectOptions(screen.getByRole("combobox", { name: "Run on" }), "wsl:Ubuntu");
  expect(document.querySelector(".cw-preview")).toBeNull();
  expect(screen.getByRole("button", { name: /Create/ })).toBeDisabled();
});

// S-VI-5: a removed host cannot be presented as this computer with a local worktree path.
test("preview does not invent a location for a removed host", async () => {
  await open();
  act(() => useUi.setState({ hostFilter: "removed-host" }));
  expect(screen.getByRole("combobox", { name: "Run on" })).toHaveValue("removed-host");
  expect(document.querySelector(".cw-preview")).toBeNull();
});

// S-VI-8
test("create_mode_is_chat_or_terminal", async () => {
  const { user } = await open();
  expect(screen.getByText("Session type")).toBeVisible();
  const modes = screen.getByRole("radiogroup", { name: "Session type" });
  expect(modes).toHaveClass("settings-segmented");
  expect(within(modes).getByRole("radio", { name: "Chat" })).toHaveAttribute("aria-checked", "true");
  await user.click(within(modes).getByRole("radio", { name: "Terminal" }));
  expect(within(modes).getByRole("radio", { name: "Terminal" })).toHaveAttribute("aria-checked", "true");
  await user.keyboard("{ArrowLeft}");
  expect(within(modes).getByRole("radio", { name: "Chat" })).toHaveFocus();
  expect(within(modes).getByRole("radio", { name: "Chat" })).toHaveAttribute("aria-checked", "true");
  expect(screen.getByText("Ctrl+Enter")).toBeVisible();
});

// S-VI-8
test("agent options show known local CLI versions but never borrow them for a remote host", async () => {
  const { user } = await open();
  const agent = screen.getByRole("combobox", { name: "Agent" });
  await waitFor(() => expect(within(agent).getByRole("option", { name: /Claude/ })).toHaveTextContent(/^Claude Code · 2\.1\.7 · default$/));
  expect(within(agent).getByRole("option", { name: /Codex/ })).toHaveTextContent(/^Codex · 0\.71\.0$/);
  await user.selectOptions(screen.getByRole("combobox", { name: "Run on" }), "wsl:Ubuntu");
  expect(agent).not.toHaveTextContent("2.1.7");
  expect(agent).not.toHaveTextContent("0.71.0");
});
