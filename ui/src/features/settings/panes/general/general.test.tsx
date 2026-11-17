import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../SettingsPage";
import { pane } from "./index";

beforeEach(() => setLanguage("en"));
const lastGeneral = (api: FakeApi) => api.calls.filter(c => c.name === "settingsSet" && "general" in (c.args[0] as object)).at(-1)?.args[0] as { general: { open_in: { id: string; label: string; program: string; args: string[] }[]; confirm_delete_worktree: boolean } };

// S-SE-10
it("S-SE-10 confirmation switches write the whole general block", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.click(await screen.findByRole("switch", { name: "Deleting a worktree" }));
  expect(lastGeneral(api).general).toEqual({ confirm_close_running: true, confirm_delete_worktree: false, open_in: [], open_in_default: null });
});

// S-SE-10
it("S-SE-10 presets add an app once, a custom app is editable, apps can be removed", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="general" />);
  await user.click(await screen.findByRole("button", { name: "Add VS Code" }));
  await waitFor(() => expect(lastGeneral(api).general.open_in).toEqual([{ id: "vscode", label: "VS Code", program: "code", args: ["{path}"] }]));
  expect(await screen.findByRole("button", { name: "Add VS Code" })).toBeDisabled();
  await user.click(screen.getByRole("button", { name: "Add custom app" }));
  const name = await screen.findByRole("textbox", { name: "App 2 name" });
  await user.type(name, "Fleet");
  await user.type(screen.getByRole("textbox", { name: "App 2 command" }), "fleet");
  await user.tab();
  await waitFor(() => expect(lastGeneral(api).general.open_in[1]).toMatchObject({ label: "Fleet", program: "fleet", args: ["{path}"] }));
  await user.click(screen.getByRole("button", { name: "Remove VS Code" }));
  await waitFor(() => expect(lastGeneral(api).general.open_in.map(a => a.label)).toEqual(["Fleet"]));
});

// S-SE-10
it("S-SE-10 at 8 apps nothing more can be added; every row has a description", async () => {
  const api = new FakeApi();
  api.seed.settings.general = { ...api.seed.settings.general, open_in: Array.from({ length: 8 }, (_, i) => ({ id: `a${i}`, label: `App ${i}`, program: `app${i}`, args: ["{path}"] })) };
  const { container } = renderWithApi(<SettingsPage initialSection="general" />, api);
  expect(await screen.findByRole("button", { name: "Add custom app" })).toBeDisabled();
  for (const entry of pane.entries) {
    expect(entry.descKey, entry.id).toBeTruthy();
    expect(within(container.querySelector(`[data-settings-section="${entry.id}"]`) as HTMLElement).getByText((_, el) => el?.classList.contains("settings-description") ?? false), entry.id).toBeTruthy();
  }
});
