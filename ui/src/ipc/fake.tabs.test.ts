import { expect, test } from "vitest";
import { FakeApi } from "./fake";

const tab = (session_id: string, pinned = false) => ({ session_id, pinned });

// S-SH-7
test("fake_tabs_keep_pinned_first", async () => {
  const api = new FakeApi();
  const [a, b, c, d] = api.sessions.map(session => session.id);
  const saved = await api.tabsSet({
    tabs: [tab(a!), tab(d!, true), tab(c!), tab(b!, true), tab(a!, true), tab("ghost", true)],
    focused: c!,
  });
  expect(saved).toEqual({ tabs: [tab(d!, true), tab(b!, true), tab(a!), tab(c!)], focused: c! });
  expect(await api.tabsGet()).toEqual(saved);
});

// S-SH-4: the FakeApi keeps the title bar's tabs under the rules of the core (crates/ac-core/src/tabs.rs).
test("fake_tabs_follow_the_core_rules", async () => {
  const api = new FakeApi();
  const [first, second] = api.sessions.map(session => session.id);
  expect(await api.tabsGet()).toEqual({ tabs: [], focused: null });
  // no duplicates, no unknown session, and a focus that is not a tab is dropped; the order of the call is kept
  expect(await api.tabsSet({ tabs: [tab(second!), tab("ghost"), tab(first!), tab(second!)], focused: "ghost" }))
    .toEqual({ tabs: [tab(second!), tab(first!)], focused: null });
  expect(await api.tabsGet()).toEqual({ tabs: [tab(second!), tab(first!)], focused: null });
  // a focus that is a tab stays; a second call replaces the first
  expect(await api.tabsSet({ tabs: [tab(first!)], focused: first! })).toEqual({ tabs: [tab(first!)], focused: first });
  expect(await api.tabsGet()).toEqual({ tabs: [tab(first!)], focused: first });
  expect(api.calls.filter(call => call.name === "tabsSet")).toHaveLength(2);
});

// S-SH-4
test("fake_tabs_survive_a_failed_save", async () => {
  const api = new FakeApi();
  const [first] = api.sessions.map(session => session.id);
  await api.tabsSet({ tabs: [tab(first!)], focused: first! });
  api.failNext("tabsSet", "disk is full");
  await expect(api.tabsSet({ tabs: [], focused: null })).rejects.toThrow("disk is full");
  // a failed save changes nothing
  expect(await api.tabsGet()).toEqual({ tabs: [tab(first!)], focused: first });
});

// S-SH-4: a tab never outlives its session
test("fake_deleting_a_session_removes_its_tab", async () => {
  const api = new FakeApi();
  const [first, second] = api.sessions.map(session => session.id);
  await api.tabsSet({ tabs: [tab(first!), tab(second!)], focused: first! });
  await api.sessionDelete(first!, false);
  expect(await api.tabsGet()).toEqual({ tabs: [tab(second!)], focused: null });
});
