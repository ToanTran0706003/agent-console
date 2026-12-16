import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi as vitest } from "vitest"; // `vi` below is the Vietnamese copy
import type { QuickCommand } from "../../../../bindings/QuickCommand";
import { setLanguage, t } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { useSettings } from "../../../../state/settings";
import { subscribeTranscript, useTranscript } from "../../../../state/transcript";
import { useUi } from "../../../../state/ui";
import { useFlash } from "../../../../ui/flash";
import { renderWithApi } from "../../../../test/render";
import { buildResults, type PaletteData } from "../../../../features/palette/search";
import { SettingsEffects } from "../../../../features/settings/SettingsEffects";
import { SettingsPage } from "../../../Settings";
import { pane } from "./index";
import css from "./quick-commands.css?raw";
import en from "../../../../i18n/settings/q.en";
import vi from "../../../../i18n/settings/q.vi";

beforeEach(() => setLanguage("en"));

const command = (id: string, rest: Partial<QuickCommand> = {}): QuickCommand => ({
  id, label: id, action: "terminal_command", agent: "claude", command: "git status", prompt: "", append_enter: true, scope: { type: "global" }, ...rest,
});

const prompt = (id: string, rest: Partial<QuickCommand> = {}) => command(id, { action: "agent_prompt", command: "", prompt: `Prompt of ${id}`, ...rest });
const rowOf = (id: string) => document.querySelector<HTMLElement>(`[data-row="quick-item-${id}"]`)!;

async function open(items: QuickCommand[] = []) {
  const api = new FakeApi();
  api.seed.settings.quick_commands = { items };
  const result = renderWithApi(<SettingsPage initialSection="quick-commands" />, api);
  await screen.findByRole("button", { name: "Add command" });
  return result;
}

// S-SE-11
it("S-SE-11 add, edit and delete replace the whole block and preserve other commands", async () => {
  const keep = command("Keep");
  const { api, user } = await open([keep]);
  await user.click(screen.getByRole("button", { name: "Add command" }));
  const dialog = screen.getByRole("dialog", { name: "Add quick command" });
  await user.type(within(dialog).getByLabelText("Label"), "Status");
  await user.type(within(dialog).getByLabelText("Command"), "git diff");
  await user.click(within(dialog).getByRole("button", { name: "Save" }));
  await screen.findByRole("button", { name: "Edit Status" });
  const saved = api.seed.settings.quick_commands.items[1]!;
  expect(saved).toMatchObject({ label: "Status", command: "git diff", append_enter: true, scope: { type: "global" } });
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ quick_commands: { items: [keep, saved] } }] });
  await user.click(screen.getByRole("button", { name: "Edit Status" }));
  await user.clear(screen.getByLabelText("Command"));
  await user.type(screen.getByLabelText("Command"), "git log");
  await user.click(screen.getByRole("switch", { name: "Press Enter after" }));
  await user.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ quick_commands: { items: [keep, { ...saved, command: "git log", append_enter: false }] } }] });
  await user.click(screen.getByRole("button", { name: "Delete Status" }));
  expect(api.seed.settings.quick_commands.items).toHaveLength(2);
  await user.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Delete" }));
  await waitFor(() => expect(api.seed.settings.quick_commands.items).toEqual([keep]));
  expect(api.calls.at(-1)).toEqual({ name: "settingsSet", args: [{ quick_commands: { items: [keep] } }] });
});

// S-SE-11
it("required quick-command messages follow field blur or a save attempt", async () => {
  const { api, user } = await open();
  await user.click(screen.getByRole("button", { name: "Add command" }));
  const dialog = within(screen.getByRole("dialog", { name: "Add quick command" }));
  const label = dialog.getByLabelText("Label");
  const commandField = dialog.getByLabelText("Command");
  expect(dialog.queryByRole("alert")).toBeNull();
  await user.click(commandField);
  expect(dialog.getAllByRole("alert")).toHaveLength(1);
  expect(label).toHaveAttribute("aria-invalid", "true");
  expect(commandField).toHaveAttribute("aria-invalid", "false");
  await user.click(dialog.getByRole("radio", { name: "Agent prompt" }));
  const promptField = dialog.getByLabelText("Prompt");
  expect(promptField).toHaveAttribute("aria-invalid", "false");
  await user.click(dialog.getByRole("button", { name: "Save" }));
  expect(promptField).toHaveAttribute("aria-invalid", "true");
  expect(dialog.getAllByText("Enter some text.")).toHaveLength(2);
  expect(api.calls.some(call => call.name === "settingsSet")).toBe(false);
  await user.click(dialog.getByRole("button", { name: "Cancel" }));
  await user.click(screen.getByRole("button", { name: "Add command" }));
  expect(screen.queryByRole("alert")).toBeNull();
  await user.keyboard("{Control>}{Enter}{/Control}");
  expect(screen.getAllByText("Enter some text.")).toHaveLength(2);
});

// S-SE-11
it("S-SE-11 validates required text and Unicode character limits with inline errors and counters", async () => {
  const { user } = await open();
  await user.click(screen.getByRole("button", { name: "Add command" }));
  const save = screen.getByRole("button", { name: "Save" });
  expect(save).toBeEnabled();
  fireEvent.change(screen.getByLabelText("Label"), { target: { value: "L".repeat(81) } });
  fireEvent.change(screen.getByLabelText("Command"), { target: { value: "x".repeat(4001) } });
  expect(save).toBeDisabled();
  expect(screen.getByText("81 / 80 characters")).toBeInTheDocument();
  expect(screen.getByText("4,001 / 4,000 characters")).toBeInTheDocument();
  // past the limit a counter also takes the error colour (the number and the message under the field say it too)
  expect(screen.getByText("81 / 80 characters")).toHaveClass("quick-counter-over");
  expect(screen.getByText("4,001 / 4,000 characters")).toHaveClass("quick-counter-over");
  expect(screen.getByLabelText("Label")).toHaveAttribute("aria-invalid", "true");
  expect(screen.getByLabelText("Command")).toHaveAttribute("aria-invalid", "true");
  fireEvent.change(screen.getByLabelText("Label"), { target: { value: "𐐀".repeat(80) } });
  fireEvent.change(screen.getByLabelText("Command"), { target: { value: "x".repeat(4000) } });
  expect(screen.getByText("80 / 80 characters")).not.toHaveClass("quick-counter-over");
  expect(screen.getByText("4,000 / 4,000 characters")).not.toHaveClass("quick-counter-over");
  expect(save).toBeEnabled();
  fireEvent.change(screen.getByLabelText("Command"), { target: { value: "   \n" } });
  await user.click(save);
  expect(screen.getByLabelText("Command")).toHaveAttribute("aria-invalid", "true");
});

// S-SE-11
it("S-SE-11 search and scope filter include each project and show the appropriate empty state", async () => {
  const { api, user } = await open([command("Global"), command("Project A", { scope: { type: "project", project_id: "a" } }), command("Project B", { scope: { type: "project", project_id: "b" } })]);
  const filter = screen.getByLabelText("Scope filter");
  await user.selectOptions(filter, "a");
  expect(screen.getByRole("button", { name: "Edit Project A" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Edit Global" })).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Edit Project B" })).not.toBeInTheDocument();
  expect(within(filter).getByRole("option", { name: api.seed.projects[0]!.name })).toBeInTheDocument();
  await user.type(screen.getByLabelText("Search commands"), "no match");
  expect(screen.getByRole("status")).toHaveTextContent("No commands match this search.");
  await user.clear(screen.getByLabelText("Search commands"));
  await user.selectOptions(filter, "c");
  expect(screen.getByRole("status")).toHaveTextContent("No commands in this scope.");
});

// S-SE-11
it("S-SE-11 duplicates with a fresh id and a bounded label, and preserves prompt drafts and scope", async () => {
  const original = command("original", { label: "L".repeat(80) });
  const { api, user } = await open([original]);
  await user.click(screen.getByRole("button", { name: `Duplicate ${original.label}` }));
  await waitFor(() => expect(api.seed.settings.quick_commands.items).toHaveLength(2));
  const duplicate = api.seed.settings.quick_commands.items[1]!;
  expect(duplicate.id).not.toBe(original.id);
  expect(Array.from(duplicate.label).length).toBeLessThanOrEqual(80);
  expect(duplicate.command).toBe(original.command);
  // a new command starts as a terminal command and offers the agent prompt kind beside it
  await user.click(screen.getByRole("button", { name: "Add command" }));
  expect(screen.getByRole("radio", { name: "Terminal command" })).toBeChecked();
  expect(screen.getByRole("radio", { name: "Agent prompt" })).not.toBeChecked();
  await user.type(screen.getByLabelText("Label"), "Status");
  await user.type(screen.getByLabelText("Command"), "git status");
  await user.selectOptions(screen.getByLabelText("Scope"), "b");
  await user.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(api.seed.settings.quick_commands.items).toHaveLength(3));
  expect(api.seed.settings.quick_commands.items[2]).toMatchObject({ action: "terminal_command", command: "git status", scope: { type: "project", project_id: "b" } });
});

// S-SE-11
it("S-SE-11 a failed write stays inline, does not alter saved items, and permits retry", async () => {
  const { api, user } = await open();
  await user.click(screen.getByRole("button", { name: "Add command" }));
  await user.type(screen.getByLabelText("Label"), "Status");
  await user.type(screen.getByLabelText("Command"), "git status");
  api.failNext("settingsSet", "Cannot save command");
  await user.click(screen.getByRole("button", { name: "Save" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Cannot save command");
  expect(api.seed.settings.quick_commands.items).toEqual([]);
  await user.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
});

// S-SE-11
it("S-SE-11 the registered palette source scopes items and writes to the focused terminal", async () => {
  const { api } = renderWithApi(<SettingsEffects />);
  const session = { ...api.seed.sessions[0]!, mode: "terminal" as const };
  const data: PaletteData = { sessions: [session], projects: api.seed.projects, actions: [], onCreate: () => {} };
  act(() => {
    useSettings.getState().set({ ...api.seed.settings, quick_commands: { items: [command("Global"), command("Insert", { append_enter: false }), command("Here", { scope: { type: "project", project_id: session.project_id } }), command("Elsewhere", { scope: { type: "project", project_id: "other" } })] } });
    useUi.setState({ currentSessionId: session.id, view: "chat", viewer: null });
  });
  const group = buildResults("", data, t).find(g => g.id === "quick-commands");
  expect(group?.label).toBe("Run quick command");
  expect(group?.items.map(i => i.title)).toEqual(["Global", "Insert", "Here"]);
  group!.items[0]!.run();
  await waitFor(() => expect(api.calls).toContainEqual({ name: "ptyWrite", args: [session.id, "git status\r"] }));
  group!.items[1]!.run();
  await waitFor(() => expect(api.calls).toContainEqual({ name: "ptyWrite", args: [session.id, "git status"] }));
  expect(buildResults("elsewhere", data, t).some(g => g.id === "quick-commands")).toBe(false);
  expect(buildResults("here", data, t).find(g => g.id === "quick-commands")?.items.map(i => i.title)).toEqual(["Here"]);
  act(() => useUi.setState({ currentSessionId: null }));
  group!.items[0]!.run();
  expect(useFlash.getState().text).toBe("Open a terminal session before running a quick command.");
  expect(api.calls.filter(c => c.name === "ptyWrite")).toHaveLength(2);
});

// S-SE-11
it("S-SE-11 controls retain fixed widths, use shared primitives, and every search entry has a description", async () => {
  const { container, user } = await open();
  expect(pane.group).toBe("agents");
  expect(css.startsWith("/* @scale-checked */")).toBe(true);
  // the control column width is the row primitive's (280, 240 under 1000 px): the pane does not set its own
  expect(css).not.toMatch(/\.quick-commands \.settings-control/);
  expect(css).toMatch(/\.quick-scope[^}]*max-width: 164px/);
  expect(css).toMatch(/\.quick-counter[^}]*font-variant-numeric: tabular-nums/);
  expect(css).toMatch(/\.quick-counter-over[^}]*color: var\(--destructive-text\)/);
  // the scope badge and the run-mode badge share one 104 px column, so the actions keep the control's width
  expect(css).toMatch(/\.quick-badges[^}]*flex: 0 1 auto[^}]*flex-direction: column/);
  expect(css).not.toMatch(/\.btn[\s.:{]|\.menu[\s.:{]/);
  for (const entry of pane.entries) {
    expect(entry.descKey).toBeTruthy();
    expect(container.querySelector(`[data-settings-section="${entry.id}"]`)).toBeInTheDocument();
  }
  for (const row of container.querySelectorAll("[data-settings-row]")) expect(row.querySelector(".settings-description")).not.toBeNull();
  expect(screen.getByLabelText("Search commands")).toHaveClass("input");
  expect(screen.getByLabelText("Scope filter")).toHaveClass("select");
  await user.click(screen.getByRole("button", { name: "Add command" }));
  for (const row of screen.getByRole("dialog").querySelectorAll("[data-settings-row]")) expect(row.querySelector(".settings-description")).not.toBeNull();
  expect(screen.getByRole("radiogroup", { name: "Kind" })).toBeInTheDocument();
  expect(screen.getByRole("switch")).toHaveAttribute("aria-checked", "true");
});

// S-SE-11
it("S-SE-11 Vietnamese copy and English copy have the same keys and no product reference", async () => {
  expect(Object.keys(vi).sort()).toEqual(Object.keys(en).sort());
  expect(Object.values(vi).join(" ")).not.toMatch(/Orca/);
  expect(Object.values(en).join(" ")).not.toMatch(/Orca/);
  setLanguage("vi");
  const { user } = renderWithApi(<SettingsPage initialSection="quick-commands" />);
  await user.click(await screen.findByRole("button", { name: "Thêm lệnh" }));
  expect(screen.getByRole("dialog", { name: "Thêm lệnh nhanh" })).toBeInTheDocument();
  expect(screen.getByLabelText("Lệnh")).toHaveClass("textarea");
  expect(within(screen.getByLabelText("Phạm vi")).getByRole("option", { name: "Dùng chung" })).toBeInTheDocument();
});

// S-SE-11
it("S-SE-11 cancel does not save and a selected project supplies the new command scope", async () => {
  const { api, user } = await open();
  await user.selectOptions(screen.getByLabelText("Scope filter"), "b");
  await user.click(screen.getByRole("button", { name: "Add command" }));
  expect(screen.getByLabelText("Scope")).toHaveValue("b");
  await user.type(screen.getByLabelText("Label"), "Draft");
  await user.click(screen.getByRole("button", { name: "Cancel" }));
  expect(api.calls.some(call => call.name === "settingsSet")).toBe(false);
});

// S-SE-11
it("S-SE-11 an agent prompt saved earlier stays editable, and an invalid terminal draft does not poison its save", async () => {
  const { api, user } = await open([command("Review", { action: "agent_prompt", command: "", prompt: "Review" })]);
  await user.click(screen.getByRole("button", { name: "Edit Review" }));
  await user.click(screen.getByRole("radio", { name: "Terminal command" }));
  fireEvent.change(screen.getByLabelText("Command"), { target: { value: "x".repeat(4001) } });
  await user.click(screen.getByRole("radio", { name: "Agent prompt" }));
  await user.clear(screen.getByLabelText("Prompt"));
  await user.type(screen.getByLabelText("Prompt"), "Review changes");
  await user.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(api.seed.settings.quick_commands.items[0]).toMatchObject({ action: "agent_prompt", command: "", prompt: "Review changes" });
});

// S-SE-11
it("S-SE-11 adds an agent prompt from Settings: the kind toggle is on the add form, the agent is chosen, the prompt is saved", async () => {
  const { api, user } = await open();
  await user.click(screen.getByRole("button", { name: "Add command" }));
  const dialog = screen.getByRole("dialog", { name: "Add quick command" });
  const kind = within(dialog).getByRole("radiogroup", { name: "Kind" });
  expect(within(dialog).queryByRole("radiogroup", { name: "Agent" })).toBeNull();
  // the toggle is a real radio group: the arrow keys move the choice
  within(kind).getByRole("radio", { name: "Terminal command" }).focus();
  await user.keyboard("{ArrowRight}");
  expect(within(kind).getByRole("radio", { name: "Agent prompt" })).toBeChecked();
  const agent = within(dialog).getByRole("radiogroup", { name: "Agent" });
  expect(within(agent).getByRole("radio", { name: "Claude Code" })).toBeChecked();
  await user.click(within(agent).getByRole("radio", { name: "Codex" }));
  await user.type(within(dialog).getByLabelText("Label"), "Review");
  await user.type(within(dialog).getByLabelText("Prompt"), "Review the diff");
  await user.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(api.seed.settings.quick_commands.items).toHaveLength(1));
  expect(api.seed.settings.quick_commands.items[0]).toMatchObject({ label: "Review", action: "agent_prompt", agent: "codex", prompt: "Review the diff", command: "", scope: { type: "global" } });
});

// S-SE-11
it("S-SE-11 each row says how the item runs, beside its scope", async () => {
  await open([command("shell"), prompt("review"), prompt("explain", { agent: "codex" })]);
  expect(within(rowOf("shell")).getByText("Terminal")).toBeInTheDocument();
  expect(within(rowOf("shell")).getByText("Global")).toBeInTheDocument();
  expect(within(rowOf("review")).getByText("Agent · Claude")).toBeInTheDocument();
  expect(within(rowOf("explain")).getByText("Agent · Codex")).toBeInTheDocument();
  act(() => setLanguage("vi"));
  expect(within(rowOf("shell")).getByText("Terminal")).toBeInTheDocument();
  // the app says "Agent" in Vietnamese, in its navigation and headings
  expect(within(rowOf("review")).getByText("Agent · Claude")).toBeInTheDocument();
  expect(within(rowOf("explain")).getByText("Agent · Codex")).toBeInTheDocument();
});

// S-SE-11
it("S-SE-11 the copy icon puts the command or prompt text on the clipboard and says so; duplicating is a separate button", async () => {
  const { api, user } = await open([command("shell", { command: "git status" }), prompt("review", { prompt: "Review the diff" }), command("empty", { command: "" })]);
  const writeText = vitest.spyOn(navigator.clipboard, "writeText");
  await user.click(screen.getByRole("button", { name: "Copy shell" }));
  expect(writeText).toHaveBeenLastCalledWith("git status");
  await waitFor(() => expect(useFlash.getState().text).toBe("Copied"));
  await user.click(screen.getByRole("button", { name: "Copy review" }));
  expect(writeText).toHaveBeenLastCalledWith("Review the diff");
  // copying changes nothing that is saved
  expect(api.calls.some(call => call.name === "settingsSet")).toBe(false);
  expect(api.seed.settings.quick_commands.items).toHaveLength(3);
  await user.click(screen.getByRole("button", { name: "Copy empty" }));
  expect(useFlash.getState().text).toBe("Nothing to copy");
  expect(writeText).toHaveBeenCalledTimes(2);
  writeText.mockRejectedValueOnce(new Error("denied"));
  await user.click(screen.getByRole("button", { name: "Copy shell" }));
  await waitFor(() => expect(useFlash.getState().text).toBe("Couldn't copy"));
  expect(screen.getByRole("button", { name: "Duplicate shell" })).not.toBe(screen.getByRole("button", { name: "Copy shell" }));
});

// S-SE-11
it("S-SE-11 the command and prompt fields show an example, in both languages", async () => {
  const { user } = await open([prompt("review")]);
  await user.click(screen.getByRole("button", { name: "Add command" }));
  expect(screen.getByLabelText("Command")).toHaveAttribute("placeholder", "npm run dev");
  await user.click(screen.getByRole("button", { name: "Cancel" }));
  await user.click(screen.getByRole("button", { name: "Edit review" }));
  expect(screen.getByLabelText("Prompt")).toHaveAttribute("placeholder", "Ask the agent to investigate this workspace");
  act(() => setLanguage("vi"));
  expect(screen.getByLabelText("Lời nhắc")).toHaveAttribute("placeholder", "Nhờ agent tìm hiểu workspace này");
});

// S-SE-11
it("S-SE-11 an agent prompt is limited to 6000 characters, counted by code point, with the error under the field", async () => {
  const { user } = await open([prompt("review")]);
  await user.click(screen.getByRole("button", { name: "Edit review" }));
  const save = screen.getByRole("button", { name: "Save" });
  fireEvent.change(screen.getByLabelText("Prompt"), { target: { value: "𐐀".repeat(6000) } });
  expect(screen.getByText("6,000 / 6,000 characters")).not.toHaveClass("quick-counter-over");
  expect(save).toBeEnabled();
  fireEvent.change(screen.getByLabelText("Prompt"), { target: { value: "𐐀".repeat(6001) } });
  expect(save).toBeDisabled();
  expect(screen.getByText("6,001 / 6,000 characters")).toHaveClass("quick-counter-over");
  expect(screen.getByLabelText("Prompt")).toHaveAttribute("aria-invalid", "true");
  expect(within(screen.getByRole("dialog")).getByRole("alert")).toHaveTextContent("Use no more than 6000 characters.");
  // a command is still limited to 4000, not 6000
  await user.click(screen.getByRole("radio", { name: "Terminal command" }));
  fireEvent.change(screen.getByLabelText("Command"), { target: { value: "x".repeat(4001) } });
  expect(within(screen.getByRole("dialog")).getByRole("alert")).toHaveTextContent("Use no more than 4000 characters.");
  expect(save).toBeDisabled();
});

// S-SE-11
it("S-SE-11 palette refuses hidden terminals, reports write errors and lists terminal commands and agent prompts", async () => {
  const { api } = renderWithApi(<SettingsEffects />);
  const session = { ...api.seed.sessions[0]!, mode: "terminal" as const };
  const data: PaletteData = { sessions: [session], projects: api.seed.projects, actions: [], onCreate: () => {} };
  act(() => {
    useSettings.getState().set({ ...api.seed.settings, quick_commands: { items: [command("Terminal"), prompt("Prompt", { prompt: "Review" })] } });
    useUi.setState({ currentSessionId: session.id, view: "settings" });
  });
  const items = buildResults("", data, t).find(g => g.id === "quick-commands")!.items;
  expect(items.map(item => item.title)).toEqual(["Terminal", "Prompt"]);
  expect(items.map(item => item.icon)).toEqual(["terminal", "chat"]);
  items[0]!.run();
  expect(api.calls.some(call => call.name === "ptyWrite")).toBe(false);
  expect(useFlash.getState().text).toBe("Open a terminal session before running a quick command.");
  act(() => useUi.setState({ view: "chat" }));
  api.failNext("ptyWrite", "Terminal closed");
  items[0]!.run();
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Something went wrong", detail: "Terminal closed" }));
  // Removing an item while the palette is open must also revoke the old result's action.
  act(() => useSettings.getState().set({ ...api.seed.settings, quick_commands: { items: [] } }));
  items[0]!.run();
  items[1]!.run();
  expect(api.calls.filter(call => call.name === "ptyWrite")).toHaveLength(1);
  expect(api.calls.some(call => call.name === "sessionCreate")).toBe(false);
});

/** The palette's quick-command items, built the way the palette builds them, with `current` as the open session. */
function paletteItems(api: FakeApi, items: QuickCommand[], current: string | null) {
  const session = api.seed.sessions[0]!;
  const data: PaletteData = { sessions: [session], projects: api.seed.projects, actions: [], onCreate: () => {} };
  act(() => {
    useSettings.getState().set({ ...api.seed.settings, quick_commands: { items } });
    useUi.setState({ currentSessionId: current, view: "grid" });
  });
  return { session, items: buildResults("", data, t).find(g => g.id === "quick-commands")?.items ?? [] };
}

// S-SE-11
it("S-SE-11 an agent prompt starts a chat session of its agent in the current project, opens it, then sends the prompt", async () => {
  const { api } = renderWithApi(<SettingsEffects />);
  const { session, items } = paletteItems(api, [prompt("Claude", { prompt: "Review the diff" }), prompt("Codex", { agent: "codex", prompt: "Explain this repo" })], api.seed.sessions[0]!.id);
  expect(items.map(item => item.title)).toEqual(["Claude", "Codex"]);
  items[1]!.run();
  await waitFor(() => expect(api.calls.some(call => call.name === "sessionSend")).toBe(true));
  const flow = api.calls.filter(call => call.name === "sessionCreate" || call.name === "sessionSend");
  expect(flow.map(call => call.name)).toEqual(["sessionCreate", "sessionSend"]);
  expect(flow[0]!.args[0]).toMatchObject({ project_id: session.project_id, agent: "codex", mode: "chat" });
  // the session is the open one (in the chat, not the split view the palette was used from) before the prompt goes out
  const created = useUi.getState().currentSessionId!;
  expect(created).not.toBe(session.id);
  expect(api.seed.sessions.find(s => s.id === created)).toMatchObject({ agent: "codex", mode: "chat", project_id: session.project_id });
  expect(useUi.getState().view).toBe("chat");
  expect(flow[1]!.args).toEqual([created, "Explain this repo", [], false]);
  expect(api.calls.some(call => call.name === "ptyWrite")).toBe(false);
  // back in the first session (this palette's list is the one built there), the other prompt starts Claude
  act(() => useUi.setState({ currentSessionId: session.id }));
  items[0]!.run();
  await waitFor(() => expect(api.calls.filter(call => call.name === "sessionSend")).toHaveLength(2));
  expect(api.calls.filter(call => call.name === "sessionCreate")[1]!.args[0]).toMatchObject({ agent: "claude", mode: "chat" });
});

// S-SE-11
it("S-SE-11 the prompt it sent stays in the transcript of the session it opened: the snapshot taken at open does not wipe it", async () => {
  const { api } = renderWithApi(<SettingsEffects />);
  const off = subscribeTranscript(api); // as the app does: `transcript-appended` goes to the store
  const { items } = paletteItems(api, [prompt("Review", { prompt: "Review the diff" })], api.seed.sessions[0]!.id);
  items[0]!.run();
  await waitFor(() => expect(api.calls.some(call => call.name === "sessionSend")).toBe(true));
  const created = useUi.getState().currentSessionId!;
  // sessionOpen answered with what the session had before the send; the message reached the store as an event, before that answer
  expect(api.calls.filter(call => call.name === "sessionOpen" || call.name === "sessionSend").map(call => call.name)).toEqual(["sessionOpen", "sessionSend"]);
  const sent = (useTranscript.getState().bySession[created] ?? []).filter(entry => entry.event.type === "user_message");
  expect(sent.map(entry => entry.event)).toMatchObject([{ type: "user_message", text: "Review the diff" }]);
  off();
});

// S-SE-11
it("S-SE-11 running an agent prompt says at once which agent is starting, in both languages", async () => {
  const { api } = renderWithApi(<SettingsEffects />);
  const { session, items } = paletteItems(api, [prompt("Claude"), prompt("Codex", { agent: "codex" })], api.seed.sessions[0]!.id);
  items[1]!.run();
  // before the core has answered: creating the worktree takes a while
  expect(api.calls.some(call => call.name === "sessionSend")).toBe(false);
  expect(useFlash.getState().text).toBe("Starting Codex…");
  expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Starting Codex…" });
  expect(useFlash.getState().messages.at(-1)?.kind ?? "info").toBe("info"); // the polite kind, which goes away by itself
  await waitFor(() => expect(api.calls.some(call => call.name === "sessionSend")).toBe(true));
  act(() => { setLanguage("vi"); useUi.setState({ currentSessionId: session.id }); });
  items[0]!.run();
  expect(useFlash.getState().text).toBe("Đang khởi chạy Claude Code…");
  await waitFor(() => expect(api.calls.filter(call => call.name === "sessionSend")).toHaveLength(2));
  // nothing to start without a project session: the refusal, not "starting"
  act(() => useUi.setState({ currentSessionId: null }));
  items[0]!.run();
  expect(useFlash.getState().text).toBe("Mở một phiên trong dự án trước khi chạy lời nhắc cho agent.");
});

// S-SE-11
it("S-SE-11 an agent prompt is offered in its own project only, and needs a project to run in", async () => {
  const { api } = renderWithApi(<SettingsEffects />);
  const own = api.seed.sessions[0]!.project_id;
  const { items } = paletteItems(api, [prompt("Everywhere"), prompt("Here", { scope: { type: "project", project_id: own } }), prompt("Elsewhere", { scope: { type: "project", project_id: "other" } })], null);
  // with no session open only the global one is offered, and it has no project to start in
  expect(items.map(item => item.title)).toEqual(["Everywhere"]);
  items[0]!.run();
  expect(useFlash.getState().text).toBe("Open a project session before running an agent prompt.");
  expect(api.calls.filter(call => call.name === "sessionCreate" || call.name === "sessionSend")).toEqual([]);
  expect(paletteItems(api, [prompt("Here", { scope: { type: "project", project_id: own } }), prompt("Elsewhere", { scope: { type: "project", project_id: "other" } })], api.seed.sessions[0]!.id).items.map(item => item.title)).toEqual(["Here"]);
});

// S-SE-11
it("S-SE-11 a refused create sends nothing, and a refused send says so while the session stays open", async () => {
  const { api } = renderWithApi(<SettingsEffects />);
  const { session, items } = paletteItems(api, [prompt("Review")], api.seed.sessions[0]!.id);
  expect(items.map(item => item.title)).toEqual(["Review"]);
  api.failNext("sessionCreate", "Cannot start the session");
  items[0]!.run();
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Something went wrong", detail: "Cannot start the session" }));
  expect(api.calls.some(call => call.name === "sessionSend")).toBe(false);
  expect(useUi.getState().currentSessionId).toBe(session.id);
  api.failNext("sessionSend", "Agent exited");
  items[0]!.run();
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Something went wrong", detail: "Agent exited" }));
  expect(useUi.getState().currentSessionId).not.toBe(session.id);
  expect(useUi.getState().view).toBe("chat");
});
