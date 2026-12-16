// S-VI-10, S-DT-2
import { act, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { DetailsPane } from "./DetailsPane";
import css from "./details.css?raw";
import layout from "../../app/layout.css?raw";
import changes from "../changes/changes.css?raw";
import files from "../files/files.css?raw";
import hosts from "../hosts/host-panel.css?raw";
import shortcuts from "../../next/settings/panes/shortcuts/shortcuts.css?raw";
import projects from "../../next/Projects.css?raw";

// S-VI-10, S-DT-2: Details opens on Changes.
test("details_opens_on_changes", async () => {
  const { api } = renderWithApi(<DetailsPane sessionId="s-run" />);
  await act(async () => useSessions.getState().load(api));
  expect(screen.getByRole("tab", { name: /^Thay đổi/ })).toHaveAttribute("aria-selected", "true");
  expect(screen.getByRole("tabpanel", { name: /^Thay đổi/ })).toBeVisible();
});

test("details_sections_have_labels_rules_and_compact_fields", async () => {
  const { api, container } = renderWithApi(<DetailsPane sessionId="s-run" />);
  await act(async () => useSessions.getState().load(api));
  act(() => useUi.getState().setDetailsTab("details"));
  expect(container.querySelectorAll(".dt-info .section-label").length).toBeGreaterThanOrEqual(2);
  expect(css).toMatch(/\.dt-tabs\s*\{[^}]*height:\s*48px/);
  expect(css).toMatch(/\.dt-tabs \[role="tab"\]\s*\{[^}]*height:\s*28px/);
  expect(css).toMatch(/grid-template-columns:\s*88px minmax\(0, 1fr\)/);
});

// S-VI-19
test("details_tabs_are_a_centred_segmented_control", () => {
  expect(css).toMatch(/\.dt-tabs\s*\{[^}]*justify-content:\s*center/);
  expect(css).toMatch(/\.dt-tabs\s*\{[^}]*height:\s*48px/);
  expect(css).toMatch(/\.dt-tabs[^{}]*aria-selected="true"[^{}]*\{[^}]*background:\s*var\(--segment-on\)/);
  expect(css).toContain("var(--tab-shadow)");
  expect(css).toMatch(/@media \(forced-colors: active\)[\s\S]*aria-selected="true"[^{}]*\{[^}]*outline:\s*1px solid Highlight/);
});

// The declaration block of the rule whose whole selector is `selector` (comments dropped); not `.a .selector` or `.a.selector`.
const ruleOf = (sheet: string, selector: string) => {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return sheet.replace(/\/\*[\s\S]*?\*\//g, "").match(new RegExp(`(?:^|\\})\\s*${escaped}\\s*\\{([^}]*)\\}`))?.[1];
};

// S-VI-19: details.css owns the pane's fill and its left line; app/layout.css only places the pane in the grid.
test("details_look_has_one_owner", () => {
  const owner = ruleOf(css, ".details");
  expect(owner, "details.css .details").toMatch(/background:\s*var\(--background\)/);
  expect(owner, "details.css .details").toMatch(/border-left:\s*1px solid var\(--border\)/);
  const placement = ruleOf(layout, ".details");
  expect(placement, "layout.css .details").toMatch(/grid-column:\s*3/);
  expect(placement, "layout.css .details").toMatch(/grid-row:\s*2/);
  expect(placement, "layout.css .details").toMatch(/overflow:\s*hidden/);
  expect(placement, "layout.css .details").not.toMatch(/background/);
  expect(placement, "layout.css .details").not.toMatch(/border-left/);
});

// S-VI-3
test("data_paths_and_branches_use_the_data_font", () => {
  for (const [sheet, selector] of [[css, ".dt-value.dt-mono, .dt-path code"], [changes, ".chg-branch"], [changes, ".chg-ab"], [files, ".fv-path"], [files, ".iv-level"], [hosts, ".disk-path"], [shortcuts, ".shortcuts-file-path"], [projects, ".ap-repos li"]]) {
    const rule = sheet!.slice(sheet!.indexOf(selector!) + selector!.length).match(/^\s*\{([^}]*)\}/)?.[1];
    expect(rule, selector).toContain(sheet === projects ? "var(--code-family)" : "var(--font-data)");
    expect(rule, selector).toContain("tabular-nums");
  }
  expect(files).toMatch(/\.fv-code\s*\{[^}]*var\(--font-mono\)/);
  expect(changes).toMatch(/\.dlines\s*\{[^}]*var\(--font-mono\)/);
});

// S-VI-19: selection changes the surface; filenames remain regular data text.
test("selected_data_rows_keep_regular_weight", () => {
  expect(files).toMatch(/\.fl-row\.on\s*\{[^}]*font-weight:\s*400/);
  expect(changes).toMatch(/\.chg-row\.on\s*\{[^}]*font-weight:\s*400/);
  expect(files).toMatch(/\.fv-path \.name\s*\{[^}]*font-weight:\s*400/);
});
