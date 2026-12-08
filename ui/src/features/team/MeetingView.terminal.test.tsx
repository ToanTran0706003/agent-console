import { act, createEvent, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import type { Session } from "../../bindings/Session";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { defaultSeed } from "../../ipc/seed";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { mkView } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import css from "./team.css?raw";

// Same xterm boundary as TerminalView.test.tsx; the real TerminalView stays mounted.
const term = vi.hoisted(() => ({
  open: vi.fn(), write: vi.fn(), dispose: vi.fn(), loadAddon: vi.fn(), onData: vi.fn(),
  onSelectionChange: vi.fn(), getSelection: vi.fn(() => "sel"), attachCustomKeyEventHandler: vi.fn(),
  focus: vi.fn(), reset: vi.fn(), clearTextureAtlas: vi.fn(), paste: vi.fn(), options: {},
  registerLinkProvider: () => ({ dispose() {} }), parser: { registerOscHandler: vi.fn((_id: number, _handler: (data: string) => boolean) => ({ dispose: vi.fn() })), registerCsiHandler: vi.fn(() => ({ dispose: vi.fn() })) },
  onBell: vi.fn((_handler: () => void) => ({ dispose: vi.fn() })), cols: 80, rows: 24,
}));
const fit = vi.hoisted(() => ({ fit: vi.fn() }));
vi.mock("@xterm/xterm", () => ({
  Terminal: Object.assign(vi.fn(function () { return term; }),
    { strings: { promptLabel: "Terminal input", tooMuchOutput: "Too much output to announce" } }),
}));
vi.mock("@xterm/addon-fit", () => ({ FitAddon: vi.fn(function () { return fit; }) }));

beforeEach(() => {
  vi.clearAllMocks();
  term.options = {};
  term.cols = 80;
  term.rows = 24;
  fit.fit.mockImplementation(() => Object.assign(term, { cols: 120, rows: 30 }));
  vi.stubGlobal("ResizeObserver", class {
    observe() {} unobserve() {} disconnect() {}
  });
  setLanguage("vi");
});
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const item = (event: TranscriptItem["event"], seq = 1): TranscriptItem => ({ seq, at: "2026-11-19T10:00:00Z", event });
const permission = (command: string) => item({ type: "permission_requested", request_id: "wreq-1", tool: "Bash",
  input: { command }, reason: null, deadline: new Date(Date.now() + 600_000).toISOString() });
const notice = (text: string, seq = 1) => item({ type: "notice", text }, seq);
type Worker = Partial<Session> & { state: Session["state"]; transcript?: TranscriptItem[] };

async function teamApp({ workers = [{ state: "working" }], mode = "terminal", onWorker,
  unknownPeek = false }: { workers?: Worker[]; mode?: Session["mode"]; onWorker?: string; unknownPeek?: boolean } = {}) {
  const seed = defaultSeed();
  const lead = seed.sessions.find(s => s.id === "s-wait")!;
  Object.assign(lead, { team: { role: "lead" }, unread: false, mode });
  seed.transcripts[lead.id] = [];
  workers.forEach(({ transcript = [], ...worker }, i) => {
    const id = worker.id ?? `worker${i}`;
    seed.sessions.push({ ...lead, id, title: `Worker ${i}`, team: { role: "worker", lead_id: lead.id },
      created_at: new Date(Date.UTC(2026, 10, 19, 9, 0, i)).toISOString(), ...worker });
    seed.transcripts[id] = transcript;
  });
  const api = new FakeApi(seed);
  const read = api.teamView.bind(api);
  vi.spyOn(api, "teamView").mockImplementation(async id => {
    await read(id);
    return mkView({ lead_id: lead.id, running: workers.length, tokens_used: 400, token_budget: 1000 });
  });
  const peek = api.sessionPeek.bind(api);
  const peeks = vi.spyOn(api, "sessionPeek").mockImplementation(async id => {
    const value = await peek(id);
    return unknownPeek && id === "worker0" ? { ...value, pending_permission: null } : value;
  });
  const rendered = renderWithApi(<App />, api);
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  act(() => useUi.getState().openSession(onWorker ?? lead.id));
  await waitFor(() => expect(document.querySelector(".meeting-view")).toBeInTheDocument());
  await waitFor(() => expect(peeks.mock.calls.map(([id]) => id)).toEqual(expect.arrayContaining(workers.map((w, i) => w.id ?? `worker${i}`))));
  // Let the real transcript peeks reach the rows before any missing-behaviour assertion.
  await act(async () => { await Promise.all(peeks.mock.results.map(result => result.value)); });
  return { ...rendered, lead, peeks };
}

const stage = () => document.querySelector<HTMLElement>(".team-stage")!;
const pill = () => document.querySelector<HTMLButtonElement>(".worker-dock-pill")!;
/** The worker list, opened if it is closed. */
const list = () => {
  if (pill().getAttribute("aria-expanded") !== "true") fireEvent.click(pill());
  return document.querySelector<HTMLElement>(".worker-dock-panel")!;
};
const select = (id: string) => {
  const button = [...list().querySelectorAll<HTMLElement>("[data-member-key]")].find(el => el.dataset.memberKey === id);
  expect(button, `member open button ${id}`).toBeDefined();
  return button!;
};
const row = (id: string) => select(id).closest<HTMLElement>("li")!;
const noComposer = () => expect(screen.queryByRole("textbox", { name: /Nhắn/ })).toBeNull();
async function terminalFor(api: FakeApi, id: string) {
  expect(stage().querySelector(".term-host"), "selected member must render TerminalView").toBeInTheDocument();
  noComposer();
  await waitFor(() => expect(api.calls.filter(c => c.name === "ptyOpen").map(c => c.args[0])).toContain(id));
}

// S-RS-23: xterm owns these keys; Escape outside it still returns to the lead.
test("digits_typed_in_a_member_terminal_reach_the_terminal", async () => {
  const { api } = await teamApp({ onWorker: "worker0", workers: [{ state: "working" }, { state: "working" }] });
  await terminalFor(api, "worker0");
  const host = stage().querySelector<HTMLElement>(".term-host")!;
  const field = document.createElement("textarea");
  host.append(field); // the mocked xterm's input
  const terminal = vi.fn();
  field.addEventListener("keydown", terminal);
  field.focus();
  for (const key of ["1", "2", "9", "Escape"]) {
    const event = createEvent.keyDown(field, { key, cancelable: true });
    fireEvent(field, event);
    expect(useUi.getState().currentSessionId).toBe("worker0");
    expect(event.defaultPrevented).toBe(false);
  }
  expect(terminal).toHaveBeenCalledTimes(4);
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(useUi.getState().currentSessionId).toBe("s-wait");
});

// S-TEAM-12
test("codex_row_says_open_it", async () => {
  const { user, peeks } = await teamApp({ workers: [{ agent: "codex", state: "needs_permission",
    transcript: [item({ type: "assistant_text", id: "codex-feed", text: "Codex is waiting" })] }] });
  expect(await within(row("worker0")).findByText("Codex is waiting")).toBeInTheDocument();
  expect((await peeks.mock.results.find((_, i) => peeks.mock.calls[i]![0] === "worker0")!.value).last_agent_text).toBe("Codex is waiting");
  await user.click(select("worker0"));
  expect(useUi.getState().currentSessionId).toBe("worker0");
  await user.click(within(stage()).getByRole("button", { name: "Về phiên chính" }));
  expect(within(row("worker0")).queryByText("Cần bạn · mở worker để trả lời"), "Codex terminal row must say open it").toBeInTheDocument();
  // the row's own button is described by the line, so a screen reader hears it
  const line = within(row("worker0")).getByText("Cần bạn · mở worker để trả lời");
  expect(line.id, "the line needs an id to be described by").not.toBe("");
  expect(select("worker0")).toHaveAttribute("aria-describedby", line.id);
});

// GUARD: terminal Claude already allows low-risk requests and opens the selected terminal.
test("claude_row_allows_low_risk", async () => {
  const { api, user } = await teamApp({ workers: [{ state: "needs_permission", transcript: [permission("npm test")] }] });
  expect(within(row("worker0")).getByText("Bash npm test")).toBeInTheDocument();
  const answer = vi.spyOn(api, "sessionPermission");
  expect(within(row("worker0")).getByRole("button", { name: "Từ chối: Worker 1" })).toBeInTheDocument();
  await user.click(within(row("worker0")).getByRole("button", { name: "Cho phép: Worker 1" }));
  expect(answer).toHaveBeenCalledExactlyOnceWith("worker0", "wreq-1", { type: "allow" });
  await user.click(select("worker0"));
  await terminalFor(api, "worker0");
});

// S-TEAM-3: no strip under the terminal: the worker pill has one 36 px row under it.
test("terminal_board_has_the_pill_under_its_terminal", async () => {
  await teamApp();
  const dock = pill().parentElement!;
  expect(dock.parentElement).toHaveClass("chat-panel");
  expect(document.querySelector(".chat-body")).toBeNull();
  expect(document.querySelector(".team-strip")).toBeNull();
  const sheet = css.replace(/\/\*[\s\S]*?\*\//g, "");
  const rule = [...sheet.matchAll(/([^{}]+)\{([^{}]*)\}/g)].find(([, selector]) => selector!.trim() === ".chat-panel > .worker-dock")?.[2] ?? "";
  expect(rule).toMatch(/(?:^|[;\s])height:\s*36px/);
  const root = document.querySelector(".meeting-view")!;
  expect(root.classList.contains("terminal"), "meeting root must mark terminal form").toBe(true);
});

test.each(["claude", "codex"] as const)("trust_row_text: %s", async agent => {
  await teamApp({ workers: [{ agent, state: "needs_permission", transcript: [
    permission("npm test"), notice("notice.team_app_closed", 2), notice("notice.team_trust", 3),
  ] }] });
  expect(within(row("worker0")).queryByText("Mở để xác nhận thư mục"), `${agent} terminal row must show the newest trust notice`).toBeInTheDocument();
  expect(within(row("worker0")).queryByRole("button", { name: /^Cho phép:/ })).toBeNull();
});

// GUARD: the open terminal renders without a composer; the lead's numbers are in the worker list.
test.each(["lead", "worker"] as const)("terminal_member_view_has_no_composer: %s", async selected => {
  const { api } = await teamApp({ onWorker: selected === "worker" ? "worker0" : undefined });
  if (selected === "lead") {
    expect(within(list()).getByText("1/4 worker")).toBeInTheDocument();
    expect(within(list()).getByText("Ngân sách: 400 / 1.000 token (40 %)")).toBeInTheDocument();
    expect(within(list()).getByRole("button", { name: "Dừng cả nhóm" })).toBeInTheDocument();
  }
  noComposer();
  await terminalFor(api, selected === "lead" ? "s-wait" : "worker0");
});

test("codex_row_has_no_inline_answer", async () => {
  await teamApp({ workers: [{ agent: "codex", state: "needs_permission", transcript: [permission("npm test")] }] });
  expect(within(row("worker0")).getByText("Bash npm test")).toBeInTheDocument();
  expect(within(row("worker0")).queryByRole("button", { name: /^Cho phép:/ })).toBeNull();
  expect(within(row("worker0")).queryByRole("button", { name: /^Từ chối:/ })).toBeNull();
});

// Review round 1: only a Claude terminal worker has an Allow path; any other agent is answered in its terminal.
test("non_claude_terminal_worker_has_no_inline_answer", async () => {
  await teamApp({ workers: [{ agent: "blank", state: "needs_permission", transcript: [permission("npm test")] }] });
  const small = within(row("worker0"));
  expect(small.getByText("Bash npm test")).toBeInTheDocument();
  expect(small.queryByText("Cần bạn · mở worker để trả lời"), "a non-Claude terminal row must say open it").toBeInTheDocument();
  expect(small.queryByRole("button", { name: /^Cho phép:/ })).toBeNull();
  expect(small.queryByRole("button", { name: /^Từ chối:/ })).toBeNull();
});

// S-TEAM-12
// Review round 1: Codex showed no ready signal for 20 s and the app sends it no key, so the core says "open the terminal".
test("open_terminal_notice_row_says_open_it", async () => {
  await teamApp({ workers: [{ state: "needs_permission", transcript: [permission("npm test"), notice("notice.team_open_terminal", 2)] }] });
  const small = within(row("worker0"));
  expect(small.getByText("Bash npm test")).toBeInTheDocument();
  expect(small.queryByText("Cần bạn · mở worker để trả lời"), "the open-terminal notice must make the row say open it").toBeInTheDocument();
  expect(small.queryByRole("button", { name: /^Cho phép:/ })).toBeNull();
  expect(small.queryByRole("button", { name: /^Từ chối:/ })).toBeNull();
});

// GUARD: a notice stays in the transcript for good; a worker that has gone on shows neither line.
test.each(["notice.team_trust", "notice.team_open_terminal"])("terminal_notice_line_only_while_it_needs_you: %s", async text => {
  await teamApp({ workers: [{ state: "working", transcript: [notice(text)] }] });
  expect(within(row("worker0")).queryByText(/Mở để xác nhận thư mục|Cần bạn · mở worker để trả lời/)).toBeNull();
  expect(select("worker0")).not.toHaveAttribute("aria-describedby");
});

// GUARD: risky and unknown Claude permissions already open the worker without answering inline.
test.each(["risky", "unknown"] as const)("risky_claude_terminal_row_opens_instead: %s", async risk => {
  const { api, user } = await teamApp({ unknownPeek: risk === "unknown", workers: [{ state: "needs_permission",
    transcript: risk === "risky" ? [permission("git push origin team/w1")] : [] }] });
  const small = within(row("worker0"));
  if (risk === "risky") expect(small.getByText("Bash git push origin team/w1")).toBeInTheDocument();
  expect(small.queryByRole("button", { name: /^Cho phép:/ })).toBeNull();
  await user.click(small.getByRole("button", { name: "Mở để xác nhận: Worker 1" }));
  expect(useUi.getState().currentSessionId).toBe("worker0");
  expect(api.calls.filter(c => c.name === "sessionPermission")).toHaveLength(0);
  await terminalFor(api, "worker0");
});

// GUARD: the existing chat form keeps its composer.
test("chat_lead_keeps_composer", async () => {
  await teamApp({ mode: "chat" });
  expect(screen.getByRole("textbox", { name: "Nhắn cho Claude Code…" })).toBeInTheDocument();
  expect(stage().querySelector(".term-host")).toBeNull();
});

test.each([
  ["codex", "Needs you · open the worker to answer"],
  ["trust", "Open to confirm the folder"],
] as const)("english_labels_terminal: %s", async (kind, text) => {
  await teamApp({ workers: [{ agent: "codex", state: "needs_permission",
    transcript: kind === "trust" ? [notice("notice.team_trust")] : [] }] });
  act(() => setLanguage("en"));
  expect(within(row("worker0")).queryByText(text), `terminal row must show English label: ${text}`).toBeInTheDocument();
});

// Review round 1: this form has no message box, so the card above a worker's terminal gives the focus back to the terminal.
test("stage_card_returns_focus_to_the_terminal", async () => {
  term.open.mockImplementation((host: HTMLElement) => {
    const input = document.createElement("textarea"); // xterm's own input, where its focus() lands
    input.className = "xterm-helper-textarea";
    host.append(input);
  });
  try {
    const { api, user } = await teamApp({ onWorker: "worker0", workers: [{ state: "error",
      transcript: [item({ type: "error", message: "API Error: quota exceeded" })] }] });
    let finish!: (session: Session) => void;
    vi.spyOn(api, "teamWorkerRetry").mockImplementationOnce(() => new Promise(done => { finish = done; }));
    await user.click(within(stage()).getByRole("button", { name: /^Chạy lại/ }));
    await act(async () => finish(useSessions.getState().byId.worker0!));
    const input = stage().querySelector<HTMLTextAreaElement>(".xterm-helper-textarea");
    expect(input, "the terminal must have its input").not.toBeNull();
    expect(input, "the focus must go to the terminal").toHaveFocus();
  } finally {
    term.open.mockReset();
  }
});
