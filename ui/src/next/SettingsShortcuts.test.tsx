import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { FakeApi } from "../ipc/fake";
import { renderWithApi } from "../test/render";
import App from "./App";

async function pane(name: string) {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  const view = renderWithApi(<App />, api);
  await view.user.click(await screen.findByRole("button", { name: "Accounts" }));
  await view.user.click(screen.getByRole("menuitem", { name: "Settings" }));
  await view.user.click(await screen.findByRole("button", { name }));
  return view;
}

it("blocks an occupied shortcut, then reloads the keybindings file", async () => {
  const { api, user } = await pane("Shortcuts");
  const change = await screen.findByRole("button", { name: "Change shortcut for Jump to sessions, projects and settings" });
  await user.click(change);
  fireEvent.keyDown(change, { key: "n", ctrlKey: true });
  expect(screen.getByRole("alert")).toHaveTextContent("Used by Create new session");
  expect(api.calls.filter(c => c.name === "settingsSet")).toHaveLength(0);
  await user.keyboard("{Escape}");
  await user.click(screen.getByRole("button", { name: "Reload" }));
  expect(await screen.findByText("Reloaded: 0 applied.")).toBeVisible();
  expect(api.calls.filter(c => c.name === "keybindingsReload")).toHaveLength(1);
});

it("keeps a newly received shortcut when its row was already recording", async () => {
  const { api, user } = await pane("Shortcuts");
  const change = await screen.findByRole("button", { name: "Change shortcut for Jump to sessions, projects and settings" });
  await user.click(change);
  await act(async () => {
    await api.settingsSet({ shortcuts: Object.assign({}, api.seed.settings.shortcuts, { bindings: { palette: ["Ctrl+Alt+K"] } }) });
  });
  expect(await screen.findByText(/changed elsewhere/)).toBeVisible();
  fireEvent.keyDown(change, { key: "o", altKey: true, shiftKey: true });
  expect(api.seed.settings.shortcuts.bindings.palette).toEqual(["Ctrl+Alt+K"]);
});

it("keeps the settings test notification honest when offline", async () => {
  const { api, user } = await pane("Notifications");
  const call = vi.spyOn(api, "notifyTest");
  const online = vi.spyOn(navigator, "onLine", "get").mockReturnValue(false);
  try {
    await user.click(screen.getByRole("button", { name: "Send test notification" }));
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent("Settings are offline"));
    expect(call).not.toHaveBeenCalled();
  } finally {
    online.mockRestore();
  }
});
