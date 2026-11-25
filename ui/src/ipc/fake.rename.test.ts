// The FakeApi names a session from its first message the way the core's `rename_from_first_message` does: the
// session's title, never its branch or its worktree (user decision 17/11/2026).
import { afterEach, expect, test, vi } from "vitest";
import type { CreateSessionInput } from "../bindings/CreateSessionInput";
import { FakeApi } from "./fake";

afterEach(() => vi.useRealTimers());

const make = (api: FakeApi, input: Partial<CreateSessionInput> = {}) =>
  api.sessionCreate({ project_id: "a", agent: "claude", mode: "chat", ...input } as CreateSessionInput);
const stored = (api: FakeApi, id: string) => api.sessions.find(s => s.id === id)!;

// S-SE-12
test("automatic session naming respects the source control toggle", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  api.seed.settings.source_control = { ...api.seed.settings.source_control, auto_name_session: false };
  const session = await make(api);
  await api.sessionSend(session.id, "Fix the first prompt naming", [], false);
  expect(stored(api, session.id).title).toBe(session.title);
});

// S-CW-9
test("the first message titles an auto-named session with its first four words and leaves its branch and worktree alone", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const s = await make(api);
  const announced: string[] = [];
  api.on("session-changed", x => x.id === s.id && announced.push(x.title));
  await api.sessionSend(s.id, "Fix the total rounding bug please", [], false);
  expect(stored(api, s.id)).toMatchObject({ title: "Fix the total rounding", auto_named: false });
  expect(stored(api, s.id).worktree).toEqual(s.worktree); // same branch, same folder
  expect(announced[0]).toBe("Fix the total rounding"); // the sidebar and the header hear about it
  // no "Renamed branch" line in the transcript, and a second message names nothing again
  await api.sessionSend(s.id, "another message", [], false);
  expect(stored(api, s.id).title).toBe("Fix the total rounding");
  const notices = (await api.sessionOpen(s.id)).items.filter(i => i.event.type === "notice");
  expect(notices.map(i => (i.event as { text: string }).text).filter(t => /Renamed branch/.test(t))).toEqual([]);
});

// S-CW-9
test("a session the user named, or one made on a branch, keeps its title", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const named = await make(api, { name: "Sửa tổng tiền" });
  const onBranch = await make(api, { branch: "feat/login" });
  await api.sessionSend(named.id, "something else entirely", [], false);
  await api.sessionSend(onBranch.id, "something else entirely", [], false);
  expect(stored(api, named.id).title).toBe("Sửa tổng tiền");
  expect(stored(api, onBranch.id)).toMatchObject({ title: onBranch.title, auto_named: false });
});

// S-CW-9
test("a first message with no words (an attachment alone) names nothing: the next one does", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  const s = await make(api);
  await api.sessionSend(s.id, "  \n ", ["C:\\w\\a.png"], false);
  expect(stored(api, s.id)).toMatchObject({ title: s.creature, auto_named: true });
  await vi.advanceTimersByTimeAsync(800); // the turn ends
  await api.sessionSend(s.id, "now with words", [], false);
  expect(stored(api, s.id)).toMatchObject({ title: "now with words", auto_named: false });
});
