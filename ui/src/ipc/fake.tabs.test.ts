import { expect, test } from "vitest";
import { FakeApi } from "./fake";

const tab = (session_id: string) => ({ session_id, pinned: false });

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

// S-SH-7 (M20-T28): the FakeApi keeps the pinned flag and puts pinned tabs first, each group in its own order, as the core does
test("fake_tabs_keep_pinned_first", async () => {
  const api = new FakeApi();
  const [a, b, c, d] = api.sessions.map(session => session.id);
  const pin = (session_id: string, pinned: boolean) => ({ session_id, pinned });
  const stored = { tabs: [pin(b!, true), pin(d!, true), pin(a!, false), pin(c!, false)], focused: c! };
  expect(await api.tabsSet({ tabs: [pin(a!, false), pin(b!, true), pin(c!, false), pin(d!, true)], focused: c! })).toEqual(stored);
  expect(await api.tabsGet()).toEqual(stored);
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
