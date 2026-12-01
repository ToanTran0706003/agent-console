import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import App from "../../app/App";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";

beforeEach(() => setLanguage("en"));

async function openSettings(api = new FakeApi()) {
  api.seed.settings.language = "en";
  const result = renderWithApi(<App />, api);
  await screen.findByRole("navigation", { name: "Sidebar" });
  act(() => useUi.getState().openSettings("appearance"));
  return result;
}

// S-SE-1
it("applies the saved scale on startup, and the select saves and zooms", async () => {
  const api = new FakeApi();
  Object.assign(api.seed.settings, { ui_scale: 110 });
  const { user } = await openSettings(api);
  await waitFor(() => expect(api.calls).toContainEqual({ name: "setZoom", args: [1.1] }));
  const select = await screen.findByLabelText("Interface scale");
  expect(within(select).getAllByRole("option").map(o => o.textContent)).toEqual(["80%", "90%", "100%", "110%", "125%", "150%"]);
  expect(select).toHaveValue("110");
  await user.selectOptions(select, "125");
  await waitFor(() => expect(api.calls).toContainEqual({ name: "setZoom", args: [1.25] }));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ ui_scale: 125 }] });
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "scale");
  expect(screen.getByLabelText("Interface scale")).toBeInTheDocument();
  expect(screen.getByLabelText("Theme")).toBeInTheDocument();
});

// S-SE-1
it("hotkeys work in inputs, step through all six values, clamp, and reset to 100", async () => {
  const { api } = await openSettings();
  const input = screen.getByRole("combobox", { name: "Search settings" });
  input.focus();
  for (const [key, scale] of [["-", 90], ["-", 80], ["-", 80], ["=", 90], ["=", 100], ["=", 110], ["=", 125], ["=", 150], ["=", 150], ["0", 100]] as const) {
    fireEvent.keyDown(input, { key, ctrlKey: true });
    await waitFor(() => expect(screen.getByLabelText("Interface scale")).toHaveValue(String(scale)));
    expect(api.seed.settings).toMatchObject({ ui_scale: scale });
    expect(api.calls).toContainEqual({ name: "setZoom", args: [scale / 100] });
  }
});

// S-SE-1
it("settings-changed updates zoom even outside Settings", async () => {
  const { api } = await openSettings();
  act(() => useUi.setState({ view: "grid" }));
  await act(async () => { await api.settingsSet({ ui_scale: 150 }); });
  await waitFor(() => expect(api.calls).toContainEqual({ name: "setZoom", args: [1.5] }));
});

// S-SE-1
it("rapid shortcuts each advance one step and a failed save keeps the current scale", async () => {
  const { api } = await openSettings();
  const input = screen.getByRole("combobox", { name: "Search settings" });
  for (let i = 0; i < 3; i++) fireEvent.keyDown(input, { key: "=", ctrlKey: true });
  await waitFor(() => expect(screen.getByLabelText("Interface scale")).toHaveValue("150"));
  expect(api.calls.filter(c => c.name === "settingsSet").map(c => c.args[0])).toEqual([
    { ui_scale: 110 }, { ui_scale: 125 }, { ui_scale: 150 },
  ]);
  api.failNext("settingsSet", "Cannot save scale");
  fireEvent.keyDown(input, { key: "-", ctrlKey: true });
  // M20-T26: the level toast of the earlier steps is on screen too, so wait for the error by its text, not for "a status".
  expect(await screen.findByText(/Cannot save scale/)).toBeInTheDocument();
  expect(screen.getByLabelText("Interface scale")).toHaveValue("150");
  fireEvent.keyDown(input, { key: "0", ctrlKey: true });
  await waitFor(() => expect(screen.getByLabelText("Interface scale")).toHaveValue("100"));
});
