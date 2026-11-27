import { screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { SessionCard } from "./SessionCard";
import cards from "./cards.css?raw";
import sidebar from "./sidebar.css?raw";

const card = (permission_mode: "ask" | "accept_edits" | "plan" | "bypass", layout: "detailed" | "compact") =>
  renderWithApi(<SessionCard session={mkSession({ permission_mode, worktree: mkWorktree() })} layout={layout} onOpen={vi.fn()} onContextMenu={vi.fn()} />);

// S-PM-2
test.each(["detailed", "compact"] as const)("a session in bypass carries a danger badge on its card in the %s layout", layout => {
  setLanguage("en");
  card("bypass", layout);
  const badge = screen.getByLabelText("Permissions are off for this session: the agent never asks");
  expect(badge).toHaveTextContent("No prompts");
  expect(badge).toHaveClass("wbp");
});

// S-PM-2
test.each(["ask", "accept_edits", "plan"] as const)("a session in %s mode has no badge", mode => {
  setLanguage("en");
  card(mode, "detailed");
  expect(screen.queryByLabelText("Permissions are off for this session: the agent never asks")).toBeNull();
});

/** The body of the rule whose selector is exactly `selector` (comments removed). */
const rule = (css: string, selector: string) =>
  [...css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)].find(m => m[1]!.trim() === selector)?.[2] ?? "";

// S-PM-2: the badge sits on the title line, after the title, and never over the branch or the title
test.each(["detailed", "compact"] as const)("a long title and the bypass badge are separate flex items on one line in the %s layout", layout => {
  setLanguage("en");
  const title = "triển khai chức năng đồng bộ dữ liệu marathon nhiều bước cho khách hàng lớn";
  renderWithApi(<SessionCard session={mkSession({ title, permission_mode: "bypass", pinned: true, unread: true, worktree: mkWorktree({ branch: "demo/marathon-long-branch-name" }) })} layout={layout} onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  const badge = screen.getByLabelText("Permissions are off for this session: the agent never asks");
  const line = badge.closest(".w1")!;
  const name = line.querySelector(".wt")!;
  expect(name).toHaveTextContent(title);
  expect(name.contains(badge)).toBe(false);
  expect(badge.parentElement).toHaveClass("tooltip-trigger"); // the Tooltip's wrapper is the flex item
  expect(badge.parentElement!.parentElement).toBe(line);
  expect(line.nextElementSibling === null || line.nextElementSibling.contains(badge) === false).toBe(true);
});

// S-PM-2, S-GL-11
test("the card's truncation rules: title and branch ellipsize, the badge and its Tooltip wrapper never shrink or float", () => {
  for (const selector of [".wt", ".wbr"]) {
    const body = rule(cards, selector);
    for (const declaration of [/text-overflow:\s*ellipsis/, /overflow-x:\s*clip/, /min-width:\s*0/, /white-space:\s*nowrap/]) expect(body, selector).toMatch(declaration);
  }
  // `.sidebar .tooltip-trigger { min-width: 0 }` lets the wrapper shrink under the badge, and the badge (flex: none) then overflows onto what is next to it
  expect(rule(sidebar, ".sidebar .tooltip-trigger")).toMatch(/min-width:\s*0/);
  expect(rule(cards, ".w1 > .tooltip-trigger:has(> .wbp)")).toMatch(/flex:\s*none/);
  const badge = rule(cards, ".wbp");
  expect(badge).toMatch(/flex:\s*none/);
  expect(badge).toMatch(/white-space:\s*nowrap/);
  expect(badge).not.toMatch(/position:\s*(?:absolute|fixed)/);
});
