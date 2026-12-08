import { act, screen, waitFor, within } from "@testing-library/react";
import { StrictMode } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { DevServer } from "../../bindings/DevServer";
import type { QuickCommand } from "../../bindings/QuickCommand";
import type { Session } from "../../bindings/Session";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useDevServers } from "../../state/devservers";
import { useHosts } from "../../state/hosts";
import { useMonitor } from "../../state/monitor";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { TitleBar } from "../../app/TitleBar";
import { SleepConfirm } from "../sidebar/SleepConfirm";
import { AppMenu } from "./AppMenu";
import { CommandsMenu } from "./CommandsMenu";

beforeEach(() => setLanguage("vi"));
afterEach(() => vi.restoreAllMocks());

const command = (id: string, rest: Partial<QuickCommand> = {}): QuickCommand => ({
  id, label: id, action: "terminal_command", agent: "claude", command: "git status", prompt: "", append_enter: true, scope: { type: "global" }, ...rest,
});
const ssh = { id: "ssh:box", kind: "ssh" as const, name: "Build", target: "box", distro: null, work_root: "/srv/worktrees", enabled: true };
const port = (session: string, number: number, hostId = "local"): DevServer => ({ hostId, sessionId: session, port: number, address: "127.0.0.1", pid: 1, program: null });

/** The menu on the fake api, with `items` saved and `sessionId` open in the chat view; `setup` changes the api first. */
async function menu(items: QuickCommand[], sessionId: string | null = "s-a1", ui = <CommandsMenu />, setup?: (api: FakeApi) => void) {
  const api = new FakeApi();
  api.seed.settings.quick_commands = { items };
  setup?.(api);
  const result = renderWithApi(ui, api);
  await act(() => Promise.all([useSessions.getState().load(api), useProjects.getState().load(api), useHosts.getState().load(api)]));
  const settings = await api.settingsGet();
  act(() => {
    useSettings.getState().set(settings);
    useUi.setState({ view: "chat", viewer: null });
    if (sessionId) useUi.getState().openSession(sessionId);
  });
  return result;
}
/** A session of the test's own, open in the chat view. */
const own = (session: Session, more: (api: FakeApi) => void = () => {}) =>
  menu([], session.id, <CommandsMenu />, api => { api.seed.sessions.push(session); more(api); });

const trigger = () => screen.getByRole("button", { name: "Thêm lệnh và thao tác" });
const box = () => screen.getByRole("menu", { name: "Thêm lệnh và thao tác" });
const names = () => within(box()).getAllByRole("menuitem").map(item => item.querySelector(".menu-label")!.textContent);
const item = (name: string) => within(box()).getByRole("menuitem", { name });

// S-SH-1 (M22-T01m): the "…" follows "+"; the Command button is gone
test("commands_button_follows_plus_and_replaces_the_command_button", async () => {
  await menu([], null, <TitleBar />);
  const banner = screen.getByRole("banner");
  const plus = within(banner).getByRole("button", { name: "Phiên mới" });
  const more = within(banner).getByRole("button", { name: "Thêm lệnh và thao tác" });
  expect(plus.closest(".tooltip-trigger")!.nextElementSibling).toBe(more.closest(".tooltip-trigger"));
  expect(more).toHaveAttribute("aria-haspopup", "menu");
  expect(more).toHaveAttribute("aria-expanded", "false");
  expect(more.querySelector("svg")).not.toBeNull();
  expect(more.textContent).toBe("");
  expect(within(banner).queryByRole("button", { name: /^Lệnh/ })).toBeNull();
  expect(banner.querySelector(".tb-command")).toBeNull();
});

// S-SE-11, S-SH-1 (M22-T01m, T01n): the open session's scope, Add, the session's actions, then the palette with its key
test("menu_lists_scoped_quick_commands_then_add_then_the_palette", async () => {
  const { user } = await menu([
    command("Trạng thái"),
    command("Build A", { scope: { type: "project", project_id: "a" } }),
    command("Build B", { scope: { type: "project", project_id: "b" } }),
    command("Xem lại", { action: "agent_prompt", command: "", prompt: "Review", scope: { type: "project", project_id: "a" } }),
  ]);
  await user.click(trigger());
  expect(trigger()).toHaveAttribute("aria-expanded", "true");
  expect(names()).toEqual(["Trạng thái", "Build A", "Xem lại", "Thêm lệnh…", "Mở trong VS Code", "Cho ngủ", "Nén ngữ cảnh", "Bảng lệnh"]);
  expect(item("Bảng lệnh")).toHaveTextContent("Ctrl+K");
  expect(within(box()).getAllByRole("separator")).toHaveLength(2);
  await user.keyboard("{Escape}");
  act(() => useUi.getState().openSession("s-wait"));
  await user.click(trigger());
  expect(names()).toEqual(["Trạng thái", "Build B", "Thêm lệnh…", "Mở trong VS Code", "Cho ngủ", "Nén ngữ cảnh", "Bảng lệnh"]);
});

// S-SE-11 (M22-T01m): the same runner as the palette
test("a_quick_command_from_the_menu_runs_as_the_palette_runs_it", async () => {
  const { api, user } = await menu([command("Trạng thái"), command("Chèn", { append_enter: false }),
    command("Hỏi Codex", { action: "agent_prompt", agent: "codex", command: "", prompt: "Explain this repo" })], "s-sleep");
  await user.click(trigger());
  await user.click(screen.getByRole("menuitem", { name: "Trạng thái" }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "ptyWrite", args: ["s-sleep", "git status\r"] }));
  await user.click(trigger());
  await user.click(screen.getByRole("menuitem", { name: "Chèn" }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "ptyWrite", args: ["s-sleep", "git status"] }));
  await user.click(trigger());
  await user.click(screen.getByRole("menuitem", { name: "Hỏi Codex" }));
  await waitFor(() => expect(api.calls.some(call => call.name === "sessionSend")).toBe(true));
  const create = api.calls.find(call => call.name === "sessionCreate")!;
  expect(create.args[0]).toMatchObject({ project_id: "c", agent: "codex", mode: "chat" });
  expect(api.calls.find(call => call.name === "sessionSend")!.args).toEqual([useUi.getState().currentSessionId, "Explain this repo", [], false]);
  // a chat session has no terminal to write to: the palette's message, nothing written
  act(() => useUi.getState().openSession("s-a1"));
  await user.click(trigger());
  await user.click(screen.getByRole("menuitem", { name: "Trạng thái" }));
  expect(useFlash.getState().text).toBe("Mở một phiên terminal trước khi chạy lệnh nhanh.");
  expect(api.calls.filter(call => call.name === "ptyWrite")).toHaveLength(2);
});

// S-SE-11 (M22-T01m): Add opens the Settings form in place, scoped to the open session's project
test("add_command_opens_the_quick_command_form_in_place_and_saves_it", async () => {
  const keep = command("Giữ");
  const { api, user } = await menu([keep], "s-a1", <StrictMode><CommandsMenu /></StrictMode>);
  await user.click(trigger());
  await user.click(screen.getByRole("menuitem", { name: "Thêm lệnh…" }));
  const dialog = screen.getByRole("dialog", { name: "Thêm lệnh nhanh" });
  expect(within(dialog).getByLabelText("Tên")).toHaveFocus();
  expect(within(dialog).queryByText("Vui lòng nhập nội dung.")).toBeNull();
  await user.type(within(dialog).getByLabelText("Tên"), "Kiểm thử");
  await user.type(within(dialog).getByLabelText("Lệnh"), "npm test");
  await user.click(within(dialog).getByRole("button", { name: "Lưu" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  const saved = api.seed.settings.quick_commands.items[1]!;
  expect(saved).toMatchObject({ label: "Kiểm thử", command: "npm test", action: "terminal_command", append_enter: true, scope: { type: "project", project_id: "a" } });
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ quick_commands: { items: [keep, saved] } }] });
  expect(useUi.getState().view).toBe("chat");
  await user.click(trigger());
  expect(names()).toContain("Kiểm thử");
});

// S-SE-11 (M22-T01m): with no open session a new command is global; Cancel saves nothing
test("add_command_without_a_session_is_global_and_cancel_saves_nothing", async () => {
  const { api, user } = await menu([], null);
  await user.click(trigger());
  expect(names()).toEqual(["Thêm lệnh…", "Bảng lệnh"]);
  await user.click(screen.getByRole("menuitem", { name: "Thêm lệnh…" }));
  const dialog = screen.getByRole("dialog", { name: "Thêm lệnh nhanh" });
  expect(within(dialog).getByLabelText("Phạm vi")).toHaveValue("");
  await user.click(within(dialog).getByRole("button", { name: "Huỷ" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(api.calls.some(call => call.name === "settingsSet")).toBe(false);
});

// S-SH-1 (M22-T01m): the palette stays one click away, with its key
test("palette_item_opens_the_palette", async () => {
  const { user } = await menu([]);
  await user.click(trigger());
  await user.click(screen.getByRole("menuitem", { name: "Bảng lệnh" }));
  await waitFor(() => expect(useUi.getState().paletteOpen).toBe(true));
  expect(screen.queryByRole("menu")).toBeNull();
});

test("palette_item_updates_its_visible_and_accessible_shortcut", async () => {
  const { user } = await menu([]);
  await user.click(trigger());
  const palette = item("Bảng lệnh");
  expect(palette).toHaveTextContent("Ctrl+K");

  const settings = useSettings.getState().settings!;
  const bind = (bindings: string[]) => act(() => useSettings.getState().set({
    ...settings, shortcuts: { ...settings.shortcuts, bindings: { ...settings.shortcuts.bindings, palette: bindings } },
  }));
  bind(["Ctrl+Alt+K", "Ctrl+Shift+P"]);
  expect(palette).toHaveTextContent("Ctrl+Alt+K / Ctrl+Shift+P");
  expect(palette).toHaveAttribute("aria-keyshortcuts", "Control+Alt+K Control+Shift+P");

  bind([]);
  expect(palette.textContent).toBe("Bảng lệnh");
  expect(palette).not.toHaveAttribute("aria-keyshortcuts");
});

test("tab_and_shift_tab_close_chrome_menus_and_focus_the_trigger", async () => {
  const { user } = await menu([], null, <><CommandsMenu /><AppMenu /><button>Last shell control</button></>);
  for (const button of [trigger(), screen.getByRole("button", { name: "Menu" })]) {
    for (const shift of [true, false]) {
      await user.click(button);
      expect(screen.getAllByRole("menuitem")[0]).toHaveFocus();
      await user.tab({ shift });
      expect(button).toHaveFocus();
      expect(screen.queryByRole("menu")).toBeNull();
    }
  }
});

// S-SH-1 (M22-T01m, T01n)
test("commands_menu_speaks_english", async () => {
  setLanguage("en");
  const { user } = await menu([], "s-run");
  await waitFor(() => expect(useDevServers.getState().byHost.local).toBeDefined());
  await user.click(screen.getByRole("button", { name: "Commands and actions" }));
  const menuBox = screen.getByRole("menu", { name: "Commands and actions" });
  expect(within(menuBox).getAllByRole("menuitem").map(row => row.textContent)).toEqual(["Add command…", "Open in VS Code", "Open :5173", "Sleep", "Command paletteCtrl+K"]);
});

// S-SH-1, S-OPS-11 (M22-T01n): the actions of the removed session header, for the open session only
test("session_actions_open_the_worktree_and_this_sessions_ports", async () => {
  const worktree = mkWorktree();
  const { api, user } = await own(mkSession({ id: "mine", project_id: "a", worktree, cwd: "C:\\wrong-folder", state: "done" }), fake =>
    vi.spyOn(fake, "devServers").mockResolvedValue([port("mine", 5173), port("mine", 8080), port("another", 3000)]));
  await waitFor(() => expect(useDevServers.getState().byHost.local).toHaveLength(3));
  await user.click(trigger());
  expect(names()).toEqual(["Thêm lệnh…", "Mở trong VS Code", "Mở :5173", "Mở :8080", "Bảng lệnh"]);
  expect(within(box()).getAllByRole("separator")).toHaveLength(2);
  await user.click(item("Mở trong VS Code"));
  expect(api.calls).toContainEqual({ name: "openInEditor", args: [worktree.path] });
  await user.click(trigger());
  await user.click(item("Mở :8080"));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "openUrl", args: ["http://localhost:8080"] }));
});

test("removing_the_focused_port_does_not_focus_or_activate_sleep", async () => {
  const { api, user } = await own(mkSession({ id: "mine", project_id: "a", state: "waiting_input" }), fake =>
    vi.spyOn(fake, "devServers").mockResolvedValue([port("mine", 5173)]));
  await waitFor(() => expect(useDevServers.getState().byHost.local).toHaveLength(1));
  await user.click(trigger());
  const portButton = item("Mở :5173");
  act(() => portButton.focus());
  expect(portButton).toHaveFocus();

  act(() => useDevServers.setState({ byHost: { local: [] } }));
  await user.keyboard("{Enter}");
  expect(api.calls.some(call => call.name === "sessionSleep")).toBe(false);
  expect(portButton).not.toBeInTheDocument();
  expect(box()).toHaveFocus();
  await user.keyboard("{ArrowDown}");
  expect(item("Thêm lệnh…")).toHaveFocus();
});

// S-VM-12, S-OPS-11 (M22-T01n): a remote worktree opens through its host, which must be up; a port through the SSH forward
test("session_actions_are_host_aware", async () => {
  const worktree = mkWorktree({ path: "/srv/worktrees/task" });
  const { api, user } = await own(mkSession({ id: "far", project_id: "a", host_id: ssh.id, worktree, state: "done" }), fake => {
    fake.seed.hosts.push(ssh);
    vi.spyOn(fake, "devServers").mockResolvedValue([port("far", 5173, ssh.id)]);
    vi.spyOn(fake, "portForward").mockResolvedValue(45173);
  });
  await waitFor(() => expect(useDevServers.getState().byHost[ssh.id]).toHaveLength(1));
  await user.click(trigger());
  expect(item("Mở trong VS Code")).toBeDisabled();
  await user.keyboard("{Escape}");
  act(() => useMonitor.setState({ snapshots: { [ssh.id]: { ...api.seed.monitorSnapshots[0]!, host_id: ssh.id, state: "running" } } }));
  await user.click(trigger());
  await user.click(item("Mở trong VS Code"));
  expect(api.calls).toContainEqual({ name: "hostOpenVscode", args: [ssh.id, worktree.path] });
  expect(api.calls.some(c => c.name === "openInEditor")).toBe(false);
  await user.click(trigger());
  await user.click(item("Mở :5173"));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "openUrl", args: ["http://localhost:45173"] }));
  expect(api.portForward).toHaveBeenCalledWith(ssh.id, 5173);
});

// S-OPS-11 (M22-T01n)
test("an_editor_failure_is_reported", async () => {
  const { user } = await own(mkSession({ id: "mine", project_id: "a", worktree: mkWorktree(), state: "done" }), fake =>
    fake.failNext("openInEditor", "[vs_code_cli_missing] VS Code unavailable"));
  await user.click(trigger());
  await user.click(item("Mở trong VS Code"));
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ code: "vs_code_cli_missing", detail: "VS Code unavailable" }));
});

// S-SH-1 (M22-T01n): Sleep only while the agent runs; nothing of a session outside the chat view or without a worktree
test("session_actions_apply_only_when_they_can", async () => {
  for (const state of ["sleeping", "exited", "error", "starting", "done", "disconnected"] as const) {
    const { unmount, user } = await own(mkSession({ id: "mine", project_id: "a", worktree: null, state }));
    await user.click(trigger());
    expect(names(), state).toEqual(["Thêm lệnh…", "Bảng lệnh"]);
    unmount();
  }
  const { user } = await menu([], "s-run");
  await user.click(trigger());
  expect(names()).toContain("Cho ngủ");
  await user.keyboard("{Escape}");
  act(() => useUi.getState().setView("grid"));
  await user.click(trigger());
  expect(names()).toEqual(["Thêm lệnh…", "Bảng lệnh"]);
});

// S-CX-2
test.each([
  ["claude", "vi", "Thêm lệnh và thao tác", "Nén ngữ cảnh"],
  ["codex", "en", "Commands and actions", "Compact context"],
] as const)("menu compacts an idle %s chat through the session API", async (agent, language, menuLabel, actionLabel) => {
  setLanguage(language);
  const { api, user } = await own(mkSession({ id: "mine", project_id: "a", agent, mode: "chat", state: "waiting_input" }));
  await user.click(screen.getByRole("button", { name: menuLabel }));
  await user.click(screen.getByRole("menuitem", { name: actionLabel }));
  expect(api.calls.filter(call => call.name === "sessionCompact")).toEqual([{ name: "sessionCompact", args: ["mine"] }]);
  expect((await api.sessionTranscriptPage("mine", null)).items.at(-1)?.event).toEqual({
    type: "notice",
    text: agent === "codex" ? "notice.codex_context_compacted" : "notice.compacted",
  });
  expect(api.calls.some(call => call.name === "sessionSend")).toBe(false);
  expect(screen.queryByRole("dialog")).toBeNull();
});

// S-CX-2
test("a failed Codex compaction shows the error and leaves Compact available", async () => {
  const session = mkSession({ id: "mine", project_id: "a", agent: "codex", mode: "chat", state: "waiting_input" });
  const { user } = await own(session, api => api.failNext("sessionCompact", "[process] agent input write failed"));
  await user.click(trigger());
  await user.click(item("Nén ngữ cảnh"));
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({
    code: "process", detail: "agent input write failed",
  }));
  await user.click(trigger());
  expect(item("Nén ngữ cảnh")).toBeInTheDocument();
});

// S-CX-2
test("compact disappears when the open session is busy, sleeping or terminal", async () => {
  const session = mkSession({ id: "mine", project_id: "a", mode: "chat", state: "waiting_input" });
  const { user } = await own(session);
  await user.click(trigger());
  expect(item("Nén ngữ cảnh")).toBeInTheDocument();
  for (const change of [{ state: "working" }, { state: "needs_permission" }, { state: "sleeping" },
    { state: "waiting_input", mode: "terminal" }] as const) {
    act(() => useSessions.getState().upsert({ ...session, ...change }));
    expect(within(box()).queryByRole("menuitem", { name: "Nén ngữ cảnh" })).toBeNull();
  }
});

// S-SE-10 (moved from the session header, M22-T01n)
test.each(["working", "needs_permission"] as const)("S-SE-10 the commands menu confirms Sleep for %s, Cancel and Escape do not stop it", async state => {
  setLanguage("en");
  const { api, user } = await own(mkSession({ id: "mine", project_id: "a", state }));
  const sleep = async () => { await user.click(screen.getByRole("button", { name: "Commands and actions" })); await user.click(screen.getByRole("menuitem", { name: "Sleep" })); };
  await sleep();
  expect(screen.getByRole("dialog")).toBeVisible();
  expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();
  expect(api.calls.filter(c => c.name === "sessionSleep")).toHaveLength(0);
  await user.click(screen.getByRole("button", { name: "Cancel" }));
  await sleep();
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(api.calls.filter(c => c.name === "sessionSleep")).toHaveLength(0);
  await sleep();
  await user.click(screen.getByRole("button", { name: "Stop and sleep" }));
  expect(api.calls).toContainEqual({ name: "sessionSleep", args: ["mine"] });
});

// S-SE-10 (M22-T01n)
test("S-SE-10 waiting_input sleeps without confirmation from the commands menu", async () => {
  const { api, user } = await own(mkSession({ id: "mine", project_id: "a", state: "waiting_input" }));
  await user.click(trigger());
  await user.click(item("Cho ngủ"));
  expect(screen.queryByRole("dialog")).toBeNull();
  await waitFor(() => expect(api.calls).toContainEqual({ name: "sessionSleep", args: ["mine"] }));
});

// S-SE-10 (M22-T01n)
test("S-SE-10 the commands menu sleeps directly with confirmation off", async () => {
  const { api, user } = await own(mkSession({ id: "mine", project_id: "a", state: "working" }), fake => { fake.seed.settings.general.confirm_close_running = false; });
  await user.click(trigger());
  await user.click(item("Cho ngủ"));
  expect(screen.queryByRole("dialog")).toBeNull();
  await waitFor(() => expect(api.calls).toContainEqual({ name: "sessionSleep", args: ["mine"] }));
});

// S-SE-10 (moved from the session header's tests, M22-T01n): a failed sleep says why and the session keeps its Sleep
test("a_failed_sleep_says_why_and_keeps_the_action", async () => {
  const { api, user } = await menu([], "s-run");
  api.failNext("sessionSleep", "session service is closed");
  await user.click(trigger());
  await user.click(item("Cho ngủ"));
  await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Dừng và cho ngủ" }));
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Đã xảy ra lỗi", detail: "session service is closed" }));
  await user.click(trigger());
  expect(names()).toContain("Cho ngủ");
});

// S-SE-10: the shared confirmation's bulk wording (moved with the header's Sleep tests, M22-T01n)
test.each([1, 2])("S-SE-10 bulk confirmation pluralizes %s running agents", n => {
  setLanguage("en");
  renderWithApi(<SleepConfirm runningCount={n} onClose={() => {}} onConfirm={() => {}} />);
  expect(screen.getByRole("dialog")).toHaveTextContent(`This selection contains ${n} running ${n === 1 ? "agent." : "agents."}`);
});

// S-SE-10 (M22-T01n): the question belongs to the session it was asked about
test("S-SE-10 the sleep confirmation keeps its session and closes when that session stops running", async () => {
  setLanguage("en");
  const session = mkSession({ id: "mine", project_id: "a", state: "working" });
  const { api, user } = await own(session);
  await user.click(screen.getByRole("button", { name: "Commands and actions" }));
  await user.click(screen.getByRole("menuitem", { name: "Sleep" }));
  act(() => useUi.getState().openSession("s-run"));
  await user.click(screen.getByRole("button", { name: "Stop and sleep" }));
  expect(api.calls).toContainEqual({ name: "sessionSleep", args: ["mine"] });
  expect(api.calls.some(c => c.name === "sessionSleep" && c.args[0] === "s-run")).toBe(false);
  act(() => useUi.getState().openSession("mine"));
  act(() => useSessions.getState().upsert({ ...session, state: "working" }));
  await user.click(screen.getByRole("button", { name: "Commands and actions" }));
  await user.click(screen.getByRole("menuitem", { name: "Sleep" }));
  act(() => useSessions.getState().upsert({ ...session, state: "exited" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(api.calls.some(c => c.name === "sessionWake")).toBe(false);
});
