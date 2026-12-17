import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { withDeadlines } from "../../ipc/deadline";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTranscript } from "../../state/transcript";
import { wireStores } from "../../state/wire";
import { renderWithApi } from "../../test/render";
import { Flash, useFlash } from "../../ui/flash";
import { useOverlayStore } from "../../ui/overlay";
import { ChatView } from "../../next/ChatView";
import { formatCountdown, PermissionCard } from "./PermissionCard";

let off: (() => void) | undefined;

// S-RS-15: a large Write is bounded until the user explicitly expands it.
test("big_input_shows_its_head_and_all_on_request", async () => {
  setLanguage("en");
  const api = new FakeApi();
  const request: TranscriptItem = { seq: 4, at: "t", event: { type: "permission_requested", request_id: "req-1",
    tool: "Write", input: { content: "x".repeat(200_000) }, reason: null, deadline: new Date(Date.now() + 60_000).toISOString() } };
  const { container } = renderWithApi(<PermissionCard sessionId="s-perm" request={request} />, api);
  await act(async () => {});
  const full = '{\n  "content": "' + "x".repeat(200_000) + '"\n}';
  expect(container.querySelector("pre")?.textContent).toBe('{\n  "content": "' + "x".repeat(3984));
  const expand = screen.getByRole("button", { name: "Show all (200,019 characters)" });
  fireEvent.click(expand);
  expect(container.querySelector("pre")?.textContent).toBe(full);
  fireEvent.click(screen.getByRole("button", { name: "Show less" }));
  expect(container.querySelector("pre")?.textContent).toHaveLength(4000);
});

// S-RS-15: cutting between a surrogate pair must not corrupt the input head.
test("input_head_keeps_a_whole_unicode_character", () => {
  setLanguage("en");
  const request: TranscriptItem = { seq: 4, at: "t", event: { type: "permission_requested", request_id: "req-1",
    tool: "Write", input: { content: "x".repeat(3983) + "🙂" + "y".repeat(100) }, reason: null, deadline: new Date(Date.now() + 60_000).toISOString() } };
  const { container } = renderWithApi(<PermissionCard sessionId="s-perm" request={request} />, new FakeApi());
  expect(container.querySelector("pre")?.textContent).toBe('{\n  "content": "' + "x".repeat(3983) + "🙂");
});

// S-RS-15, S-CH-11: command and plan safety override the display cap.
test.each(["Bash", "ExitPlanMode"])("shell_command_is_never_cut: %s", tool => {
  const text = "safe-looking start\n" + "x".repeat(10_000) + "\nimportant ending";
  const request: TranscriptItem = { seq: 4, at: "t", event: { type: "permission_requested", request_id: "req-1", tool,
    input: tool === "Bash" ? { command: text } : { plan: text }, reason: null, deadline: new Date(Date.now() + 60_000).toISOString() } };
  const { container } = renderWithApi(<PermissionCard sessionId="s-perm" request={request} />, new FakeApi());
  expect(container.querySelector("pre")?.textContent).toBe(text);
  expect(screen.queryByRole("button", { name: /Show all|Hiện đầy đủ/ })).toBeNull();
});

// S-RS-15: clock ticks must not rebuild the card or serialise its input/key.
test("countdown_tick_does_not_rerender_the_card", async () => {
  setLanguage("en");
  vi.useFakeTimers();
  const api = new FakeApi();
  const request: TranscriptItem = { seq: 4, at: "t", event: { type: "permission_requested", request_id: "req-1", tool: "Write",
    input: { content: "hello" }, reason: null, deadline: new Date(Date.now() + 60_000).toISOString() } };
  renderWithApi(<PermissionCard sessionId="s-perm" request={request} />, api);
  await act(async () => {});
  const stringify = vi.spyOn(JSON, "stringify");
  try {
    for (let i = 0; i < 5; i++) await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
    expect(stringify).not.toHaveBeenCalled();
    expect(screen.getByRole("timer")).toHaveTextContent("0:55");
  } finally { stringify.mockRestore(); }
});

// S-RS-12, S-GL-8
test("answer_that_never_returns_frees_the_buttons_with_retry", async () => {
  setLanguage("vi");
  vi.useFakeTimers();
  const target = new FakeApi();
  const answer = vi.spyOn(target, "sessionPermission").mockImplementation(() => new Promise(() => {}));
  const api = withDeadlines(target);
  renderWithApi(<><PermissionCard sessionId="s-perm" request={target.seed.transcripts["s-perm"]![3]!} /><Flash /></>, api);
  await act(async () => {});
  const deny = screen.getByRole("button", { name: /^Từ chối/ });
  deny.focus();
  fireEvent.click(deny);
  expect(deny).toBeDisabled();
  deny.blur(); // Browser focus can fall to body when the pressed button becomes disabled.
  await act(async () => { await vi.advanceTimersByTimeAsync(10_000); });
  expect(deny).toBeEnabled();
  expect(deny).toHaveFocus();
  fireEvent.click(screen.getByRole("button", { name: "Thử lại" }));
  expect(answer).toHaveBeenNthCalledWith(2, "s-perm", "req-1", { type: "deny", reason: null });
  expect(deny).toBeDisabled();
  await act(async () => { await vi.advanceTimersByTimeAsync(10_000); });
});

// S-RS-12: Retry keeps the already-confirmed decision and cannot send twice while busy.
test("deadline_retry_does_not_rearm_a_confirmed_risky_allow", async () => {
  setLanguage("vi");
  vi.useFakeTimers();
  const target = new FakeApi();
  const peek = await target.sessionPeek("s-perm");
  vi.spyOn(target, "sessionPeek").mockResolvedValue({ ...peek, pending_permission: { ...peek.pending_permission!, risky: true } });
  const answer = vi.spyOn(target, "sessionPermission").mockImplementation(() => new Promise(() => {}));
  renderWithApi(<PermissionCard sessionId="s-perm" request={target.seed.transcripts["s-perm"]![3]!} />, withDeadlines(target));
  await act(async () => {});
  const allow = screen.getByRole("button", { name: /^Cho phép/ });
  fireEvent.click(allow);
  expect(answer).not.toHaveBeenCalled();
  fireEvent.click(allow);
  expect(answer).toHaveBeenCalledTimes(1);
  await act(async () => { await vi.advanceTimersByTimeAsync(10_000); });
  const retry = useFlash.getState().messages.at(-1)?.action;
  expect(retry).toBeDefined();
  act(() => { retry!.onClick(); retry!.onClick(); });
  expect(answer).toHaveBeenCalledTimes(2);
  expect(answer).toHaveBeenLastCalledWith("s-perm", "req-1", { type: "allow" });
  await act(async () => { await vi.advanceTimersByTimeAsync(10_000); });
});
afterEach(() => {
  off?.();
  off = undefined;
  vi.useRealTimers();
});

/** The chat view of `sessionId` with the stores `App` would have loaded and its transcript opened. */
async function renderChat(sessionId: string, { api = new FakeApi(), wired = false, risky = false } = {}) {
  // Existing one-press tests exercise a non-risky peek; risk-specific tests use the real classifier.
  if (!risky) {
    const read = api.sessionPeek.bind(api);
    vi.spyOn(api, "sessionPeek").mockImplementation(async id => {
      const peek = await read(id);
      return { ...peek, pending_permission: peek.pending_permission ? { ...peek.pending_permission, risky: false } : null };
    });
  }
  const view = renderWithApi(<ChatView sessionId={sessionId} />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    await useTranscript.getState().fetch(api, sessionId);
  });
  if (wired) off = wireStores(api);
  return view;
}

test("formatCountdown", () => {
  expect(formatCountdown(299_000)).toBe("4:59");
  expect(formatCountdown(-5)).toBe("0:00");
  expect(formatCountdown(600_000)).toBe("10:00");
  expect(formatCountdown(0)).toBe("0:00");
  expect(formatCountdown(61_000)).toBe("1:01");
  expect(formatCountdown(59_001)).toBe("1:00"); // a started second still counts
});

// S-TEAM-4
test("holding_a_does_not_confirm", async () => {
  const { api } = await renderChat("s-perm", { risky: true });
  const answer = vi.spyOn(api, "sessionPermission").mockResolvedValue(undefined);
  fireEvent.keyDown(document.body, { key: "a" });
  fireEvent.keyDown(document.body, { key: "a", repeat: true });
  expect(answer).not.toHaveBeenCalled();
  fireEvent.keyUp(document.body, { key: "a" });
  fireEvent.keyDown(document.body, { key: "a" });
  expect(answer).toHaveBeenCalledExactlyOnceWith("s-perm", "req-1", { type: "allow" });
});

// S-TEAM-4
test.each(["Enter", " "])("holding_enter_on_allow_does_not_confirm: %s", async key => {
  const { api, user } = await renderChat("s-perm", { risky: true });
  const answer = vi.spyOn(api, "sessionPermission").mockResolvedValue(undefined);
  const button = screen.getByRole("button", { name: /^Cho phép/ });
  button.focus();
  await user.keyboard(key === "Enter" ? "{Enter}" : " ");
  // jsdom has no native button activation: emulate the browser default only if keydown was not cancelled.
  if (fireEvent.keyDown(button, { key, repeat: true })) fireEvent.click(button);
  expect(answer).not.toHaveBeenCalled();
  fireEvent.keyUp(button, { key });
  await user.keyboard(key === "Enter" ? "{Enter}" : " ");
  expect(answer).toHaveBeenCalledExactlyOnceWith("s-perm", "req-1", { type: "allow" });
});

// S-TEAM-4
test("non_risky_request_never_shows_risk_banner", async () => {
  const api = new FakeApi();
  const peek = await api.sessionPeek("s-perm");
  let resolve!: (value: typeof peek) => void;
  vi.spyOn(api, "sessionPeek").mockImplementation(() => new Promise(done => { resolve = done; }));
  const { container } = await renderChat("s-perm", { api, risky: true });
  expect(container.querySelector(".perm-risk")).toBeNull();
  await act(async () => resolve({ ...peek, pending_permission: { ...peek.pending_permission!, risky: false } }));
  expect(container.querySelector(".perm-risk")).toBeNull();
});

// S-TEAM-4
test("stale_peek_retries_and_normal_request_allows_once", async () => {
  const api = new FakeApi();
  const peek = await api.sessionPeek("s-perm");
  const read = vi.spyOn(api, "sessionPeek")
    .mockResolvedValueOnce({ ...peek, pending_permission: { ...peek.pending_permission!, request_id: "another", risky: false } })
    .mockResolvedValue({ ...peek, pending_permission: { ...peek.pending_permission!, risky: false } });
  vi.useFakeTimers();
  await renderChat("s-perm", { api, risky: true });
  const answer = vi.spyOn(api, "sessionPermission").mockResolvedValue(undefined);
  await act(() => vi.advanceTimersByTimeAsync(300));
  fireEvent.keyDown(document.body, { key: "a" });
  expect(answer).toHaveBeenCalledExactlyOnceWith("s-perm", "req-1", { type: "allow" });
  await act(() => vi.advanceTimersByTimeAsync(1000));
  expect(read).toHaveBeenCalledTimes(2);
});

// S-TEAM-4
test("stale_peek_retries_are_bounded_and_cancelled_on_unmount", async () => {
  const api = new FakeApi();
  const peek = await api.sessionPeek("s-perm");
  const read = vi.spyOn(api, "sessionPeek").mockResolvedValue({ ...peek, pending_permission: null });
  vi.useFakeTimers();
  const view = await renderChat("s-perm", { api, risky: true });
  await act(() => vi.advanceTimersByTimeAsync(2000));
  expect(read).toHaveBeenCalledTimes(3);
  view.unmount();
  read.mockClear();
  const next = await renderChat("s-perm", { api, risky: true });
  next.unmount();
  await act(() => vi.advanceTimersByTimeAsync(2000));
  expect(read).toHaveBeenCalledTimes(1);
});

// S-TEAM-4
test.each(["click-click", "a-a", "a-click", "click-a"])("risky_allow_takes_two_presses: %s", async path => {
  const { api, user } = await renderChat("s-perm", { risky: true });
  const answer = vi.spyOn(api, "sessionPermission").mockResolvedValue(undefined);
  const press = async (kind: string) => kind === "a" ? user.keyboard("a") : user.click(screen.getByRole("button", { name: /cho phép/i }));
  const [first, second] = path.split("-");
  await press(first!);
  expect(answer).not.toHaveBeenCalled();
  expect(screen.getByRole("button", { name: /Bấm lần nữa để cho phép/ })).toBeInTheDocument();
  await press(second!);
  expect(answer).toHaveBeenCalledExactlyOnceWith("s-perm", "req-1", { type: "allow" });
});

// S-TEAM-4
test("unknown_peek_takes_two_presses", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "sessionPeek").mockImplementation(() => new Promise(() => {}));
  const answer = vi.spyOn(api, "sessionPermission").mockResolvedValue(undefined);
  const { user } = await renderChat("s-perm", { api, risky: true });
  await user.keyboard("a");
  expect(answer).not.toHaveBeenCalled();
  await user.keyboard("a");
  expect(answer).toHaveBeenCalledTimes(1);
});

// S-TEAM-4
test("risky_confirmation_expires_after_five_seconds", async () => {
  const { api } = await renderChat("s-perm", { risky: true });
  const answer = vi.spyOn(api, "sessionPermission").mockResolvedValue(undefined);
  vi.useFakeTimers();
  act(() => screen.getByRole("button", { name: /^Cho phép/ }).click());
  expect(answer).not.toHaveBeenCalled();
  await act(() => vi.advanceTimersByTimeAsync(5000));
  expect(screen.getByRole("button", { name: /^Cho phép/ })).toBeInTheDocument();
  act(() => screen.getByRole("button", { name: /^Cho phép/ }).click());
  expect(answer).not.toHaveBeenCalled();
});

// S-TEAM-4
test.each(["blur", "button-blur", "window-blur", "deny"])("risky_confirmation_disarms_on_%s", async action => {
  const { api, user } = await renderChat("s-perm", { risky: true });
  const answer = vi.spyOn(api, "sessionPermission").mockResolvedValue(undefined);
  await user.click(screen.getByRole("button", { name: /^Cho phép/ }));
  if (action === "blur") act(() => screen.getByRole("log").focus());
  else if (action === "button-blur") await user.click(screen.getByRole("textbox", { name: /lý do/i }));
  else if (action === "window-blur") act(() => window.dispatchEvent(new Event("blur")));
  else await user.click(screen.getByRole("button", { name: /^Từ chối/ }));
  expect(screen.getByRole("button", { name: /^Cho phép/ })).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: /^Cho phép/ }));
  expect(answer.mock.calls.filter(([, , d]) => d.type !== "deny")).toHaveLength(0);
  if (action === "deny") expect(answer).toHaveBeenCalledExactlyOnceWith("s-perm", "req-1", { type: "deny", reason: null });
});

// S-TEAM-4
test.each(["allow_always", "allow_for_session", "allow_with_execpolicy"] as const)("risky_choice_takes_two_presses: %s", async type => {
  const api = new FakeApi();
  const request = api.seed.transcripts["s-perm"]!.at(-1)!;
  if (request.event.type !== "permission_requested") throw new Error("Expected permission fixture");
  request.event.choices = [{ type }];
  const { user } = await renderChat("s-perm", { api, risky: true });
  const answer = vi.spyOn(api, "sessionPermission").mockResolvedValue(undefined);
  const label = { allow_always: "Luôn cho phép", allow_for_session: "Cho phép cả phiên", allow_with_execpolicy: "Cho phép kèm quy tắc" }[type];
  await user.click(screen.getByRole("button", { name: label }));
  expect(answer).not.toHaveBeenCalled();
  await user.click(screen.getByRole("button", { name: "Bấm lần nữa để cho phép" }));
  expect(answer).toHaveBeenCalledExactlyOnceWith("s-perm", "req-1", { type });
});

// S-TEAM-4
test("non_risky_allow_is_one_press", async () => {
  const api = new FakeApi();
  const event = api.seed.transcripts["s-perm"]!.at(-1)!.event;
  if (event.type !== "permission_requested") throw new Error("Expected permission fixture");
  event.input = { command: "git status" };
  const { user } = await renderChat("s-perm", { api, risky: true });
  const answer = vi.spyOn(api, "sessionPermission").mockResolvedValue(undefined);
  await user.keyboard("a");
  expect(answer).toHaveBeenCalledExactlyOnceWith("s-perm", "req-1", { type: "allow" });
});

// S-TEAM-4
test("mismatched_peek_cannot_allow_with_one_press", async () => {
  const api = new FakeApi();
  const read = api.sessionPeek.bind(api);
  vi.spyOn(api, "sessionPeek").mockImplementation(async id => {
    const peek = await read(id);
    return { ...peek, pending_permission: { ...peek.pending_permission!, request_id: "another", risky: false } };
  });
  const { user } = await renderChat("s-perm", { api, risky: true });
  const answer = vi.spyOn(api, "sessionPermission").mockResolvedValue(undefined);
  await user.keyboard("a");
  expect(answer).not.toHaveBeenCalled();
  await user.keyboard("a");
  expect(answer).toHaveBeenCalledTimes(1);
});

// S-CH-7
test("the card names the agent and the tool, shows the command, and answers in two buttons with their keys", async () => {
  await renderChat("s-perm");
  expect(screen.getByText("Claude Code muốn chạy lệnh")).toBeInTheDocument();
  expect(screen.getByText("git push").tagName).toBe("PRE"); // a `command` string as it is
  expect(screen.getByRole("button", { name: /^Cho phép/ })).toHaveTextContent("A");
  expect(screen.getByRole("button", { name: /^Từ chối/ })).toHaveTextContent("D");
  expect(screen.getByRole("textbox", { name: /lý do/i })).toBeInTheDocument();
});

test("an input without a command is shown as indented JSON", async () => {
  const api = new FakeApi();
  api.seed.transcripts["s-perm"]!.splice(3, 1, {
    seq: 4,
    at: "2026-11-16T10:03:00Z",
    event: { type: "permission_requested", request_id: "req-1", tool: "Write", input: { file_path: "C:\\work\\hello.txt", content: "hi" }, reason: null, deadline: new Date(Date.now() + 600_000).toISOString() },
  });
  await renderChat("s-perm", { api });
  const pre = screen.getByText(/"file_path"/);
  expect(pre.tagName).toBe("PRE");
  expect(pre.textContent).toBe(JSON.stringify({ file_path: "C:\\work\\hello.txt", content: "hi" }, null, 2));
});

// S-CH-7
test("allow sends decision; deny sends reason", async () => {
  const { api, user } = await renderChat("s-perm");
  await user.type(screen.getByRole("textbox", { name: /lý do/i }), "chỉ đọc");
  await user.click(screen.getByRole("button", { name: /từ chối/i }));
  expect(api.calls.at(-1)).toEqual({ name: "sessionPermission", args: ["s-perm", "req-1", { type: "deny", reason: "chỉ đọc" }] });
  await user.click(screen.getByRole("button", { name: /cho phép/i }));
  expect(api.calls.at(-1)).toEqual({ name: "sessionPermission", args: ["s-perm", "req-1", { type: "allow" }] });
});

test("a deny without a reason, or with white space only, carries none", async () => {
  const { api, user } = await renderChat("s-perm");
  await user.click(screen.getByRole("button", { name: /từ chối/i }));
  expect(api.calls.at(-1)?.args[2]).toEqual({ type: "deny", reason: null });
  await user.type(screen.getByRole("textbox", { name: /lý do/i }), "   ");
  await user.click(screen.getByRole("button", { name: /từ chối/i }));
  expect(api.calls.at(-1)?.args[2]).toEqual({ type: "deny", reason: null });
});

test("a failed answer says why and leaves the card as it was", async () => {
  const api = new FakeApi();
  const { user } = await renderChat("s-perm", { api });
  api.failNext("sessionPermission", "This request was already answered");
  await user.click(screen.getByRole("button", { name: /cho phép/i }));
  expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Đã xảy ra lỗi", detail: "This request was already answered" });
  expect(screen.getByRole("button", { name: /cho phép/i })).toBeEnabled();
});

test("the buttons wait for the answer, so a second click cannot answer twice", async () => {
  const api = new FakeApi();
  let finish: () => void = () => {};
  vi.spyOn(api, "sessionPermission").mockImplementation(() => new Promise<void>(resolve => (finish = resolve)));
  const { user } = await renderChat("s-perm", { api });
  await user.click(screen.getByRole("button", { name: /cho phép/i }));
  expect(screen.getByRole("button", { name: /cho phép/i })).toBeDisabled();
  expect(screen.getByRole("button", { name: /từ chối/i })).toBeDisabled();
  await act(async () => finish());
  expect(screen.getByRole("button", { name: /cho phép/i })).toBeEnabled();
});

// S-CH-7
test("countdown ticks", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  api.seed.transcripts["s-perm"]!.at(-1)!.event = {
    type: "permission_requested",
    request_id: "req-1",
    tool: "Bash",
    input: { command: "git push" },
    reason: null,
    deadline: new Date(Date.now() + 300_000).toISOString(),
  };
  await renderChat("s-perm", { api });
  expect(screen.getByText("Tự từ chối sau 5:00")).toBeInTheDocument();
  await act(() => vi.advanceTimersByTimeAsync(1000));
  expect(screen.getByText("Tự từ chối sau 4:59")).toBeInTheDocument();
  await act(() => vi.advanceTimersByTimeAsync(299_000));
  expect(screen.getByText("Tự từ chối sau 0:00")).toBeInTheDocument();
  await act(() => vi.advanceTimersByTimeAsync(5000));
  expect(screen.getByText("Tự từ chối sau 0:00")).toBeInTheDocument(); // never negative
});

test("a and d hotkeys act on the pending request", async () => {
  const { api, user } = await renderChat("s-perm");
  await user.keyboard("A");
  expect(api.calls.at(-1)).toEqual({ name: "sessionPermission", args: ["s-perm", "req-1", { type: "allow" }] });
  await user.keyboard("d");
  expect(api.calls.at(-1)).toEqual({ name: "sessionPermission", args: ["s-perm", "req-1", { type: "deny", reason: null }] });
  await user.keyboard("D");
  expect(api.calls.filter(c => c.name === "sessionPermission")).toHaveLength(3);
});

test("a is ignored while typing a reason or with an overlay open", async () => {
  const { api, user } = await renderChat("s-perm");
  const reason = screen.getByRole("textbox", { name: /lý do/i });
  await user.click(reason);
  await user.keyboard("a");
  expect(api.calls.some(c => c.name === "sessionPermission")).toBe(false);
  expect(reason).toHaveValue("a");
  await user.click(document.body);
  act(() => useOverlayStore.getState().openOverlay("x"));
  await user.keyboard("a");
  expect(api.calls.some(c => c.name === "sessionPermission")).toBe(false);
  act(() => useOverlayStore.getState().closeOverlay("x"));
  await user.keyboard("a");
  expect(api.calls.at(-1)?.name).toBe("sessionPermission");
});

test("the keys answer the latest request nobody has answered, and nothing once none is open", async () => {
  const api = new FakeApi();
  const ask = (seq: number, id: string): TranscriptItem => ({
    seq,
    at: "2026-11-16T10:00:00Z",
    event: { type: "permission_requested", request_id: id, tool: "Bash", input: { command: id }, reason: null, deadline: new Date(Date.now() + 600_000).toISOString() },
  });
  const answered = (seq: number, id: string): TranscriptItem => ({ seq, at: "2026-11-16T10:01:00Z", event: { type: "permission_resolved", request_id: id, decision: { type: "allow" }, auto: false, app_closed: false } });
  api.seed.transcripts["s-perm"] = [ask(1, "old"), answered(2, "old"), ask(3, "first"), ask(4, "second")];
  const { user } = await renderChat("s-perm", { api });
  await user.keyboard("a");
  expect(api.calls.at(-1)?.args.slice(0, 2)).toEqual(["s-perm", "second"]);
  act(() => useTranscript.getState().append("s-perm", answered(5, "second")));
  await user.keyboard("aa"); // the peek still names the newer request: the older request is conservatively risky
  expect(api.calls.at(-1)?.args.slice(0, 2)).toEqual(["s-perm", "first"]);
  act(() => useTranscript.getState().append("s-perm", answered(6, "first")));
  const before = api.calls.length;
  await user.keyboard("a");
  await user.keyboard("d");
  expect(api.calls).toHaveLength(before);
});

// "the keys do not answer from the Terminal or Changes tab" moved to ChatView.viewer.test.tsx: the tabs are gone (17/11/2026),
// what hides the chat now is a diff in the main area, and the keys stay quiet behind it too.

test("Esc in the reason box belongs to the box: it does not stop the agent", async () => {
  const { api, user } = await renderChat("s-perm");
  await user.click(screen.getByRole("textbox", { name: /lý do/i }));
  await user.keyboard("{Escape}");
  expect(api.calls.some(c => c.name === "sessionStop")).toBe(false);
  await user.click(document.body);
  await user.keyboard("{Escape}");
  expect(api.calls.some(c => c.name === "sessionStop")).toBe(false);
  await user.click(screen.getByRole("button", { name: "Thu gọn yêu cầu" }));
  await user.keyboard("{Escape}");
  expect(api.calls.at(-1)).toEqual({ name: "sessionStop", args: ["s-perm"] });
});

test("the card becomes one line when the core resolves the request, and then the keys are idle", async () => {
  const { api, user } = await renderChat("s-perm", { wired: true });
  await user.type(screen.getByRole("textbox", { name: /lý do/i }), "không");
  await user.click(screen.getByRole("button", { name: /từ chối/i }));
  await screen.findByText("Bạn đã từ chối · Bash · “không”");
  expect(screen.queryByRole("button", { name: /cho phép/i })).toBeNull();
  expect(screen.queryByRole("textbox", { name: /lý do/i })).toBeNull();
  // The fake agent finishes its turn later; wait for its session-changed / ledger refresh before counting calls.
  await screen.findByText("Understood, I will not run it.");
  const before = api.calls.length;
  await user.keyboard("a");
  expect(api.calls).toHaveLength(before);
});

/** A card for a request that was answered with `decision`, asked at 09:00:00 and answered half a minute later. */
function resolvedLine(request: AgentEvent, decision: AgentEvent) {
  const req: TranscriptItem = { seq: 1, at: "2026-11-17T09:00:00Z", event: request };
  const res: TranscriptItem = { seq: 2, at: "2026-11-17T09:00:30Z", event: decision };
  return renderWithApi(<PermissionCard sessionId="s-perm" request={req} resolved={res} />);
}
const asked = (deadline: string): AgentEvent => ({ type: "permission_requested", request_id: "r", tool: "Bash", input: { command: "ls" }, reason: null, deadline });

test("resolved variants", () => {
  resolvedLine(asked("2026-11-17T09:10:00Z"), { type: "permission_resolved", request_id: "r", decision: { type: "allow" }, auto: false, app_closed: false });
  expect(screen.getByText("Bạn đã cho phép · Bash")).toBeInTheDocument();
});

test("resolved: a deny shows its reason, and so does any answer that carries one", () => {
  const deny = resolvedLine(asked("2026-11-17T09:10:00Z"), { type: "permission_resolved", request_id: "r", decision: { type: "deny", reason: "chỉ đọc" }, auto: false, app_closed: false });
  expect(screen.getByText("Bạn đã từ chối · Bash · “chỉ đọc”")).toBeInTheDocument();
  deny.unmount();
  // the protocol has no reason for an allow, but a transcript written by another version might
  resolvedLine(asked("2026-11-17T09:10:00Z"), { type: "permission_resolved", request_id: "r", decision: { type: "allow", reason: "ok" } as never, auto: false, app_closed: false });
  expect(screen.getByText("Bạn đã cho phép · Bash · “ok”")).toBeInTheDocument();
});

test("resolved: no answer before the deadline is an auto-deny of that many minutes, and its own reason is not repeated", () => {
  resolvedLine(asked("2026-11-17T09:10:00Z"), { type: "permission_resolved", request_id: "r", decision: { type: "deny", reason: "auto-denied: no answer before deadline" }, auto: true, app_closed: false });
  expect(screen.getByText("Tự từ chối sau 10 phút không trả lời · Bash")).toBeInTheDocument();
});

test("resolved: a request cancelled by Stop or Sleep says so, not that it timed out", () => {
  resolvedLine(asked("2026-11-17T09:10:00Z"), { type: "permission_resolved", request_id: "r", decision: { type: "deny", reason: "stopped" }, auto: true, app_closed: false });
  expect(screen.getByText("Đã dừng trước khi trả lời · Bash")).toBeInTheDocument();
});

test("the resolved line has a look of its own for an allow and for a refusal", () => {
  const allow = resolvedLine(asked("2026-11-17T09:10:00Z"), { type: "permission_resolved", request_id: "r", decision: { type: "allow" }, auto: false, app_closed: false });
  expect(screen.getByText("Bạn đã cho phép · Bash").closest(".tr-sys")).toHaveClass("ok");
  allow.unmount();
  resolvedLine(asked("2026-11-17T09:10:00Z"), { type: "permission_resolved", request_id: "r", decision: { type: "deny", reason: null }, auto: false, app_closed: false });
  expect(screen.getByText("Bạn đã từ chối · Bash").closest(".tr-sys")).toHaveClass("no");
});

test("english", async () => {
  setLanguage("en");
  await renderChat("s-perm");
  expect(screen.getByText("Claude Code wants to run")).toBeInTheDocument();
  expect(screen.getByText(/^Auto-denies in \d+:\d\d$/)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^Allow/ })).toBeInTheDocument();
});

// The keys and the message box: after Enter the box keeps the cursor, and A / D are idle while an input has it (S-CH-7).
const lateAsk = (api: FakeApi, seq = 100, id = "late-1") => {
  const item: TranscriptItem = {
    seq,
    at: "2026-11-17T09:00:00Z",
    event: { type: "permission_requested", request_id: id, tool: "Bash", input: { command: "ls" }, reason: null, deadline: new Date(Date.now() + 600_000).toISOString() },
  };
  api.seed.transcripts["s-wait"]!.push(item); // the core has it; now the UI is told
  act(() => api.emit("transcript-appended", { session_id: "s-wait", item }));
};
const messageBox = () => screen.getByRole("textbox", { name: /nhắn/i });
const clock = (start = 1_700_000_000_000) => {
  let now = start;
  vi.spyOn(Date, "now").mockImplementation(() => now);
  return (ms: number) => void (now += ms);
};

test("a request that arrives while the empty box has the cursor takes the cursor, so A and D can answer it", async () => {
  const api = new FakeApi();
  const { user } = await renderChat("s-wait", { api, wired: true });
  await user.click(messageBox());
  expect(messageBox()).toHaveFocus();
  lateAsk(api);
  const card = await screen.findByRole("group", { name: /cần quyền chạy Bash/ });
  expect(card).toHaveFocus();
  expect(card).toHaveAttribute("data-request-id", "late-1");
});

test("the box keeps the cursor when something is being typed in it", async () => {
  const api = new FakeApi();
  const { user } = await renderChat("s-wait", { api, wired: true });
  await user.type(messageBox(), "hel");
  lateAsk(api);
  expect(await screen.findByRole("button", { name: "Hiện đầy đủ yêu cầu" })).toBeVisible();
  expect(messageBox()).toHaveFocus();
  expect(screen.queryByRole("group", { name: /cần quyền chạy Bash/ })).toBeNull();
  await user.keyboard("a"); // a letter of the message, not an answer
  expect(messageBox()).toHaveValue("hela");
  expect(api.calls.some(c => c.name === "sessionPermission")).toBe(false);
});

test("a request leaves unclaimed focus alone and replaces the preceding request in the dock", async () => {
  const api = new FakeApi();
  const { user } = await renderChat("s-wait", { api, wired: true });
  expect(document.body).toHaveFocus();
  lateAsk(api);
  const card = await screen.findByRole("group", { name: /cần quyền chạy Bash/ });
  expect(document.body).toHaveFocus();
  await user.click(within(card).getByRole("textbox", { name: /lý do/i }));
  lateAsk(api, 101, "late-2");
  const dock = within(screen.getByRole("button", { name: "Thu gọn yêu cầu" }).closest(".chat-request-dock")!);
  const replacement = dock.getByRole("group", { name: /cần quyền chạy Bash/ });
  expect(replacement).toHaveAttribute("data-request-id", "late-2");
  expect(replacement).toHaveFocus();
});

test("a key pressed in the moment the card takes the cursor is not an answer; a moment later it is", async () => {
  const tick = clock();
  const api = new FakeApi();
  const { user } = await renderChat("s-wait", { api, wired: true });
  await user.click(messageBox());
  lateAsk(api);
  await screen.findByRole("group", { name: /cần quyền chạy Bash/ });
  await user.keyboard("a"); // the user was about to type a message: this 'a' is a letter, not an Allow
  expect(api.calls.some(c => c.name === "sessionPermission")).toBe(false);
  tick(700);
  await user.keyboard("a");
  // the last permission call, not the last call: with the stores wired, the answer's events make `App`'s other stores ask for more
  expect(api.calls.filter(c => c.name === "sessionPermission").at(-1)).toEqual({ name: "sessionPermission", args: ["s-wait", "late-1", { type: "allow" }] });
});

test("once the request is answered the cursor goes back to the box it was taken from", async () => {
  const tick = clock();
  const api = new FakeApi();
  const { user } = await renderChat("s-wait", { api, wired: true });
  await user.click(messageBox());
  lateAsk(api);
  await screen.findByRole("group", { name: /cần quyền chạy Bash/ });
  tick(700);
  await user.keyboard("d");
  await screen.findByText("Bạn đã từ chối · Bash");
  expect(messageBox()).toHaveFocus();
  await user.keyboard("a"); // typing goes on where it was
  expect(messageBox()).toHaveValue("a");
});

test("answering with the mouse gives the cursor back to the box too", async () => {
  const tick = clock();
  const api = new FakeApi();
  const { user } = await renderChat("s-wait", { api, wired: true });
  await user.click(messageBox());
  lateAsk(api);
  const card = await screen.findByRole("group", { name: /cần quyền chạy Bash/ });
  tick(700);
  await user.click(within(card).getByRole("button", { name: /cho phép/i })); // the button that had the cursor goes with the card
  await screen.findByText("Bạn đã cho phép · Bash");
  expect(messageBox()).toHaveFocus();
});

test("the cursor is not taken back when the user has put it somewhere else meanwhile", async () => {
  const api = new FakeApi();
  const { user } = await renderChat("s-wait", { api, wired: true });
  await user.click(messageBox());
  lateAsk(api);
  await screen.findByRole("group", { name: /cần quyền chạy Bash/ });
  const log = screen.getByRole("log");
  log.focus();
  expect(log).toHaveFocus();
  await act(() => api.sessionPermission("s-wait", "late-1", { type: "allow" })); // answered some other way
  await screen.findByText("Bạn đã cho phép · Bash");
  expect(log).toHaveFocus();
  expect(messageBox()).not.toHaveFocus();
});

test("a session opened with a waiting request reveals the box on collapse", async () => {
  const { api, user } = await renderChat("s-perm", { wired: true });
  expect(screen.getByRole("group", { name: /cần quyền/ })).not.toHaveFocus();
  await user.click(screen.getByRole("button", { name: "Thu gọn yêu cầu" }));
  expect(messageBox()).toHaveFocus();
  expect(api.calls.some(c => c.name === "sessionPermission")).toBe(false);
});

// S-CH-14
test("a request closed by a restart reads as neither granted nor refused", () => {
  resolvedLine(asked("2026-11-17T09:10:00Z"), { type: "permission_resolved", request_id: "r", decision: { type: "deny", reason: null }, auto: true, app_closed: true });
  const line = screen.getByText("Đã đóng vì ứng dụng đã tắt · Bash").closest(".tr-sys");
  expect(line).toHaveClass("closed");
  expect(line).not.toHaveClass("ok");
  expect(line).not.toHaveClass("no");
});
