// S-RS-2: a tool's input or a diff the core cut on its way to the window shows all of it on request.
import { screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { errorText } from "../../ipc/errorText";
import { renderWithApi } from "../../test/render";
import type { ToolsBlock } from "./group";
import { cappedBy, ToolRunGroup } from "./ToolRunGroup";

const AT = "2026-11-27T10:00:00Z";
const ID = "s-run";
// A Write's content as the window gets it: 8 192 characters, then the core's marker for the 52 000 left out.
const HEAD = "const a = 1;\n".repeat(630) + "//";
const REST = "export const b = 2;\n".repeat(2_599) + "// end of the file.\n";
const CONTENT = HEAD + REST;
const CUT = `${HEAD}… [+${[...REST].length}]`;
// A diff as the window gets it: its head, then the marker. The core counts characters, not UTF-16 units: 😀 is one.
const DIFF_HEAD = "@@ -1,400 +1,400 @@\n" + "+dòng mới 😀\n".repeat(150);
const DIFF_REST = "-dòng cũ\n".repeat(149) + "-dòng cuối";
const DIFF = DIFF_HEAD + DIFF_REST;
const DIFF_CUT = `${DIFF_HEAD}… [+${[...DIFF_REST].length}]`;

const write = (content: string): TranscriptItem => ({
  seq: 7, at: AT, event: { type: "tool_started", id: "t1", name: "Write", input: { file_path: "src/big.ts", content } },
});
const finished: TranscriptItem = { seq: 8, at: AT, event: { type: "tool_finished", id: "t1", ok: true, output_preview: "" } };
const changed = (diff: string): TranscriptItem => ({
  seq: 9, at: AT, event: { type: "file_changed", id: "t1", path: "src/big.ts", kind: "modified", diff },
});
const block = (items: TranscriptItem[]): ToolsBlock => ({ kind: "tools", items, commands: 0, edits: 1, other: 0, failed: 0 });

/** The group as the chat shows it, opened. */
async function opened(items: TranscriptItem[]) {
  setLanguage("vi");
  const view = renderWithApi(<ToolRunGroup block={block(items)} sessionId={ID} />);
  await view.user.click(screen.getByRole("button", { expanded: false }));
  return view;
}
const showAll = (n: string) => screen.queryByRole("button", { name: `Hiện đầy đủ (${n} ký tự)` });
const shownText = () => document.querySelector(".tg-rows pre")?.textContent;

test("the counts the buttons show", () => {
  expect([...HEAD].length).toBe(8_192);
  expect([...REST].length).toBe(52_000);
  expect([...DIFF_HEAD].length + [...DIFF_REST].length).toBe(3_171);
});

// S-RS-2
test("capped_input_shows_all_on_request", async () => {
  const { api, user } = await opened([write(CUT), finished]);
  const read = vi.spyOn(api, "sessionTranscriptItem").mockResolvedValue(write(CONTENT));
  const button = showAll("60.192");
  expect(button).not.toBeNull();
  // the stored row is read on a click, never to render
  expect(read).not.toHaveBeenCalled();
  expect(shownText()).toBeUndefined();
  // the text comes into a polite live region that is already there: a screen reader reads it, the focus stays put
  const region = document.querySelector('.tg-rows [aria-live="polite"]');
  expect(region).not.toBeNull();
  await user.click(button!);
  await waitFor(() => expect(button).toHaveTextContent("Thu gọn"));
  expect(read.mock.calls).toEqual([[ID, 7]]);
  expect(shownText()).toBe(CONTENT);
  expect(region!.querySelector("pre")?.textContent).toBe(CONTENT);
  expect(button).toHaveFocus();
  await user.click(button!);
  expect(shownText()).toBeUndefined();
  expect(button).toHaveTextContent("Hiện đầy đủ (60.192 ký tự)");
  expect(read).toHaveBeenCalledTimes(1);
});

// S-RS-2
test("capped_diff_shows_all_on_request", async () => {
  const { api, user } = await opened([changed(DIFF_CUT)]);
  const read = vi.spyOn(api, "sessionTranscriptItem").mockResolvedValue(changed(DIFF));
  expect(shownText()).toBe(DIFF_CUT);
  const region = document.querySelector('.tg-rows [aria-live="polite"]');
  expect(region?.querySelector("pre")?.textContent).toBe(DIFF_CUT);
  const button = showAll("3.171");
  expect(button).not.toBeNull();
  await user.click(button!);
  await waitFor(() => expect(button).toHaveTextContent("Thu gọn"));
  expect(read.mock.calls).toEqual([[ID, 9]]);
  expect(shownText()).toBe(DIFF);
  expect(region!.querySelector("pre")?.textContent).toBe(DIFF);
  await user.click(button!);
  expect(shownText()).toBe(DIFF_CUT);
  expect(button).toHaveTextContent("Hiện đầy đủ (3.171 ký tự)");
});

// S-RS-2
test("failed_load_shows_inline_retry", async () => {
  const { api, user } = await opened([write(CUT), finished]);
  const error = new Error("[not_found] not found: transcript row 7 of session s-run");
  const read = vi.spyOn(api, "sessionTranscriptItem").mockRejectedValueOnce(error).mockResolvedValueOnce(write(CONTENT));
  const button = showAll("60.192");
  expect(button).not.toBeNull();
  await user.click(button!);
  expect(await screen.findByRole("alert")).toHaveTextContent(`Không tải được: ${errorText(error)}`);
  expect(button).toHaveTextContent("Thử lại");
  expect(button).toHaveFocus();
  await user.click(button!);
  await waitFor(() => expect(button).toHaveTextContent("Thu gọn"));
  expect(screen.queryByRole("alert")).toBeNull();
  expect(read).toHaveBeenCalledTimes(2);
  expect(shownText()).toBe(CONTENT);
});

// S-RS-2
test("row_capped_at_storage_keeps_its_head", async () => {
  const { api, user } = await opened([changed(DIFF_CUT)]);
  vi.spyOn(api, "sessionTranscriptItem").mockResolvedValue(changed(DIFF_CUT));
  const button = showAll("3.171");
  expect(button).not.toBeNull();
  await user.click(button!);
  await waitFor(() => expect(screen.queryByRole("button", { name: /Hiện đầy đủ|Thu gọn|Thử lại/ })).toBeNull());
  expect(shownText()).toBe(DIFF_CUT);
  // the keyboard stays on what is shown
  expect(document.querySelector(".tg-rows pre")).toHaveFocus();
});

// S-RS-2
test("an input cut when it was stored shows the head it has", async () => {
  const { api, user } = await opened([write(CUT), finished]);
  vi.spyOn(api, "sessionTranscriptItem").mockResolvedValue(write(CUT));
  const button = showAll("60.192");
  expect(button).not.toBeNull();
  await user.click(button!);
  await waitFor(() => expect(screen.queryByRole("button", { name: /Hiện đầy đủ|Thu gọn|Thử lại/ })).toBeNull());
  expect(shownText()).toBe(CUT);
  expect(document.querySelector(".tg-rows pre")).toHaveFocus();
});

// S-RS-2
test("the button never shows for a marker in the middle of a text", async () => {
  expect(cappedBy("abc… [+3]")).toBe(3);
  expect(cappedBy("… [+12]")).toBe(12);
  expect(cappedBy("a… [+5] và còn nữa")).toBeNull();
  expect(cappedBy("abc… [+x]")).toBeNull();
  expect(cappedBy("abc")).toBeNull();
  await opened([write("Ghi chú… [+3] vẫn tiếp tục"), finished]);
  expect(screen.queryByRole("button", { name: /Hiện đầy đủ/ })).toBeNull();
});
