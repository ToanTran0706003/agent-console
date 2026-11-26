import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { Profiler } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { ResultsGrid } from "./ResultsGrid";
import { RowStore } from "../resultPaging";

beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(280);
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(480);
});
afterEach(() => vi.restoreAllMocks());
const columns = [{ name: "item", type_name: "text" }];

// S-DB-16 — DB_CLIENT §1b: closed Find must not commit the entire grid again after each page.
test("closed_find_does_not_add_a_grid_commit_after_appending_a_page", () => {
  let commits = 0;
  const frame = (rows: RowStore) => <Profiler id="result-grid" onRender={() => { commits++; }}>
    <ResultsGrid columns={columns} rows={rows} hasMore={true} label="Kết quả" />
  </Profiler>;
  const rows = new RowStore([["first"]]);
  const view = render(frame(rows));
  const before = commits;
  view.rerender(frame(rows.append([["next"]])));
  expect(commits - before).toBe(1);
});

function find(rows: (string | null)[][], hasMore = false) {
  const view = render(<ResultsGrid columns={columns} rows={rows} hasMore={hasMore} label="Kết quả" />);
  const cell = screen.getAllByRole("gridcell")[0]!;
  act(() => cell.focus());
  fireEvent.keyDown(cell, { key: "f", ctrlKey: true });
  const input = screen.queryByRole("searchbox", { name: "Tìm trong kết quả" });
  expect(input).not.toBeNull();
  return { ...view, input: input!, cell };
}

// S-DB-16: catches missing search, incorrect counts, wrap navigation and focus theft.
test("find_matches_count_navigation_and_focus_return", async () => {
  const { input } = find([["Alpha"], [null], ["beta"], ["alphabet"]]);
  fireEvent.change(input, { target: { value: "ALP" } });
  await screen.findByText("1/2");
  expect(document.querySelectorAll(".db-grid-match")).toHaveLength(2);
  expect(input).toHaveFocus();
  fireEvent.keyDown(input, { key: "Enter" });
  expect(screen.getByText("2/2")).toBeInTheDocument();
  fireEvent.keyDown(input, { key: "Enter", shiftKey: true });
  expect(screen.getByText("1/2")).toBeInTheDocument();
  fireEvent.keyDown(input, { key: "Enter", shiftKey: true });
  expect(screen.getByText("2/2")).toBeInTheDocument();
  fireEvent.keyDown(input, { key: "Escape" });
  expect(screen.queryByRole("searchbox")).toBeNull();
  expect(screen.getByRole("gridcell", { name: "alphabet" })).toHaveFocus();
});

// S-DB-16
test("find_reveals_an_offscreen_match_and_notes_loaded_rows", async () => {
  const { input } = find(Array.from({ length: 1000 }, (_, i) => [i === 900 ? "needle" : String(i)]), true);
  expect(screen.getByText("Chỉ tìm trong 1.000 dòng đã tải")).toBeInTheDocument();
  fireEvent.change(input, { target: { value: "needle" } });
  await screen.findByText("1/1");
  await waitFor(() => expect(screen.getByRole("gridcell", { name: "needle" })).toBeInTheDocument());
  expect(screen.getByRole("grid").scrollTop).toBeGreaterThan(0);
  expect(input).toHaveFocus();
});

// S-DB-16
test("find_no_matches_and_appended_pages_refresh_without_running_sql", async () => {
  const { input, rerender } = find([["first"]], true);
  fireEvent.change(input, { target: { value: "missing" } });
  await screen.findByText("0/0");
  fireEvent.keyDown(input, { key: "Enter" });
  rerender(<ResultsGrid columns={columns} rows={[["first"], ["missing"]]} hasMore={false} label="Kết quả" />);
  await screen.findByText("1/1");
  expect(screen.queryByText(/Chỉ tìm trong/)).toBeNull();
  expect(input).toHaveFocus();
});

// S-DB-16
test("ctrl_f_refocuses_the_existing_find_bar", () => {
  const { input, cell } = find([["first"]]);
  act(() => cell.focus());
  fireEvent.keyDown(cell, { key: "f", ctrlKey: true });
  expect(input).toHaveFocus();
});

// S-DB-16: an empty result still owns Ctrl+F and returns focus safely on Escape.
test("find_empty_result_returns_focus_to_the_grid", () => {
  render(<ResultsGrid columns={columns} rows={[]} hasMore={false} label="Kết quả" />);
  const grid = screen.getByRole("grid");
  act(() => grid.focus());
  fireEvent.keyDown(grid, { key: "f", ctrlKey: true });
  const input = screen.queryByRole("searchbox", { name: "Tìm trong kết quả" });
  expect(input).not.toBeNull();
  expect(screen.getByText("0/0")).toBeInTheDocument();
  fireEvent.keyDown(input!, { key: "Escape" });
  expect(grid).toHaveFocus();
});

// S-DB-16: keyboard users can dismiss find after focusing its navigation buttons.
test("find_escape_from_navigation_controls_returns_to_the_match", async () => {
  const { input } = find([["one"], ["one more"]]);
  fireEvent.change(input, { target: { value: "one" } });
  await screen.findByText("1/2");
  const next = screen.getByRole("button", { name: "Kết quả tiếp theo" });
  act(() => next.focus());
  fireEvent.click(next);
  fireEvent.keyDown(next, { key: "Escape" });
  expect(screen.queryByRole("searchbox")).toBeNull();
  expect(screen.getByRole("gridcell", { name: "one more" })).toHaveFocus();
});

// S-DB-16: a page append cannot reset the selected match or reveal the first one.
test("find_append_keeps_match_position_scroll_and_status", async () => {
  const rows = Array.from({ length: 30 }, (_, i) => [i === 0 || i === 15 || i === 29 ? `needle-${i}` : String(i)]);
  const { input, rerender } = find(rows, true);
  fireEvent.change(input, { target: { value: "needle" } });
  await screen.findByText("1/3");
  fireEvent.keyDown(input, { key: "Enter" });
  expect(screen.getByText("2/3")).toBeInTheDocument();
  const grid = screen.getByRole("grid"); const top = grid.scrollTop;
  expect(top).toBeGreaterThan(0);
  rerender(<ResultsGrid columns={columns} rows={[...rows, ["needle-30"], ["needle-31"]]} hasMore={false} label="Kết quả" />);
  expect(screen.getByText("2/3")).toBeInTheDocument();
  await screen.findByText("2/5");
  expect(grid.scrollTop).toBe(top);
  expect(input).toHaveFocus();
  fireEvent.keyDown(input, { key: "Escape" });
  expect(screen.getByRole("gridcell", { name: "needle-15" })).toHaveFocus();
});
