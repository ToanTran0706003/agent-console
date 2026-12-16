import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import type { AskQuestion } from "../../bindings/AskQuestion";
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
import { ChatView } from "../../next/ChatView";
import { QuestionCard } from "./QuestionCard";

let off: (() => void) | undefined;

// S-RS-15: only the timer may read new state on a tick, not the question/option tree.
test("countdown_tick_does_not_rerender_the_questions", async () => {
  setLanguage("en");
  vi.useFakeTimers();
  const read = vi.fn(() => "A question that stays put");
  const question: AskQuestion = { header: "", get question() { return read(); }, options: [], multi_select: false, allow_other: true, secret: false };
  const request = { seq: 4, at: "t", event: { type: "question_asked" as const, request_id: "q-tick", questions: [question], deadline: new Date(Date.now() + 60_000).toISOString() } };
  renderWithApi(<QuestionCard sessionId="s-perm" request={request} />, new FakeApi());
  await act(async () => {});
  read.mockClear();
  for (let i = 0; i < 5; i++) await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
  expect(read).not.toHaveBeenCalled();
  expect(screen.getByRole("timer")).toHaveTextContent("0:55");
});
afterEach(() => {
  off?.();
  off = undefined;
  vi.useRealTimers();
});

const colour: AskQuestion = {
  header: "Colour",
  question: "Which colour do you prefer?",
  options: [
    { label: "Red", description: "Choose red" },
    { label: "Green", description: "Choose green" },
    { label: "Blue", description: "Choose blue" },
  ],
  multi_select: false,
  allow_other: true,
  secret: false,
};

// S-RS-12, S-GL-8
test("answer_that_never_returns_frees_the_buttons_with_retry", async () => {
  setLanguage("vi");
  vi.useFakeTimers();
  const target = new FakeApi();
  const answer = vi.spyOn(target, "sessionAnswerQuestion").mockImplementation(() => new Promise(() => {}));
  const api = withDeadlines(target);
  const request = { seq: 4, at: new Date().toISOString(), event: { type: "question_asked" as const, request_id: "q-deadline", questions: [colour], deadline: new Date(Date.now() + 600_000).toISOString() } };
  renderWithApi(<><QuestionCard sessionId="s-perm" request={request} /><Flash /></>, api);
  fireEvent.click(screen.getByRole("button", { name: /^Green/ }));
  const submit = screen.getByRole("button", { name: "Trả lời" });
  submit.focus();
  fireEvent.click(submit);
  expect(submit).toBeDisabled();
  submit.blur();
  await act(async () => { await vi.advanceTimersByTimeAsync(10_000); });
  expect(submit).toBeEnabled();
  expect(submit).toHaveFocus();
  expect(screen.getByRole("button", { name: /^Green/ })).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(screen.getByRole("button", { name: "Thử lại" }));
  expect(answer).toHaveBeenNthCalledWith(2, "s-perm", "q-deadline", [["Green"]]);
  expect(submit).toBeDisabled();
  await act(async () => { await vi.advanceTimersByTimeAsync(10_000); });
});

// S-RS-12, S-GL-8: no automatic retry or focus theft; stale Retry cannot overlap a new answer.
test("deadline_keeps_other_field_focus_and_serializes_retry", async () => {
  setLanguage("vi");
  vi.useFakeTimers();
  const target = new FakeApi();
  const answer = vi.spyOn(target, "sessionAnswerQuestion").mockImplementation(() => new Promise(() => {}));
  const request = { seq: 4, at: new Date().toISOString(), event: { type: "question_asked" as const, request_id: "q-focus", questions: [colour], deadline: new Date(Date.now() + 600_000).toISOString() } };
  renderWithApi(<><QuestionCard sessionId="s-perm" request={request} /><input aria-label="other field" /></>, withDeadlines(target));
  fireEvent.click(screen.getByRole("button", { name: "Bỏ qua" }));
  const field = screen.getByRole("textbox", { name: "other field" });
  field.focus();
  await act(async () => { await vi.advanceTimersByTimeAsync(10_000); });
  expect(field).toHaveFocus();
  expect(answer).toHaveBeenCalledTimes(1);
  const retry = useFlash.getState().messages.at(-1)?.action;
  expect(retry).toBeDefined();
  act(() => { retry!.onClick(); retry!.onClick(); });
  expect(answer).toHaveBeenCalledTimes(2);
  expect(answer).toHaveBeenLastCalledWith("s-perm", "q-focus", null);
  await act(async () => { await vi.advanceTimersByTimeAsync(10_000); });
  expect(field).toHaveFocus();
});

/** The seeded `s-perm` session, its pending permission replaced by `questions` (what the core puts on the transcript). */
async function renderAsked(questions: AskQuestion[], { wired = false, resolved }: { wired?: boolean; resolved?: AgentEvent } = {}) {
  const api = new FakeApi();
  const items = api.seed.transcripts["s-perm"]!;
  items.splice(3, 1, {
    seq: 4,
    at: "2026-11-16T10:03:00Z",
    event: { type: "question_asked", request_id: "req-1", questions, deadline: new Date(Date.now() + 600_000).toISOString() },
  });
  if (resolved) items.push({ seq: 5, at: "2026-11-16T10:04:00Z", event: resolved });
  const view = renderWithApi(<ChatView sessionId="s-perm" />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    await useTranscript.getState().fetch(api, "s-perm");
  });
  if (wired) off = wireStores(api);
  return { ...view, api };
}

// S-CH-11
test("a question is a card: the agent, the header, the question and every option with what it means", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-11-16T10:03:00Z"));
  await renderAsked([colour]);
  expect(screen.getByRole("group", { name: "Claude Code có câu hỏi cho bạn" })).toBeInTheDocument();
  expect(screen.getByText("Colour")).toBeInTheDocument();
  expect(screen.getByText("Which colour do you prefer?")).toBeInTheDocument();
  for (const [label, description] of [["Red", "Choose red"], ["Green", "Choose green"], ["Blue", "Choose blue"]]) {
    expect(screen.getByRole("button", { name: new RegExp(`^${label}`) })).toHaveTextContent(description!);
  }
  expect(screen.getByRole("button", { name: "Trả lời" })).toBeDisabled();
  expect(within(screen.getByRole("group", { name: "Claude Code có câu hỏi cho bạn" })).getByRole("timer")).toHaveTextContent("Tự bỏ qua sau 10:00");
});

// S-CH-11
test("picking an option and answering sends that label, once", async () => {
  const { api, user } = await renderAsked([colour]);
  await user.click(screen.getByRole("button", { name: /^Green/ }));
  expect(screen.getByRole("button", { name: /^Green/ })).toHaveAttribute("aria-pressed", "true");
  await user.click(screen.getByRole("button", { name: /^Blue/ }));
  expect(screen.getByRole("button", { name: /^Green/ })).toHaveAttribute("aria-pressed", "false"); // one choice
  await user.click(screen.getByRole("button", { name: "Trả lời" }));
  expect(api.calls.at(-1)).toEqual({ name: "sessionAnswerQuestion", args: ["s-perm", "req-1", [["Blue"]]] });
});

// S-CH-11
test("a question that allows several picks answers with all of them", async () => {
  const { api, user } = await renderAsked([{ ...colour, question: "Which toppings?", header: "Toppings", multi_select: true }]);
  expect(screen.getByText("Chọn một hoặc nhiều")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: /^Red/ }));
  await user.click(screen.getByRole("button", { name: /^Blue/ }));
  await user.click(screen.getByRole("button", { name: "Trả lời" }));
  expect(api.calls.at(-1)?.args).toEqual(["s-perm", "req-1", [["Red", "Blue"]]]);
});

// S-CH-11
test("Other lets the user type an answer of their own, which replaces a pick on a single choice", async () => {
  const { api, user } = await renderAsked([colour]);
  await user.click(screen.getByRole("button", { name: /^Red/ }));
  await user.click(screen.getByRole("button", { name: "Khác…" }));
  expect(screen.getByRole("button", { name: /^Red/ })).toHaveAttribute("aria-pressed", "false");
  expect(screen.getByRole("button", { name: "Trả lời" })).toBeDisabled(); // nothing typed yet
  await user.type(screen.getByRole("textbox", { name: "Câu trả lời của bạn" }), "  Purple ");
  await user.click(screen.getByRole("button", { name: "Trả lời" }));
  expect(api.calls.at(-1)?.args).toEqual(["s-perm", "req-1", [["Purple"]]]);
});

// S-CH-11
test("with two questions, Answer waits until each has an answer", async () => {
  const { api, user } = await renderAsked([colour, { ...colour, header: "Size", question: "Which size?", options: [{ label: "Small", description: "s" }, { label: "Large", description: "l" }] }]);
  await user.click(screen.getByRole("button", { name: /^Red/ }));
  expect(screen.getByRole("button", { name: "Trả lời" })).toBeDisabled();
  await user.click(screen.getByRole("button", { name: /^Large/ }));
  await user.click(screen.getByRole("button", { name: "Trả lời" }));
  expect(api.calls.at(-1)?.args).toEqual(["s-perm", "req-1", [["Red"], ["Large"]]]);
});

// S-CH-11
test("a question without options is a text box, and a secret one masks what is typed", async () => {
  const { api, user } = await renderAsked([{ ...colour, header: "Key", question: "Your API key?", options: [], secret: true }]);
  const box = screen.getByLabelText("Câu trả lời của bạn");
  expect(box).toHaveAttribute("type", "password");
  await user.type(box, "hunter2");
  await user.click(screen.getByRole("button", { name: "Trả lời" }));
  expect(api.calls.at(-1)?.args).toEqual(["s-perm", "req-1", [["hunter2"]]]);
});

// S-CH-11
test("Skip declines the question", async () => {
  const { api, user } = await renderAsked([colour]);
  await user.click(screen.getByRole("button", { name: "Bỏ qua" }));
  expect(api.calls.at(-1)).toEqual({ name: "sessionAnswerQuestion", args: ["s-perm", "req-1", null] });
});

// S-CH-11
test("a failed answer says why and leaves the card as it was", async () => {
  const { api, user } = await renderAsked([colour]);
  api.failNext("sessionAnswerQuestion", "This request was already answered");
  await user.click(screen.getByRole("button", { name: /^Red/ }));
  await user.click(screen.getByRole("button", { name: "Trả lời" }));
  expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Đã xảy ra lỗi", detail: "This request was already answered" });
  expect(screen.getByRole("button", { name: "Trả lời" })).toBeEnabled();
});

// S-CH-11
test("A and D are the permission keys: they never answer a question", async () => {
  const { api, user } = await renderAsked([colour]);
  await user.keyboard("A");
  await user.keyboard("d");
  expect(api.calls.filter(c => c.name === "sessionPermission" || c.name === "sessionAnswerQuestion")).toEqual([]);
});

// S-CH-11
test("an answered question is one line with the answers, a skipped one says so, a refusal of the core says so", async () => {
  const answered = await renderAsked([colour], { resolved: { type: "question_resolved", request_id: "req-1", answers: [["Green"]], auto: false, app_closed: false } });
  expect(screen.queryByRole("group", { name: /có câu hỏi/ })).not.toBeInTheDocument();
  expect(screen.getByText(/Bạn đã trả lời · Green/)).toBeInTheDocument();
  answered.unmount();
  const skipped = await renderAsked([colour], { resolved: { type: "question_resolved", request_id: "req-1", answers: null, auto: false, app_closed: false } });
  expect(screen.getByText(/Bạn đã bỏ qua/)).toBeInTheDocument();
  skipped.unmount();
  await renderAsked([colour], { resolved: { type: "question_resolved", request_id: "req-1", answers: null, auto: true, app_closed: false } });
  expect(screen.getByText(/Tự bỏ qua/)).toBeInTheDocument();
});

// S-CH-11
test("answering moves the session on: the card becomes one line and the agent works again", async () => {
  const { api, user } = await renderAsked([colour], { wired: true });
  await user.click(screen.getByRole("button", { name: /^Red/ }));
  await user.click(screen.getByRole("button", { name: "Trả lời" }));
  await waitFor(() => expect(screen.queryByRole("group", { name: /có câu hỏi/ })).not.toBeInTheDocument());
  expect(screen.getByText(/Bạn đã trả lời · Red/)).toBeInTheDocument();
  expect(useSessions.getState().byId["s-perm"]!.state).toBe("working");
  expect(api.calls.filter(c => c.name === "sessionAnswerQuestion")).toHaveLength(1);
});

// S-CH-11
test("the fake agent asks when told 'ask me', waits for the answer, and carries on with it", async () => {
  const api = new FakeApi();
  const view = renderWithApi(<ChatView sessionId="s-wait" />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    await useTranscript.getState().fetch(api, "s-wait");
  });
  off = wireStores(api);
  await act(async () => void (await api.sessionSend("s-wait", "ask me", [], false)));
  await screen.findByRole("group", { name: "Claude Code có câu hỏi cho bạn" });
  expect(useSessions.getState().byId["s-wait"]!.state).toBe("needs_permission");
  await view.user.click(screen.getByRole("button", { name: /^Green/ }));
  await view.user.click(screen.getByRole("button", { name: "Trả lời" }));
  expect(await screen.findByText("Got it: Green.")).toBeInTheDocument();
  expect(useSessions.getState().byId["s-wait"]!.state).toBe("waiting_input");
});

// S-CH-11
test("a question nobody asked, or one already answered, is refused by the fake as the core refuses it", async () => {
  const api = new FakeApi();
  await expect(api.sessionAnswerQuestion("s-wait", "nope", null)).rejects.toThrow("This request was already answered");
});

// S-CH-11
test("a plan the agent wants approved is shown whole, with its own words on the buttons", async () => {
  const api = new FakeApi();
  api.seed.transcripts["s-perm"]!.splice(3, 1, {
    seq: 4,
    at: "2026-11-16T10:03:00Z",
    event: {
      type: "permission_requested",
      request_id: "req-1",
      tool: "ExitPlanMode",
      input: { plan: "1. Add the flag\n2. Write the test", planFilePath: "C:\\work\\.claude\\plans\\p.md" },
      reason: null,
      deadline: new Date(Date.now() + 600_000).toISOString(),
    },
  });
  const view = renderWithApi(<ChatView sessionId="s-perm" />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    await useTranscript.getState().fetch(api, "s-perm");
  });
  expect(screen.getByText("Claude Code đề xuất một kế hoạch và chờ bạn duyệt")).toBeInTheDocument();
  expect(screen.getByText(/1\. Add the flag/)).toBeInTheDocument();
  expect(screen.getByText(/2\. Write the test/)).toBeInTheDocument();
  await view.user.type(screen.getByRole("textbox", { name: /Cần sửa gì/ }), "smaller steps");
  await view.user.click(screen.getByRole("button", { name: /^Sửa lại kế hoạch/ }));
  expect(api.calls.at(-1)).toEqual({ name: "sessionPermission", args: ["s-perm", "req-1", { type: "deny", reason: "smaller steps" }] });
  await view.user.click(screen.getByRole("button", { name: /^Duyệt kế hoạch/ }));
  expect(api.calls.at(-1)).toEqual({ name: "sessionPermission", args: ["s-perm", "req-1", { type: "allow" }] });
});
