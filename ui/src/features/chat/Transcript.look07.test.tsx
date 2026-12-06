import { act, fireEvent, screen } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { AgentEvent } from "../../bindings/AgentEvent";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { renderWithApi } from "../../test/render";
import { colour, luminance, over, themeTokens } from "../../test/colour";
import chatCss from "./chat.css?raw";
import { groupTranscript, type ReceiptBlock, type ToolsBlock } from "./group";
import { MessageBubble } from "./MessageBubble";
import { Diff, ToolRunGroup } from "./ToolRunGroup";
import { TurnReceipt } from "./TurnReceipt";

beforeEach(() => setLanguage("en"));
const rows = (...events: AgentEvent[]): TranscriptItem[] => events.map((event, i) => ({ seq: i + 1, at: "2026-11-30T01:00:00Z", event }));
const done: AgentEvent = { type: "turn_completed", duration_ms: null, input_tokens: null, output_tokens: null, cost_usd: null };
const change: AgentEvent = { type: "file_changed", id: "edit:0", path: "src/order.ts", kind: "add", diff: "@@ -0,0 +1,2 @@\n+first\n+second" };
const tool = (id: string, name: string, input: unknown): AgentEvent => ({ type: "tool_started", id, name, input });
const receipt = (event: AgentEvent = done): ReceiptBlock => ({ kind: "receipt", item: rows(event)[0]!, commands: 2, files: 1, added: 2, removed: 0 });
const tools = (...events: AgentEvent[]) => groupTranscript(rows(...events)).find(b => b.kind === "tools") as ToolsBlock;

// S-VI-3, S-CH-2
test("collapsed_group_names_the_first_command", () => {
  renderWithApi(<ToolRunGroup block={tools(change, tool("a", "Bash", { command: "psql -c 'select 1'" }), tool("b", "PowerShell", { command: "Get-Date" }))} />);
  const header = screen.getByRole("button", { expanded: false });
  expect(header).toHaveTextContent("$ psql -c 'select 1'");
  expect(header.querySelector(".tg-command")).not.toHaveClass("tg-path");
  expect(header).toHaveTextContent("+1 command");
  fireEvent.click(header);
  expect(screen.getByText("Get-Date")).toBeInTheDocument();
});

// S-VI-3, S-CH-2
test("collapsed_group_names_the_first_file", () => {
  renderWithApi(<ToolRunGroup block={tools(tool("edit", "Edit", { file_path: "src/order.ts" }), change,
    { ...change, id: "edit2", path: "src/other.ts" })} />);
  const header = screen.getByRole("button", { expanded: false });
  expect(header).toHaveTextContent("src/order.ts");
  expect(header).toHaveTextContent("+1 file");
  expect(header.querySelector(".tg-command")).toHaveClass("tg-path");
  fireEvent.click(header);
  expect(screen.getByText("src/order.ts", { selector: ".tooltip-trigger > .tg-in" })).toHaveClass("tg-path");
  expect(chatCss).toMatch(/\.tg-path\s*\{[^}]*font-family:\s*var\(--font-data\)/);
  expect(chatCss).toMatch(/\.tg-path\s*\{[^}]*font-variant-numeric:\s*tabular-nums/);
});

// S-VI-3, S-CH-2, S-VI-5
test("receipt_after_every_turn", () => {
  const blocks = groupTranscript(rows(tool("a", "Bash", { command: "echo ok" }), change, done, done), true);
  expect(blocks.map(b => b.kind)).toEqual(["tools", "turn-diff", "receipt", "receipt"]);
  expect(blocks[2]).toMatchObject({ commands: 1, files: 1, added: 2, removed: 0 });
  expect(blocks[3]).toMatchObject({ commands: 0, files: 0, added: 0, removed: 0 });
  expect(groupTranscript(rows(change, done), false).at(-1)).toMatchObject({ kind: "receipt", files: 1, added: 2 });
});

// S-VI-3
test("receipt_drops_missing_parts", () => {
  const { container } = renderWithApi(<TurnReceipt block={receipt()} />);
  expect(container).toHaveTextContent("Turn complete · 2 commands · 1 file +2 −0");
  expect(container.textContent).not.toMatch(/token|US\$|USD|second|null|undefined/);
});

// S-VI-3: exact minutes do not add an empty seconds part; sub-minute zero remains meaningful.
test.each([[60000, "1 minute"], [120000, "2 minutes"], [0, "0 seconds"]])("receipt_duration_%i", (duration_ms, duration) => {
  const { container } = renderWithApi(<TurnReceipt block={receipt({ ...done, duration_ms })} />);
  expect(container).toHaveTextContent(`Turn complete · ${duration} · 2 commands`);
});

// S-VI-3
test("receipt_formats_vi_numbers", () => {
  setLanguage("vi");
  const { container } = renderWithApi(<TurnReceipt block={receipt({ ...done, duration_ms: 112000, input_tokens: 18000, output_tokens: 412, cost_usd: 0.09 })} />);
  expect(container).toHaveTextContent("Xong lượt · 1 phút 52 giây · 2 lệnh · 1 tệp +2 −0 · 18.412 token · ≈0,09 US$");
  act(() => setLanguage("en"));
  expect(container).toHaveTextContent("18,412 tokens");
});

// S-VI-4, S-CH-2
test("user_message_is_a_right_bubble_without_mark", () => {
  const { container } = renderWithApi(<MessageBubble side="mine" text="Ẫ Ỡ Ặ long prompt" first last />);
  expect(container.querySelector(".prompt-mark")).toBeNull();
  expect(chatCss).toMatch(/\.tr-row\.mine\s*\{[^}]*justify-content:\s*flex-end/);
  const bubble = /\.tr-row\.mine \.bub\s*\{([^}]*)\}/.exec(chatCss)?.[1] ?? "";
  expect(bubble).toMatch(/width:\s*fit-content/);
  expect(bubble).toMatch(/max-width:\s*78%/);
  expect(bubble).toMatch(/border-radius:\s*var\(--radius-bubble\)/);
  expect(bubble).toMatch(/padding:\s*10px 16px/);
  expect(bubble).toMatch(/background:\s*var\(--chat-user-bg\)/);
  expect(bubble).toMatch(/border:\s*(?:0|none)/);
  expect(screen.getByText("Ẫ Ỡ Ặ long prompt")).toBeInTheDocument();
});

// S-CH-2
test("collapsed_failure_keeps_its_error_visible", () => {
  renderWithApi(<ToolRunGroup block={tools(tool("a", "Bash", { command: "psql" }), { type: "tool_finished", id: "a", ok: false, output_preview: "syntax error near Order" })} />);
  expect(screen.getByText("syntax error near Order")).toBeVisible();
});

// S-VI-3: a hunk's +++text is added content, not a file header.
test("file_diff_colours_hunk_content_only", () => {
  const { container } = renderWithApi(<Diff text={'--- a/file\n+++ b/file\n@@ -1 +1 @@\n-old\n+++content\ndiff --git a/next b/next\n+++ b/next'} />);
  expect(screen.getByText("+++content")).toHaveClass("add");
  expect(container.querySelectorAll(".add")).toHaveLength(1);
  expect(screen.getByText("+++ b/file")).not.toHaveClass("add");
});

// S-GL-6: dim pending text without losing normal-text AA contrast.
test.each(["light", "dark"] as const)("pending_prompt_stays_readable_%s", theme => {
  const vars = themeTokens(theme);
  const opacity = Number(/\.pending-send \.bub\s*\{[^}]*opacity:\s*([\d.]+)/.exec(chatCss)?.[1] ?? 1);
  const canvas = colour("var(--background)", vars);
  const fade = (token: string) => {
    const rgba = colour(`var(--${token})`, vars);
    rgba[3] *= opacity;
    return luminance(over(rgba, canvas));
  };
  const [hi, lo] = [fade("muted-foreground"), fade("card")].sort((a, b) => b - a);
  expect((hi! + 0.05) / (lo! + 0.05)).toBeGreaterThanOrEqual(4.5);
});

// S-GL-9 (M20-T20): the dot between the parts of a receipt is text, so it is drawn in the receipt's own ink, as demo 3 does. --separator is the ink
// of hairlines: the light/dark pass measured the dot at 1.57:1 / 1.45:1 on the card.
test.each(["light", "dark"] as const)("receipt_separator_dot_holds_text_contrast_%s", theme => {
  const vars = themeTokens(theme);
  const inkOf = (selector: string) => /(?:^|[;\s])color:\s*var\(--([\w-]+)\)/.exec(new RegExp(`${selector}\\s*\\{([^}]*)\\}`).exec(chatCss)?.[1] ?? "")?.[1];
  // a dot with no colour of its own inherits the receipt's
  const token = inkOf("\\.receipt-separator") ?? inkOf("\\.turn-receipt")!;
  for (const surface of ["background", "card"]) {
    const under = colour(`var(--${surface})`, vars);
    const [hi, lo] = [luminance(over(colour(`var(--${token})`, vars), under)), luminance(under)].sort((a, b) => b - a);
    expect((hi! + 0.05) / (lo! + 0.05), `--${token} on --${surface}`).toBeGreaterThanOrEqual(4.5);
  }
});

// S-VI-3
test("receipt_uses_tabular_data_font", () => {
  const { container } = renderWithApi(<TurnReceipt block={receipt()} />);
  expect(container.querySelector(".turn-receipt")).toHaveTextContent("Turn complete");
  const receiptStyle = /\.turn-receipt\s*\{([^}]*)\}/.exec(chatCss)?.[1] ?? "";
  expect(receiptStyle).toMatch(/font:\s*400 11px\/20px var\(--font-data\)/);
  expect(receiptStyle).toMatch(/font-variant-numeric:\s*tabular-nums/);
});
