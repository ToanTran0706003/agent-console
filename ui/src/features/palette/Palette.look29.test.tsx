import { act, screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { setLanguage, t } from "../../i18n";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { Palette } from "./Palette";

// S-VI-4: the selected-row mark is allowed; settings titles are not breadcrumbs.
test.each(["vi", "en"] as const)("settings results have plain accessible names and settings badges in %s", async language => {
  setLanguage(language);
  const { user } = renderWithApi(<Palette />);
  act(() => useUi.getState().setPaletteOpen(true));
  await user.type(screen.getByRole("combobox"), t("sidebar.settings"));
  const group = screen.getByRole("group", { name: t("sidebar.settings") });
  const rows = within(group).getAllByRole("option");
  expect(rows.length).toBeGreaterThan(0);
  for (const row of rows) {
    expect(row.getAttribute("aria-label")).not.toContain("›");
    expect(row.querySelector("b")?.textContent).not.toMatch(/^(Cài đặt|Settings) ›/);
    expect(row.querySelector(".palette-badge")).toHaveTextContent(t("sidebar.settings"));
  }
});
