import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { QuickCommand } from "../../bindings/QuickCommand";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { TitleBar } from "../../app/TitleBar";
import { CommandsMenu } from "./CommandsMenu";

beforeEach(() => setLanguage("vi"));

const command = (id: string, rest: Partial<QuickCommand> = {}): QuickCommand => ({
  id, label: id, action: "terminal_command", agent: "claude", command: "git status", prompt: "", append_enter: true, scope: { type: "global" }, ...rest,
});

/** The menu on the fake api, with `items` saved and `sessionId` open in the chat view. */
async function menu(items: QuickCommand[], sessionId: string | null = "s-a1", ui = <CommandsMenu />) {
  const api = new FakeApi();
  api.seed.settings.quick_commands = { items };
  const result = renderWithApi(ui, api);
  await act(() => useSessions.getState().load(api));
  await act(() => useProjects.getState().load(api));
  const settings = await api.settingsGet();
  act(() => {
    useSettings.getState().set(settings);
    useUi.setState({ view: "chat", viewer: null });
    if (sessionId) useUi.getState().openSession(sessionId);
  });
  return result;
}

const trigger = () => screen.getByRole("button", { name: "Thêm lệnh và thao tác" });
const names = () => within(screen.getByRole("menu", { name: "Thêm lệnh và thao tác" })).getAllByRole("menuitem").map(item => item.querySelector(".menu-label")!.textContent);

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

// S-SE-11, S-SH-1 (M22-T01m): the open session's scope, then Add, then the palette with its key
test("menu_lists_scoped_quick_commands_then_add_then_the_palette", async () => {
  const { user } = await menu([
    command("Trạng thái"),
    command("Build A", { scope: { type: "project", project_id: "a" } }),
    command("Build B", { scope: { type: "project", project_id: "b" } }),
    command("Xem lại", { action: "agent_prompt", command: "", prompt: "Review", scope: { type: "project", project_id: "a" } }),
  ]);
  await user.click(trigger());
  expect(trigger()).toHaveAttribute("aria-expanded", "true");
  expect(names()).toEqual(["Trạng thái", "Build A", "Xem lại", "Thêm lệnh…", "Bảng lệnh"]);
  const box = screen.getByRole("menu", { name: "Thêm lệnh và thao tác" });
  expect(within(box).getByRole("menuitem", { name: "Bảng lệnh" })).toHaveTextContent("Ctrl+K");
  expect(within(box).getAllByRole("separator")).toHaveLength(1);
  await user.keyboard("{Escape}");
  act(() => useUi.getState().openSession("s-wait"));
  await user.click(trigger());
  expect(names()).toEqual(["Trạng thái", "Build B", "Thêm lệnh…", "Bảng lệnh"]);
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
  const { api, user } = await menu([keep]);
  await user.click(trigger());
  await user.click(screen.getByRole("menuitem", { name: "Thêm lệnh…" }));
  const dialog = screen.getByRole("dialog", { name: "Thêm lệnh nhanh" });
  expect(within(dialog).getByLabelText("Tên")).toHaveFocus();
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
  expect(useUi.getState().paletteOpen).toBe(true);
  expect(screen.queryByRole("menu")).toBeNull();
});

// S-SH-1 (M22-T01m)
test("commands_menu_speaks_english", async () => {
  setLanguage("en");
  const { user } = await menu([]);
  await user.click(screen.getByRole("button", { name: "Commands and actions" }));
  const box = screen.getByRole("menu", { name: "Commands and actions" });
  expect(within(box).getAllByRole("menuitem").map(item => item.textContent)).toEqual(["Add command…", "Command paletteCtrl+K"]);
});
