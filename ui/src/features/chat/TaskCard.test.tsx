import { act, screen, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import { setLanguage } from "../../i18n";
import { useTranscript } from "../../state/transcript";
import { renderWithApi } from "../../test/render";
import { Transcript } from "../../next/Transcript";
import chatCss from "./chat.css?raw";

const sessionId = "tasks";
const started = { type: "task_started", id: "agent", description: "Tìm nơi gọi truy vấn", agent_type: "Explore", background: true } as const;
const summary = "**Kết quả**\nĐã tìm thấy truy vấn";

function show(...events: AgentEvent[]) {
  const view = renderWithApi(<Transcript sessionId={sessionId} />);
  let seq = 0;
  const append = (...next: AgentEvent[]) => act(() => {
    for (const event of next) useTranscript.getState().append(sessionId, { seq: ++seq, at: "2026-11-17T09:00:00Z", event });
  });
  append(...events);
  return { ...view, append };
}

beforeEach(() => setLanguage("vi"));

const steps = (n: number): AgentEvent[] => Array.from({ length: n }, (_, i) => ({
  type: "task_step", task_id: "agent", id: `step-${i}`, tool: "Read", text: `file-${i}.ts`, ok: null,
}));

// S-TEAM-2
test("running_card_shows_last_three_steps", async () => {
  const { user, container } = show(started, { type: "task_progress", id: "agent", description: "Đọc tệp" }, ...steps(5));
  expect(screen.queryByText("file-0.ts")).toBeNull();
  expect(screen.queryByText("file-1.ts")).toBeNull();
  expect(container.querySelectorAll(".task-step")).toHaveLength(3);
  expect(screen.getByText("file-4.ts").closest(".task-step")).not.toHaveAttribute("aria-live");
  expect(container.querySelectorAll('[aria-live="polite"]')).toHaveLength(1);
  expect(screen.getByText("file-4.ts")).toHaveAttribute("title", "file-4.ts");
  expect(screen.getByText("Chạy bên trong phiên chính · chỉ xem")).toBeInTheDocument();
  const button = screen.getByRole("button", { name: "5 bước" });
  expect(button).toHaveAttribute("aria-expanded", "false");
  await user.click(button);
  expect(container.querySelectorAll(".task-step")).toHaveLength(5);
  expect(button).toHaveAttribute("aria-expanded", "true");
  await user.click(button);
  expect(container.querySelectorAll(".task-step")).toHaveLength(3);
});

// S-TEAM-2
test.each([["vi", "lỗi"], ["en", "failed"]] as const)("%s keeps a persistent live region before the first step", (language, failure) => {
  setLanguage(language);
  const { append, container } = show(started, { type: "task_progress", id: "agent", description: "Reading" });
  const live = container.querySelector('.sr-only[aria-live="polite"]');
  expect(live).toBeInTheDocument();
  expect(live).toHaveAttribute("aria-atomic", "true");
  expect(live).toBeEmptyDOMElement();
  append(...steps(1));
  expect(container.querySelector('.sr-only[aria-live="polite"]')).toBe(live);
  expect(live?.textContent).toBe("Read file-0.ts");
  expect(container.querySelector(".task-progress")).not.toHaveAttribute("aria-live");
  append({ type: "task_step", task_id: "agent", id: "new", tool: "Write", text: "new.ts", ok: null });
  expect(live?.textContent).toBe("Write new.ts");
  append({ type: "task_step", task_id: "agent", id: "new", tool: null, text: "result", ok: false });
  expect(live?.textContent).toBe(`Write new.ts ${failure}`);
  expect(container.querySelectorAll('[aria-live="polite"]')).toHaveLength(1);
  expect(container.querySelectorAll(".task-step[aria-live]")).toHaveLength(0);
  append({ type: "task_finished", id: "agent", status: "completed", summary: null });
  expect(container.querySelector('.sr-only[aria-live="polite"]')).toBeNull();
});

// S-TEAM-2
test("failed_step_marked", () => {
  show(started, ...steps(1), { type: "task_step", task_id: "agent", id: "step-0", tool: null, text: "result hidden", ok: false });
  const row = screen.getByText("file-0.ts").closest(".task-step")!;
  expect(within(row as HTMLElement).getByText("lỗi")).toHaveClass("sr-only");
  expect(row.querySelector('.task-step-result svg path[d="M12 9v4M12 17h.01"]')).toBeInTheDocument();
  expect(row).toHaveClass("failed");
  expect(screen.queryByText("result hidden")).toBeNull();
});

// S-TEAM-2
test.each([0, 1, 3, 4])("running card with %s steps only offers a toggle for hidden rows", n => {
  const { container } = show(started, ...steps(n));
  expect(container.querySelectorAll(".task-step")).toHaveLength(Math.min(n, 3));
  const toggle = screen.queryByRole("button", { name: `${n} bước` });
  if (n > 3) expect(toggle).toBeInTheDocument();
  else expect(toggle).toBeNull();
  const readOnly = screen.queryByText("Chạy bên trong phiên chính · chỉ xem");
  if (n > 0) {
    expect(readOnly).toBeInTheDocument();
    expect(readOnly?.previousElementSibling).toHaveClass("task-steps");
    if (toggle) expect(readOnly?.nextElementSibling).toBe(toggle);
  } else expect(readOnly).toBeNull();
});

// S-TEAM-2
test("finished card keeps both toggles together and read-only text beside visible rows", async () => {
  const { container, user } = show(started, ...steps(3), { type: "task_finished", id: "agent", status: "completed", summary });
  const stepToggle = screen.getByRole("button", { name: "3 bước" });
  const summaryToggle = screen.getByRole("button", { name: "Xem kết quả" });
  expect(screen.queryByText("Chạy bên trong phiên chính · chỉ xem")).toBeNull();
  expect(container.querySelectorAll(".task-step")).toHaveLength(0);
  expect(stepToggle.nextElementSibling).toBe(summaryToggle);
  await user.click(stepToggle);
  expect(container.querySelectorAll(".task-step")).toHaveLength(3);
  const readOnly = screen.getByText("Chạy bên trong phiên chính · chỉ xem");
  expect(readOnly.previousElementSibling).toHaveClass("task-steps");
  expect(readOnly.nextElementSibling).toBe(stepToggle);
  expect(stepToggle.nextElementSibling).toBe(summaryToggle);
  await user.click(stepToggle);
  expect(screen.queryByText("Chạy bên trong phiên chính · chỉ xem")).toBeNull();
  expect(stepToggle.nextElementSibling).toBe(summaryToggle);
});

// S-TEAM-2
test("finished_card_hides_steps_until_expanded", async () => {
  const { user } = show(started, ...steps(1), { type: "task_finished", id: "agent", status: "completed", summary });
  expect(screen.queryByText("file-0.ts")).toBeNull();
  await user.click(screen.getByRole("button", { name: "1 bước" }));
  expect(screen.getByText("file-0.ts")).toBeInTheDocument();
  expect(screen.queryByText(/Đã tìm thấy truy vấn/)).toBeNull();
  await user.click(screen.getByRole("button", { name: "Xem kết quả" }));
  expect(screen.getByText(/Đã tìm thấy truy vấn/)).toBeInTheDocument();
});

// S-CH-12
test("a running agent shows its latest live activity, chips and spinner", () => {
  const { append } = show(started, { type: "task_progress", id: "agent", description: "Đọc tệp" });
  const card = within(screen.getByRole("group", { name: "Agent phụ: Tìm nơi gọi truy vấn" }));
  expect(card.getByText(started.description)).toBeInTheDocument();
  expect(card.getByText("Explore")).toBeInTheDocument();
  expect(card.getByText("Chạy nền")).toBeInTheDocument();
  expect(card.getByText("Đang chạy")).toHaveClass("task-status");
  expect(card.getByText("Đang chạy").querySelector(".task-spinner")).toBeInTheDocument();
  append({ type: "task_progress", id: "agent", description: "Tìm truy vấn" });
  expect(card.queryByText("Đọc tệp")).toBeNull();
  expect(card.getByText("Tìm truy vấn")).toHaveAttribute("aria-live", "polite");
});

// S-CH-12
test("a completed task keeps the status box and toggles a plain-text summary", async () => {
  const { append, user } = show(started, { type: "task_progress", id: "agent", description: "Đọc tệp" });
  const status = screen.getByText("Đang chạy");
  append({ type: "task_finished", id: "agent", status: "completed", summary });
  expect(screen.getByText("Xong")).toBe(status);
  expect(status).toHaveClass("task-status");
  expect(chatCss).toMatch(/\.task-status\s*\{(?:[^}]*;)?\s*width:\s*112px\s*;/);
  expect(screen.queryByText("Đọc tệp")).toBeNull();
  const button = screen.getByRole("button", { name: "Xem kết quả" });
  expect(button).toHaveAttribute("aria-expanded", "false");
  expect(screen.queryByText(/Đã tìm thấy truy vấn/)).toBeNull();
  await user.click(button);
  expect(screen.getByRole("button", { name: "Ẩn kết quả" })).toHaveAttribute("aria-expanded", "true");
  expect(screen.getByText(/Đã tìm thấy truy vấn/).textContent).toBe(summary);
  await user.click(button);
  expect(screen.queryByText(/Đã tìm thấy truy vấn/)).toBeNull();
});

// S-CH-12
test("process exit stops all running cards and keeps task details on reload", async () => {
  const { api, append, user } = show(
    { type: "tool_started", id: "agent", name: "Agent", input: {} },
    started,
    { type: "task_progress", id: "agent", description: "Đọc tệp" },
    { ...started, id: "other", description: "Đọc log" },
    { ...started, id: "finished", description: "Tìm bài kiểm thử" },
    { type: "task_finished", id: "finished", status: "completed", summary },
  );
  append({ type: "exited", code: 1 });
  const expectStopped = async () => {
    expect(screen.getAllByRole("button", { name: /Đã dừng/ })).toHaveLength(2);
    expect(screen.queryByText("Đang chạy")).toBeNull();
    expect(screen.getByTestId("transcript").querySelector(".task-spinner")).toBeNull();
    const finishedRow = screen.getByRole("button", { name: /Tìm bài kiểm thử/ });
    expect(within(finishedRow).getByText("Xong")).toBeInTheDocument();
    for (const description of [started.description, "Tìm bài kiểm thử"]) {
      const row = screen.getByRole("button", { name: new RegExp(description) });
      if (row.getAttribute("aria-expanded") === "false") await user.click(row);
      expect(row).toHaveAttribute("aria-expanded", "true");
    }
    expect(screen.getByText("Đọc tệp")).toBeInTheDocument();
    expect(screen.getByText(/Đã tìm thấy truy vấn/).textContent).toBe(summary);
  };
  await expectStopped();
  const stored = useTranscript.getState().bySession[sessionId]!;
  api.seed.transcripts["s-run"] = structuredClone(stored);
  const { items } = await api.sessionOpen("s-run");
  act(() => useTranscript.getState().load(sessionId, items));
  await expectStopped();
});

// S-CH-12
test.each([["failed", "Lỗi"], ["stopped", "Đã dừng"]] as const)("%s uses the same status box with its own label", (status, label) => {
  const { append } = show(started);
  const statusBox = screen.getByText("Đang chạy");
  append({ type: "task_finished", id: "agent", status, summary: null });
  expect(screen.getByText(label)).toBe(statusBox);
  expect(statusBox).toHaveClass("task-status", status);
  expect(screen.queryByRole("button", { name: "Xem kết quả" })).toBeNull();
});

// S-CH-12
test("a background shell has a command label", () => {
  show(
    { type: "tool_started", id: "shell", name: "Bash", input: { command: "tail -f log" } },
    { type: "task_started", id: "shell", description: "Theo dõi log", agent_type: null, background: true },
  );
  const card = within(screen.getByRole("group", { name: "Lệnh chạy nền: Theo dõi log" }));
  expect(card.getByText("Lệnh chạy nền")).toBeInTheDocument();
  expect(card.getByText("Theo dõi log")).toBeInTheDocument();
});

// S-CH-12
test("reopening marks the original task card new when its result arrived while away", async () => {
  const { api } = renderWithApi(<Transcript sessionId="s-run" />);
  api.sessions.find(session => session.id === "s-run")!.last_seen_seq = 2;
  api.seed.transcripts["s-run"] = [
    { seq: 1, at: "t", event: { type: "tool_started", id: "agent", name: "Agent", input: {} } },
    { seq: 2, at: "t", event: started },
    { seq: 3, at: "t", event: { type: "task_finished", id: "agent", status: "completed", summary } },
  ];
  await act(() => useTranscript.getState().fetch(api, "s-run"));
  const divider = screen.queryByRole("separator", { name: "Mới" });
  expect(divider).toBeInTheDocument();
  expect(divider?.nextElementSibling?.firstElementChild).toBe(screen.getByRole("group", { name: `Agent phụ: ${started.description}` }));
});

// S-CH-12
test.each([true, false])("backgrounding a focused command keeps keyboard focus from the disclosure with aria-expanded=%s", async expanded => {
  const { append, user } = show({ type: "tool_started", id: "shell", name: "Bash", input: { command: "tail -f log" } });
  const expand = screen.getByRole("button", { expanded });
  await user.tab();
  if (!expanded) await user.tab();
  expect(expand).toHaveFocus();
  append({ type: "task_started", id: "shell", description: "Theo dõi log", agent_type: null, background: true });
  expect(expand).not.toBeInTheDocument();
  expect(screen.getByTestId("transcript").contains(document.activeElement)).toBe(true);
});
