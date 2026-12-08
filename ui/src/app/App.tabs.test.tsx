import { act, screen, waitFor } from "@testing-library/react";
import { expect, test } from "vitest";
import { FakeApi } from "../ipc/fake";
import { useSessions } from "../state/sessions";
import { flatten, useTabs } from "../state/tabs";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";
import { useFlash } from "../ui/flash";
import App from "./App";

const tab = (session_id: string) => ({ session_id, pinned: false });

/** What the last run left: these session tabs, in order, and `focused` (or none) with the focus. */
async function lastRun(api: FakeApi, ids: string[], focused: string | null) {
  const tabs = new Map<string, string>();
  for (const id of ids) tabs.set(id, (await api.tabsOpen({ session_id: id, kind: "session", target: null })).tabs.find(t => t.session_id === id)!.id);
  await api.tabsActivate(focused === null ? null : tabs.get(focused)!);
}

// S-SH-4: every launch brings the tabs back, in order, and opens the one that had the focus
test("tabs_come_back_and_the_focused_one_opens", async () => {
  const api = new FakeApi();
  await lastRun(api, ["s-a1", "s-wait"], "s-wait");
  renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  await waitFor(() => expect(useUi.getState().currentSessionId).toBe("s-wait"));
  expect(useTabs.getState().tabs).toEqual(["s-a1", "s-wait"]);
  expect(useUi.getState().view).toBe("chat");
});

// S-SH-4: no tab had the focus, so the home screen stays
test("no_focused_tab_leaves_the_home_screen", async () => {
  const api = new FakeApi();
  await lastRun(api, ["s-a1"], null);
  renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  await waitFor(() => expect(useTabs.getState().loaded).toBe(true));
  expect(useTabs.getState().tabs).toEqual(["s-a1"]);
  expect(useUi.getState().currentSessionId).toBeNull();
  expect(await screen.findByTestId("shell-empty")).toBeInTheDocument();
});

// S-SH-4: a session the user opened while the read was still pending keeps the focus, and the restored tabs come first
test("a_session_opened_before_the_read_finishes_keeps_the_focus", async () => {
  const api = new FakeApi();
  await lastRun(api, ["s-a1"], "s-a1");
  const read = api.tabsGet.bind(api);
  let release!: () => void;
  const gate = new Promise<void>(resolve => { release = resolve; });
  api.tabsGet = async () => { await gate; return read(); };
  renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  act(() => useUi.getState().openSession("s-run"));
  release();
  await waitFor(() => expect(useTabs.getState().loaded).toBe(true));
  expect(useUi.getState().currentSessionId).toBe("s-run");
  expect(useTabs.getState().tabs).toEqual(["s-a1", "s-run"]);
  // and what the last run left is not overwritten by a list of one: the save of that first open waited for the read
  await waitFor(async () => expect(flatten(await api.tabsGet())).toEqual({ tabs: [tab("s-a1"), tab("s-run")], focused: "s-run" }));
});

// S-SH-4: a failed read leaves the app usable with no tab, and says so
test("a_failed_read_leaves_the_app_usable_and_says_so", async () => {
  const api = new FakeApi();
  api.failNext("tabsGet", "the saved tabs are unreadable");
  renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  await waitFor(() => expect(useTabs.getState().loaded).toBe(true));
  expect(useTabs.getState().tabs).toEqual([]);
  expect(useUi.getState().currentSessionId).toBeNull();
  await waitFor(() => expect(useFlash.getState().messages.some(message => `${message.text} ${message.detail ?? ""}`.includes("unreadable"))).toBe(true));
});
