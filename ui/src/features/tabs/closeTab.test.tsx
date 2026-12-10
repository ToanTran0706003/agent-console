import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import type { AgentKind } from "../../bindings/AgentKind";
import { t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { teamSeed } from "../../ipc/seed";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { wireStores } from "../../state/wire";
import { shareWorkspace } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { SessionTabs } from "./SessionTabs";

let off: (() => void) | undefined;
afterEach(() => { off?.(); off = undefined; });

async function strip(api = new FakeApi()) {
  shareWorkspace(api, api.sessions.map(session => session.id)); // one strip for every tab of these tests
  renderWithApi(<SessionTabs />, api);
  off = wireStores(api);
  await useSessions.getState().load(api);
  useSettings.getState().set(await api.settingsGet()); // the app reads them at startup: the switch of Settings › Chung is read from here
  return api;
}
/** Opens the sessions as clicks do: each one answered by the core before the next. */
const open = async (...ids: string[]) => {
  for (const id of ids) await act(async () => { useUi.getState().openSession(id); await new Promise(resolve => setTimeout(resolve, 0)); });
};
const tab = (id: string) => screen.queryAllByRole("tab").find(item => item.getAttribute("data-tab-session") === id) ?? null;
const cross = (id: string) => tab(id)!.querySelector(".session-tab-close")!;
const slept = (api: FakeApi) => api.calls.filter(call => call.name === "sessionSleep").map(call => call.args[0]);
const middle = (id: string) => fireEvent(tab(id)!, new MouseEvent("auxclick", { button: 1, bubbles: true, cancelable: true }));

// S-SH-4, S-SE-10: a turn in flight asks first; the tab stays until the answer is yes and the sleep has worked
test("close_x_middle_click_and_delete_sleep_a_running_session_after_asking", async () => {
  const api = await strip();
  await open("s-run", "s-perm", "s-start");
  // x
  fireEvent.click(cross("s-run"));
  expect(await screen.findByRole("dialog")).toHaveTextContent(t("session.sleepRunningTitle"));
  expect(slept(api)).toEqual([]);
  expect(tab("s-run")).not.toBeNull();
  fireEvent.click(screen.getByRole("button", { name: t("session.sleepRunningConfirm") }));
  await waitFor(() => expect(slept(api)).toEqual(["s-run"]));
  await waitFor(() => expect(tab("s-run")).toBeNull());
  // middle-click asks the same question; Esc-like cancel keeps the tab and nothing sleeps
  middle("s-perm");
  expect(await screen.findByRole("dialog")).toHaveTextContent(t("session.sleepRunningTitle"));
  fireEvent.click(screen.getByRole("button", { name: t("common.cancel") }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(tab("s-perm")).not.toBeNull();
  expect(slept(api)).toEqual(["s-run"]);
  // Delete on a focused tab asks it too
  tab("s-start")!.focus();
  fireEvent.keyDown(tab("s-start")!, { key: "Delete" });
  expect(await screen.findByRole("dialog")).toHaveTextContent(t("session.sleepRunningTitle"));
});

// S-SH-4: an agent that waits between turns loses nothing, so it sleeps at once
test("an_idle_agent_sleeps_without_asking", async () => {
  const api = await strip();
  await open("s-a1");
  fireEvent.click(cross("s-a1"));
  await waitFor(() => expect(slept(api)).toEqual(["s-a1"]));
  expect(screen.queryByRole("dialog")).toBeNull();
  await waitFor(() => expect(tab("s-a1")).toBeNull());
});

/** Makes the fake's session `id` a local terminal session of `agent` at its prompt, before the strip loads. */
const terminal = (api: FakeApi, id: string, agent: AgentKind) =>
  Object.assign(api.sessions.find(session => session.id === id)!, { mode: "terminal", agent, state: "waiting_input", host_id: "local" });

// S-SE-10 (M31-T10): a Claude terminal at its prompt still runs Claude, so closing its tab asks first and says Claude continues
test("closing_an_idle_claude_terminal_tab_asks_first", async () => {
  const api = new FakeApi();
  terminal(api, "s-wait", "claude");
  await strip(api);
  await open("s-wait");
  fireEvent.click(cross("s-wait"));
  expect(slept(api)).toEqual([]);
  const dialog = await screen.findByRole("dialog");
  expect(dialog).toHaveTextContent(t("session.sleepRunningTitle"));
  expect(dialog).toHaveTextContent(t("m31t10.endsClaude"));
  expect(tab("s-wait")).not.toBeNull();
  fireEvent.click(screen.getByRole("button", { name: t("session.sleepRunningConfirm") }));
  await waitFor(() => expect(slept(api)).toEqual(["s-wait"]));
  await waitFor(() => expect(tab("s-wait")).toBeNull());
});

// S-SE-10 (M31-T10): a Codex terminal may not get its conversation back, and the question says so
test("closing_an_idle_codex_terminal_tab_names_the_conversation_risk", async () => {
  const api = new FakeApi();
  terminal(api, "s-wait", "codex");
  await strip(api);
  await open("s-wait");
  fireEvent.click(cross("s-wait"));
  expect(slept(api)).toEqual([]);
  const dialog = await screen.findByRole("dialog");
  expect(dialog).toHaveTextContent(t("m31t10.endsCodex"));
  expect(dialog).not.toHaveTextContent(t("session.sleepRunningText"));
  fireEvent.click(screen.getByRole("button", { name: t("common.cancel") }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(slept(api)).toEqual([]);
  expect(tab("s-wait")).not.toBeNull();
});

// S-SE-10 (M31-T10): the switch of Settings › Chung decides, as for a turn in flight
test("the_question_follows_the_confirm_setting", async () => {
  const api = new FakeApi();
  terminal(api, "s-wait", "claude");
  await strip(api);
  await open("s-wait");
  fireEvent.click(cross("s-wait"));
  expect(slept(api)).toEqual([]);
  expect(await screen.findByRole("dialog")).toHaveTextContent(t("m31t10.endsClaude"));
  fireEvent.click(screen.getByRole("button", { name: t("common.cancel") }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  const settings = useSettings.getState().settings!;
  act(() => useSettings.getState().set({ ...settings, general: { ...settings.general, confirm_close_running: false } }));
  fireEvent.click(cross("s-wait"));
  await waitFor(() => expect(slept(api)).toEqual(["s-wait"]));
  expect(screen.queryByRole("dialog")).toBeNull();
  await waitFor(() => expect(tab("s-wait")).toBeNull());
});

// S-SE-10 (M31-T10): a Blank terminal runs no agent, so its tab closes as today
test("an_idle_blank_terminal_closes_without_a_question", async () => {
  const api = new FakeApi();
  terminal(api, "s-wait", "blank");
  await strip(api);
  await open("s-wait");
  fireEvent.click(cross("s-wait"));
  await waitFor(() => expect(slept(api)).toEqual(["s-wait"]));
  expect(screen.queryByRole("dialog")).toBeNull();
  await waitFor(() => expect(tab("s-wait")).toBeNull());
});

// S-SH-4: the switch of Settings › Chung turns the question off, as it does for the other Sleep entry points
test("the_settings_switch_turns_the_question_off", async () => {
  const api = new FakeApi();
  api.seed.settings.general.confirm_close_running = false;
  await strip(api);
  await open("s-run");
  fireEvent.click(cross("s-run"));
  await waitFor(() => expect(slept(api)).toEqual(["s-run"]));
  expect(screen.queryByRole("dialog")).toBeNull();
});

// S-SH-4: a failed sleep keeps the tab and shows the error
test("a_cancelled_or_failed_sleep_keeps_the_tab", async () => {
  const api = await strip();
  await open("s-a1");
  api.failNext("sessionSleep", "the agent did not stop");
  fireEvent.click(cross("s-a1"));
  await waitFor(() => expect(useFlash.getState().messages.some(message => `${message.text} ${message.detail ?? ""}`.includes("did not stop"))).toBe(true));
  expect(tab("s-a1")).not.toBeNull();
});

// S-SH-4: asleep, exited, done: there is no process to end
test("a_session_with_nothing_to_end_just_loses_its_tab", async () => {
  const api = await strip();
  await open("s-sleep", "s-exit", "s-a3");
  for (const id of ["s-sleep", "s-exit", "s-a3"]) {
    fireEvent.click(cross(id));
    await waitFor(() => expect(tab(id)).toBeNull());
  }
  expect(slept(api)).toEqual([]);
  expect(screen.queryByRole("dialog")).toBeNull();
});

// S-SH-4 (M28-T07): the tab used before the selected one is shown; the workspace's last tab shows the home screen
test("closing_the_selected_tab_shows_the_one_used_before_it_or_home", async () => {
  await strip();
  await open("s-sleep", "s-exit", "s-a3");
  expect(useUi.getState().currentSessionId).toBe("s-a3");
  fireEvent.click(cross("s-a3"));
  await waitFor(() => expect(useUi.getState().currentSessionId).toBe("s-exit"));
  expect(tab("s-exit")).toHaveAttribute("aria-selected", "true");
  fireEvent.click(cross("s-exit"));
  fireEvent.click(cross("s-sleep"));
  await waitFor(() => expect(useUi.getState().currentSessionId).toBeNull());
  expect(useTabs.getState().tabs).toEqual([]);
});

// S-SH-4, S-TEAM-9: a lead with running workers asks about them, as Sleep does
test("a_lead_with_running_workers_asks_about_them", async () => {
  const api = await strip(new FakeApi(teamSeed()));
  await open("team-lead");
  fireEvent.click(cross("team-lead"));
  expect(await screen.findByRole("dialog")).toHaveTextContent(t("team.stopLead.title", { n: 2 }));
  fireEvent.click(screen.getByRole("button", { name: t("team.stopLead.no") }));
  await waitFor(() => expect(slept(api)).toEqual(["team-lead"]));
  await waitFor(() => expect(tab("team-lead")).toBeNull());
});
