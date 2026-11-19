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
  await view.user.click(screen.getByRole("button", { name: "Cần bạn · 3" }));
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

// S-TEAM-4
test("title_bar_and_status_bar_show_the_same_count", async () => {
  const api = new FakeApi();
  nonRiskyPeek(api);
  const view = renderWithApi(<><TitleBar /><StatusBar /></>, api);
  unsubscribe = subscribeSessions(view.api);
  await act(async () => useSessions.getState().load(view.api));
  const expectCounts = (n: number) => {
    const status = screen.getByRole("contentinfo", { name: "Thanh trạng thái" });
    const label = status.querySelector(".sbi.static")!.getAttribute("aria-label")!;
    const count = Number(label.match(/(\d+) cần bạn/)![1]);
    expect(count).toBe(n);
    expect(screen.getByRole("button", { name: `Cần bạn · ${count}` })).toBeInTheDocument();
  };
  expectCounts(3);
  await view.user.click(screen.getByRole("button", { name: "Cần bạn · 3" }));
  await view.user.click(await screen.findByRole("button", { name: "Cho phép" }));
  expectCounts(2);
  const reply = screen.getAllByRole("group").find(row => row.getAttribute("data-session-id") === "s-wait")!;
  await view.user.click(within(reply).getByRole("button", { name: "Mở" }));
  await waitFor(() => expectCounts(1));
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
  await waitFor(() => expect(screen.getByRole("button", { name: "Cần bạn · 2" })).toBeInTheDocument());
  await view.user.click(screen.getByRole("button", { name: "Cần bạn · 2" }));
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
  await view.user.click(screen.getByRole("button", { name: "Cần bạn · 3" }));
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
  expect(screen.getByRole("button", { name: "Cần bạn · 3" })).not.toHaveFocus();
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
  const trigger = screen.getByRole("button", { name: "Cần bạn · 3" });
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
  await view.user.click(screen.getByRole("button", { name: "Needs you · 3" }));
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
  await view.user.click(screen.getByRole("button", { name: "Cần bạn · 3" }));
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
  const button = screen.getByRole("button", { name: "Cần bạn · 3" });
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
  await waitFor(() => expect(useFlash.getState().text).toBe("permission failed"));
  expect(screen.getAllByRole("group")).toHaveLength(3);
  await view.user.keyboard("a");
  expect(answers(view.api)).toHaveLength(2);
});

test("last_answer_keeps_empty_popover_until_escape", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-a2")!.state = "done";
  api.sessions.find(s => s.id === "s-wait")!.unread = false;
  const view = await setup(api);
  await view.user.click(screen.getByRole("button", { name: "Cần bạn · 1" }));
  await screen.findByText("Bash · git push");
  const trigger = screen.getByRole("button", { name: "Cần bạn · 1" });
  await view.user.click(screen.getByRole("button", { name: "Cho phép" }));
  expect(screen.getByText("Không có gì cần bạn")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Cần bạn · 0" })).toBe(trigger);
  expect(trigger.isConnected).toBe(true);
  const focus = vi.spyOn(trigger, "focus");
  await view.user.keyboard("{Escape}");
  expect(focus).toHaveBeenCalledWith({ preventScroll: true });
  expect(screen.queryByRole("menu")).toBeNull();
  expect(screen.queryByRole("button", { name: /Cần bạn ·/ })).toBeNull();
});

test.each(["vi", "en"] as const)("footer_has_one_pair_per_shortcut: %s", async language => {
  const view = await setup();
  act(() => setLanguage(language));
  await view.user.click(screen.getByRole("button", { name: language === "vi" ? "Cần bạn · 3" : "Needs you · 3" }));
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
  const button = screen.getByRole("button", { name: "Cần bạn · 9" });
  const count = button.querySelector(".needs-count");
  expect(count).not.toBeNull();
  expect(count).toHaveTextContent("9");
  const structure = [...button.children].map(child => [child.tagName, child.className]);
  act(() => useSessions.getState().upsert({ ...session, id: "need-9" }));
  expect(screen.getByRole("button", { name: "Cần bạn · 10" })).toBe(button);
  expect(button.querySelector(".needs-count")).toBe(count);
  expect(count).toHaveTextContent("10");
  expect([...button.children].map(child => [child.tagName, child.className])).toEqual(structure);
  expect(css).toMatch(/\.needs-count\s*\{[^}]*min-width:\s*2ch/);
  expect(css).toMatch(/\.needs-count\s*\{[^}]*text-align:\s*start/);
  expect(css).not.toMatch(/\.needs-trigger\s*\{[^}]*min-width/);
});

test("trigger_primitive_and_full_row_title", async () => {
  const view = await setup();
  const button = screen.getByRole("button", { name: "Cần bạn · 3" });
  expect(button).toHaveClass("btn", "btn-ghost", "btn-sm", "needs-trigger");
  expect(css).toContain("font-variant-numeric: tabular-nums");
  expect(css).toContain("height: var(--h-field-compact)");
  await openQueue(view);
  const row = current();
  const session = view.api.sessions.find(s => s.id === "s-perm")!;
  const project = useProjects.getState().projects.find(p => p.id === session.project_id)!;
  expect(within(row).getByTitle(`${project.name} · ${session.title}`)).toBeInTheDocument();
});

test("titlebar_places_queue_before_theme", async () => {
  const view = renderWithApi(<TitleBar />);
  await act(() => useSessions.getState().load(view.api));
  const right = document.querySelector(".tb-right")!;
  expect(right.firstElementChild).toHaveClass("needs-trigger");
});
