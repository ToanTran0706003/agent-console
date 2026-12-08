import { fireEvent, screen, within } from "@testing-library/react";
import { useState } from "react";
import { beforeEach, expect, test } from "vitest";
import type { SessionPeek } from "../../bindings/SessionPeek";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { GridPane } from "./GridPane";
import gridCss from "./grid.css?raw";

beforeEach(() => setLanguage("vi"));
const session = mkSession({ id: "pane", title: "Pane", state: "waiting_input", mode: "chat", agent: "claude" });
const basePeek: SessionPeek = { session_id: "pane", pending_permission: null, last_agent_text: null, last_error: null, last_notice: null, last_turn_completed: null, terminal_tail: [] };
const noop = () => {};
const props = { session, peek: basePeek, selected: true, onSelect: noop, onOpen: noop, onAnswer: noop, inputRef: null };

// S-VI-11: D3 titles are text, and touching cells share a single hairline.
test("d3_titles_are_plain_text_buttons", () => {
  const title = gridCss.match(/\.btn\.gp-title\s*\{([^}]*)\}/)?.[1] ?? "";
  expect(title).toMatch(/border-color:\s*transparent/);
  expect(title).toMatch(/background:\s*transparent/);
  expect(title).toMatch(/padding-inline:\s*0/);
});

// S-VI-11: adjacent panes share one line instead of two card borders and a gap.
test("d3_cells_touch_with_single_hairlines", () => {
  const grid = gridCss.match(/\.gridv\s*\{([^}]*)\}/)?.[1] ?? "";
  expect(grid).toMatch(/gap:\s*0\s*;/);
  expect(grid).toMatch(/border-top:\s*1px solid var\(--border\)/);
  expect(grid).toMatch(/border-left:\s*1px solid var\(--border\)/);
  const pane = gridCss.match(/\.gp\s*\{([^}]*)\}/)?.[1] ?? "";
  expect(pane).toMatch(/border-width:\s*0 1px 1px 0/);
  expect(pane).toMatch(/border-radius:\s*0/);
});

// S-VI-11: only the selected tab is boxed; unselected tabs still react to hover.
test("d3_unselected_filters_are_plain", () => {
  const filter = gridCss.match(/\.gf\s*\{([^}]*)\}/)?.[1] ?? "";
  expect(filter).toMatch(/border-color:\s*transparent/);
  expect(filter).toMatch(/background:\s*transparent/);
  expect(gridCss).toMatch(/\.gf:hover\s*\{[^}]*background:\s*var\(--hover-fill\)/);
});

// S-VI-11: action words yield to the keys within the split header's own width.
test("d3_hint_words_hide_in_narrow_containers", () => {
  expect(gridCss).toMatch(/container-type:\s*inline-size/);
  expect(gridCss).toMatch(/@container split \(max-width: 1100px\)/);
  expect(gridCss).toMatch(/\.gkey-word\s*\{[^}]*display:\s*none/);
});

// S-GL-11, S-VI-11: box shadows disappear in Windows high contrast.
test("split_selection_keeps_an_inset_system_outline_in_forced_colors", () => {
  const forced = gridCss.match(/@media \(forced-colors: active\) \{([\s\S]*?)\n\}/)?.[1] ?? "";
  expect(forced).toContain(".gp.sel");
  expect(forced).toContain('.gf[aria-pressed="true"]');
  expect(forced).toMatch(/outline:\s*1px solid Highlight/);
  expect(forced).toMatch(/outline-offset:\s*-1px/);
});

// S-VI-11, S-SV-3
test("only_selected_pane_frames_the_reply", () => {
  renderWithApi(<><GridPane {...props} /><GridPane {...props} session={{ ...session, id: "other", title: "Other" }} selected={false} /></>);
  const selected = within(screen.getByRole("group", { name: "Pane" })).getByRole("textbox");
  const other = within(screen.getByRole("group", { name: "Other" })).getByRole("textbox");
  expect(selected).toHaveClass("input");
  expect(other).not.toHaveClass("input");
  expect(other).toHaveAttribute("placeholder", "Trả lời…");
});

// S-VI-11
test("split_pane_selection_is_the_ring_only", () => {
  const { container } = renderWithApi(<GridPane {...props} />);
  expect(container.querySelector(".gp-pointer")).toBeNull();
  expect(container).not.toHaveTextContent("›");
  expect(gridCss).toMatch(/\.gp\.sel\s*\{[^}]*box-shadow:\s*inset 0 0 0 1px var\(--ring\)/);
});

// S-VI-19
test("split_filter_weights_match_selected_segments_and_counts", () => {
  expect(gridCss).toMatch(/\.gf b\s*\{[^}]*font-weight:\s*600/);
  expect(gridCss).toMatch(/\.gf\[aria-pressed="true"\]\s*\{[^}]*font-weight:\s*500/);
});

// S-VI-11, S-SV-3
test("reply_line_becomes_input_on_focus", () => {
  function Pane() {
    const [selected, select] = useState(false);
    return <GridPane {...props} selected={selected} onSelect={() => select(true)} />;
  }
  renderWithApi(<Pane />);
  const reply = screen.getByRole("textbox");
  expect(reply).not.toHaveClass("input");
  fireEvent.focus(reply);
  expect(reply).toHaveClass("input");
  expect(screen.getByRole("group", { name: "Pane" })).toHaveAttribute("data-selected", "true");
});

// S-VI-11, S-SV-3
test("terminal_pane_shows_last_three_lines", () => {
  const peek = { ...basePeek, terminal_tail: ["PS C:\\work> git status", "On branch main", "Working tree clean"], last_turn_completed: null };
  const { api } = renderWithApi(<GridPane {...props} session={{ ...session, mode: "terminal", agent: "blank", state: "working" }} peek={peek} />);
  for (const line of peek.terminal_tail) expect(screen.getByText(line)).toBeInTheDocument();
  expect(api.calls.filter(c => c.name === "ptyOpen" || c.name === "sessionTranscriptPage")).toHaveLength(0);
});

// S-VI-11, S-SV-3
test("finished_pane_shows_receipt", () => {
  const receipt: TranscriptItem = { seq: 4, at: "2026-12-01T11:00:00Z", event: { type: "turn_completed", duration_ms: 112000, input_tokens: 18000, output_tokens: 412, cost_usd: 0.09 } };
  const peek = { ...basePeek, last_turn_completed: receipt, terminal_tail: [] };
  const { container, api } = renderWithApi(<GridPane {...props} peek={peek} />);
  expect(container.querySelector(".turn-receipt")).toHaveTextContent("Xong lượt");
  expect(container.querySelector(".turn-receipt")).toHaveTextContent("1 phút 52 giây");
  expect(container.querySelector(".turn-receipt")).toHaveTextContent("18.412 token");
  expect(container.querySelector(".turn-receipt")).not.toHaveTextContent("0 lệnh");
  expect(api.calls.filter(c => c.name === "sessionTranscriptPage")).toHaveLength(0);
});

// S-SV-1: a receipt of the turn before the question would make the tallest pane taller still, and every pane shares its height
test("pending_permission_drops_the_receipt", () => {
  const receipt: TranscriptItem = { seq: 4, at: "2026-12-01T11:00:00Z", event: { type: "turn_completed", duration_ms: 112000, input_tokens: 18000, output_tokens: 412, cost_usd: 0.09 } };
  const pending_permission = { request_id: "r", tool: "Bash", input_summary: "git push -u origin main", deadline: "2026-12-01T11:10:00Z", risky: false };
  const { container } = renderWithApi(<GridPane {...props} session={{ ...session, state: "needs_permission" }} peek={{ ...basePeek, last_turn_completed: receipt, pending_permission }} />);
  expect(container.querySelector(".turn-receipt")).toBeNull();
});

// S-SV-1: the command waiting for the user is a full-width block, a shell command after a `$`, at most two lines; the tool
// name moves to the state line, so the block spends no line on it
test.each([
  ["Bash", "git push -u origin main", true],
  ["PowerShell", "Remove-Item -Recurse dist", true],
  ["Edit", "C:\work\src\app.ts", false],
] as const)("permission_command_is_a_full_width_block: %s", (tool, command, shell) => {
  const pending_permission = { request_id: "r", tool, input_summary: command, deadline: "2026-12-01T11:10:00Z", risky: false };
  const { container } = renderWithApi(<GridPane {...props} session={{ ...session, state: "needs_permission" }} peek={{ ...basePeek, pending_permission }} />);
  expect(container.querySelector(".gp-chip .gp-tool")).toHaveTextContent(tool);
  expect(container.querySelector(".gp-need .gp-tool")).toBeNull();
  const cmd = container.querySelector(".gp-need.perm .gp-cmd");
  expect(cmd).toHaveTextContent(command);
  if (shell) expect(cmd).toHaveClass("shell");
  else expect(cmd).not.toHaveClass("shell");
  expect(gridCss).toMatch(/\.gp-need\.perm\s*\{[^}]*align-items:\s*stretch/);
  expect(gridCss).toMatch(/\.gp-cmd > span\s*\{[^}]*white-space:\s*pre-wrap;[^}]*-webkit-line-clamp:\s*2;/);
  expect(gridCss).toMatch(/\.gp-cmd\.shell > span::before\s*\{[^}]*content:\s*"\$ "/);
});

// S-SV-3: the title takes the free width of its line; the agent, project and host take what they need, up to a cap
test("pane_title_takes_the_free_width", () => {
  expect(gridCss).toMatch(/\.gp-head\s*\{[^}]*grid-template-columns:\s*minmax\(0, 1fr\) auto;/);
  expect(gridCss).toMatch(/\.gp-meta\s*\{[^}]*max-width:\s*11rem;/);
});
