import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { setLanguage, t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { shareWorkspace } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { Palette } from "./Palette";
import { age } from "./search";

const tick = () => new Promise(resolve => setTimeout(resolve, 0));
const README = { kind: "file", sessionId: "s-run", path: "README.md" } as const;

/**
 * Three workspaces: "UAT-95" alone; "Tối ưu truy vấn" with its README; "Sửa lỗi đơn hàng" and "Báo cáo doanh thu" sharing a
 * worktree, opened last, so that one is the open workspace.
 */
async function setup() {
  const api = new FakeApi();
  shareWorkspace(api, ["s-a1", "s-a2"]);
  const result = renderWithApi(<Palette />, api);
  await act(async () => {
    setLanguage("vi");
    useSettings.getState().set(api.seed.settings);
    await Promise.all([useSessions.getState().load(api), useProjects.getState().load(api)]);
    for (const open of [() => useUi.getState().openSession("s-wait"), () => useUi.getState().openSession("s-run"),
      () => useUi.getState().openViewer(README), () => useUi.getState().openSession("s-a2"), () => useUi.getState().openSession("s-a1")]) {
      open();
      await tick(); // the core's answer places the tab
    }
    useUi.getState().setPaletteOpen(true);
  });
  return result;
}
const group = () => screen.getByRole("group", { name: "Tab đang mở" });
const rows = () => within(group()).getAllByRole("option");
const input = () => screen.getByRole("combobox");

// S-PA-1, S-UX-7 (M28-T09): the palette leads with the open tabs of every workspace, the open workspace first, each row named
// "project · branch", the open workspace's rows marked "đang mở", every row with the age of its last use
test("open_tabs_group_lists_every_workspace_open_one_first", async () => {
  await setup();
  const groups = screen.getAllByRole("group");
  expect(groups[0]).toBe(group());
  expect(rows().map(row => row.querySelector("b")?.textContent)).toEqual([
    "Sửa lỗi đơn hàng", "Báo cáo doanh thu", "README.md", "Tối ưu truy vấn", "UAT-95 làm tròn tiền",
  ]);
  const [a1, a2, readme, run, wait] = rows();
  expect(a1).toHaveTextContent("Project A · demo/sua-loi-don-hang");
  expect(readme).toHaveTextContent("Project A · demo/toi-uu-truy-van");
  expect(wait).toHaveTextContent("Project B · demo/uat-95");
  for (const row of [a1!, a2!]) expect(within(row).getByText("đang mở")).toHaveClass("palette-chip");
  for (const row of [readme!, run!, wait!]) expect(within(row).queryByText("đang mở")).toBeNull();
  for (const row of rows()) expect(row.querySelector(".palette-age")).toHaveTextContent("vừa xong");
  // a session row shows its state, a file row its file glyph
  expect(a1!.querySelector(".state-glyph")).not.toBeNull();
  expect(readme!.querySelector(".state-glyph")).toBeNull();
  // the digit that picks each of the first nine rows
  expect(a1!.querySelector("kbd")).toHaveTextContent("1");
  expect(wait!.querySelector("kbd")).toHaveTextContent("5");
});

// S-PA-1, S-UX-7 (M28-T09): with no query a digit picks its row: the tab opens with its workspace; once a query is typed digits type
test("digits_pick_rows_on_an_empty_query", async () => {
  await setup();
  fireEvent.keyDown(input(), { key: "3", code: "Digit3" });
  expect(useUi.getState().paletteOpen).toBe(false);
  expect(useUi.getState().viewer).toEqual(README);
  expect(useTabs.getState().strip.map(tab => tab.kind)).toEqual(["session", "file"]);
  act(() => useUi.getState().setPaletteOpen(true));
  // the open workspace is the README's now: its rows lead
  expect(rows().slice(0, 2).map(row => row.querySelector("b")?.textContent)).toEqual(["README.md", "Tối ưu truy vấn"]);
  fireEvent.keyDown(input(), { key: "5", code: "Digit5" });
  expect(useUi.getState().currentSessionId).toBe("s-wait");
  expect(useUi.getState().viewer).toBeNull();
  // a typed query keeps its digits
  act(() => useUi.getState().setPaletteOpen(true));
  fireEvent.change(input(), { target: { value: "uat" } });
  const digit = fireEvent.keyDown(input(), { key: "9", code: "Digit9" });
  expect(digit).toBe(true);
  expect(useUi.getState().paletteOpen).toBe(true);
  expect(within(group()).getByRole("option", { name: /^UAT-95 làm tròn tiền/ })).toBeInTheDocument();
});

// S-UX-7 (M28-T09): the age of a row, short: now, minutes, hours, then days
test("open_tab_age_is_short", () => {
  setLanguage("en");
  const now = Date.UTC(2026, 11, 8, 12);
  expect(age(now - 20_000, now, t)).toBe("now");
  expect(age(now - 5 * 60_000, now, t)).toBe("5m");
  expect(age(now - 3 * 3_600_000, now, t)).toBe("3h");
  expect(age(now - 3 * 86_400_000, now, t)).toBe("3d");
  setLanguage("vi");
  expect(age(now - 5 * 60_000, now, t)).toBe("5 phút");
  expect(age(now - 3 * 3_600_000, now, t)).toBe("3 giờ");
  expect(age(now - 3 * 86_400_000, now, t)).toBe("3 ngày");
});

// S-PA-1, S-UX-7 (M28-T10): a diff tab's row carries its file's status letter after the name, and a screen reader hears which kind of
// tab each file row is
test("a_diff_tab_row_shows_its_status_letter_and_its_kind", async () => {
  await setup();
  await act(async () => {
    useUi.getState().setPaletteOpen(false);
    useUi.getState().openViewer({ kind: "diff", sessionId: "s-run", group: "staged", path: "src/queries/orders.sql" });
    await tick();
    useUi.getState().openViewer({ kind: "file", sessionId: "s-run", path: "src/queries/orders.sql" });
    await tick();
    useUi.getState().setPaletteOpen(true);
  });
  const [file, diff] = rows().filter(row => row.querySelector("b")?.textContent === "orders.sql");
  await waitFor(() => expect(diff!.querySelector(".tab-letter")).toHaveTextContent("M"));
  expect(diff!.querySelector(".tab-letter")).toHaveClass("chg-st", "mod");
  expect(diff!.querySelector(".tab-letter")?.previousElementSibling?.tagName).toBe("B");
  expect(file!.querySelector(".tab-letter")).toBeNull();
  expect(diff).toHaveAttribute("aria-label", expect.stringMatching(/^orders\.sql · .* · Thay đổi$/));
  expect(file).toHaveAttribute("aria-label", expect.stringMatching(/^orders\.sql · .* · Tệp$/));
});
