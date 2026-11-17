import { act, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTranscript } from "../../state/transcript";
import { wireStores } from "../../state/wire";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { useOverlayStore } from "../../ui/overlay";
import { ChatView } from "./ChatView";
import { formatCountdown, PermissionCard } from "./PermissionCard";

let off: (() => void) | undefined;
afterEach(() => {
  off?.();
  off = undefined;
  vi.useRealTimers();
});

/** The chat view of `sessionId` with the stores `App` would have loaded and its transcript opened. */
async function renderChat(sessionId: string, { api = new FakeApi(), wired = false } = {}) {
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

test("the card names the agent and the tool, shows the command, and answers in two buttons with their keys", async () => {
  await renderChat("s-perm");
  expect(screen.getByText("Claude Code cần quyền chạy Bash")).toBeInTheDocument();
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
  expect(useFlash.getState().text).toBe("This request was already answered");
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
  const answered = (seq: number, id: string): TranscriptItem => ({ seq, at: "2026-11-16T10:01:00Z", event: { type: "permission_resolved", request_id: id, decision: { type: "allow" }, auto: false } });
  api.seed.transcripts["s-perm"] = [ask(1, "old"), answered(2, "old"), ask(3, "first"), ask(4, "second")];
  const { user } = await renderChat("s-perm", { api });
  await user.keyboard("a");
  expect(api.calls.at(-1)?.args.slice(0, 2)).toEqual(["s-perm", "second"]);
  act(() => useTranscript.getState().append("s-perm", answered(5, "second")));
  await user.keyboard("a");
  expect(api.calls.at(-1)?.args.slice(0, 2)).toEqual(["s-perm", "first"]);
  act(() => useTranscript.getState().append("s-perm", answered(6, "first")));
  const before = api.calls.length;
  await user.keyboard("a");
  await user.keyboard("d");
  expect(api.calls).toHaveLength(before);
});

test("the keys do not answer from the Terminal or Changes tab", async () => {
  const { api, user } = await renderChat("s-perm");
  await user.click(screen.getByRole("tab", { name: "Thay đổi" }));
  await user.keyboard("a");
  expect(api.calls.some(c => c.name === "sessionPermission")).toBe(false);
  await user.click(screen.getByRole("tab", { name: "Chat" }));
  await user.keyboard("a");
  expect(api.calls.at(-1)?.name).toBe("sessionPermission");
});

test("Esc in the reason box belongs to the box: it does not stop the agent", async () => {
  const { api, user } = await renderChat("s-perm");
  await user.click(screen.getByRole("textbox", { name: /lý do/i }));
  await user.keyboard("{Escape}");
  expect(api.calls.some(c => c.name === "sessionStop")).toBe(false);
  await user.click(document.body);
  await user.keyboard("{Escape}"); // outside any field, with the message box empty, Esc stops the agent
  expect(api.calls.at(-1)).toEqual({ name: "sessionStop", args: ["s-perm"] });
});

test("the card becomes one line when the core resolves the request, and then the keys are idle", async () => {
  const { api, user } = await renderChat("s-perm", { wired: true });
  await user.type(screen.getByRole("textbox", { name: /lý do/i }), "không");
  await user.click(screen.getByRole("button", { name: /từ chối/i }));
  await screen.findByText("Bạn đã từ chối · Bash · “không”");
  expect(screen.queryByRole("button", { name: /cho phép/i })).toBeNull();
  expect(screen.queryByRole("textbox", { name: /lý do/i })).toBeNull();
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
  resolvedLine(asked("2026-11-17T09:10:00Z"), { type: "permission_resolved", request_id: "r", decision: { type: "allow" }, auto: false });
  expect(screen.getByText("Bạn đã cho phép · Bash")).toBeInTheDocument();
});

test("resolved: a deny shows its reason, and so does any answer that carries one", () => {
  const deny = resolvedLine(asked("2026-11-17T09:10:00Z"), { type: "permission_resolved", request_id: "r", decision: { type: "deny", reason: "chỉ đọc" }, auto: false });
  expect(screen.getByText("Bạn đã từ chối · Bash · “chỉ đọc”")).toBeInTheDocument();
  deny.unmount();
  // the protocol has no reason for an allow, but a transcript written by another version might
  resolvedLine(asked("2026-11-17T09:10:00Z"), { type: "permission_resolved", request_id: "r", decision: { type: "allow", reason: "ok" } as never, auto: false });
  expect(screen.getByText("Bạn đã cho phép · Bash · “ok”")).toBeInTheDocument();
});

test("resolved: no answer before the deadline is an auto-deny of that many minutes, and its own reason is not repeated", () => {
  resolvedLine(asked("2026-11-17T09:10:00Z"), { type: "permission_resolved", request_id: "r", decision: { type: "deny", reason: "auto-denied: no answer before deadline" }, auto: true });
  expect(screen.getByText("Tự từ chối sau 10 phút không trả lời · Bash")).toBeInTheDocument();
});

test("resolved: a request cancelled by Stop or Sleep says so, not that it timed out", () => {
  resolvedLine(asked("2026-11-17T09:10:00Z"), { type: "permission_resolved", request_id: "r", decision: { type: "deny", reason: "stopped" }, auto: true });
  expect(screen.getByText("Đã dừng trước khi trả lời · Bash")).toBeInTheDocument();
});

test("the resolved line has a look of its own for an allow and for a refusal", () => {
  const allow = resolvedLine(asked("2026-11-17T09:10:00Z"), { type: "permission_resolved", request_id: "r", decision: { type: "allow" }, auto: false });
  expect(screen.getByText("Bạn đã cho phép · Bash").closest(".tr-sys")).toHaveClass("ok");
  allow.unmount();
  resolvedLine(asked("2026-11-17T09:10:00Z"), { type: "permission_resolved", request_id: "r", decision: { type: "deny", reason: null }, auto: false });
  expect(screen.getByText("Bạn đã từ chối · Bash").closest(".tr-sys")).toHaveClass("no");
});

test("english", async () => {
  setLanguage("en");
  await renderChat("s-perm");
  expect(screen.getByText("Claude Code needs access to Bash")).toBeInTheDocument();
  expect(screen.getByText(/^Auto-denies in \d+:\d\d$/)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^Allow/ })).toBeInTheDocument();
});
