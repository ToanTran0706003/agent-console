import { screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { setLanguage } from "../../../../i18n";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../../../next/Settings";
import { pane } from "./index";

// S-SE-9
it("S-SE-9 the master switch writes the whole block and gates the per-kind toggles", async () => {
  setLanguage("en");
  const { api, user } = renderWithApi(<SettingsPage initialSection="notifications" />);
  const master = await screen.findByRole("switch", { name: "Notifications" });
  expect(screen.getByLabelText("Needs permission")).toBeEnabled();
  await user.click(master);
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ notifications: { enabled: false, suppress_when_focused: true, session_error: true, session_exited: true } }] });
  expect(await screen.findByLabelText("Needs permission")).toBeDisabled();
  expect(screen.getByLabelText("Turn finished")).toBeDisabled();
  expect(screen.getByLabelText("Quiet while you are looking at the session")).toBeDisabled();
  // the test button still reports, so the user can check Windows' own settings
  expect(screen.getByRole("button", { name: "Send test notification" })).toBeEnabled();
});

// S-SE-9
it("S-SE-9 suppress-while-focused writes the block; every row has a description", async () => {
  setLanguage("en");
  const { api, user, container } = renderWithApi(<SettingsPage initialSection="notifications" />);
  await user.click(await screen.findByRole("switch", { name: "Quiet while you are looking at the session" }));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ notifications: { enabled: true, suppress_when_focused: false, session_error: true, session_exited: true } }] });
  for (const entry of pane.entries) {
    expect(entry.descKey, entry.id).toBeTruthy();
    expect(container.querySelector(`[data-settings-section="${entry.id}"] .settings-description`), entry.id).not.toBeNull();
  }
});

// S-NT-2
it("S-NT-2 error and exit toasts have their own switches, written in the block and gated by the master switch", async () => {
  setLanguage("vi");
  const { api, user } = renderWithApi(<SettingsPage initialSection="notifications" />);
  const error = await screen.findByRole("switch", { name: "Thông báo khi phiên gặp lỗi" });
  const exited = screen.getByRole("switch", { name: "Thông báo khi phiên thoát" });
  expect(error).toBeChecked();
  expect(exited).toBeChecked();
  await user.click(error);
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ notifications: { enabled: true, suppress_when_focused: true, session_error: false, session_exited: true } }] });
  await user.click(screen.getByRole("switch", { name: "Thông báo" }));
  expect(await screen.findByRole("switch", { name: "Thông báo khi phiên thoát" })).toBeDisabled();
});
