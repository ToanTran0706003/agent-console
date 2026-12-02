import { expect, test } from "vitest";
import { t } from "../../i18n";
import { shortcutActions } from "./panes/shortcuts/actions";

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
