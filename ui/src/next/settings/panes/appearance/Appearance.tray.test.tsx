import { screen, waitFor } from "@testing-library/react";
import { expect, it } from "vitest";
import { setLanguage, t } from "../../../../i18n";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../../Settings";
import { buildSettingsIndex, searchSettings } from "../../../../features/settings/filter";
import { pane } from "../general";

// S-SE-8 (the reference app's appearance.12)
it("offers 'minimize to tray on close', off by default, in its own Window group, and saves it alone", async () => {
  setLanguage("vi");
  const { api, user, container } = renderWithApi(<SettingsPage initialSection="general" />);
  const toggle = await screen.findByRole("switch", { name: "Thu nhỏ xuống khay khi đóng" });
  expect(toggle).toHaveAttribute("aria-checked", "false");
  expect(screen.getByText("Khi bật, đóng cửa sổ chỉ ẩn Termplex xuống khay hệ thống; các phiên vẫn chạy. Mở lại hoặc thoát từ biểu tượng ở khay.")).toBeInTheDocument();
  expect(screen.getByRole("heading", { name: "Cửa sổ" })).toBeInTheDocument();
  expect([...container.querySelectorAll("[data-settings-row]")].at(-1)?.getAttribute("data-row")).toBe("appearance.tray");
  await user.click(toggle);
  await waitFor(() => expect(api.seed.settings.appearance.minimize_to_tray_on_close).toBe(true));
  expect(api.seed.settings.appearance.show_git_ignored).toBe(true);
});

// S-SE-8
it("finds the tray switch from the settings search in both languages", () => {
  for (const [language, query] of [["en", "tray"], ["vi", "khay"], ["en", "close"]] as const) {
    setLanguage(language);
    const index = buildSettingsIndex([pane], { panes: [pane], contributions: [] }, t);
    expect(searchSettings(query, index).some(hit => hit.sectionId === "appearance.tray" && hit.pane === "general"), `${language} ${query}`).toBe(true);
  }
});
