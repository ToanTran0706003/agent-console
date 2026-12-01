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
  expect(other).toHaveAttribute("placeholder", "› Trả lời…");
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
