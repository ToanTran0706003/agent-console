import { screen, within } from "@testing-library/react";
import { createElement } from "react";
import { expect, test } from "vitest";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage, t } from "../../i18n";
import { renderWithApi } from "../../test/render";
import { groupTranscript, noticeText, pendingRequestId } from "./group";
import { PermissionCard } from "./PermissionCard";
import { QuestionCard } from "./QuestionCard";

// S-CH-14
test("closed_by_restart_card_cannot_be_answered", () => {
  const at = "2026-11-24T00:00:00Z";
  const permission = {
    type: "permission_resolved", request_id: "p", decision: { type: "deny", reason: null }, auto: true, app_closed: true,
  } as const;
  const question = { type: "question_resolved", request_id: "q", answers: null, auto: true, app_closed: true } as const;
  const permissionRequest = { type: "permission_requested", request_id: "p", tool: "Write", input: {}, reason: null, deadline: at } as const;
  const questionRequest = { type: "question_asked", request_id: "q", questions: [], deadline: at } satisfies TranscriptItem["event"];
  const rows: TranscriptItem[] = [permissionRequest, questionRequest, permissionRequest, questionRequest, permission, question]
    .map((event, i) => ({ seq: i + 1, at, event }));
  expect(pendingRequestId(rows.slice(0, 4))).toBe("p");
  expect(pendingRequestId(rows)).toBeUndefined();
  const blocks = groupTranscript(rows);
  expect(blocks).toHaveLength(4);
  for (const [language, label] of [["vi", "Đã đóng vì ứng dụng đã tắt"], ["en", "Closed: the app closed"]] as const) {
    setLanguage(language);
    const views = blocks.map(block => {
      if (block.kind !== "permission" && block.kind !== "question") throw new Error("Expected a request card");
      const Card = block.kind === "permission" ? PermissionCard : QuestionCard;
      return renderWithApi(createElement(Card, { sessionId: "chat", ...block }));
    });
    expect(screen.queryAllByText(text => text.startsWith(label))).toHaveLength(4);
    for (const view of views) {
      expect(within(view.container).queryByRole("button")).toBeNull();
      expect(view.container.querySelector(".tr-sys.no")).toBeNull();
      view.unmount();
    }
  }
});

// S-CH-14
test("notice_key_translates", () => {
  for (const [language, notice] of [
    ["vi", "Lượt bị ngắt vì ứng dụng đã đóng. Gửi tin nhắn để agent làm tiếp."],
    ["en", "Turn interrupted: the app closed. Send a message to continue."],
  ] as const) {
    setLanguage(language);
    expect(noticeText("notice.turn_interrupted_app_closed", t)).toBe(notice);
  }
});
