import { act, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { CreateSessionInput } from "../../bindings/CreateSessionInput";
import type { Session } from "../../bindings/Session";
import { setLanguage } from "../../i18n";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { mkSession } from "../../test/factories";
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
  await user.click(screen.getByRole("radio", { name: "Terminal" }));
  await user.click(screen.getByRole("button", { name: "Create" }));
  expect(lastCreate(api)).toMatchObject({ mode: "terminal", team: true });
  expect(api.calls.filter(c => c.name === "settingsSet").map(c => c.args[0])).toEqual([{ default_mode: "terminal" }]);
});

// ---- M10-T19 (red tests, written before the code): the second-team warning of S-TEAM-14 ----
// The dialog decides from `useSessions` alone, and `openDialog()` loads none: a test puts the leads of project b there.
// A team is running when its lead is in CAN_SLEEP (starting, working, needs_permission, waiting_input) and either the lead
// is busy or at least one worker is in CAN_SLEEP too (G30).

const lead = (id: string, partial: Partial<Session> = {}) =>
  mkSession({ id, project_id: "b", title: `Nhóm ${id}`, state: "working", team: { role: "lead" }, ...partial });
const worker = (id: string, leadId: string, partial: Partial<Session> = {}) =>
  mkSession({ id, project_id: "b", title: `Việc ${id}`, state: "working", team: { role: "worker", lead_id: leadId }, ...partial });
const put = (...sessions: Session[]) => act(() => { for (const s of sessions) useSessions.getState().upsert(s); });
/** The team's live region in the form body; the resource warning lives separately in the footer. */
function region() {
  const live = screen.queryAllByRole("status").find(el => el.closest(".cw-body")) ?? null;
  expect(live, "a role=status region in the dialog").not.toBeNull();
  return live!;
}
const warns = (n: number) => expect(region()).toHaveTextContent(`Dự án này đang có ${n} nhóm khác chạy`);
const silent = () => expect(screen.queryByText(/nhóm khác chạy/)).toBeNull();
type Harness = Awaited<ReturnType<typeof openDialog>>;
const tick = ({ user }: Harness) => user.click(teamCheckbox());

// S-TEAM-14
test("second_team_in_project_warns", async () => {
  const { api, user } = await openDialog();
  put(lead("s-wait", { title: "UAT-95 làm tròn tiền" }));
  silent(); // the box is not ticked
  await user.click(teamCheckbox());
  warns(1);
  await user.click(teamCheckbox());
  silent();
  await user.click(teamCheckbox());
  warns(1);
  await user.click(screen.getByRole("button", { name: "Tạo" })); // a warning, not a block
  await waitFor(() => expect(api.calls.some(c => c.name === "sessionCreate")).toBe(true));
  expect(lastCreate(api)).toMatchObject({ project_id: "b", team: true });
});

// S-TEAM-14. The rows that expect nothing end with a control (a running lead of this project is added and warns), so they
// are red until the warning exists instead of passing on its absence.
test.each([
  ["the box is off: a running team warns only once the box is ticked", async (h: Harness) => {
    put(lead("l1"));
    silent();
    await tick(h);
    warns(1);
  }],
  ["the box is on, the running lead is in another project: nothing", async (h: Harness) => {
    put(lead("l1", { project_id: "a" }));
    await tick(h);
    silent();
    put(lead("l2"));
    warns(1);
  }],
  ["the box is on, the leads of this project are asleep or done: nothing", async (h: Harness) => {
    put(lead("l1", { state: "sleeping" }), worker("w1", "l1"), lead("l2", { state: "done" }));
    await tick(h);
    silent();
    put(lead("l3"));
    warns(1);
  }],
  ["the box is on, an idle lead has no live worker: nothing", async (h: Harness) => {
    put(lead("l1", { state: "waiting_input" }), worker("w1", "l1", { state: "done" }), worker("w2", "l1", { state: "sleeping" }), worker("w3", "l1", { state: "error" }));
    await tick(h);
    silent();
    put(lead("l2"));
    warns(1); // l1 is not a running team: only l2 counts
  }],
  ["the box is on, an idle lead has a waiting worker: one team", async (h: Harness) => {
    put(lead("l1", { state: "waiting_input" }), worker("w1", "l1", { state: "waiting_input" }));
    await tick(h);
    warns(1);
  }],
  ["the box is on, a running lead: one team", async (h: Harness) => {
    put(lead("l1"));
    await tick(h);
    warns(1);
  }],
  ["the box is on, two running leads: two teams", async (h: Harness) => {
    put(lead("l1"), lead("l2", { state: "starting" }));
    await tick(h);
    warns(2);
  }],
  ["Blank Terminal hides the box and the warning goes with it", async (h: Harness) => {
    put(lead("l1"));
    await tick(h);
    warns(1);
    await h.user.selectOptions(screen.getByLabelText("Agent"), "blank");
    expect(screen.queryByRole("checkbox", { name: "Nhóm agent" })).toBeNull();
    silent();
    await h.user.selectOptions(screen.getByLabelText("Agent"), "claude");
    silent(); // the box starts unticked again
    await tick(h);
    warns(1);
  }],
  ["a project without a team has nothing to warn about, and the warning comes back with the project", async (h: Harness) => {
    put(lead("l1"));
    await tick(h);
    warns(1);
    await h.user.selectOptions(screen.getByLabelText("Dự án"), "a");
    silent();
    await h.user.selectOptions(screen.getByLabelText("Dự án"), "b");
    warns(1);
  }],
] as [string, (h: Harness) => Promise<void>][])("second_team_warning_only_with_checkbox_and_running_team: %s", async (_name, run) => run(await openDialog()));

const sheets = import.meta.glob("../../**/*.css", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
/** Every declaration of the rules that name a class of `el` or of what is inside it (icons left out: `.i` is shared by all of them). */
function styleOf(el: Element): string {
  const names = new Set([el, ...el.querySelectorAll("*")].filter(node => !node.closest("svg")).flatMap(node => [...node.classList]));
  const out: string[] = [];
  for (const [, selectors, body] of Object.values(sheets).join("\n").replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const last = selectors!.split(",").map(selector => selector.trim().split(/[\s>+~]+/).at(-1)!);
    if (last.some(compound => !compound.includes(":") && [...names].some(name => new RegExp(`\\.${name}(?![\\w-])`).test(compound)))) out.push(body!);
  }
  return out.join(";");
}

// S-TEAM-14
test("second_team_warning_is_a_polite_status_and_does_not_block", async () => {
  const { api, user } = await openDialog();
  put(lead("l1"));
  const checkbox = teamCheckbox();
  const hintId = checkbox.getAttribute("aria-describedby")!;
  // the live region is there before there is anything to say: a node that arrives with its text is not reliably announced
  const live = region();
  expect(live).toBeEmptyDOMElement();
  await user.click(checkbox);
  expect(region()).toBe(live); // the same region, its text changed
  warns(1);
  // an alert icon, in the warning colour: the text of an error is red and this is not one
  expect(String(live.querySelector("svg.i g")?.innerHTML)).toContain("m21.73 18");
  const style = styleOf(live);
  expect(style).toMatch(/color:\s*var\(--status-warning-text\)/);
  expect(style).not.toMatch(/--destructive/);
  // the box keeps its hint, the button stays enabled, and Ctrl+Enter still creates a team
  expect(checkbox.getAttribute("aria-describedby")!.split(" ")).toContain(hintId);
  expect(document.getElementById(hintId)).toHaveTextContent("Phiên này có thể chia việc");
  expect(screen.getByRole("button", { name: "Tạo" })).toBeEnabled();
  await user.keyboard("{Control>}{Enter}{/Control}");
  await waitFor(() => expect(api.calls.some(c => c.name === "sessionCreate")).toBe(true));
  expect(lastCreate(api)).toMatchObject({ team: true });
});

// S-TEAM-13
test("second_team_warning_makes_no_team_calls", async () => {
  const { api, user } = await openDialog();
  put(lead("l1"));
  await user.click(teamCheckbox());
  // control: the dialog does warn, from the sessions it already has…
  warns(1);
  // …and asked the core nothing about teams: a project with no team costs nothing (U7)
  expect(api.calls.filter(c => c.name.startsWith("team"))).toEqual([]);
});

// S-TEAM-14
test("english_and_plurals", async () => {
  const { user } = await openDialog();
  act(() => setLanguage("en"));
  put(lead("l1"));
  await user.click(screen.getByRole("checkbox", { name: "Agent team" }));
  expect(region()).toHaveTextContent("This project has 1 other team running");
  put(lead("l2"));
  expect(region()).toHaveTextContent("This project has 2 other teams running");
});
