import { screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { SessionCard } from "./SessionCard";

const card = (permission_mode: "ask" | "accept_edits" | "plan" | "bypass", layout: "detailed" | "compact") =>
  renderWithApi(<SessionCard session={mkSession({ permission_mode, worktree: mkWorktree() })} layout={layout} onOpen={vi.fn()} onContextMenu={vi.fn()} />);

// S-PM-2
test.each(["detailed", "compact"] as const)("a session in bypass carries a danger badge on its card in the %s layout", layout => {
  setLanguage("en");
  card("bypass", layout);
  const badge = screen.getByLabelText("Permissions are off for this session: the agent never asks");
  expect(badge).toHaveTextContent("Bypass");
  expect(badge).toHaveClass("wbp");
});

// S-PM-2
test.each(["ask", "accept_edits", "plan"] as const)("a session in %s mode has no badge", mode => {
  setLanguage("en");
  card(mode, "detailed");
  expect(screen.queryByLabelText("Permissions are off for this session: the agent never asks")).toBeNull();
});
