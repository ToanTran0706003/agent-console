import { expect, it } from "vitest";
import { filterSettings } from "./filter";
import type { SettingRow } from "./rows";

// S-SE-1
it("filter_matches_without_diacritics", () => {
  const rows: SettingRow[] = [
    { id: "notify.permission", section: "notifications", labelKey: "settings.notify.permission" },
    { id: "git.prefix", section: "git", labelKey: "settings.git.prefix", keywords: ["branch"] },
  ];
  const tr = (k: string) => k === "settings.notify.permission" ? "Thông báo khi cần quyền" : "Tiền tố nhánh";
  expect(filterSettings("thong bao", rows, tr).map(r => r.id)).toEqual(["notify.permission"]);
  expect(filterSettings("TIEN TO", rows, tr).map(r => r.id)).toEqual(["git.prefix"]);
  expect(filterSettings("branch", rows, tr).map(r => r.id)).toEqual(["git.prefix"]);
  expect(filterSettings("", rows, tr)).toHaveLength(2);
  expect(filterSettings("missing", rows, tr)).toEqual([]);
});
