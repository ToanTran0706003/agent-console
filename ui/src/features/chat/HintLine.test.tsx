import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { useSessions } from "../../state/sessions";
import { renderWithApi } from "../../test/render";
import composerCss from "./composer.css?raw";
import { HintLine } from "./HintLine";

// S-CH-8
test("fail_hint_is_a_bordered_notice_with_restart", async () => {
  const { api, user } = renderWithApi(<HintLine sessionId="s-a2" />);
  await act(() => useSessions.getState().load(api));

  const restart = screen.getByRole("button", { name: "Khởi động lại" });
  const notice = restart.closest<HTMLElement>(".cstate")!;
  expect(notice).toHaveAttribute("data-tone", "fail");
  expect(notice.querySelector("svg[width='16']")).not.toBeNull();
  expect(within(notice).getByText("Agent gặp lỗi · Gửi tin nhắn để thử lại")).toBeVisible();
  expect(restart).toHaveClass("btn-outline", "btn-xs");
  expect(composerCss).toMatch(/\.cstate\[data-tone="fail"\]\s*\{[^}]*border:\s*1px solid var\(--border\)/);

  await user.click(restart);
  await waitFor(() => expect(restart).not.toBeInTheDocument());
  expect(useSessions.getState().byId["s-a2"]?.state).not.toBe("error");
});

// S-CH-8
test("attention_hint_shows_the_needs_you_glyph", async () => {
  const { api } = renderWithApi(<HintLine sessionId="s-perm" />);
  await act(() => useSessions.getState().load(api));

  const notice = screen.getByText("Trả lời yêu cầu ở trên").closest<HTMLElement>(".cstate")!;
  expect(notice).toHaveAttribute("data-tone", "attention");
  expect(notice.querySelector('svg[data-visual="attention"][aria-hidden="true"]')).not.toBeNull();
  expect(within(notice).queryByRole("button", { name: "Khởi động lại" })).toBeNull();
});
