import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage, t } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { useUi } from "../../../../state/ui";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../SettingsPage";

beforeEach(() => setLanguage("en"));
const writes = (api: FakeApi) => api.calls.filter(c => c.name === "settingsSet");
const settle = () => act(async () => { await Promise.resolve(); await Promise.resolve(); });
const commitCard = () => screen.findByRole("group", { name: "Commit message recipe" });
const stored = (api: FakeApi) => api.seed.settings.source_control.recipes;

// S-SE-12
it("segmented controls save the entire source control block and retain recipes", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="git" />);
  await user.click(await screen.findByRole("radio", { name: "Staged first" }));
  await waitFor(() => expect(api.seed.settings.source_control.group_order).toBe("staged_first"));
  await user.click(screen.getByRole("radio", { name: "Branch upstream" }));
  await waitFor(() => expect(api.seed.settings.source_control.compare_base).toBe("upstream"));
  expect(writes(api).at(-1)?.args[0]).toEqual({ source_control: api.seed.settings.source_control });
  expect(api.seed.settings.source_control.recipes.branch_name.template).toBe("{basePrompt}");
});

// S-VI-12, S-SE-1
it("git_templates_save_on_blur: a valid template saves on blur and on Enter, and the Save button is gone", async () => {
  const { api } = renderWithApi(<SettingsPage initialSection="git" />);
  const card = await commitCard();
  expect(within(card).queryByRole("button", { name: "Save" })).toBeNull();
  expect(within(card).queryByRole("button", { name: "Discard" })).toBeNull();
  expect(within(card).queryByText(/Unsaved changes/)).toBeNull();
  const box = within(card).getByRole("textbox", { name: "Command template" });
  fireEvent.change(box, { target: { value: "msg {stagedPatch}" } });
  expect(writes(api)).toHaveLength(0);
  fireEvent.blur(box);
  await waitFor(() => expect(stored(api).commit_message.template).toBe("msg {stagedPatch}"));
  expect(writes(api)).toHaveLength(1);
  // The whole block is written, and only this recipe's template differs from what was stored.
  expect(writes(api)[0]!.args[0]).toEqual({ source_control: api.seed.settings.source_control });
  expect(stored(api).branch_name.template).toBe("{basePrompt}");
  fireEvent.change(box, { target: { value: "second" } });
  // Enter is consumed by the save; it does not also add a line.
  expect(fireEvent.keyDown(box, { key: "Enter" })).toBe(false);
  await waitFor(() => expect(stored(api).commit_message.template).toBe("second"));
  expect(writes(api)).toHaveLength(2);
});

// S-SE-1: Shift+Enter is a new line in the textarea; an IME's Enter only confirms its composition.
it("Shift+Enter adds a line and an IME Enter confirms the composition; neither saves", async () => {
  const { api } = renderWithApi(<SettingsPage initialSection="git" />);
  const box = within(await commitCard()).getByRole("textbox", { name: "Command template" });
  fireEvent.change(box, { target: { value: "line one" } });
  expect(fireEvent.keyDown(box, { key: "Enter", shiftKey: true })).toBe(true);
  expect(fireEvent.keyDown(box, { key: "Enter", isComposing: true })).toBe(true);
  expect(fireEvent.keyDown(box, { key: "Enter", keyCode: 229 })).toBe(true);
  await settle();
  expect(writes(api)).toHaveLength(0);
  expect(stored(api).commit_message.template).toBe("{basePrompt}");
  expect(box).toHaveValue("line one");
  // The same text saves on a plain Enter, so the three keys above were refused for their own sake.
  fireEvent.keyDown(box, { key: "Enter" });
  await waitFor(() => expect(stored(api).commit_message.template).toBe("line one"));
  expect(writes(api)).toHaveLength(1);
});

// S-SE-1
it("a blur right after Enter writes once, and a blur with nothing changed writes nothing", async () => {
  const { api } = renderWithApi(<SettingsPage initialSection="git" />);
  const box = within(await commitCard()).getByRole("textbox", { name: "Command template" });
  fireEvent.blur(box);
  await settle();
  expect(writes(api)).toHaveLength(0);
  fireEvent.change(box, { target: { value: "once" } });
  fireEvent.keyDown(box, { key: "Enter" });
  fireEvent.blur(box);
  await waitFor(() => expect(stored(api).commit_message.template).toBe("once"));
  fireEvent.blur(box);
  await settle();
  expect(writes(api)).toHaveLength(1);
});

// S-SE-1: the agent is a choice, so it saves on change; the arguments save like the template.
it("the agent saves on change and the arguments on blur or Enter", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="git" />);
  const card = await commitCard();
  await user.selectOptions(within(card).getByRole("combobox", { name: "Agent" }), "claude");
  await waitFor(() => expect(stored(api).commit_message.agent).toBe("claude"));
  const args = within(card).getByRole("textbox", { name: "Arguments" });
  fireEvent.change(args, { target: { value: "--model sonnet" } });
  fireEvent.blur(args);
  await waitFor(() => expect(stored(api).commit_message.args).toBe("--model sonnet"));
  fireEvent.change(args, { target: { value: "--model opus" } });
  fireEvent.keyDown(args, { key: "Enter" });
  await waitFor(() => expect(stored(api).commit_message.args).toBe("--model opus"));
  expect(stored(api).commit_message).toEqual({ agent: "claude", args: "--model opus", template: "{basePrompt}" });
  expect(writes(api)).toHaveLength(3);
});

// S-SE-12, S-SE-1
it("advanced template: chips insert at the caret without writing, and blur saves it", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="git" />);
  const toggle = await screen.findByRole("button", { name: "Advanced", expanded: false });
  expect(toggle).toHaveClass("settings-disclosure-toggle");
  expect(toggle).not.toHaveClass("btn");
  await user.click(toggle);
  expect(toggle).toHaveAttribute("aria-expanded", "true");
  const box = screen.getByRole("textbox", { name: "Branch naming prompt template" });
  fireEvent.change(box, { target: { value: "hello world" } });
  (box as HTMLTextAreaElement).setSelectionRange(6, 6);
  await user.click(screen.getAllByRole("button", { name: "Insert {firstPrompt}" })[0]!);
  expect(box).toHaveValue("hello {firstPrompt}world");
  expect(writes(api)).toHaveLength(0);
  const panel = box.closest(".settings-disclosure-body") as HTMLElement;
  expect(within(panel).queryByRole("button", { name: "Save" })).toBeNull();
  expect(within(panel).queryByRole("button", { name: "Discard" })).toBeNull();
  fireEvent.blur(box);
  await waitFor(() => expect(stored(api).branch_name.template).toBe("hello {firstPrompt}world"));
  expect(writes(api)).toHaveLength(1);
});

// S-SE-12, S-SE-1
it("two recipe cards and another control save without overwriting a newer block value", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="git" />);
  const card = await commitCard();
  await user.selectOptions(within(card).getByRole("combobox", { name: "Agent" }), "claude");
  const args = within(card).getByRole("textbox", { name: "Arguments" });
  fireEvent.change(args, { target: { value: "--model sonnet" } });
  fireEvent.blur(args);
  const box = within(card).getByRole("textbox", { name: "Command template" });
  await user.click(within(card).getByRole("button", { name: "Insert {stagedPatch}" }));
  // Another control saves the block while the template draft is still open.
  await user.click(screen.getByRole("radio", { name: "Staged first" }));
  fireEvent.blur(box);
  await waitFor(() => expect(stored(api).commit_message).toEqual({ agent: "claude", args: "--model sonnet", template: "{basePrompt}{stagedPatch}" }));
  expect(api.seed.settings.source_control.group_order).toBe("staged_first");
  await user.click(screen.getByRole("switch", { name: "Show Source Control AI actions" }));
  await waitFor(() => expect(screen.queryByRole("group", { name: "Commit message recipe" })).toBeNull());
  expect(api.seed.settings.source_control.ai_enabled).toBe(false);
  expect(stored(api).commit_message.template).toBe("{basePrompt}{stagedPatch}");
});

// S-SE-12, S-SE-1
it("a refused save keeps the draft and the error; Enter retries and clears the error", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="git" />);
  await user.click(await screen.findByRole("button", { name: "Advanced", expanded: false }));
  const box = screen.getByRole("textbox", { name: "Branch naming prompt template" });
  fireEvent.change(box, { target: { value: "keep this draft" } });
  vi.spyOn(api, "settingsSet").mockRejectedValueOnce(new Error("cannot save settings"));
  fireEvent.blur(box);
  expect(await screen.findByRole("alert")).toHaveTextContent("cannot save settings");
  expect(box).toHaveValue("keep this draft");
  expect(stored(api).branch_name.template).toBe("{basePrompt}");
  fireEvent.keyDown(box, { key: "Enter" });
  await waitFor(() => expect(stored(api).branch_name.template).toBe("keep this draft"));
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
});

// S-SE-1, T15c: a pending save keeps the field focused, read-only and busy; it is never disabled.
it("while a write is held the field is read-only and busy, keeps focus, and a second Enter writes nothing", async () => {
  const { api } = renderWithApi(<SettingsPage initialSection="git" />);
  const box = within(await commitCard()).getByRole("textbox", { name: "Command template" });
  box.focus();
  fireEvent.change(box, { target: { value: "held" } });
  const real = api.settingsSet.bind(api);
  let release!: () => void;
  const spy = vi.spyOn(api, "settingsSet").mockImplementationOnce(patch => new Promise(resolve => { release = () => resolve(real(patch)); }));
  fireEvent.keyDown(box, { key: "Enter" });
  await waitFor(() => expect(box).toHaveAttribute("readonly"));
  expect(box).toHaveAttribute("aria-busy", "true");
  expect(box).not.toBeDisabled();
  expect(box).toHaveFocus();
  fireEvent.keyDown(box, { key: "Enter" });
  fireEvent.blur(box);
  expect(spy).toHaveBeenCalledTimes(1);
  release();
  await waitFor(() => expect(box).not.toHaveAttribute("readonly"));
  expect(stored(api).commit_message.template).toBe("held");
  expect(spy).toHaveBeenCalledTimes(1);
});

// S-SE-1: autosave takes away the deliberate Save click, so a value the core would refuse is never sent.
it("invalid_template_is_not_saved: a blank or too long template and too long arguments stay drafts with a message", async () => {
  const { api } = renderWithApi(<SettingsPage initialSection="git" />);
  const card = await commitCard();
  const box = within(card).getByRole("textbox", { name: "Command template" });
  const args = within(card).getByRole("textbox", { name: "Arguments" });
  fireEvent.change(box, { target: { value: "   " } });
  fireEvent.blur(box);
  expect(await within(card).findByRole("alert")).toHaveTextContent(t("settings.look18.templateRequired"));
  expect(box).toHaveAttribute("aria-invalid", "true");
  fireEvent.change(box, { target: { value: "x".repeat(8001) } });
  fireEvent.blur(box);
  await waitFor(() => expect(within(card).getByRole("alert")).toHaveTextContent(/at most 8,000 characters/));
  fireEvent.change(args, { target: { value: "y".repeat(2001) } });
  fireEvent.blur(args);
  await waitFor(() => expect(within(card).getAllByRole("alert").some(a => /at most 2,000 characters/.test(a.textContent ?? ""))).toBe(true));
  expect(writes(api)).toHaveLength(0);
  expect(box).toHaveValue("x".repeat(8001));
  expect(args).toHaveValue("y".repeat(2001));
  fireEvent.change(box, { target: { value: "ok {basePrompt}" } });
  fireEvent.blur(box);
  await waitFor(() => expect(stored(api).commit_message.template).toBe("ok {basePrompt}"));
  fireEvent.change(args, { target: { value: "--ok" } });
  fireEvent.blur(args);
  await waitFor(() => expect(stored(api).commit_message.args).toBe("--ok"));
  await waitFor(() => expect(within(card).queryByRole("alert")).toBeNull());
});

// S-VI-8, S-VI-12: the base branch has one name, and "Tên nhánh" titles one thing.
it("git_pane_names_the_base_branch_once: the vi pane has one 'Tên nhánh' title and no 'nhánh chính'", async () => {
  setLanguage("vi");
  const { container } = renderWithApi(<SettingsPage initialSection="git" />);
  await screen.findByText("Nhánh gốc để so sánh");
  expect(screen.getAllByText("Tên nhánh")).toHaveLength(1);
  expect(container.textContent ?? "").not.toMatch(/nhánh chính/i);
});

// S-SE-12: agents.20 / chat.23 share one switch; chat.23a remains skipped.
it("the agents naming switch saves auto_name_session", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="agents" />);
  await user.click(await screen.findByRole("switch", { name: "Name sessions from the first message" }));
  await waitFor(() => expect(api.seed.settings.source_control.auto_name_session).toBe(false));
});

// S-SE-12
it("search finds recipe fields and a deep link reveals the advanced template", async () => {
  const { user } = renderWithApi(<SettingsPage initialSection="git" />);
  await screen.findByRole("button", { name: "Advanced", expanded: false });
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "stagedPatch");
  expect(await screen.findByRole("option", { name: /Commit message.*template/i })).toBeInTheDocument();
  act(() => useUi.getState().openSettingsTarget({ pane: "git", sectionId: "git-auto-rename-branch-name-template" }));
  expect(await screen.findByRole("textbox", { name: "Branch naming prompt template" })).toBeVisible();
});
