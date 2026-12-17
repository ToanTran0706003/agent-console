import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, expect, test, vi } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import App from "../../app/App";
import { FakeApi } from "../../ipc/fake";
import { defaultSeed } from "../../ipc/seed";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { subscribeTranscript, useTranscript } from "../../state/transcript";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { DetailsToggle } from "../bar/DetailsToggle";
import { ChatView } from "../../next/ChatView";
import chatCss from "./chat.css?raw";
import composerCss from "./composer.css?raw";
import permissionCss from "./permission.css?raw";

afterEach(() => vi.restoreAllMocks());

async function arrivingCard(kind: "permission" | "question") {
  const rendered = await renderChat(<ChatView sessionId="s-wait" />);
  await act(() => useTranscript.getState().fetch(rendered.api, "s-wait"));
  const box = screen.getByRole("textbox", { name: /nhắn/i });
  const arrive = () => {
    const common = { request_id: "t09-request", deadline: new Date(Date.now() + 600_000).toISOString() };
    const event: AgentEvent = kind === "permission"
      ? { type: "permission_requested", ...common, tool: "Bash", input: { command: "git status" }, reason: null }
      : { type: "question_asked", ...common, questions: [{ header: "Colour", question: "Which colour?", options: [
        { label: "Red", description: "Red" }, { label: "Blue", description: "Blue" },
      ], multi_select: false, allow_other: true, secret: false }] };
    const item = { seq: 100, at: new Date().toISOString(), event };
    rendered.api.seed.transcripts["s-wait"]!.push(item);
    act(() => useTranscript.getState().append("s-wait", item));
    return document.querySelector<HTMLElement>(`${kind === "question" ? ".askcard" : ".permcard:not(.askcard)"}[data-request-id="t09-request"]`)!;
  };
  return { ...rendered, box, arrive };
}

function activityClock() {
  const wall = Date.now(), monotonic = Math.floor(performance.now());
  let elapsed = 0;
  vi.spyOn(Date, "now").mockImplementation(() => wall + elapsed);
  vi.spyOn(performance, "now").mockImplementation(() => monotonic + elapsed);
  return (ms: number) => { elapsed += ms; };
}

// S-RS-24
test.each(["permission", "question"] as const)("card_does_not_take_the_cursor_from_a_box_in_use: %s", async kind => {
  const tick = activityClock();
  const { api, user, box, arrive } = await arrivingCard(kind);
  await user.type(box, "x{Backspace}");
  expect(box).toHaveValue("");
  tick(200);
  const card = arrive();
  expect(card).toBeInTheDocument();
  expect(box).toHaveFocus();
  tick(700); // past the old A/D grace period
  await user.keyboard("d");
  expect(box).toHaveValue("d");
  expect(api.calls.filter(c => c.name === "sessionPermission" || c.name === "sessionAnswerQuestion")).toHaveLength(0);
  await user.click(screen.getByRole("button", { name: "Hiện đầy đủ yêu cầu" }));
  expect(card).toHaveFocus();
});

// S-RS-24, S-GL-10
test.each(["permission", "question"] as const)("card_does_not_take_the_cursor_during_ime_composition: %s", async kind => {
  const tick = activityClock();
  const { box, arrive } = await arrivingCard(kind);
  box.focus();
  fireEvent.compositionStart(box);
  tick(2_000);
  const card = arrive();
  expect(box).toHaveFocus();
  expect(card).not.toHaveFocus();
  fireEvent.compositionEnd(box, { data: "" });
  expect(box).toHaveFocus();
});

// S-RS-24: permission is a green guard; question exposes the missing idle-focus path.
test.each(["permission", "question"] as const)("card_takes_the_cursor_from_an_idle_empty_box: %s", async kind => {
  const tick = activityClock();
  const { box, arrive } = await arrivingCard(kind);
  box.focus();
  tick(1_500);
  expect(arrive()).toHaveFocus();
});

// S-RS-24: the deadline is based on the latest key, including a send that emptied the box.
test.each(["delete", "send"] as const)("card_focus_counts_the_last_box_key: %s", async last => {
  const tick = activityClock();
  const { user, box, arrive } = await arrivingCard("permission");
  await user.type(box, last === "send" ? "hello{Enter}" : "x{Backspace}");
  expect(box).toHaveValue("");
  tick(1_499);
  expect(arrive()).not.toHaveFocus();
  expect(box).toHaveFocus();
});

// S-RS-24: a used but now idle box can still give the cursor to a new card.
test("card_focus_resumes_after_the_box_is_idle", async () => {
  const tick = activityClock();
  const { user, box, arrive } = await arrivingCard("permission");
  await user.type(box, "x{Backspace}");
  tick(1_500);
  expect(arrive()).toHaveFocus();
});

// S-RS-24: a card in one pane must not take another pane's active box.
test("card_does_not_take_another_chats_box", async () => {
  const { api, user } = await renderChat(<><ChatView sessionId="s-wait" /><ChatView sessionId="s-start" /></>);
  await act(async () => { await Promise.all(["s-wait", "s-start"].map(id => useTranscript.getState().fetch(api, id))); });
  const box = screen.getAllByRole("textbox", { name: /nhắn/i })[1]!;
  await user.type(box, "x{Backspace}");
  act(() => useTranscript.getState().append("s-wait", { seq: 100, at: new Date().toISOString(), event: {
    type: "permission_requested", request_id: "other-pane", tool: "Bash", input: { command: "git status" },
    reason: null, deadline: new Date(Date.now() + 600_000).toISOString(),
  } }));
  expect(box).toHaveFocus();
});

// S-RS-24: focusing a question must not arm A/D for a different, older permission.
test.each(["older-permission", "t09-request"])("question_focus_does_not_answer_an_older_permission: %s", async requestId => {
  const tick = activityClock();
  const { api, user, box, arrive } = await arrivingCard("question");
  const older = { seq: 90, at: new Date().toISOString(), event: {
    type: "permission_requested" as const, request_id: requestId, tool: "Bash", input: { command: "git status" },
    reason: null, deadline: new Date(Date.now() + 600_000).toISOString(),
  } };
  api.seed.transcripts["s-wait"]!.push(older);
  act(() => useTranscript.getState().append("s-wait", older));
  await user.click(screen.getByRole("button", { name: "Thu gọn yêu cầu" }));
  expect(box).toHaveFocus();
  tick(1_500);
  const card = arrive();
  expect(card).toHaveClass("askcard");
  expect(card).toHaveFocus();
  card.focus();
  tick(700);
  await user.keyboard("d");
  expect(api.calls.filter(c => c.name === "sessionPermission")).toHaveLength(0);
});

// S-RS-24: request kind is part of the identity, for focus and for permission keys.
test("permission_keys_find_the_replacement_for_a_question_with_the_same_id", async () => {
  const tick = activityClock();
  const { api, user, box, arrive } = await arrivingCard("question");
  arrive();
  await user.click(screen.getByRole("button", { name: "Thu gọn yêu cầu" }));
  expect(box).toHaveFocus();
  const permission = { seq: 101, at: new Date().toISOString(), event: {
    type: "permission_requested" as const, request_id: "t09-request", tool: "Bash", input: { command: "git status" },
    reason: null, deadline: new Date(Date.now() + 600_000).toISOString(),
  } };
  api.seed.transcripts["s-wait"]!.push(permission);
  const answer = vi.spyOn(api, "sessionPermission").mockResolvedValue(undefined);
  tick(1_500);
  act(() => useTranscript.getState().append("s-wait", permission));
  expect(document.querySelector('.permcard:not(.askcard)[data-request-id="t09-request"]')).toHaveFocus();
  tick(700);
  await user.keyboard("d");
  expect(answer).toHaveBeenCalledExactlyOnceWith("s-wait", "t09-request", { type: "deny", reason: null });
});

// S-RS-24: a resolved question no longer owns focus or disables an older permission's keys.
test.each(["recent", "idle"])("resolved_question_leaves_the_pending_permission_reachable: %s", async state => {
  const tick = activityClock();
  const { api, user, box, arrive } = await arrivingCard("question");
  const older = { seq: 90, at: new Date().toISOString(), event: {
    type: "permission_requested" as const, request_id: "still-pending", tool: "Bash", input: { command: "git status" },
    reason: null, deadline: new Date(Date.now() + 600_000).toISOString(),
  } };
  api.seed.transcripts["s-wait"]!.push(older);
  act(() => useTranscript.getState().append("s-wait", older));
  await user.click(screen.getByRole("button", { name: "Thu gọn yêu cầu" }));
  expect(box).toHaveFocus();
  tick(1_500);
  expect(arrive()).toHaveFocus();
  await user.click(screen.getByRole("button", { name: "Thu gọn yêu cầu" }));
  await user.type(box, "x{Backspace}");
  expect(box).toHaveValue("");
  tick(state === "idle" ? 1_500 : 200);
  const resolved = { seq: 101, at: new Date().toISOString(), event: {
    type: "question_resolved" as const, request_id: "t09-request", answers: null, auto: false, app_closed: false,
  } };
  api.seed.transcripts["s-wait"]!.push(resolved);
  act(() => useTranscript.getState().append("s-wait", resolved));
  const permission = document.querySelector<HTMLElement>('.permcard:not(.askcard)[data-request-id="still-pending"]')!;
  expect(state === "idle" ? permission : box).toHaveFocus();
  if (state === "recent") await user.click(screen.getByRole("button", { name: "Hiện đầy đủ yêu cầu" }));
  expect(permission).toHaveFocus();
  tick(700);
  const answer = vi.spyOn(api, "sessionPermission").mockResolvedValue(undefined);
  await user.keyboard("a");
  expect(answer).toHaveBeenCalledExactlyOnceWith("s-wait", "still-pending", { type: "allow" });
});

// S-CH-1, S-CH-2: Mac column and right user bubble; the session header is gone (M22-T01n).
test("P4 chat keeps a shared centred column and quiet assistant output", () => {
  for (const [css, selector] of [[chatCss, ".tr-list"], [composerCss, ".composer"]]) {
    const rule = css!.slice(css!.indexOf(`${selector} {`)).split("}")[0]!;
    expect(rule).toContain("max-width: var(--chat-width, var(--chat-max))");
    expect(rule).toContain("width: calc(100% - 48px)");
    expect(rule).toContain("margin: 0 auto");
  }
  expect(permissionCss).toMatch(/\.permcard\s*\{[^}]*width: 100%/);
  expect(chatCss).not.toMatch(/(^|[\s,}])\.(ch|chi|ct|th|cst|ch-[a-z-]+)\s*[{,:]/m);
  expect(chatCss).toMatch(/\.tr-row\.mine\s*\{[^}]*justify-content: flex-end/);
  expect(chatCss).toMatch(/\.tr-row\.mine \.stack\s*\{[^}]*max-width: 100%/);
  expect(chatCss).toMatch(/\.tr-row\.mine \.bub\s*\{[^}]*border-radius: var\(--radius-bubble\)/);
  expect(chatCss.match(/\.bub\s*\{([^}]+)\}/)?.[1]).not.toContain("background:");
  expect(chatCss).not.toContain("tr-in");
  expect(composerCss).toContain("box-shadow: 0 0 0 3px var(--ring-halo)");
});

// S-CH-4: empty transcript has actions and the session shortcut.
test("the empty transcript offers a primary action that focuses its composer", async () => {
  const { api, user } = await renderChat(<ChatView sessionId="s-start" />);
  await act(() => useTranscript.getState().fetch(api, "s-start"));
  const write = screen.getByRole("button", { name: "Viết tin nhắn" });
  expect(write).toHaveClass("btn-default");
  expect(screen.getByText("Ctrl+N", { selector: ".chat-empty .kbd" })).toBeInTheDocument();
  await user.click(write);
  expect(screen.getByRole("textbox", { name: /nhắn/i })).toHaveFocus();
});

// S-CH-9, S-TM-2
test("opening a session loads its transcript and marks it read; it shows what the session was made as: a terminal session its terminal, a chat session its chat", async () => {
  const api = new FakeApi(defaultSeed());
  const term = api.sessions.find(s => s.mode === "terminal")!;
  renderWithApi(<App />, api);
  await act(() => useUi.getState().openSession(term.id));
  expect(api.calls.some(c => c.name === "sessionOpen" && c.args[0] === term.id)).toBe(true);
  expect(await screen.findByTestId("terminal-slot")).toBeInTheDocument();
  expect(screen.queryByTestId("chat-body")).toBeNull();
  await act(() => useUi.getState().openSession("s-run"));
  expect(await screen.findByTestId("chat-body")).toBeInTheDocument();
  expect(screen.queryByTestId("terminal-slot")).toBeNull();
});

test("leaving chat blurs focus", async () => {
  const api = new FakeApi(defaultSeed());
  renderWithApi(<App />, api);
  await act(() => useUi.getState().openSession(api.sessions[0]!.id));
  act(() => useUi.getState().setView("grid"));
  // the last `sessionFocus`, not the last call: `App` also tells the core which chat is open (`uiSetOpenSession`) and the
  // split view that opens reads its panes (`sessionPeek`)
  expect(api.calls.filter(c => c.name === "sessionFocus").at(-1)).toMatchObject({ name: "sessionFocus", args: [null] });
});

test("transcript-appended appends to the store", async () => {
  const api = new FakeApi(defaultSeed());
  const release = useTranscript.getState().retain("x");
  const off = subscribeTranscript(api);
  api.emit("transcript-appended", { session_id: "x", item: { seq: 1, at: "t", event: { type: "notice", text: "hi" } } });
  expect(useTranscript.getState().bySession.x).toHaveLength(1);
  off();
  release();
});

// Extras beyond the plan.
/** The chat view with the stores `App` would have loaded. */
async function renderChat(ui: ReactElement, api = new FakeApi()) {
  const r = renderWithApi(ui, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
  });
  return r;
}

// S-CH-1, S-TM-2: M22-T01n removed the session header; the name and agent stay in the tab and the composer
test("the open session fills the view with only what it was made as: no header, no tab strip", async () => {
  const { api } = await renderChat(<ChatView />);
  act(() => useUi.getState().openSession("s-start")); // a session that has not started: nothing to read yet
  expect(await screen.findByRole("region", { name: "oarfish" })).toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "oarfish" })).toBeNull();
  expect(document.querySelector("header, .ch")).toBeNull();
  expect(screen.getByTestId("chat-body")).toHaveTextContent("Chưa có tin nhắn");
  expect(screen.getByRole("textbox", { name: /nhắn/i })).toBeInTheDocument(); // the message box
  expect(screen.queryByRole("tablist")).toBeNull();
  expect(screen.queryByRole("tab")).toBeNull();
  expect(screen.queryByTestId("terminal-slot")).toBeNull();
  act(() => useUi.getState().openSession("s-sleep")); // a terminal session
  expect(await screen.findByTestId("terminal-slot")).toBeInTheDocument();
  expect(screen.queryByTestId("chat-body")).toBeNull();
  expect(screen.queryByRole("textbox")).toBeNull(); // nobody to message: the agent runs in the terminal
  expect(screen.queryByRole("tablist")).toBeNull();
  // a chat session never gets a terminal of its own: the plain shell it used to have on a tab is gone from the UI
  expect(api.calls.filter(c => c.name === "ptyOpen").map(c => c.args[0])).toEqual(["s-sleep"]);
});

test("a sessionId prop wins over the open session; an unknown or no session shows the empty message", async () => {
  await renderChat(<ChatView sessionId="s-wait" />);
  act(() => useUi.setState({ currentSessionId: "s-run" }));
  expect(screen.getByRole("region", { name: "UAT-95 làm tròn tiền" })).toBeInTheDocument();
  expect(screen.queryByRole("region", { name: "Tối ưu truy vấn" })).toBeNull();
});

// S-CH-8, S-CH-1 (M22-T01n): the Restart the session header had sits in the chat's error notice, where the error shows
test("a_chat_in_error_offers_restart_in_its_error_notice", async () => {
  const { api, user } = await renderChat(<ChatView sessionId="s-a2" />);
  const notice = (await screen.findByText(/Gửi tin nhắn để thử lại/)).closest(".cstate") as HTMLElement;
  const restart = within(notice).getByRole("button", { name: "Khởi động lại" });
  await user.click(restart);
  await waitFor(() => expect(api.calls).toContainEqual({ name: "sessionWake", args: ["s-a2"] }));
  await waitFor(() => expect(screen.queryByRole("button", { name: "Khởi động lại" })).toBeNull());
});

// S-CH-8 (M22-T01n): only an error offers it; a failed restart says why
test("restart_is_only_for_an_error_and_a_failure_is_reported", async () => {
  const api = new FakeApi();
  api.failNext("sessionWake", "[io] Could not start the agent");
  const { user } = await renderChat(<><ChatView sessionId="s-perm" /><ChatView sessionId="s-a2" /></>, api);
  const perm = await screen.findByRole("region", { name: "Đẩy nhánh lên remote" });
  expect(await within(perm).findByText("Trả lời yêu cầu ở trên")).toBeInTheDocument();
  expect(within(perm).queryByRole("button", { name: "Khởi động lại" })).toBeNull();
  const failed = (await within(screen.getByRole("region", { name: "Báo cáo doanh thu" })).findByText(/Gửi tin nhắn để thử lại/)).closest(".cstate") as HTMLElement;
  await user.click(within(failed).getByRole("button", { name: "Khởi động lại" }));
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ code: "io", detail: "Could not start the agent" }));
  expect(within(failed).getByRole("button", { name: "Khởi động lại" })).toBeEnabled();
});

test("no open session, or one that is gone, shows the empty message", async () => {
  await renderChat(<ChatView />);
  expect(screen.getByText(/Chọn một phiên bên trái/)).toBeInTheDocument();
  act(() => useUi.setState({ currentSessionId: "nope" }));
  expect(screen.getByText(/Chọn một phiên bên trái/)).toBeInTheDocument();
});

// S-DT-2
test("Details toggles the details pane and says whether it is on", async () => {
  const { user } = await renderChat(<DetailsToggle />);
  act(() => useUi.getState().openSession("s-run"));
  const details = screen.getByRole("button", { name: "Chi tiết" });
  expect(details).toHaveAttribute("aria-pressed", "false");
  await user.click(details);
  expect(useUi.getState().detailsOpen).toBe(true);
  expect(details).toHaveAttribute("aria-pressed", "true");
});

test("opening a session loads its transcript into the store, expands its project, and focuses it", async () => {
  const api = new FakeApi();
  renderWithApi(<ChatView />, api);
  await act(async () => {
    await useSessions.getState().load(api);
  });
  await act(async () => useUi.getState().openSession("s-perm"));
  expect(useTranscript.getState().bySession["s-perm"]?.at(-1)?.event).toMatchObject({ type: "permission_requested", request_id: "req-1" });
  expect(useUi.getState().openProjects.has("b")).toBe(true);
  expect(useUi.getState()).toMatchObject({ view: "chat", currentSessionId: "s-perm" });
});

test("a failed open is flashed and leaves the view on the session", async () => {
  const api = new FakeApi();
  renderWithApi(<ChatView />, api);
  await act(async () => {
    await useSessions.getState().load(api);
  });
  api.failNext("sessionOpen", "database is locked");
  await act(async () => useUi.getState().openSession("s-run"));
  expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Đã xảy ra lỗi", detail: "database is locked" });
  expect(useUi.getState().currentSessionId).toBe("s-run");
});

test("coming back to the chat view focuses the session again; leaving with no session says nothing", async () => {
  const api = new FakeApi();
  renderWithApi(<ChatView />, api);
  await act(async () => {
    await useSessions.getState().load(api);
  });
  act(() => useUi.getState().setView("grid"));
  expect(api.calls.some(c => c.name === "sessionFocus")).toBe(false);
  await act(async () => useUi.getState().openSession("s-run"));
  act(() => useUi.getState().setView("settings"));
  expect(api.calls.at(-1)).toEqual({ name: "sessionFocus", args: [null] });
  act(() => useUi.getState().setView("chat"));
  expect(api.calls.at(-1)).toEqual({ name: "sessionFocus", args: ["s-run"] });
  act(() => useUi.getState().openSettings("projects"));
  expect(api.calls.at(-1)).toEqual({ name: "sessionFocus", args: [null] });
});

test("the open session being deleted empties the view", async () => {
  const api = new FakeApi();
  renderWithApi(<App />, api);
  await screen.findByText("Xem song song");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  await act(async () => useUi.getState().openSession("s-run"));
  expect(await screen.findByRole("region", { name: "Tối ưu truy vấn" })).toBeInTheDocument();
  await act(async () => {
    await api.sessionDelete("s-run", false);
  });
  expect(screen.queryByRole("region", { name: "Tối ưu truy vấn" })).toBeNull();
  expect(screen.getByText(/Chọn một phiên bên trái/)).toBeInTheDocument();
});
