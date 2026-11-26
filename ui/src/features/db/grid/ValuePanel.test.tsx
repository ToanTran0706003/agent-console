import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { ResultsGrid } from "./ResultsGrid";

const clipboard = vi.fn<(value: string) => Promise<void>>();
beforeEach(() => {
  clipboard.mockReset().mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: clipboard } });
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(280);
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(480);
});
afterEach(() => { vi.restoreAllMocks(); Reflect.deleteProperty(navigator, "clipboard"); });
function preview(value: string | null, type = "text") {
  render(<ResultsGrid columns={[{ name: "value", type_name: type }]} rows={[[value]]} hasMore={false} label="Kết quả" />);
  fireEvent.doubleClick(screen.getByRole("gridcell"));
  return screen.getByRole("region", { name: "Giá trị ô" });
}

// S-DB-16
test("value_panel_copies_the_original_value", () => {
  const value = '  {"n":9007199254740993}  ';
  const panel = preview(value, "jsonb");
  const copy = within(panel).queryByRole("button", { name: "Sao chép" });
  expect(copy).not.toBeNull(); fireEvent.click(copy!);
  expect(clipboard).toHaveBeenCalledWith(value);
});

// S-DB-16: text JSON is inspectable and the tree supports keyboard collapse/expand.
test("value_panel_json_tree_keys_keyboard_and_raw_toggle", () => {
  const raw = '{"items":[{"name":"one"}],"n":9007199254740993,"n":1e10000}';
  const panel = preview(raw);
  expect(within(panel).queryByRole("tree", { name: "Cây JSON" })).not.toBeNull();
  const root = within(panel).getAllByRole("treeitem")[0]!;
  root.focus(); fireEvent.keyDown(root, { key: "ArrowRight" });
  const items = within(panel).getAllByRole("treeitem");
  expect(items.some(item => item.textContent?.includes("items"))).toBe(true);
  expect(items.some(item => item.textContent?.includes("9007199254740993"))).toBe(true);
  expect(items.some(item => item.textContent?.includes("1e10000"))).toBe(true);
  fireEvent.keyDown(root, { key: "Enter" });
  expect(root).toHaveAttribute("aria-expanded", "false");
  fireEvent.keyDown(root, { key: "ArrowRight" });
  expect(root).toHaveAttribute("aria-expanded", "true");
  fireEvent.click(within(panel).getByRole("button", { name: "Văn bản gốc" }));
  expect(panel.querySelector("pre")?.textContent).toBe(raw);
  expect(within(panel).queryByRole("tree")).toBeNull();
  fireEvent.click(within(panel).getByRole("button", { name: "Văn bản gốc" }));
  expect(within(panel).getByRole("tree")).toBeInTheDocument();
});

// S-DB-16
test("value_panel_caps_utf8_preview_without_changing_copy", () => {
  const value = "界".repeat(400_000);
  const panel = preview(value);
  expect(within(panel).queryByText("Chỉ hiển thị 1 MiB đầu tiên. Sao chép vẫn lấy toàn bộ giá trị.")).not.toBeNull();
  const text = panel.querySelector("pre")!.textContent!;
  expect(new TextEncoder().encode(text).length).toBeLessThanOrEqual(1_048_576);
  expect(text.endsWith("�")).toBe(false);
  fireEvent.click(within(panel).getByRole("button", { name: "Sao chép" }));
  expect(clipboard).toHaveBeenCalledWith(value);
});

// S-DB-16
test("value_panel_null_has_safe_readonly_copy", () => {
  const panel = preview(null, "jsonb");
  const copy = within(panel).queryByRole("button", { name: "Sao chép" });
  expect(copy).not.toBeNull(); fireEvent.click(copy!);
  expect(clipboard).toHaveBeenCalledWith("NULL");
  expect(panel.querySelector("pre")).toHaveTextContent("NULL");
});

// S-DB-16
test("value_panel_invalid_json_stays_plain_text", () => {
  const panel = preview('{"broken":', "jsonb");
  expect(panel.querySelector("pre")).toHaveTextContent('{"broken":');
  expect(within(panel).queryByRole("tree")).toBeNull();
  fireEvent.click(within(panel).getByRole("button", { name: "Sao chép" }));
  expect(clipboard).toHaveBeenCalledWith('{"broken":');
});

// S-DB-16: wide JSON must retain keyboard navigation and ordinal ARIA positions without a huge DOM.
test("json_tree_windows_wide_objects_and_end_reveals_the_last_key", () => {
  const panel = preview(JSON.stringify(Object.fromEntries(Array.from({ length: 300 }, (_, i) => [`k${i}`, i]))));
  const items = within(panel).getAllByRole("treeitem");
  expect(items.length).toBeLessThan(30);
  const root = items[0]!;
  root.focus(); fireEvent.keyDown(root, { key: "End" });
  const last = within(panel).getAllByRole("treeitem").find(item => item.textContent?.includes('"k299"'))!;
  expect(last).toHaveFocus();
  expect(last).toHaveAttribute("aria-posinset", "300");
  expect(last).toHaveAttribute("aria-setsize", "300");
  fireEvent.keyDown(last, { key: "ArrowLeft" });
  expect(within(panel).getAllByRole("treeitem")[0]).toHaveFocus();
});

// S-DB-16: a pressed toggle keeps the same accessible name in either mode.
test("raw_toggle_keeps_its_accessible_name", () => {
  const panel = preview('{"n":1}');
  const toggle = within(panel).getByRole("button", { name: "Văn bản gốc" });
  expect(toggle).toHaveAttribute("aria-pressed", "false");
  fireEvent.click(toggle);
  expect(toggle).toHaveAccessibleName("Văn bản gốc");
  expect(toggle).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(toggle);
  expect(toggle).toHaveAccessibleName("Văn bản gốc");
  expect(toggle).toHaveAttribute("aria-pressed", "false");
});
