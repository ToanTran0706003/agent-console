import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import { useTranscript } from "../../state/transcript";
import { renderWithApi } from "../../test/render";
import chatCss from "./chat.css?raw";
import { Transcript } from "./Transcript";

const sessionId = "s-a2";
const error = (message: string): AgentEvent => ({ type: "error", message });
const prompt = (text: string): AgentEvent => ({ type: "user_message", text, attachments: [], steered: false });
const done: AgentEvent = { type: "turn_completed", duration_ms: null, input_tokens: null, output_tokens: null, cost_usd: null };

function show(...events: AgentEvent[]) {
  act(() => useTranscript.getState().load(sessionId, events.map((event, i) => ({
    seq: i + 1, at: "2026-12-08T08:00:00Z", event,
  }))));
}

function errorCard(message: string) {
  return screen.getByText(message, { exact: true }).closest(".tr-sys");
}

// S-CH-8
test("error_row_is_left_aligned_with_icon_and_title", () => {
  renderWithApi(<Transcript sessionId={sessionId} />);
  show(error("Connection refused"));
  const row = errorCard("Connection refused");
  expect(row).toHaveTextContent("Agent gặp lỗi");
  expect(row?.querySelector('svg[width="16"][height="16"][aria-hidden="true"]')).not.toBeNull();
  expect(chatCss).toMatch(/\.tr-sys\.err\s*\{[^}]*text-align:\s*left/);
  expect(chatCss).toMatch(/\.tr-sys\.err\s*\{[^}]*border:\s*1px solid var\(--border\)/);
});

// S-CH-8
test("raw_error_text_sits_behind_details_with_copy", async () => {
  const { user } = renderWithApi(<Transcript sessionId={sessionId} />);
  show(error("Connection refused"));
  const diagnostic = screen.getByText("Connection refused", { exact: true });
  expect(diagnostic).not.toBeVisible();
  const details = diagnostic.closest("details")!;
  expect(details).not.toHaveAttribute("open");
  await user.click(within(details).getByText("Chi tiết"));
  expect(diagnostic).toBeVisible();
  expect(diagnostic).toHaveAttribute("translate", "no");
  await user.click(within(details).getByRole("button", { name: "Sao chép chi tiết" }));
  expect(await navigator.clipboard.readText()).toBe("Agent gặp lỗi\n\nConnection refused");
  expect(screen.queryByRole("button", { name: "Khởi động lại" })).toBeNull();
});

// S-CH-8
test("error_followed_by_a_finished_turn_is_muted", () => {
  renderWithApi(<Transcript sessionId={sessionId} />);
  const firstFailure = [prompt("Run the report"), error("Connection refused"), done];
  const failedRetry = [...firstFailure, prompt("Retry"), done, error("Request timed out")];

  show(...firstFailure);
  expect(errorCard("Connection refused")).not.toHaveAttribute("data-settled", "true");

  show(...failedRetry, prompt("Try again"));
  expect(errorCard("Connection refused")).not.toHaveAttribute("data-settled", "true");
  expect(errorCard("Request timed out")).not.toHaveAttribute("data-settled", "true");

  show(...failedRetry, prompt("Try again"), done, prompt("Start another report"), error("Permission denied"));
  expect(errorCard("Connection refused")).toHaveAttribute("data-settled", "true");
  expect(errorCard("Request timed out")).toHaveAttribute("data-settled", "true");
  expect(errorCard("Permission denied")).not.toHaveAttribute("data-settled", "true");
  const details = screen.getByText("Connection refused").closest("details")!;
  fireEvent.click(within(details).getByText("Chi tiết"));
  expect(details).toHaveAttribute("open");
  expect(within(details).getByRole("button", { name: "Sao chép chi tiết" })).toBeVisible();
});
