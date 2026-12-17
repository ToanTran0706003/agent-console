import { act, fireEvent, screen } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { TeamView } from "../../bindings/TeamView";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { defaultSeed } from "../../ipc/seed";
import { useSettings } from "../../state/settings";
import { useTeam } from "../../state/team";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useHotkey } from "../../ui/hotkeys";
import { TeamHeader } from "./TeamHeader";

beforeEach(() => setLanguage("vi"));

function showBudget(patch: Partial<TeamView> = {}, escapeBinding?: string[], appEscape?: () => void) {
  const seed = defaultSeed();
  seed.settings.team.token_budget = 2_000_000;
  if (escapeBinding) seed.settings.shortcuts.bindings.escape = escapeBinding;
  seed.sessions.push(mkSession({ id: "lead", team: { role: "lead" } }));
  seed.transcripts.lead = [{ seq: 1, at: "2026-11-24T00:00:00Z", event: {
    type: "turn_completed", input_tokens: 1_200_000, output_tokens: 0, duration_ms: null, cost_usd: null,
  } }];
  const initial: TeamView = {
    lead_id: "lead", roster_state: "current", running: 0, per_session_limit: 4, queued: [], spawn_requests: [],
    tokens_used: 1_200_000, token_budget: 2_000_000, budget_custom: false, paused: false, ...patch,
  };
  function Header() {
    useHotkey("escape", () => appEscape?.(), { allowInInput: true });
    return <TeamHeader view={useTeam(s => s.byLead.lead) ?? initial} />;
  }
  const result = renderWithApi(<Header />, new FakeApi(seed));
  act(() => useSettings.getState().set(seed.settings));
  return result;
}

const edit = () => screen.getByRole("button", { name: "Sửa" });
const field = () => screen.getByRole("textbox", { name: "Ngân sách token" });
const save = () => screen.getByRole("button", { name: "Lưu" });

// S-TEAM-15
test("edit_budget_inline_and_save", async () => {
  const { api, user } = showBudget({ budget_custom: true });
  expect(screen.queryByText("Ngân sách: 1,2 triệu / 2 triệu token (60 %)")).toBeInTheDocument();
  const setBudget = vi.spyOn(api, "teamBudgetSet").mockRejectedValueOnce(new Error("Lỗi lưu thử nghiệm"));
  await user.click(edit());
  expect(field()).toHaveFocus();
  expect(field()).toHaveValue("2.000.000");
  for (const value of ["-1", "abc", "1.5", "1.0000000000000001", "9007199254740993"]) {
    fireEvent.change(field(), { target: { value } });
    expect(save()).toBeDisabled();
    expect(field()).toHaveAccessibleDescription(/Nhập số nguyên không âm\./);
    fireEvent.keyDown(field(), { key: "Enter" });
  }
  expect(setBudget).not.toHaveBeenCalled();

  fireEvent.change(field(), { target: { value: "2400000" } });
  await user.keyboard("{Enter}");
  const error = await screen.findByRole("alert");
  expect(error).toHaveTextContent("Đã xảy ra lỗi");
  expect(error).toHaveTextContent("Lỗi lưu thử nghiệm");
  expect(field()).toHaveValue("2400000");
  await user.click(save());
  expect(await screen.findByText("Ngân sách: 1,2 triệu / 2,4 triệu token (50 %)")).toBeInTheDocument();
  expect(edit()).toHaveFocus();
  expect(setBudget.mock.calls).toEqual([["lead", 2_400_000], ["lead", 2_400_000]]);
});

// S-TEAM-15
test("follow_default_option", async () => {
  const { api, user } = showBudget({ budget_custom: true, token_budget: 3_000_000 });
  expect(screen.queryByRole("button", { name: "Sửa" })).toBeInTheDocument();
  await user.click(edit());
  expect(screen.getByText("Ngân sách token", { selector: "label" })).toBeVisible();
  expect(field()).toHaveAccessibleDescription("Nhập 0 để bỏ giới hạn.");
  await user.click(screen.getByRole("checkbox", { name: "Theo cài đặt chung (2 triệu token)" }));
  expect(screen.queryByLabelText("Ngân sách token")).not.toBeInTheDocument();
  await user.click(save());
  expect(api.calls).toContainEqual({ name: "teamBudgetSet", args: ["lead", null] });
  expect(await screen.findByText("Ngân sách: 1,2 triệu / 2 triệu token (60 %)")).toBeInTheDocument();
  await user.click(edit());
  const followDefault = screen.getByRole("checkbox", { name: "Theo cài đặt chung (2 triệu token)" });
  expect(followDefault).toBeChecked();
  expect(followDefault).toHaveFocus();
  await user.click(followDefault);
  expect(field()).toBeEnabled();
});

// S-TEAM-15
test("zero_reads_unlimited", async () => {
  const { api, user } = showBudget({ budget_custom: true, token_budget: 0 });
  expect(screen.queryByText("Ngân sách: Không giới hạn")).toBeInTheDocument();
  await user.click(edit());
  expect(field()).toHaveValue("0");
  await user.click(save());
  expect(api.calls).toContainEqual({ name: "teamBudgetSet", args: ["lead", 0] });
});

// S-TEAM-15
test("paused_header_explains_resume", async () => {
  const { user } = showBudget({ token_budget: 1_000_000, budget_custom: true, paused: true });
  expect(screen.queryByText("Tăng ngân sách để chạy tiếp")).toBeInTheDocument();
  expect(screen.getByRole("status")).toHaveTextContent("Tăng ngân sách để chạy tiếp");
  await user.click(edit());
  const cluster = field().closest(".team-budget-editor");
  expect(cluster).toContainElement(save());
  expect(cluster).toContainElement(screen.getByRole("button", { name: "Huỷ" }));
  const status = screen.getByRole("status");
  expect(cluster?.nextElementSibling).toBe(status);
  expect(status.parentElement?.nextElementSibling).toBe(screen.getByRole("button", { name: "Dừng cả nhóm" }));
});

// S-TEAM-15
test("esc_cancels_during_ime_does_not", async () => {
  const { api, user } = showBudget({ budget_custom: true });
  expect(screen.queryByRole("button", { name: "Sửa" })).toBeInTheDocument();
  await user.click(edit());
  for (const key of ["Enter", "Escape"]) {
    fireEvent.keyDown(field(), { key, isComposing: true });
    fireEvent.keyDown(field(), { key, keyCode: 229 });
  }
  expect(field()).toHaveFocus();
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("textbox", { name: "Ngân sách token" })).not.toBeInTheDocument();
  expect(edit()).toHaveFocus();
  expect(api.calls).not.toContainEqual(expect.objectContaining({ name: "teamBudgetSet" }));
});

// S-TEAM-15
test.each([["disabled", []], ["remapped", ["Ctrl+J"]]] as const)("physical_escape_cancels_when_app_escape_is_%s", async (_name, binding) => {
  const { api, user } = showBudget({ budget_custom: true }, [...binding]);
  await user.click(edit());
  await user.keyboard("{Escape}");
  expect(edit()).toHaveFocus();
  expect(api.calls).not.toContainEqual(expect.objectContaining({ name: "teamBudgetSet" }));
});

// S-TEAM-15
test("editor_escape_does_not_reach_the_app_shortcut", async () => {
  const appEscape = vi.fn();
  const { user } = showBudget({ budget_custom: true }, undefined, appEscape);
  await user.click(edit());
  fireEvent.keyDown(screen.getByRole("button", { name: "Dừng cả nhóm" }), { key: "Escape" });
  expect(appEscape).toHaveBeenCalledOnce();
  expect(field()).toBeInTheDocument();
  await user.keyboard("{Escape}");
  expect(edit()).toHaveFocus();
  expect(appEscape).toHaveBeenCalledOnce();
});

// S-TEAM-15
test.each([
  ["vi", "Sửa", "Ngân sách token", "Lưu", "100.000", "200.000", "200,000"],
  ["en", "Edit", "Token budget", "Save", "100,000", "200,000", "200.000"],
] as const)("budget_accepts_grouped_and_plain_digits_in_%s", async (lang, editLabel, fieldLabel, saveLabel, formatted, grouped, wrongSeparator) => {
  setLanguage(lang);
  const { api, user } = showBudget({ budget_custom: true, token_budget: 100_000 });
  const setBudget = vi.spyOn(api, "teamBudgetSet");
  const editBudget = () => screen.getByRole("button", { name: editLabel });
  await user.click(editBudget());
  const input = screen.getByLabelText(fieldLabel);
  const saveBudget = screen.getByRole("button", { name: saveLabel });
  expect(input).toHaveValue(formatted);
  expect(input).toHaveFocus();
  fireEvent.change(input, { target: { value: wrongSeparator } });
  expect(saveBudget).toBeDisabled();
  fireEvent.change(input, { target: { value: grouped } });
  await user.click(saveBudget);
  expect(setBudget).toHaveBeenLastCalledWith("lead", 200_000);

  await user.click(editBudget());
  fireEvent.change(screen.getByLabelText(fieldLabel), { target: { value: "300000" } });
  await user.keyboard("{Enter}");
  expect(setBudget).toHaveBeenLastCalledWith("lead", 300_000);
});

// S-TEAM-15
test("english_budget_plural_follows_the_limit", async () => {
  setLanguage("en");
  const { user } = showBudget({ budget_custom: true, tokens_used: 0, token_budget: 1 });
  const initial = screen.queryByText("Budget: 0 / 1 token (0%)");
  expect(initial).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Edit" }));
  expect(screen.getByRole("checkbox", { name: "Follow global settings (2 million tokens)" })).toBeVisible();
  expect(screen.getByLabelText("Token budget")).toHaveAccessibleDescription("Enter 0 for no limit.");
});

// S-TEAM-15
test.each([
  [1_960_000, "Ngân sách: 1,96 triệu / 2 triệu token (98 %)"],
  [1_999_999, "Ngân sách: 1,999999 triệu / 2 triệu token (99 %)"],
])("rounded_usage_below_the_limit_stays_distinct (%s)", (tokens_used, expected) => {
  showBudget({ tokens_used });
  expect(screen.queryByText(expected)).toBeInTheDocument();
});
