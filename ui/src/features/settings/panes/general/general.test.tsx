import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../SettingsPage";
import { pane } from "./index";

beforeEach(() => setLanguage("en"));

// S-SE-10
it("PATH checks skip unsaved drafts and start after the same command is saved", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.click(await screen.findByRole("button", { name: "Add custom app" }));
  const input = screen.getByRole("textbox", { name: "App 1 command" });
  vi.useFakeTimers();
  try {
    fireEvent.change(input, { target: { value: "missing -n" } });
    await act(async () => { vi.advanceTimersByTime(500); });
    expect(api.calls.filter(c => c.name === "appCommandCheck")).toEqual([]);
    expect(input).not.toHaveAttribute("aria-describedby");
    fireEvent.change(screen.getByRole("textbox", { name: "App 1 name" }), { target: { value: "Editor" } });
    await act(async () => { fireEvent.blur(input); });
    await act(async () => { vi.advanceTimersByTime(300); });
    expect(api.calls.filter(c => c.name === "appCommandCheck")).toEqual([{ name: "appCommandCheck", args: ["missing"] }]);
    expect(input).toHaveAccessibleDescription(/Not found on PATH/);
  } finally { vi.useRealTimers(); }
});

// S-SE-10
it("PATH checks debounce typing, ignore stale answers and skip empty commands", async () => {
  const api = new FakeApi();
  api.seed.settings.general = { ...api.seed.settings.general, open_in: [{ id: "vscode", label: "VS Code", program: "code", args: ["{path}"] }] };
  const check = vi.fn<(command: string) => Promise<boolean>>().mockResolvedValue(true);
  api.appCommandCheck = check;
  renderWithApi(<SettingsPage initialSection="general" />, api);
  const input = await screen.findByRole("textbox", { name: "App 1 command" });
  await waitFor(() => expect(check).toHaveBeenCalledWith("code"));
  vi.useFakeTimers();
  try {
    check.mockClear();
    let release!: (value: boolean) => void;
    check.mockImplementationOnce(() => new Promise(resolve => { release = resolve; }));
    fireEvent.change(input, { target: { value: "slow" } });
    await act(async () => vi.advanceTimersByTime(299));
    expect(check).not.toHaveBeenCalled();
    await act(async () => vi.advanceTimersByTime(1));
    expect(check).toHaveBeenCalledWith("slow");
    fireEvent.change(input, { target: { value: "cursor -n" } });
    await act(async () => { vi.advanceTimersByTime(300); });
    expect(check).toHaveBeenLastCalledWith("cursor");
    await act(async () => release(false));
    expect(input).not.toHaveAttribute("aria-describedby");
    check.mockResolvedValueOnce(false);
    fireEvent.change(input, { target: { value: "missing" } });
    await act(async () => { vi.advanceTimersByTime(300); });
    expect(input).toHaveAccessibleDescription(/Not found on PATH/);
    check.mockClear();
    fireEvent.change(input, { target: { value: "   " } });
    await act(async () => { vi.advanceTimersByTime(500); });
    expect(check).not.toHaveBeenCalled();
    expect(input).not.toHaveAttribute("aria-describedby");
  } finally { vi.useRealTimers(); }
});

// S-SE-10
it("PATH warnings check loaded commands and presets, describe the input and do not block saving", async () => {
  const api = new FakeApi();
  api.seed.settings.general = { ...api.seed.settings.general, open_in: [{ id: "custom-1", label: "Editor", program: "missing", args: ["{path}"] }] };
  const { user } = renderWithApi(<SettingsPage initialSection="general" />, api);
  const command = await screen.findByRole("textbox", { name: "App 1 command" });
  const warning = await screen.findByText("Not found on PATH. Agent Console cannot open this app until the command resolves.");
  expect(command).toHaveAttribute("aria-describedby", warning.id);
  expect(warning.querySelector("svg")).not.toBeNull();
  await user.clear(command);
  await user.type(command, '"C:\\Unknown Editor\\app.exe" -n');
  await user.tab();
  await waitFor(() => expect(lastGeneral(api).general.open_in[0]?.program).toBe("C:\\Unknown Editor\\app.exe"));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "appCommandCheck", args: ["C:\\Unknown Editor\\app.exe"] }));
  await user.click(screen.getByRole("button", { name: "Add Zed" }));
  await waitFor(() => expect(screen.getByRole("textbox", { name: "App 2 command" })).toHaveAccessibleDescription(/Not found on PATH/));
  await user.clear(command);
  await user.type(command, "code -n");
  await waitFor(() => expect(command).not.toHaveAttribute("aria-describedby"));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "appCommandCheck", args: ["code"] }));
});

it("S-SE-10 app rows use stylesheet layout and their own action group", async () => {
  const { user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.click(await screen.findByRole("button", { name: "Add custom app" }));
  const row = screen.getByRole("textbox", { name: "App 1 name" }).closest("li")!;
  expect(row).not.toHaveAttribute("style");
  expect(row.querySelector(".open-in-row-actions")).not.toBeNull();
});

// S-SE-10
it.each(["App 1 name", "App 1 command"])("S-SE-10 custom drafts require both fields when only %s is filled", async field => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.click(await screen.findByRole("button", { name: "Add custom app" }));
  await user.type(screen.getByRole("textbox", { name: field }), "Editor");
  await user.tab();
  expect(screen.getByRole("alert")).toHaveTextContent("Name and command are required");
  expect(screen.getByRole("alert").querySelector("svg")).not.toBeNull();
  const row = screen.getByRole("textbox", { name: field }).closest("li")!;
  expect(row).not.toHaveAttribute("style");
  expect(screen.getByRole("alert")).not.toHaveAttribute("style");
  expect(row.querySelector(".open-in-row-actions")).not.toBeNull();
  expect(api.calls.filter(c => c.name === "settingsSet")).toHaveLength(0);
});

// S-SE-10
it.each([
  ["code -n", "code", ["-n", "{path}"]],
  ['"C:\\Program Files\\X\\x.exe" -n', "C:\\Program Files\\X\\x.exe", ["-n", "{path}"]],
])("S-SE-10 command %s saves terminal arguments and round-trips", async (command, program, args) => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.click(await screen.findByRole("button", { name: "Add custom app" }));
  await user.type(screen.getByRole("textbox", { name: "App 1 name" }), "Editor");
  const input = screen.getByRole("textbox", { name: "App 1 command" });
  await user.type(input, command as string);
  await user.tab();
  await waitFor(() => expect(lastGeneral(api).general.open_in[0]).toMatchObject({ program, args }));
  await waitFor(() => expect(input).toHaveValue(command));
});

// S-SE-10
it("S-SE-10 move down swaps saved apps with disabled boundary buttons and no native titles", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.click(await screen.findByRole("button", { name: "Add VS Code" }));
  await user.click(screen.getByRole("button", { name: "Add Cursor" }));
  expect(screen.getByRole("button", { name: "Move VS Code up" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Move Cursor down" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Remove VS Code" })).not.toHaveAttribute("title");
  await user.click(screen.getByRole("button", { name: "Move VS Code down" }));
  await waitFor(() => expect(lastGeneral(api).general.open_in.map(a => a.id)).toEqual(["cursor", "vscode"]));
});
const lastGeneral = (api: FakeApi) => api.calls.filter(c => c.name === "settingsSet" && "general" in (c.args[0] as object)).at(-1)?.args[0] as { general: { open_in: { id: string; label: string; program: string; args: string[] }[]; confirm_delete_worktree: boolean } };

// S-SE-10
it("S-SE-10 removing a draft during its pending blur save removes the saved app too", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.click(await screen.findByRole("button", { name: "Add custom app" }));
  const save = api.settingsSet.bind(api);
  let release!: () => void;
  let started = false;
  const pending = new Promise<void>(resolve => { release = resolve; });
  api.settingsSet = async patch => { started = true; await pending; return save(patch); };
  await user.type(screen.getByRole("textbox", { name: "App 1 name" }), "Fleet");
  await user.type(screen.getByRole("textbox", { name: "App 1 command" }), "fleet");
  await user.tab();
  expect(started).toBe(true);
  await user.click(screen.getByRole("button", { name: "Remove New app" }));
  await act(async () => release());
  await waitFor(() => expect(lastGeneral(api).general.open_in).toEqual([]));
  expect((await api.settingsGet()).general.open_in).toEqual([]);
  expect(screen.queryByRole("textbox", { name: "App 1 name" })).toBeNull();
  expect(screen.queryByDisplayValue("Fleet")).toBeNull();
});

it("S-SE-10 another row keeps unblurred command text when a pending save answers", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.click(await screen.findByRole("button", { name: "Add VS Code" }));
  await user.click(screen.getByRole("button", { name: "Add Cursor" }));
  const save = api.settingsSet.bind(api);
  let release!: () => void;
  let started = false;
  const pending = new Promise<void>(resolve => { release = resolve; });
  api.settingsSet = async patch => { started = true; await pending; return save(patch); };
  const first = screen.getByRole("textbox", { name: "App 1 command" });
  await user.clear(first);
  await user.type(first, "code -n");
  await user.tab();
  expect(started).toBe(true);
  const second = screen.getByRole("textbox", { name: "App 2 command" });
  await user.clear(second);
  await user.type(second, "cursor --new-window");
  await act(async () => release());
  await waitFor(() => expect(lastGeneral(api).general.open_in[0]).toMatchObject({ args: ["-n", "{path}"] }));
  expect(second).toHaveFocus();
  expect(second).toHaveValue("cursor --new-window");
  expect((await api.settingsGet()).general.open_in[1]).toMatchObject({ program: "cursor", args: ["{path}"] });
});

it("S-SE-10 a new draft survives an old removed draft's pending save", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.click(await screen.findByRole("button", { name: "Add custom app" }));
  const save = api.settingsSet.bind(api);
  let release!: () => void;
  let started = false;
  const pending = new Promise<void>(resolve => { release = resolve; });
  api.settingsSet = async patch => { started = true; await pending; return save(patch); };
  await user.type(screen.getByRole("textbox", { name: "App 1 name" }), "Fleet");
  await user.type(screen.getByRole("textbox", { name: "App 1 command" }), "fleet");
  await user.tab();
  expect(started).toBe(true);
  await user.click(screen.getByRole("button", { name: "Remove New app" }));
  await user.click(screen.getByRole("button", { name: "Add custom app" }));
  await user.type(screen.getByRole("textbox", { name: "App 1 name" }), "New editor");
  await act(async () => release());
  await waitFor(() => expect(lastGeneral(api).general.open_in).toEqual([]));
  expect((await api.settingsGet()).general.open_in).toEqual([]);
  expect(screen.getByRole("textbox", { name: "App 1 name" })).toHaveValue("New editor");
  expect(screen.getByRole("textbox", { name: "App 1 command" })).toHaveValue("");
  expect(screen.queryByDisplayValue("Fleet")).toBeNull();
});

it("S-SE-10 remove and re-add follows saved order; drafts stay last with moves disabled", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.click(await screen.findByRole("button", { name: "Add VS Code" }));
  await user.click(screen.getByRole("button", { name: "Add Cursor" }));
  await user.click(screen.getByRole("button", { name: "Move VS Code down" }));
  await user.click(screen.getByRole("button", { name: "Remove Cursor" }));
  await user.click(screen.getByRole("button", { name: "Add Cursor" }));
  expect(screen.getAllByRole("textbox").filter(el => el.getAttribute("aria-label")?.endsWith("name")).map(el => (el as HTMLInputElement).value)).toEqual(lastGeneral(api).general.open_in.map(a => a.label));
  await user.click(screen.getByRole("button", { name: "Add custom app" }));
  expect(screen.getByRole("button", { name: "Move New app up" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Move New app down" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Move Cursor down" })).toBeDisabled();
});

it("S-SE-10 pending blur edit survives a queued move and confirmation write", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.click(await screen.findByRole("button", { name: "Add VS Code" }));
  await user.click(screen.getByRole("button", { name: "Add Cursor" }));
  const save = api.settingsSet.bind(api);
  let release!: () => void;
  const pending = new Promise<void>(resolve => { release = resolve; });
  api.settingsSet = async patch => { await pending; return save(patch); };
  const command = screen.getByRole("textbox", { name: "App 1 command" });
  await user.clear(command);
  await user.type(command, "code -n");
  await user.click(screen.getByRole("button", { name: "Move VS Code down" }));
  await user.click(screen.getByRole("switch", { name: "Deleting a worktree" }));
  await act(async () => release());
  await waitFor(() => expect(lastGeneral(api).general.open_in.map(a => a.id)).toEqual(["cursor", "vscode"]));
  expect(lastGeneral(api).general.open_in[1]).toMatchObject({ program: "code", args: ["-n", "{path}"] });
  expect(lastGeneral(api).general.confirm_delete_worktree).toBe(false);
});

// S-SE-10
it("S-SE-10 confirmation switches write the whole general block", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.click(await screen.findByRole("switch", { name: "Deleting a worktree" }));
  expect(lastGeneral(api).general).toEqual({ confirm_close_running: true, confirm_delete_worktree: false, open_in: [], open_in_default: null });
});

// S-SE-10
it("S-SE-10 presets add an app once, a custom app is editable, apps can be removed", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.click(await screen.findByRole("button", { name: "Add VS Code" }));
  await waitFor(() => expect(lastGeneral(api).general.open_in).toEqual([{ id: "vscode", label: "VS Code", program: "code", args: ["{path}"] }]));
  expect(await screen.findByRole("button", { name: "Add VS Code" })).toBeDisabled();
  await user.click(screen.getByRole("button", { name: "Add custom app" }));
  const name = await screen.findByRole("textbox", { name: "App 2 name" });
  await user.type(name, "Fleet");
  await user.type(screen.getByRole("textbox", { name: "App 2 command" }), "fleet");
  await user.tab();
  await waitFor(() => expect(lastGeneral(api).general.open_in[1]).toMatchObject({ label: "Fleet", program: "fleet", args: ["{path}"] }));
  await user.click(screen.getByRole("button", { name: "Remove VS Code" }));
  await waitFor(() => expect(lastGeneral(api).general.open_in.map(a => a.label)).toEqual(["Fleet"]));
});

// S-SE-10
it("S-SE-10 at 8 apps nothing more can be added; every row has a description", async () => {
  const api = new FakeApi();
  api.seed.settings.general = { ...api.seed.settings.general, open_in: Array.from({ length: 8 }, (_, i) => ({ id: `a${i}`, label: `App ${i}`, program: `app${i}`, args: ["{path}"] })) };
  const { container } = renderWithApi(<SettingsPage initialSection="general" />, api);
  expect(await screen.findByRole("button", { name: "Add custom app" })).toBeDisabled();
  for (const entry of pane.entries) {
    expect(entry.descKey, entry.id).toBeTruthy();
    expect(within(container.querySelector(`[data-settings-section="${entry.id}"]`) as HTMLElement).getByText((_, el) => el?.classList.contains("settings-description") ?? false), entry.id).toBeTruthy();
  }
});
