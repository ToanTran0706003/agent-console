import { act, screen, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import { setLanguage } from "../../i18n";
import { useTranscript } from "../../state/transcript";
import { renderWithApi } from "../../test/render";
import { Transcript } from "./Transcript";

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
