import { act, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { DeleteSessionDialog } from "./DeleteSessionDialog";

// S-VI-8
test("confirm_buttons_name_the_action", () => {
  renderWithApi(<DeleteSessionDialog session={mkSession({ worktree: mkWorktree() })} onClose={vi.fn()} />);
  act(() => setLanguage("en"));
  expect(screen.getByRole("button", { name: "Delete session" })).toHaveClass("btn-destructive");
  expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();
});
