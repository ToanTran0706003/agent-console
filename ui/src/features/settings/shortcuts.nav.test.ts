import { expect, test } from "vitest";
import { t } from "../../i18n";
import { shortcutActions } from "../../next/settings/panes/shortcuts/actions";

// S-GL-4, S-SH-5: shell/composer chords stay available until the user binds these two actions.
test("settings_lists_the_two_nav_rows_unbound", () => {
  const rows = shortcutActions.filter(action => ["nav-back", "nav-forward"].includes(action.id));
  expect(rows).toHaveLength(2);
  expect(rows.map(row => t(row.labelKey))).toEqual(["Quay lại tab", "Tiến tới tab"]);
  for (const row of rows) {
    expect(row.defaults).toEqual([]);
    expect(row.keywords.length).toBeGreaterThanOrEqual(3);
  }
});

// S-GL-4, S-SH-7
test("settings_lists_the_six_new_rows_unbound", () => {
  const ids = ["nav-back", "nav-forward", "pin-tab", "move-tab-left", "move-tab-right", "new-tab"];
  const rows = shortcutActions.filter(action => ids.includes(action.id));
  expect(rows.map(row => row.id)).toEqual(ids);
  expect(rows.map(row => t(row.labelKey))).toEqual(["Quay lại tab", "Tiến tới tab", "Ghim tab", "Dời tab sang trái", "Dời tab sang phải", "Tab mới"]);
  for (const row of rows) {
    expect(row.defaults).toEqual([]);
    expect(row.keywords.length).toBeGreaterThanOrEqual(3);
  }
});
