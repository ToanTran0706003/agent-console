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
import type { SessionPeek } from "../../bindings/SessionPeek";
import { setLanguage } from "../../i18n";

let unsubscribe: (() => void) | undefined;
afterEach(() => { unsubscribe?.(); vi.restoreAllMocks(); vi.useRealTimers(); });

async function setup(api = new FakeApi()) {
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
  await view.user.click(screen.getByRole("button", { name: "Cần bạn · 2" }));
  await screen.findByText("Bash · git push");
}
const current = () => screen.getAllByRole("option").find(row => row.getAttribute("aria-selected") === "true")!;
const answers = (api: FakeApi) => api.calls.filter(c => c.name === "sessionPermission");

test("a_allows_d_denies_n_next", async () => {
  const view = await setup();
  await openQueue(view);
  expect(current()).toHaveAttribute("data-session-id", "s-perm");
  await view.user.keyboard("n");
  expect(current()).toHaveAttribute("data-session-id", "s-a2");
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
  vi.spyOn(api, "sessionPeek").mockImplementation(() => new Promise(done => { resolve = done; }));
  const view = await setup(api);
  act(() => useUi.getState().setHostFilter("another-host"));
  await view.user.click(screen.getByRole("button", { name: "Cần bạn · 2" }));
  expect(screen.getAllByRole("option")).toHaveLength(2);
  expect(screen.getByText("Đang hỏi bạn")).toBeInTheDocument();
  await view.user.keyboard("ad");
  expect(answers(api)).toHaveLength(0);
  await act(async () => resolve(peek));
  await screen.findByText("Bash · git push");
  const answer = vi.spyOn(api, "sessionPermission").mockImplementation(() => new Promise(() => {}));
  await view.user.keyboard("aa");
  expect(answer).toHaveBeenCalledTimes(1);
  expect(screen.getAllByRole("option")).toHaveLength(2);
});

test("selecting_last_row_then_removing_it_keeps_current_in_range", async () => {
  const view = await setup();
  await openQueue(view);
  await view.user.keyboard("n");
  act(() => useSessions.getState().remove("s-a2"));
  expect(current()).toHaveAttribute("data-session-id", "s-perm");
  await view.user.keyboard("o");
  expect(useUi.getState().currentSessionId).toBe("s-perm");
});

test("english_labels_and_row_open_button", async () => {
  const view = await setup();
  act(() => setLanguage("en"));
  await view.user.click(screen.getByRole("button", { name: "Needs you · 2" }));
  const rows = screen.getAllByRole("option");
  expect(within(rows[1]!).getByText("Error")).toBeInTheDocument();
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
  await setup(api);
  expect(screen.queryByRole("button")).toBeNull();
});

test("question_item_ignores_a_and_d", async () => {
  const api = new FakeApi();
  const read = api.sessionPeek.bind(api);
  vi.spyOn(api, "sessionPeek").mockImplementation(async id => ({ ...await read(id), pending_permission: null }));
  const view = await setup(api);
  await view.user.click(screen.getByRole("button", { name: "Cần bạn · 2" }));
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
  const button = screen.getByRole("button", { name: "Cần bạn · 2" });
  await openQueue(view);
  expect(view.api.calls.filter(c => c.name === "sessionPeek").map(c => c.args[0])).toEqual(["s-perm"]);
  await view.user.keyboard("{Escape}");
  expect(button).toHaveFocus();
  expect(button).toHaveAttribute("aria-expanded", "false");
  await view.user.keyboard("adno");
  expect(answers(view.api)).toHaveLength(0);
  expect(useUi.getState().currentSessionId).toBeNull();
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
  expect(screen.getAllByRole("option")).toHaveLength(2);
  await view.user.keyboard("a");
  expect(answers(view.api)).toHaveLength(2);
});

test("last_answer_keeps_empty_popover_until_escape", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-a2")!.state = "done";
  const view = await setup(api);
  await view.user.click(screen.getByRole("button", { name: "Cần bạn · 1" }));
  await screen.findByText("Bash · git push");
  await view.user.click(screen.getByRole("button", { name: "Cho phép" }));
  expect(screen.getByText("Không có gì cần bạn")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /Cần bạn ·/ })).toBeNull();
  await view.user.keyboard("{Escape}");
  expect(screen.queryByRole("menu")).toBeNull();
});

test("count_width_stable", async () => {
  const view = await setup();
  const button = screen.getByRole("button", { name: "Cần bạn · 2" });
  expect(button).toHaveClass("btn", "btn-ghost", "btn-sm", "needs-trigger");
  expect(css).toMatch(/min-width:\s*\d+px/);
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
