import { act, screen } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { CreateSessionInput } from "../../bindings/CreateSessionInput";
import { setLanguage } from "../../i18n";
import { useProjects } from "../../state/projects";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { CreateWorktreeDialog } from "./CreateWorktreeDialog";

beforeEach(() => setLanguage("vi"));

async function openDialog() {
  const view = renderWithApi(<CreateWorktreeDialog />);
  await act(async () => {
    await useProjects.getState().load(view.api);
    useSettings.getState().set(await view.api.settingsGet());
    useUi.getState().openCreate({ projectId: "b" });
  });
  return view;
}

const teamCheckbox = () => screen.getByRole("checkbox", { name: "Nhóm agent" });
const lastCreate = (api: ReturnType<typeof renderWithApi>["api"]) =>
  api.calls.filter(c => c.name === "sessionCreate").at(-1)!.args[0] as CreateSessionInput;

test("team_checkbox_keeps_focus_when_toggled", async () => {
  const { user } = await openDialog();
  const checkbox = teamCheckbox();
  const hintId = checkbox.getAttribute("aria-describedby");
  act(() => checkbox.focus());
  await user.keyboard(" ");
  expect(checkbox).toHaveFocus();
  expect(checkbox).toBeChecked();
  expect(checkbox).toHaveAttribute("aria-describedby", hintId);
  expect(screen.queryByRole("tooltip")).toBeNull();
  await user.keyboard(" ");
  expect(checkbox).toHaveFocus();
  expect(checkbox).not.toBeChecked();
  expect(checkbox).toHaveAttribute("aria-describedby", hintId);
});

test("team_hint_shows_only_when_checked", async () => {
  const { user } = await openDialog();
  let checkbox = teamCheckbox();
  const hintText = "Phiên này có thể chia việc cho worker và sub-agent. Cả nhóm cùng dạng Chat hoặc Terminal.";
  const hintId = checkbox.getAttribute("aria-describedby")!;
  const hint = document.getElementById(hintId)!;
  expect(checkbox).not.toBeChecked();
  expect(checkbox).toHaveAccessibleDescription(hintText);
  // jsdom has no layout: verify the existing visually hidden utility instead of toBeVisible().
  expect(hint).toHaveClass("sr-only");
  expect(hint).not.toHaveClass("cw-help");
  expect(hint.parentElement).not.toHaveClass("cw-field");
  await user.hover(checkbox.closest("label")!);
  expect(await screen.findByRole("tooltip")).toHaveTextContent(hintText);
  await user.unhover(checkbox.closest("label")!);
  await user.click(checkbox);
  checkbox = teamCheckbox();
  expect(checkbox).toBeChecked();
  expect(checkbox).toHaveAttribute("aria-describedby", hintId);
  expect(checkbox).toHaveAccessibleDescription(hintText);
  expect(document.getElementById(hintId)).toHaveClass("cw-help");
  expect(document.getElementById(hintId)).not.toHaveClass("sr-only");
  expect(document.getElementById(hintId)).toBeVisible();
  expect(checkbox.closest(".tooltip-trigger")).not.toBeNull();
  await user.hover(checkbox.closest("label")!);
  expect(screen.queryByRole("tooltip")).toBeNull();
  await user.unhover(checkbox.closest("label")!);
  await user.click(checkbox);
  expect(document.getElementById(hintId)).toHaveClass("sr-only");
  checkbox = teamCheckbox();
  expect(document.getElementById(hintId)!.parentElement).not.toHaveClass("cw-field");
  expect(checkbox).toHaveAccessibleDescription(hintText);
});

// S-TEAM-1
test.each(["claude", "codex"] as const)("team_checkbox_sends_team_true (%s)", async agent => {
  const { api, user } = await openDialog();
  await user.selectOptions(screen.getByLabelText("Agent"), agent);
  const checkbox = teamCheckbox();
  expect(checkbox).not.toBeChecked();
  expect(checkbox).toHaveClass("checkbox");
  expect(checkbox.closest("label")).toHaveClass("cw-def", "cw-setdef");
  expect(checkbox).toHaveAccessibleDescription("Phiên này có thể chia việc cho worker và sub-agent. Cả nhóm cùng dạng Chat hoặc Terminal.");
  await user.click(checkbox);
  await user.type(screen.getByLabelText(/Tạo từ/), "team-work");
  await user.click(screen.getByRole("button", { name: "Tạo" }));
  expect(lastCreate(api)).toMatchObject({ agent, mode: "chat", team: true });
  const plans = api.calls.filter(c => c.name === "sessionBranchPlan");
  expect(plans.length).toBeGreaterThan(0);
  for (const call of plans) expect("team" in (call.args[0] as object)).toBe(false);
  expect(api.calls.some(c => c.name === "settingsSet")).toBe(false);
});

// S-TEAM-1
test("team_hidden_for_blank", async () => {
  const { api, user } = await openDialog();
  await user.click(teamCheckbox());
  await user.selectOptions(screen.getByLabelText("Agent"), "blank");
  expect(screen.queryByRole("checkbox", { name: "Nhóm agent" })).toBeNull();
  expect(screen.queryByText(/Phiên này có thể chia việc/)).toBeNull();
  await user.selectOptions(screen.getByLabelText("Agent"), "claude");
  expect(teamCheckbox()).not.toBeChecked();
  await user.click(teamCheckbox());
  await user.selectOptions(screen.getByLabelText("Agent"), "blank");
  await user.click(screen.getByRole("button", { name: "Tạo" }));
  expect(lastCreate(api)).toMatchObject({ agent: "blank", mode: "terminal" });
  expect("team" in lastCreate(api)).toBe(false);
});

// S-TEAM-13
test.each([false, true])("team_off_sends_no_team (toggle: %s)", async toggle => {
  const { api, user } = await openDialog();
  expect(teamCheckbox()).not.toBeChecked();
  if (toggle) {
    await user.click(teamCheckbox());
    await user.click(teamCheckbox());
  }
  await user.click(screen.getByRole("button", { name: "Tạo" }));
  expect("team" in lastCreate(api)).toBe(false);
});

// S-TEAM-1
test("team in Terminal form has translated label and hint", async () => {
  const { api, user } = await openDialog();
  act(() => setLanguage("en"));
  const checkbox = screen.getByRole("checkbox", { name: "Agent team" });
  expect(checkbox).toHaveAccessibleDescription("This session can hand work to workers and sub-agents. The whole team uses the same form, Chat or Terminal.");
  await user.click(checkbox);
  await user.click(screen.getByRole("tab", { name: "Terminal" }));
  await user.click(screen.getByRole("button", { name: "Create" }));
  expect(lastCreate(api)).toMatchObject({ mode: "terminal", team: true });
  expect(api.calls.filter(c => c.name === "settingsSet").map(c => c.args[0])).toEqual([{ default_mode: "terminal" }]);
});
