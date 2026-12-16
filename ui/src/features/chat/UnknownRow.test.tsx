import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { useTranscript } from "../../state/transcript";
import { renderWithApi } from "../../test/render";
import { groupTranscript, pendingRequestId } from "./group";
import { Transcript } from "../../next/Transcript";

const raw = '{"type":"future_event","text":"<b>literal</b>"}';
const at = "2026-11-24T00:00:00Z";
const unknown: TranscriptItem = { seq: 2, at, event: { type: "unknown", raw } };

afterEach(() => vi.restoreAllMocks());

// S-CH-15
test("shows_muted_line_with_details_and_copy", async () => {
  setLanguage("en");
  const { user } = renderWithApi(<Transcript sessionId="unknown-row" />);
  const write = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue(undefined);
  act(() => useTranscript.getState().load("unknown-row", [unknown]));

  const message = screen.getByText("One item can't be shown (written by another app version)");
  expect(message.closest(".tr-sys")).not.toBeNull();
  const summary = screen.getByText("Details", { selector: "summary" });
  const details = summary.closest("details")!;
  expect(details).not.toHaveAttribute("open");
  await user.tab();
  expect(summary).toHaveFocus();
  fireEvent.click(summary);
  expect(details).toHaveAttribute("open");
  expect(within(details).getByText(raw, { selector: "pre" })).toBeVisible();
  fireEvent.click(within(details).getByRole("button", { name: "Copy" }));
  expect(write).toHaveBeenCalledWith(raw);

  act(() => setLanguage("vi"));
  expect(screen.getByText("Không hiển thị được một mục (do phiên bản ứng dụng khác ghi)")).toBeInTheDocument();
  expect(screen.getByText("Chi tiết", { selector: "summary" })).toBeInTheDocument();
});

// S-CH-15
test("grouping_skips_unknown", () => {
  const known: TranscriptItem[] = [
    { seq: 1, at, event: { type: "tool_started", id: "edit", name: "Edit", input: {} } },
    { seq: 3, at, event: { type: "file_changed", id: "other", path: "a.txt", kind: "modify", diff: "@@ -1 +1 @@\n-old\n+new" } },
    { seq: 4, at, event: { type: "tool_finished", id: "edit", ok: true, output_preview: "" } },
    { seq: 5, at, event: { type: "turn_completed", duration_ms: null, input_tokens: null, output_tokens: null, cost_usd: null } },
    { seq: 6, at, event: { type: "permission_requested", request_id: "r", tool: "Edit", input: {}, reason: null, deadline: at } },
  ];
  const items = [known[0]!, unknown, ...known.slice(1), { ...unknown, seq: 7 }];
  const blocks = groupTranscript(items, true);
  expect(blocks.map(block => block.kind)).toEqual(["tools", "unknown", "turn-diff", "receipt", "permission", "unknown"]);
  expect(blocks.filter(block => block.kind !== "unknown")).toEqual(groupTranscript(known, true));
  expect(pendingRequestId(items)).toBe("r");
});
