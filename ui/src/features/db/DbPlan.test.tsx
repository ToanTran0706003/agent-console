import { fireEvent, render, screen, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { DbPlan } from "./DbPlan";

const document = [{ Plan: { "Node Type": "Sort", "Total Cost": 100, "Actual Total Time": 100, "Actual Loops": 1, "Plan Rows": 10, "Actual Rows": 10,
  Filter: "status = 'paid'",
  Plans: [{ "Node Type": "Seq Scan", "Relation Name": "orders", "Total Cost": 80, "Actual Total Time": 80, "Actual Loops": 1,
    "Plan Rows": 10, "Actual Rows": 12400, Filter: "total > 100", "Shared Hit Blocks": 42 }] }, "Execution Time": 100, "Planning Time": 2 }];

// S-DB-11
test("hottest_row_is_marked_focused_and_scrolled", () => {
  const scroll = vi.fn();
  Object.defineProperty(HTMLElement.prototype, "scrollIntoView", { configurable: true, value: scroll });
  try {
    render(<DbPlan plan={JSON.stringify(document)} />);
    const hottest = screen.getByText("Tốn nhất (thời gian riêng)").closest('[role="treeitem"]');
    expect(hottest).toHaveTextContent("Seq Scan");
    expect(hottest).toHaveTextContent("80 ms");
    expect(hottest).toHaveTextContent("1.240");
    expect(hottest).toHaveFocus();
    expect(scroll).toHaveBeenCalledWith({ block: "nearest" });
    expect(screen.getByText("total > 100")).toBeVisible();
  } finally { Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView"); }
});
// S-DB-11
test("keyboard_tree_moves_and_collapses_without_running_sql", () => {
  render(<DbPlan plan={JSON.stringify(document)} />);
  const tree = screen.getByRole("tree", { name: "Kế hoạch truy vấn" });
  const items = within(tree).getAllByRole("treeitem");
  expect(items[1]).toHaveFocus();
  fireEvent.keyDown(items[1]!, { key: "ArrowLeft" });
  expect(items[0]).toHaveFocus();
  fireEvent.keyDown(items[0]!, { key: "ArrowLeft" });
  expect(items[0]).toHaveAttribute("aria-expanded", "false");
  expect(within(tree).getAllByRole("treeitem")).toHaveLength(1);
  fireEvent.keyDown(items[0]!, { key: "ArrowRight" });
  fireEvent.keyDown(items[0]!, { key: "ArrowRight" });
  expect(within(tree).getAllByRole("treeitem")[1]).toHaveFocus();
  fireEvent.keyDown(within(tree).getAllByRole("treeitem")[1]!, { key: "Home" });
  expect(items[0]).toHaveFocus();
  fireEvent.keyDown(items[0]!, { key: "End" });
  expect(within(tree).getAllByRole("treeitem")[1]).toHaveFocus();
});
// S-DB-11
test("raw_json_toggle_preserves_original_plan", () => {
  const raw = JSON.stringify(document, null, 2);
  render(<DbPlan plan={raw} />);
  fireEvent.click(screen.getByRole("button", { name: "Xem JSON gốc" }));
  expect(screen.getByRole("region", { name: "JSON gốc" }).textContent).toBe(raw);
  expect(screen.queryByRole("tree")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Xem cây" }));
  expect(screen.getByRole("tree")).toBeVisible();
});
// S-DB-11
test("returning_from_raw_restores_visible_tree_focus_when_hottest_is_collapsed", () => {
  render(<DbPlan plan={JSON.stringify(document)} />);
  const items = screen.getAllByRole("treeitem");
  fireEvent.keyDown(items[1]!, { key: "ArrowLeft" });
  fireEvent.keyDown(items[0]!, { key: "ArrowLeft" });
  fireEvent.click(screen.getByRole("button", { name: "Xem JSON gốc" }));
  fireEvent.click(screen.getByRole("button", { name: "Xem cây" }));
  expect(screen.getByRole("treeitem")).toHaveFocus();
});
// S-DB-11
test("without_analyze_explains_missing_timings", () => {
  render(<DbPlan plan={JSON.stringify([{ Plan: { "Node Type": "Seq Scan", "Total Cost": 10, "Plan Rows": 12 } }])} />);
  expect(screen.getByText("Chạy EXPLAIN ANALYZE để xem thời gian thực tế.")).toBeVisible();
  expect(screen.getByText("Chi phí riêng: 10")).toBeVisible();
  expect(screen.queryByText(/\d+ ms/)).toBeNull();
});

// S-DB-11
test("never_executed_node_is_labeled_without_an_estimate_warning", () => {
  render(<DbPlan plan={JSON.stringify([{ Plan: { "Node Type": "Seq Scan", "Plan Rows": 1000, "Actual Rows": 0, "Actual Loops": 0, "Actual Total Time": 0 } }])} />);
  expect(screen.getByText("Không chạy")).toBeVisible();
  expect(screen.queryByText(/thừa|cao hơn/)).toBeNull();
  expect(screen.queryByText(/Tốn nhất/)).toBeNull();
  expect(screen.getByRole("treeitem")).toHaveFocus();
});
// S-DB-11
test("selecting_a_condition_does_not_collapse_its_node", () => {
  render(<DbPlan plan={JSON.stringify(document)} />);
  const condition = screen.getByText("status = 'paid'");
  const range = window.document.createRange(); range.selectNodeContents(condition);
  const selection = window.getSelection(); selection?.removeAllRanges(); selection?.addRange(range);
  try {
    fireEvent.click(condition);
    expect(screen.getAllByRole("treeitem")).toHaveLength(2);
  } finally { selection?.removeAllRanges(); }
});
// S-DB-11
test("shows_clear_estimate_direction_and_one_decimal_percent", () => {
  render(<DbPlan plan={JSON.stringify(document)} />);
  expect(screen.getByText("Ước tính thấp hơn ×1.240")).toBeVisible();
  expect(screen.getByText("80,0% tổng")).toBeVisible();
});
// S-DB-11
test("labels_per_loop_rows_and_only_nonzero_buffers_including_local", () => {
  render(<DbPlan plan={JSON.stringify([{ Plan: { "Node Type": "Index Scan", "Actual Loops": 10, "Actual Rows": 1, "Rows Removed by Filter": 2,
    "Shared Hit Blocks": 420, "Shared Read Blocks": 12, "Temp Read Blocks": 0, "Temp Written Blocks": 3, "Local Hit Blocks": 7, "Local Read Blocks": 2 } }])} />);
  expect(screen.getByText("thực tế 1/vòng")).toBeVisible();
  expect(screen.getByText("Lọc bỏ 2 dòng/vòng")).toBeVisible();
  const buffers = screen.getByText(/Buffer:/);
  expect(buffers).toHaveTextContent("shared hit 420 · shared read 12");
  expect(buffers).toHaveTextContent("temp ghi 3");
  expect(buffers).toHaveTextContent("local hit 7 · local read 2");
  expect(buffers).not.toHaveTextContent("temp đọc 0");
});
// S-DB-11
test("parallel_timing_disclosure_stays_when_its_branch_is_collapsed", () => {
  render(<DbPlan plan={JSON.stringify([{ Plan: { "Node Type": "Sort", "Actual Total Time": 100, Plans: [
    { "Node Type": "Gather", "Actual Total Time": 80, Plans: [{ "Node Type": "Parallel Seq Scan", "Actual Total Time": 60, "Actual Loops": 3 }] },
  ] }, "Execution Time": 100 }])} />);
  const items = screen.getAllByRole("treeitem");
  fireEvent.keyDown(items[2]!, { key: "Home" });
  fireEvent.keyDown(items[0]!, { key: "ArrowLeft" });
  expect(screen.getByText(/Thời gian song song/)).toBeVisible();
});
