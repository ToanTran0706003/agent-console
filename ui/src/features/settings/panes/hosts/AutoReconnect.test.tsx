import { screen, waitFor } from "@testing-library/react";
import { expect, it } from "vitest";
import { setLanguage } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { useSettings } from "../../../../state/settings";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../../../next/Settings";

// S-UB-13
it.each([
  ["vi", "Tự kết nối lại"],
  ["en", "Auto-reconnect"],
] as const)("auto_reconnect_is_on_by_default_in_%s", async (language, name) => {
  setLanguage(language);
  renderWithApi(<SettingsPage initialSection="hosts" />);
  expect(await screen.findByRole("switch", { name })).toHaveAttribute("aria-checked", "true");
});

// S-UB-13
it("auto_reconnect_save_preserves_watchdog", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.settings.hosts_ops.watchdog = {
    rules: [{ RamMb: 4096 }, { CpuPctFor: { pct: 200, secs: 90 } }],
    off_hosts: ["local"],
  };
  const watchdog = structuredClone(api.seed.settings.hosts_ops.watchdog);
  const { user } = renderWithApi(<SettingsPage initialSection="hosts" />, api);
  await user.click(await screen.findByRole("switch", { name: "Auto-reconnect" }));
  const saved = { auto_reconnect: false, watchdog };
  await waitFor(() => expect(api.seed.settings.hosts_ops).toEqual(saved));
  expect(api.calls.filter(call => call.name === "settingsSet")).toEqual([
    { name: "settingsSet", args: [{ hosts_ops: saved }] },
  ]);
  expect(useSettings.getState().settings?.hosts_ops).toEqual(saved);
  expect(screen.getByRole("switch", { name: "Auto-reconnect" })).toHaveAttribute("aria-checked", "false");
});

// S-UB-13
it.each([true, false])("refused_auto_reconnect_save_keeps_saved_value_%s", async saved => {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.settings.hosts_ops.auto_reconnect = saved;
  const { user } = renderWithApi(<SettingsPage initialSection="hosts" />, api);
  const toggle = await screen.findByRole("switch", { name: "Auto-reconnect" });
  expect(toggle).toHaveAttribute("aria-checked", String(saved));
  api.failNext("settingsSet", "Save failed");
  await user.click(toggle);
  expect(await screen.findByRole("alert")).toHaveTextContent("Save failed");
  expect(toggle).toHaveAttribute("aria-checked", String(saved));
  expect(api.seed.settings.hosts_ops.auto_reconnect).toBe(saved);
  expect(useSettings.getState().settings?.hosts_ops.auto_reconnect).toBe(saved);
  await user.click(toggle);
  await waitFor(() => expect(toggle).toHaveAttribute("aria-checked", String(!saved)));
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
});
