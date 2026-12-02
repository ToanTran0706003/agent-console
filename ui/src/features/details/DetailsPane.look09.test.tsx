// S-VI-10, S-DT-2
import { act, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { DetailsPane } from "./DetailsPane";
import css from "./details.css?raw";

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
  expect(css).toContain("var(--shadow-segment)");
});
