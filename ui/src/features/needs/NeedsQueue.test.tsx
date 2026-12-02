import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { useProjects } from "../../state/projects";
import { subscribeSessions, useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { NeedsQueue } from "./NeedsQueue";
import css from "./needs.css?raw";
import { TitleBar } from "../../app/TitleBar";
import { StatusBar } from "../statusbar/StatusBar";
import type { SessionPeek } from "../../bindings/SessionPeek";
import { en, setLanguage, vi as viLocale } from "../../i18n";
import App from "../../app/App";
import type { SpawnRequest } from "../../bindings/SpawnRequest";
import { mkSpawn, mkView } from "../../test/factories";
import { wireStores } from "../../state/wire";
import { Sidebar } from "../sidebar/Sidebar";
import permissionCss from "../chat/permission.css?raw";

let unsubscribe: (() => void) | undefined;
afterEach(() => { unsubscribe?.(); vi.restoreAllMocks(); vi.useRealTimers(); });

async function setup(api = new FakeApi(), risky = false) {
  if (!risky) nonRiskyPeek(api);
  // Give the permission the oldest timestamp; keep the real seed request and transcript.
  api.sessions.find(s => s.id === "s-perm")!.updated_at = "2020-01-01T00:00:00Z";
  const view = renderWithApi(<NeedsQueue />, api);
  unsubscribe = subscribeSessions(api);
  await act(async () => {
    await useProjects.getState().load(api);
    await useSessions.getState().load(api);
  });
  return view;
}
async function openQueue(view: Awaited<ReturnType<typeof setup>>) {
  await view.user.click(screen.getByRole("button", { name: "3 cần bạn" }));
  await screen.findAllByText("Bash · git push");
}
const current = () => screen.getAllByRole("group").find(row => row.getAttribute("aria-current") === "true")!;
const answers = (api: FakeApi) => api.calls.filter(c => c.name === "sessionPermission");

/** Keep legacy one-press scenarios explicitly non-risky without changing their summary fixtures. */
function nonRiskyPeek(api: FakeApi) {
  if (vi.isMockFunction(api.sessionPeek)) return;
  const read = api.sessionPeek.bind(api);
  api.sessionPeek = async id => {
    const peek = await read(id);
    return { ...peek, pending_permission: peek.pending_permission ? { ...peek.pending_permission, risky: false } : null };
  };
}

// S-TEAM-4
test.each(["a", "click"])("risky_item_opens_instead_of_allowing: %s", async action => {
  const view = await setup(new FakeApi(), true);
  await openQueue(view);
  const row = current();
  expect(within(row).getByText("Rủi ro")).toBeInTheDocument();
  const open = within(row).getByRole("button", { name: "Mở để cho phép" });
  if (action === "a") await view.user.keyboard("a");
  else await view.user.click(open);
  expect(answers(view.api)).toHaveLength(0);
  expect(useUi.getState().currentSessionId).toBe("s-perm");
  expect(useFlash.getState().text).toBe("Lệnh này cần mở phiên để xác nhận (ghi ngoài worktree, xoá, push, mạng)");
});

// S-TEAM-4
test("risky_item_still_denies_with_one_press", async () => {
  const view = await setup(new FakeApi(), true);
  await openQueue(view);
  await view.user.keyboard("d");
  expect(answers(view.api).map(c => c.args)).toEqual([["s-perm", "req-1", { type: "deny", reason: null }]]);
});

// S-TEAM-4 (M20-T27): the queue opens from the status bar; the title bar carries no needs pill
test("status_bar_shows_the_count_and_opens_the_queue_and_the_title_bar_has_none", async () => {
  const api = new FakeApi();
  nonRiskyPeek(api);
  const view = renderWithApi(<><TitleBar /><StatusBar /></>, api);
  unsubscribe = subscribeSessions(view.api);
  await act(async () => useSessions.getState().load(view.api));
  const status = within(screen.getByRole("contentinfo", { name: "Thanh trạng thái" }));
  const expectCount = (n: number) => expect(status.getByRole("button", { name: `${n} cần bạn` })).toBeInTheDocument();
  expectCount(3);
  expect(within(screen.getByRole("banner")).queryByRole("button", { name: /cần bạn/ })).toBeNull();
  await view.user.click(status.getByRole("button", { name: "3 cần bạn" }));
  await view.user.click(await screen.findByRole("button", { name: "Cho phép" }));
  expectCount(2);
  const reply = screen.getAllByRole("group").find(row => row.getAttribute("data-session-id") === "s-wait")!;
  await view.user.click(within(reply).getByRole("button", { name: "Mở" }));
  await waitFor(() => expectCount(1));
});

test.each(["o", "{Enter}"])("reply_has_only_open_and_leaves_queue_when_read: %s", async key => {
  const view = await setup();
  await openQueue(view);
  await view.user.keyboard("nn");
  const row = current();
  expect(row).toHaveAttribute("data-session-id", "s-wait");
  expect(row).toHaveAccessibleDescription("Xong lượt, chờ bạn đọc");
  expect(within(row).getAllByRole("button")).toHaveLength(1);
  expect(within(row).getByRole("button", { name: "Mở" })).toHaveFocus();
  await view.user.keyboard("ad");
  expect(answers(view.api)).toHaveLength(0);
  expect(useUi.getState().currentSessionId).toBeNull();
  await view.user.keyboard(key);
  expect(useUi.getState().currentSessionId).toBe("s-wait");
  await waitFor(() => expect(screen.getByRole("button", { name: "2 cần bạn" })).toBeInTheDocument());
  await view.user.click(screen.getByRole("button", { name: "2 cần bạn" }));
  expect(screen.queryByText("Xong lượt, chờ bạn đọc")).toBeNull();
  expect(screen.getAllByRole("group")).toHaveLength(2);
});

test("row_groups_label_describe_and_mark_current", async () => {
  const view = await setup();
  await openQueue(view);
  const rows = screen.queryAllByRole("group");
  expect(rows).toHaveLength(3);
  expect(screen.queryByRole("listbox")).toBeNull();
  expect(screen.queryByRole("option")).toBeNull();
  for (const row of rows) {
    const from = row.querySelector(".needs-from")!;
    const detail = row.querySelector(".needs-detail")!;
    expect(row).toHaveAttribute("aria-labelledby", from.id);
    expect(row).toHaveAttribute("aria-describedby", detail.id);
    expect(row).toHaveAccessibleName(from.textContent!);
    expect(row).toHaveAccessibleDescription(detail.textContent!);
    expect(row).not.toHaveAttribute("aria-selected");
  }
  expect(rows[0]).toHaveAttribute("aria-current", "true");
  await view.user.keyboard("n");
  expect(rows[0]).not.toHaveAttribute("aria-current", "true");
  expect(rows[1]).toHaveAttribute("aria-current", "true");
  expect(css).toContain('.needs-row[aria-current="true"]');
});

test("a_allows_d_denies_n_next", async () => {
  const view = await setup();
  await openQueue(view);
  expect(current()).toHaveAttribute("data-session-id", "s-perm");
  await view.user.keyboard("n");
  expect(current()).toHaveAttribute("data-session-id", "s-a2");
  await view.user.keyboard("ad");
  expect(answers(view.api)).toHaveLength(0);
  await view.user.keyboard("n");
  expect(current()).toHaveAttribute("data-session-id", "s-wait");
  await view.user.keyboard("ad");
  expect(answers(view.api)).toHaveLength(0);
  await view.user.keyboard("na");
  expect(answers(view.api).map(c => c.args)).toEqual([["s-perm", "req-1", { type: "allow" }]]);
  expect(current()).toHaveAttribute("data-session-id", "s-a2");
});

test("d_denies_permission", async () => {
  const view = await setup();
  await openQueue(view);
  await view.user.keyboard("d");
  expect(answers(view.api).map(c => c.args)).toEqual([["s-perm", "req-1", { type: "deny", reason: null }]]);
});

test("rows_render_before_peek_and_repeated_keys_answer_once", async () => {
  const api = new FakeApi();
  const peek = await api.sessionPeek("s-perm");
  api.calls.length = 0;
  let resolve!: (value: SessionPeek) => void;
  const read = api.sessionPeek.bind(api);
  vi.spyOn(api, "sessionPeek").mockImplementation(id => id === "s-perm" ? new Promise(done => { resolve = done; }) : read(id));
  const view = await setup(api);
  act(() => useUi.getState().setHostFilter("another-host"));
  await view.user.click(screen.getByRole("button", { name: "3 cần bạn" }));
  expect(screen.getAllByRole("group")).toHaveLength(3);
  expect(screen.getByText("Đang hỏi bạn")).toBeInTheDocument();
  await view.user.keyboard("ad");
  expect(answers(api)).toHaveLength(0);
  await act(async () => resolve({ ...peek, pending_permission: { ...peek.pending_permission!, risky: false } }));
  await screen.findByText("Bash · git push");
  const answer = vi.spyOn(api, "sessionPermission").mockImplementation(() => new Promise(() => {}));
  await view.user.keyboard("aa");
  expect(answer).toHaveBeenCalledTimes(1);
  expect(screen.getAllByRole("group")).toHaveLength(3);
});

test("answered_permission_is_hidden_even_before_session_moves_on", async () => {
  const view = await setup();
  await openQueue(view);
  vi.spyOn(view.api, "sessionPermission").mockResolvedValue(undefined);
  await view.user.keyboard("a");
  expect(screen.queryByRole("button", { name: "Cho phép" })).toBeNull();
  expect(screen.getByText("Đang hỏi bạn")).toBeInTheDocument();
});

test.each([true, false])("new_permission_spell_waits_for_fresh_peek: answered_here=%s", async answeredHere => {
  const view = await setup();
  await openQueue(view);
  const peek = await view.api.sessionPeek("s-perm");
  if (answeredHere) await view.user.keyboard("a");
  else act(() => useSessions.getState().upsert({ ...view.api.sessions.find(s => s.id === "s-perm")!, state: "working" }));
  let resolve!: (value: SessionPeek) => void;
  const read = view.api.sessionPeek.bind(view.api);
  vi.spyOn(view.api, "sessionPeek").mockImplementation(id => id === "s-perm" ? new Promise(done => { resolve = done; }) : read(id));
  act(() => useSessions.getState().upsert({ ...view.api.sessions.find(s => s.id === "s-perm")!, state: "needs_permission", updated_at: "2020-01-01T00:00:00Z" }));
  for (let step = 0; step < 2 && current().getAttribute("data-session-id") !== "s-perm"; step++) await view.user.keyboard("n");
  expect(current()).toHaveAttribute("data-session-id", "s-perm");
  expect(screen.queryByRole("button", { name: "Cho phép" })).toBeNull();
  const before = answers(view.api).length;
  await view.user.keyboard("ad");
  expect(answers(view.api)).toHaveLength(before);
  await act(async () => resolve({ ...peek, pending_permission: { ...peek.pending_permission!, request_id: "req-2" } }));
  await screen.findByRole("button", { name: "Cho phép" });
  await view.user.keyboard("a");
  expect(answers(view.api).at(-1)?.args).toEqual(["s-perm", "req-2", { type: "allow" }]);
});

test("selecting_last_row_then_removing_it_keeps_current_in_range", async () => {
  const view = await setup();
  await openQueue(view);
  await view.user.keyboard("nn");
  act(() => useSessions.getState().remove("s-wait"));
  expect(current()).toHaveAttribute("data-session-id", "s-a2");
  expect(within(current()).getByRole("button", { name: "Mở" })).toHaveFocus();
  await view.user.keyboard("o");
  expect(useUi.getState().currentSessionId).toBe("s-a2");
});

test.each(["{Enter}", " "])("focus_follows_current_and_native_open: %s", async key => {
  const scroll = vi.fn();
  Object.defineProperty(HTMLElement.prototype, "scrollIntoView", { configurable: true, value: scroll });
  const view = await setup();
  await openQueue(view);
  expect(within(current()).getByRole("button", { name: "Mở" })).toHaveFocus();
  await view.user.keyboard("n");
  expect(within(current()).getByRole("button", { name: "Mở" })).toHaveFocus();
  expect(scroll).toHaveBeenLastCalledWith({ block: "nearest" });
  await view.user.keyboard(key);
  expect(useUi.getState().currentSessionId).toBe("s-a2");
  expect(answers(view.api)).toHaveLength(0);
  expect(screen.getByRole("button", { name: "3 cần bạn" })).not.toHaveFocus();
});

test("tab_to_deny_enter_answers_once_without_opening", async () => {
  const view = await setup();
  await openQueue(view);
  await view.user.tab({ shift: true });
  expect(screen.getByRole("button", { name: "Từ chối" })).toHaveFocus();
  await view.user.keyboard("{Enter}");
  expect(answers(view.api).map(c => c.args)).toEqual([["s-perm", "req-1", { type: "deny", reason: null }]]);
  expect(useUi.getState().currentSessionId).toBeNull();
});

test("tab_to_another_rows_allow_preserves_native_activation", async () => {
  const api = new FakeApi();
  const peek = await api.sessionPeek("s-perm");
  api.sessions.find(s => s.id === "s-a2")!.state = "needs_permission";
  vi.spyOn(api, "sessionPeek").mockImplementation(async id => ({ ...peek, session_id: id, pending_permission: { ...peek.pending_permission!, risky: false, request_id: id === "s-perm" ? "req-1" : "req-2" } }));
  const view = await setup(api);
  await openQueue(view);
  await view.user.tab();
  const second = screen.getAllByRole("group")[1]!;
  expect(within(second).getByRole("button", { name: "Cho phép" })).toHaveFocus();
  await view.user.keyboard("{Enter}");
  expect(answers(api).map(c => c.args)).toEqual([["s-a2", "req-2", { type: "allow" }]]);
  expect(useUi.getState().currentSessionId).toBeNull();
});

test.each(["toggle", "escape", "outside", "tab"])("close_focus_policy: %s", async way => {
  const view = await setup();
  const outside = document.createElement("button");
  outside.textContent = "Outside";
  view.container.append(outside);
  const trigger = screen.getByRole("button", { name: "3 cần bạn" });
  await openQueue(view);
  if (way === "toggle") await view.user.click(trigger);
  else if (way === "escape") await view.user.keyboard("{Escape}");
  else if (way === "outside") await view.user.click(outside);
  else {
    act(() => within(screen.getAllByRole("group").at(-1)!).getByRole("button", { name: "Mở" }).focus());
    await view.user.tab();
  }
  expect(screen.queryByRole("menu")).toBeNull();
  if (way === "toggle" || way === "escape") expect(trigger).toHaveFocus();
  else expect(trigger).not.toHaveFocus();
});

test("english_labels_and_row_open_button", async () => {
  const view = await setup();
  act(() => setLanguage("en"));
  await view.user.click(screen.getByRole("button", { name: "3 need you" }));
  const rows = screen.getAllByRole("group");
  expect(within(rows[1]!).getByText("Error · API Error: Connection error.")).toBeInTheDocument();
  expect(within(rows[2]!).getByText("Turn finished, waiting for you")).toBeInTheDocument();
  await view.user.click(within(rows[1]!).getByRole("button", { name: "Open" }));
  expect(useUi.getState().currentSessionId).toBe("s-a2");
  expect(screen.queryByRole("menu")).toBeNull();
});

test.each(["input", "textarea", "editable"])("letters_typed_elsewhere_do_nothing: %s", async kind => {
  const view = await setup();
  await openQueue(view);
  const field = document.createElement(kind === "editable" ? "div" : kind);
  if (kind === "editable") { field.setAttribute("contenteditable", "true"); field.tabIndex = 0; }
  // Keep the popover open while a typing target receives keys, so this tests the input guard itself.
  screen.getByRole("menu").append(field);
  act(() => field.focus());
  for (const key of "adno") fireEvent.keyDown(field, { key });
  expect(answers(view.api)).toHaveLength(0);
  expect(useUi.getState().currentSessionId).toBeNull();
  expect(current()).toHaveAttribute("data-session-id", "s-perm");
});

test("hidden_when_nothing_needs_you", async () => {
  const api = new FakeApi();
  api.sessions.forEach(s => { if (s.state === "needs_permission" || s.state === "error") s.state = "done"; });
  api.sessions.forEach(s => { s.unread = false; });
  await setup(api);
  expect(screen.queryByRole("button")).toBeNull();
});

test("question_item_ignores_a_and_d", async () => {
  const api = new FakeApi();
  const read = api.sessionPeek.bind(api);
  vi.spyOn(api, "sessionPeek").mockImplementation(async id => ({ ...await read(id), pending_permission: null }));
  const view = await setup(api);
  await view.user.click(screen.getByRole("button", { name: "3 cần bạn" }));
  await screen.findByText("Đang hỏi bạn");
  await view.user.keyboard("ad");
  expect(answers(api)).toHaveLength(0);
});

test.each(["o", "{Enter}"])("o_opens_the_session: %s", async key => {
  const view = await setup();
  await openQueue(view);
  await view.user.keyboard(key);
  expect(useUi.getState().currentSessionId).toBe("s-perm");
  expect(screen.queryByRole("menu")).toBeNull();
  expect(answers(view.api)).toHaveLength(0);
});

test("peeks_only_while_open_and_count_does_not_wait_for_peek", async () => {
  const view = await setup();
  expect(view.api.calls.filter(c => c.name === "sessionPeek")).toHaveLength(0);
  const button = screen.getByRole("button", { name: "3 cần bạn" });
  await openQueue(view);
  expect(view.api.calls.filter(c => c.name === "sessionPeek").map(c => c.args[0]).sort()).toEqual(["s-a2", "s-perm"]);
  await view.user.keyboard("{Escape}");
  expect(button).toHaveFocus();
  expect(button).toHaveAttribute("aria-expanded", "false");
  await view.user.keyboard("adno");
  expect(answers(view.api)).toHaveLength(0);
  expect(useUi.getState().currentSessionId).toBeNull();
});

test("error_row_reads_and_shows_last_error", async () => {
  const api = new FakeApi();
  const read = api.sessionPeek.bind(api);
  vi.spyOn(api, "sessionPeek").mockImplementation(async id => ({ ...await read(id), last_error: id === "s-a2" ? "Connection refused" : null }));
  const view = await setup(api);
  await openQueue(view);
  expect(await screen.findByText("Lỗi · Connection refused")).toBeInTheDocument();
});

test("closing_cancels_a_debounced_peek", async () => {
  const view = await setup();
  await openQueue(view);
  vi.useFakeTimers();
  act(() => view.api.emit("session-changed", view.api.sessions.find(s => s.id === "s-perm")!));
  const before = view.api.calls.filter(c => c.name === "sessionPeek").length;
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  await act(() => vi.advanceTimersByTimeAsync(500));
  expect(view.api.calls.filter(c => c.name === "sessionPeek")).toHaveLength(before);
});

test("failed_answer_flashes_and_can_be_retried", async () => {
  const view = await setup();
  await openQueue(view);
  view.api.failNext("sessionPermission", "permission failed");
  await view.user.keyboard("a");
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Đã xảy ra lỗi", detail: "permission failed" }));
  expect(screen.getAllByRole("group")).toHaveLength(3);
  await view.user.keyboard("a");
  expect(answers(view.api)).toHaveLength(2);
});

test("last_answer_keeps_empty_popover_until_escape", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-a2")!.state = "done";
  api.sessions.find(s => s.id === "s-wait")!.unread = false;
  const view = await setup(api);
  await view.user.click(screen.getByRole("button", { name: "1 cần bạn" }));
  await screen.findByText("Bash · git push");
  const trigger = screen.getByRole("button", { name: "1 cần bạn" });
  await view.user.click(screen.getByRole("button", { name: "Cho phép" }));
  expect(screen.getByText("Không có gì cần bạn")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "0 cần bạn" })).toBe(trigger);
  expect(trigger.isConnected).toBe(true);
  const focus = vi.spyOn(trigger, "focus");
  await view.user.keyboard("{Escape}");
  expect(focus).toHaveBeenCalledWith({ preventScroll: true });
  expect(screen.queryByRole("menu")).toBeNull();
  expect(screen.queryByRole("button", { name: /cần bạn/ })).toBeNull();
});

test.each(["vi", "en"] as const)("footer_has_one_pair_per_shortcut: %s", async language => {
  const view = await setup();
  act(() => setLanguage(language));
  await view.user.click(screen.getByRole("button", { name: language === "vi" ? "3 cần bạn" : "3 need you" }));
  const footer = screen.getByRole("contentinfo");
  const pairs = [...footer.querySelectorAll("kbd")].map(kbd => kbd.parentElement!.textContent);
  expect(pairs).toEqual(language === "vi" ? ["A Cho phép", "D Từ chối", "N Tiếp", "O Mở", "Esc Đóng"] : ["A Allow", "D Deny", "N Next", "O Open", "Esc Close"]);
  expect(viLocale).not.toHaveProperty("needs.keys");
  expect(en).not.toHaveProperty("needs.keys");
  expect(css).toMatch(/\.needs-keys\s*\{[^}]*flex-wrap:\s*wrap/);
  expect(css).toMatch(/\.needs-keys\s*\{[^}]*font-size:\s*12px/);
});

test("count_span_structure_stays_the_same_from_9_to_10", async () => {
  const api = new FakeApi();
  const session = api.sessions.find(s => s.id === "s-perm")!;
  await setup(api);
  act(() => useSessions.setState({ byId: Object.fromEntries(Array.from({ length: 9 }, (_, i) => [`need-${i}`, { ...session, id: `need-${i}` }])) }));
  const button = screen.getByRole("button", { name: "9 cần bạn" });
  const count = button.querySelector(".needs-count");
  expect(count).not.toBeNull();
  expect(count).toHaveTextContent("9");
  const structure = [...button.children].map(child => [child.tagName, child.className]);
  act(() => useSessions.getState().upsert({ ...session, id: "need-9" }));
  expect(screen.getByRole("button", { name: "10 cần bạn" })).toBe(button);
  expect(button.querySelector(".needs-count")).toBe(count);
  expect(count).toHaveTextContent("10");
  expect([...button.children].map(child => [child.tagName, child.className])).toEqual(structure);
  expect(css).toMatch(/\.needs-count\s*\{[^}]*min-width:\s*2ch/);
  expect(css).toMatch(/\.needs-count\s*\{[^}]*text-align:\s*end/);
  expect(css).not.toMatch(/\.needs-trigger\s*\{[^}]*min-width/);
});

test("trigger_primitive_and_full_row_title", async () => {
  const view = await setup();
  const button = screen.getByRole("button", { name: "3 cần bạn" });
  expect(button).toHaveClass("btn", "btn-ghost", "btn-sm", "needs-trigger");
  expect(css).toContain("font-variant-numeric: tabular-nums");
  // S-VI-6: the queue trigger is the chrome's compact needs-you pill.
  expect(css).toMatch(/\.needs-trigger\s*\{[^}]*height:\s*20px/);
  await openQueue(view);
  const row = current();
  const session = view.api.sessions.find(s => s.id === "s-perm")!;
  const project = useProjects.getState().projects.find(p => p.id === session.project_id)!;
  expect(within(row).getByTitle(`${project.name} · ${session.title}`)).toBeInTheDocument();
});

// S-TEAM-4 (M20-T27): the bar keeps the tabs and the window controls; the queue and Settings are not in it
test("title_bar_has_no_queue_and_no_theme_button", async () => {
  const view = renderWithApi(<TitleBar />);
  await act(() => useSessions.getState().load(view.api));
  expect(document.querySelector(".needs-trigger")).toBeNull();
  expect(document.querySelector(".tb-right")).toBeNull();
});

// QA: only spawn requests need attention. Mock IPC reads/answers, then deliver core events explicitly;
// this does not assume a private FakeApi request-seeding representation from T16.
async function queueApp(requests: SpawnRequest[], { shell = false, ownItem = false, leadId = "s-wait" } = {}) {
  const api = new FakeApi();
  api.sessions.forEach(s => { s.state = "done"; s.unread = false; });
  const lead = api.sessions.find(s => s.id === leadId)!;
  lead.team = { role: "lead" };
  lead.state = ownItem ? "needs_permission" : "waiting_input";
  let pending = [...requests];
  vi.spyOn(api, "teamRequests").mockImplementation(async () => [...pending]);
  vi.spyOn(api, "teamView").mockImplementation(async id => mkView({ lead_id: id, spawn_requests: pending.filter(r => r.lead_id === id) }));
  const answer = vi.spyOn(api, "teamSpawnAnswer").mockResolvedValue(undefined);
  const view = renderWithApi(shell ? <><TitleBar /><StatusBar /><Sidebar /></> : <NeedsQueue />, api);
  unsubscribe = wireStores(api);
  await act(async () => { await useProjects.getState().load(api); await useSessions.getState().load(api); });
  const { useTeam } = await import("../../state/team");
  // Standalone queue fixtures do not mount App's startup; use the public T17 hydration boundary.
  await act(async () => useTeam.getState().hydrate(api));
  const setRequests = (next: SpawnRequest[]) => {
    pending = next;
    act(() => api.emit("team-changed", mkView({ lead_id: leadId, spawn_requests: next.filter(r => r.lead_id === leadId) })));
  };
  const open = async (count = requests.length + Number(ownItem)) => {
    await view.user.click(within(shell ? screen.getByRole("contentinfo", { name: "Thanh trạng thái" }) : document.body).getByRole("button", { name: `${count} cần bạn` }));
  };
  return { ...view, answer, open, setRequests, lead };
}
const spawn = (edit = true, request_id = "sr-1") => mkSpawn({ request_id, lead_id: "s-wait", title: edit ? "Sửa API" : "Đọc log", agent: edit ? "codex" : "claude", edit });
const spawnRow = (id = "sr-1") => screen.queryAllByRole("group").find(row => row.dataset.requestId === id)!;
const allowSpawn = (id = "sr-1") => within(spawnRow(id)).getByRole("button", { name: /Cho phép|Bấm lần nữa để cho phép/ });
const key = (value: string) => fireEvent.keyDown(document.activeElement ?? document.body, { key: value });

// T18-01
// S-TEAM-7
test("spawn_request_in_queue_edit_two_press", async () => {
  const requests = [spawn(), spawn(false, "sr-2")];
  const view = await queueApp(requests);
  await view.open();
  expect(within(spawnRow()).getByText("Tạo Sửa API (Codex, được sửa, worktree mới)?")).toBeInTheDocument();
  const button = allowSpawn();
  expect(button).toHaveClass("btn-destructive");
  await view.user.keyboard("a");
  expect(view.answer).not.toHaveBeenCalled();
  expect(allowSpawn()).toBe(button);
  expect(button).toHaveAccessibleName("Bấm lần nữa để cho phép");
  expect(button).toHaveClass("btn-outline", "perm-armed");
  expect(button).not.toHaveClass("btn-destructive");
  expect(document.querySelector('[aria-live="polite"].sr-only')).toHaveTextContent("Bấm lần nữa để cho phép");
  await view.user.keyboard("a");
  expect(view.answer).toHaveBeenCalledExactlyOnceWith("sr-1", true);
  view.setRequests([requests[1]!]);
  expect(spawnRow()).toBeUndefined();
  expect(within(spawnRow("sr-2")).getByText("Tạo Đọc log (Claude Code, chỉ đọc)?")).toBeInTheDocument();
  expect(allowSpawn("sr-2")).not.toHaveClass("btn-destructive");
  await view.user.keyboard("a");
  expect(view.answer.mock.calls).toEqual([["sr-1", true], ["sr-2", true]]);
});

// T18-04 / S-TEAM-7
test.each([
  [false, "a", true], [false, "click-allow", true], [false, "d", false],
  [false, "click-deny", false], [true, "d", false], [true, "click-deny", false],
] as const)("read_only_spawn_allow_deny_one_press: edit=%s %s", async (edit, action, allow) => {
  const view = await queueApp([spawn(edit)]);
  await view.open();
  if (action.startsWith("click")) await view.user.click(within(spawnRow()).getByRole("button", { name: allow ? "Cho phép" : "Từ chối" }));
  else await view.user.keyboard(action === "a" ? "aa" : "dd");
  expect(view.answer).toHaveBeenCalledExactlyOnceWith("sr-1", allow);
  expect(screen.queryByRole("button", { name: "Bấm lần nữa để cho phép" })).toBeNull();
});

// T18-05 / S-TEAM-7
test.each(["click-click", "a-a", "a-click", "click-a"])("edit_spawn_mixed_click_and_key_share_one_armed_state: %s", async path => {
  const view = await queueApp([spawn()]);
  await view.open();
  for (const [i, press] of path.split("-").entries()) {
    if (press === "a") await view.user.keyboard("a"); else await view.user.click(allowSpawn());
    expect(view.answer).toHaveBeenCalledTimes(i);
  }
  expect(view.answer).toHaveBeenCalledExactlyOnceWith("sr-1", true);
});

// T18-06 / S-TEAM-7
test("edit_spawn_arm_expires_after_five_seconds", async () => {
  const view = await queueApp([spawn()]); await view.open();
  vi.useFakeTimers();
  act(() => key("a"));
  await act(() => vi.advanceTimersByTimeAsync(4999));
  expect(allowSpawn()).toHaveAccessibleName("Bấm lần nữa để cho phép");
  await act(() => vi.advanceTimersByTimeAsync(1));
  expect(allowSpawn()).toHaveAccessibleName("Cho phép");
  act(() => key("a"));
  expect(allowSpawn()).toHaveAccessibleName("Bấm lần nữa để cho phép");
  expect(view.answer).not.toHaveBeenCalled();
});

// T18-07 / S-TEAM-7
test.each(["n", "deny", "window-blur", "button-blur", "popover-closed"])("edit_spawn_disarms_on_next_deny_blur: %s", async action => {
  const requests = [spawn(), spawn(true, "sr-2")];
  const view = await queueApp(requests); await view.open();
  await view.user.keyboard("a");
  expect(allowSpawn()).toHaveAccessibleName("Bấm lần nữa để cho phép");
  if (action === "n") { await view.user.keyboard("nn"); }
  else if (action === "deny") {
    await view.user.keyboard("d");
    expect(view.answer).toHaveBeenCalledExactlyOnceWith("sr-1", false);
    view.setRequests([requests[1]!]);
  } else if (action === "window-blur") act(() => window.dispatchEvent(new Event("blur")));
  else if (action === "button-blur") act(() => within(spawnRow()).getByRole("button", { name: "Mở" }).focus());
  else { await view.user.keyboard("{Escape}"); await view.open(); }
  const id = action === "deny" ? "sr-2" : "sr-1";
  expect(allowSpawn(id)).toHaveAccessibleName("Cho phép");
  await view.user.click(allowSpawn(id));
  expect(allowSpawn(id)).toHaveAccessibleName("Bấm lần nữa để cho phép");
  expect(view.answer.mock.calls.filter(([, allow]) => allow)).toHaveLength(0);
});

// T18-08 / S-TEAM-7
test.each(["a", "Enter", " "])("holding_a_or_enter_on_edit_allow_does_not_confirm: %s", async pressed => {
  const view = await queueApp([spawn()]); await view.open();
  const button = allowSpawn();
  act(() => button.focus());
  await view.user.keyboard(pressed === "Enter" ? "{Enter}" : pressed);
  expect(button).toHaveAccessibleName("Bấm lần nữa để cho phép");
  if (pressed === "a") fireEvent.keyDown(document.body, { key: pressed, repeat: true });
  else if (fireEvent.keyDown(button, { key: pressed, repeat: true })) fireEvent.click(button);
  expect(view.answer).not.toHaveBeenCalled();
  fireEvent.keyUp(button, { key: pressed });
  await view.user.keyboard(pressed === "Enter" ? "{Enter}" : pressed);
  expect(view.answer).toHaveBeenCalledExactlyOnceWith("sr-1", true);
});

// T18-09 / S-TEAM-4: Split opens sessions, so its badge deliberately excludes spawn requests.
test("spawn_item_is_counted_everywhere_the_queue_is", async () => {
  const requests = [spawn(false), spawn(false, "sr-2")];
  const view = await queueApp(requests, { shell: true, ownItem: true });
  const counts = (n: number) => {
    // the queue is the status bar's (S-TEAM-4); the title bar has none
    expect(within(screen.getByRole("banner")).queryByRole("button", { name: /cần bạn/ })).toBeNull();
    expect(within(screen.getByRole("contentinfo", { name: "Thanh trạng thái" })).getByRole("button", { name: `${n} cần bạn` })).toBeInTheDocument();
    expect(document.querySelector('[data-testid="splitview-badge"]')).toHaveTextContent("1");
  };
  counts(3); await view.open(3);
  await view.user.click(allowSpawn());
  expect(view.answer).toHaveBeenCalledExactlyOnceWith("sr-1", true);
  view.setRequests([requests[1]!]); counts(2);
});

// T18-10
test("spawn_items_do_not_collide_with_their_leads_own_item", async () => {
  const requests = [mkSpawn({ request_id: "sr-1", lead_id: "s-perm", edit: false }), mkSpawn({ request_id: "sr-2", lead_id: "s-perm", edit: false })];
  const view = await queueApp(requests, { ownItem: true, leadId: "s-perm" }); await view.open(3);
  const rows = screen.getAllByRole("group"); expect(rows).toHaveLength(3);
  for (const attr of ["aria-labelledby", "aria-describedby"]) {
    const ids = rows.map(row => row.getAttribute(attr)); expect(new Set(ids).size).toBe(3);
    ids.forEach(id => expect(document.getElementById(id!)).not.toBeNull());
  }
  expect(current()).not.toHaveAttribute("data-request-id", "sr-1");
  await view.user.keyboard("n"); expect(current()).toHaveAttribute("data-request-id", "sr-1");
  await view.user.keyboard("n"); expect(current()).toHaveAttribute("data-request-id", "sr-2");
  await view.user.keyboard("n"); expect(current()).not.toHaveAttribute("data-request-id", "sr-2");
  await view.user.click(allowSpawn()); view.setRequests([requests[1]!]);
  expect(screen.getAllByRole("group")).toHaveLength(2); expect(current()).toBeInTheDocument();
  act(() => useSessions.getState().remove("s-perm"));
  expect(screen.getByRole("menu")).toBeInTheDocument();
  expect(screen.queryByText(/undefined/)).toBeNull();
  const orphan = spawnRow("sr-2");
  if (orphan) expect(orphan.querySelector(".needs-from")).toHaveTextContent(useProjects.getState().projects.find(p => p.id === view.lead.project_id)!.name);
});

// T18-12
test.each(["o", "Enter", "click"])("spawn_item_open_goes_to_the_lead: %s", async action => {
  const view = await queueApp([spawn()]); await view.open();
  if (action === "click") await view.user.click(within(spawnRow()).getByRole("button", { name: "Mở" }));
  else await view.user.keyboard(action === "Enter" ? "{Enter}" : action);
  expect(useUi.getState().currentSessionId).toBe("s-wait");
  expect(screen.queryByRole("menu")).toBeNull(); expect(view.answer).not.toHaveBeenCalled();
});

// T18-13: reject at the mocked IPC boundary; FakeApi's private request storage is not a fixture API.
test.each([false, true])("failed_spawn_answer_flashes_and_can_retry: edit=%s", async edit => {
  const view = await queueApp([spawn(edit)]); await view.open();
  view.answer.mockRejectedValueOnce(new Error("boom"));
  await view.user.keyboard(edit ? "aa" : "a");
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Đã xảy ra lỗi", detail: "boom" }));
  expect(spawnRow()).toBeInTheDocument(); expect(allowSpawn()).toHaveAccessibleName("Cho phép");
  await view.user.keyboard("a"); expect(view.answer).toHaveBeenCalledTimes(edit ? 1 : 2);
  if (edit) await view.user.keyboard("a");
  expect(view.answer.mock.calls).toEqual([["sr-1", true], ["sr-1", true]]);
});

// T18-14
test("spawn_request_arriving_and_leaving_while_open", async () => {
  const first = spawn(); const second = spawn(true, "sr-2");
  const view = await queueApp([first]); await view.open();
  const original = current(); view.setRequests([first, second]);
  expect(spawnRow("sr-2")).toBeInTheDocument(); expect(current()).toBe(original);
  await view.user.keyboard("a"); view.setRequests([second]);
  expect(current()).toHaveAttribute("data-request-id", "sr-2");
  expect(allowSpawn("sr-2")).toHaveAccessibleName("Cho phép");
  await view.user.keyboard("a"); expect(view.answer).not.toHaveBeenCalled();
  view.setRequests([]);
  expect(screen.getByText("Không có gì cần bạn")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "0 cần bạn" })).toBeInTheDocument();
  await view.user.keyboard("{Escape}");
  expect(screen.queryByRole("button", { name: /cần bạn/ })).toBeNull();
});

// T18-15 / S-TEAM-13: real startup, without manually hydrating useTeam.
test("queue_hydrates_spawn_requests_only_when_a_team_exists", async () => {
  for (const team of [true, false]) {
    const api = new FakeApi();
    api.sessions.forEach(s => { s.state = "done"; s.unread = false; s.team = null; });
    const lead = api.sessions.find(s => s.id === "s-wait")!;
    if (team) { lead.team = { role: "lead" }; lead.state = "waiting_input"; }
    const requests = vi.spyOn(api, "teamRequests").mockResolvedValue(team ? [spawn(false)] : []);
    const viewCall = vi.spyOn(api, "teamView");
    const view = renderWithApi(<App />, api);
    await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
    if (team) {
      expect(await within(screen.getByRole("contentinfo", { name: "Thanh trạng thái" })).findByRole("button", { name: "1 cần bạn" })).toHaveAttribute("aria-expanded", "false");
      expect(requests).toHaveBeenCalledTimes(1);
      await act(async () => Promise.resolve()); expect(requests).toHaveBeenCalledTimes(1);
    } else {
      expect(requests).not.toHaveBeenCalled(); expect(viewCall).not.toHaveBeenCalled();
      expect(screen.queryByRole("button", { name: /cần bạn/ })).toBeNull();
      const { useTeam } = await import("../../state/team"); expect(useTeam.getState().requests()).toEqual([]);
    }
    view.unmount();
  }
});

// T18-16
test.each(['<img src=x onerror=alert(1)> Sửa', "x".repeat(200), "Dòng một\nDòng hai"])("spawn_item_text_is_plain_and_clipped: %s", async title => {
  const view = await queueApp([mkSpawn({ request_id: "sr-1", title, edit: false, agent: "claude" })]); await view.open();
  const detail = spawnRow().querySelector(".needs-detail")!;
  expect(detail.textContent).toBe(`Tạo ${title} (Claude Code, chỉ đọc)?`);
  expect(detail).toHaveAttribute("title", `Tạo ${title} (Claude Code, chỉ đọc)?`);
  expect(spawnRow().querySelector("img")).toBeNull();
  const rule = css.match(/[^{}]*\.needs-detail[^{}]*\{([^}]*)\}/)![1]!;
  for (const declaration of ["min-width: 0", "overflow-x: clip", "text-overflow: ellipsis", "white-space: nowrap"]) expect(rule).toContain(declaration);
});

// T18-26: jsdom cannot prove geometry; the 960px screenshot belongs to the lead's manual pass.
test("queue_popover_fits_960", async () => {
  expect(css).toMatch(/\.needs-actions\s*\{[^}]*flex-wrap:\s*wrap/);
  const spawnRules = [...css.matchAll(/[^{}]*\.needs-spawn[^{}]*\{([^}]*)\}/g)];
  expect(spawnRules.length).toBeGreaterThan(0);
  for (const [, rule] of spawnRules) {
    for (const declaration of ["min-width: 0", "overflow-x: clip", "text-overflow: ellipsis"]) expect(rule).toContain(declaration);
  }
  const view = await queueApp([spawn()]); await view.open(); await view.user.keyboard("a");
  const button = allowSpawn();
  expect(button.querySelector(".perm-label")).not.toBeNull();
  expect(button.querySelector(".perm-sizer")).toHaveTextContent("Bấm lần nữa để cho phép");
  // PermissionCard-only selectors do not style a queue button. Accept global or queue-scoped rules.
  const styles = [...(css + permissionCss).matchAll(/([^{}]+)\{([^}]*)\}/g)]
    .filter(([, selector]) => !selector!.includes(".permcard")).map(match => match[0]).join("\n");
  expect(styles).toMatch(/\.perm-label\s*\{[^}]*display:\s*grid/);
  expect(styles).toMatch(/\.perm-label\s*>\s*span\s*\{[^}]*grid-area:\s*1\s*\/\s*1/);
  expect(styles).toMatch(/\.perm-sizer\s*\{[^}]*visibility:\s*hidden/);
  expect(styles).toMatch(/\.perm-armed\s*\{[^}]*color:\s*var\(--destructive-text\)/);
});
