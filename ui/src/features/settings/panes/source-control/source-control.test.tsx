import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { useUi } from "../../../../state/ui";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../SettingsPage";

beforeEach(() => setLanguage("en"));
const writes = (api: FakeApi) => api.calls.filter(c => c.name === "settingsSet");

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

// S-SE-12
it("advanced template stays local until Save; Discard restores it; chips insert at the caret", async () => {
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
  expect(within(panel).getByRole("status")).toHaveTextContent("Unsaved changes");
  await user.click(within(panel).getByRole("button", { name: "Discard" }));
  expect(box).toHaveValue("{basePrompt}");
  fireEvent.change(box, { target: { value: "task {assistantMessage}" } });
  await user.click(within(panel).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(api.seed.settings.source_control.recipes.branch_name.template).toBe("task {assistantMessage}"));
  expect(within(panel).getByRole("status")).toHaveTextContent("Saved");
  expect(within(panel).getByRole("button", { name: "Save" })).toBeDisabled();
});

// S-SE-12
it("two recipe cards save agent, args and template without overwriting a newer block value", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="git" />);
  const card = await screen.findByRole("group", { name: "Commit message recipe" });
  expect(screen.getAllByRole("group", { name: /recipe$/ })).toHaveLength(2);
  expect(within(card).getAllByRole("option").map(o => o.textContent)).toEqual(["None", "Claude", "Codex"]);
  await user.selectOptions(within(card).getByRole("combobox", { name: "Agent" }), "claude");
  fireEvent.change(within(card).getByRole("textbox", { name: "Arguments" }), { target: { value: "--model sonnet" } });
  await user.click(within(card).getByRole("button", { name: "Insert {stagedPatch}" }));
  await user.click(screen.getByRole("radio", { name: "Staged first" }));
  await user.click(within(card).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(api.seed.settings.source_control.recipes.commit_message).toEqual({ agent: "claude", args: "--model sonnet", template: "{basePrompt}{stagedPatch}" }));
  expect(api.seed.settings.source_control.group_order).toBe("staged_first");
  await user.click(screen.getByRole("switch", { name: "Show Source Control AI actions" }));
  await waitFor(() => expect(screen.queryByRole("group", { name: "Commit message recipe" })).toBeNull());
  expect(api.seed.settings.source_control.ai_enabled).toBe(false);
});

// S-SE-12
it("save failures retain the template draft and show the backend error", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="git" />);
  await user.click(await screen.findByRole("button", { name: "Advanced", expanded: false }));
  const box = screen.getByRole("textbox", { name: "Branch naming prompt template" });
  fireEvent.change(box, { target: { value: "keep this draft" } });
  vi.spyOn(api, "settingsSet").mockRejectedValueOnce(new Error("cannot save settings"));
  await user.click(within(box.closest(".settings-disclosure-body") as HTMLElement).getByRole("button", { name: "Save" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("cannot save settings");
  expect(box).toHaveValue("keep this draft");
  expect(api.seed.settings.source_control.recipes.branch_name.template).toBe("{basePrompt}");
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
