import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { FakeApi } from "../ipc/fake";
import { renderWithApi } from "../test/render";
import App from "./App";

async function pane(name: string, api = new FakeApi()) {
  api.seed.settings.language = "en";
  const view = renderWithApi(<App />, api);
  await view.user.click(await screen.findByRole("button", { name: "Accounts" }));
  await view.user.click(screen.getByRole("menuitem", { name: "Settings" }));
  await view.user.click(await screen.findByRole("button", { name }));
  return view;
}

it("preserves an edited chat font when the same field changes elsewhere", async () => {
  const { api, user } = await pane("Chat");
  const font = screen.getByRole("textbox", { name: "Font family" });
  await user.type(font, "Local draft");
  await act(async () => {
    await api.settingsSet({ chat: Object.assign({}, api.seed.settings.chat, { font_family: "Saved elsewhere" }) });
  });

  expect(font).toHaveValue("Local draft");
  expect(screen.getByRole("alert")).toHaveTextContent("This setting changed elsewhere");
  await user.keyboard("{Enter}");
  expect(api.seed.settings.chat.font_family).toBe("Saved elsewhere");
  await user.keyboard("{Escape}");
  expect(font).toHaveValue("Saved elsewhere");
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
});

it("keeps a refused terminal number and reloads the successful retry", async () => {
  const { api, user, unmount } = await pane("Terminal");
  const size = screen.getByRole("spinbutton", { name: "Font size" });
  const original = structuredClone(api.seed.settings.terminal);
  api.failNext("settingsSet", "Font size cannot be saved yet.");
  await user.clear(size);
  await user.type(size, "19{Enter}");
  expect(await screen.findByRole("alert")).toHaveTextContent("Font size cannot be saved yet.");
  expect(size).toHaveValue(19);
  expect(api.seed.settings.terminal).toEqual(original);
  await user.keyboard("{Enter}");
  await waitFor(() => expect(api.seed.settings.terminal.font_size).toBe(19));
  expect(api.calls.filter(c => c.name === "settingsSet").at(-1)?.args).toEqual([{ terminal: Object.assign({}, original, { font_size: 19 }) }]);

  unmount();
  await pane("Terminal", api);
  expect(screen.getByRole("spinbutton", { name: "Font size" })).toHaveValue(19);
});

it("reports offline appearance changes before a settings write", async () => {
  const { api, user } = await pane("Appearance");
  const write = vi.spyOn(api, "settingsSet");
  const online = vi.spyOn(navigator, "onLine", "get").mockReturnValue(false);
  try {
    await user.click(screen.getByRole("switch", { name: "Also show pinned sessions in groups" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Settings are offline");
    expect(write).not.toHaveBeenCalled();
  } finally {
    online.mockRestore();
  }
});

it("keeps auto-reconnect unchanged and reports an offline save", async () => {
  const { api, user } = await pane("Hosts");
  const toggle = screen.getByRole("switch", { name: "Auto-reconnect" });
  const oldValue = toggle.getAttribute("aria-checked");
  const write = vi.spyOn(api, "settingsSet");
  const online = vi.spyOn(navigator, "onLine", "get").mockReturnValue(false);
  try {
    await user.click(toggle);
    expect(await screen.findByRole("alert")).toHaveTextContent("Settings are offline");
    expect(toggle).toHaveAttribute("aria-checked", oldValue);
    expect(write).not.toHaveBeenCalled();
  } finally {
    online.mockRestore();
  }
});

it("reports an offline storage action without showing a compaction result", async () => {
  const { api, user } = await pane("Data and network");
  const button = screen.getByRole("button", { name: "Compact" });
  await waitFor(() => expect(button).toBeEnabled());
  const compact = vi.spyOn(api, "storageCompact");
  const online = vi.spyOn(navigator, "onLine", "get").mockReturnValue(false);
  try {
    await user.click(button);
    expect(await screen.findByRole("alert")).toHaveTextContent("Settings are offline");
    expect(compact).not.toHaveBeenCalled();
  } finally {
    online.mockRestore();
  }
});

it("keeps a font draft when its saved font changes", async () => {
  const { api, user } = await pane("Appearance");
  const font = screen.getByRole("combobox", { name: "Interface font" });
  await user.clear(font);
  await user.type(font, "My font");
  await act(async () => { await api.settingsSet({ appearance: { ...api.seed.settings.appearance, app_font_family: "External font" } }); });

  expect(font).toHaveValue("My font");
  expect(screen.getByRole("alert")).toHaveTextContent("This setting changed elsewhere");
  await user.keyboard("{Enter}");
  expect(api.seed.settings.appearance.app_font_family).toBe("External font");
  await user.keyboard("{Escape}");
  expect(font).toHaveValue("External font");
});

it("refuses to pick a background while offline", async () => {
  const { api, user } = await pane("Appearance");
  const pick = vi.spyOn(api, "pickImage");
  const online = vi.spyOn(navigator, "onLine", "get").mockReturnValue(false);
  try {
    await user.click(screen.getByRole("button", { name: "Choose image..." }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Settings are offline");
    expect(pick).not.toHaveBeenCalled();
  } finally {
    online.mockRestore();
  }
});

it("keeps a background preview draft when the same slider value changes elsewhere", async () => {
  const api = new FakeApi();
  api.seed.settings.background = { ...api.seed.settings.background, file: "bg-gradient-1.png", dim: 25 };
  const { user } = await pane("Appearance", api);
  const dim = screen.getByRole("slider", { name: "Dim the image" });
  dim.focus();
  fireEvent.change(dim, { target: { value: "40" } });
  await act(async () => { await api.settingsSet({ background: { ...api.seed.settings.background, dim: 55 } }); });

  expect(dim).toHaveValue("40");
  expect(screen.getByRole("alert")).toHaveTextContent("This setting changed elsewhere");
  const write = vi.spyOn(api, "settingsSet");
  fireEvent.keyUp(dim, { key: "ArrowRight" });
  expect(write).not.toHaveBeenCalled();
  await user.keyboard("{Escape}");
  expect(dim).toHaveValue("55");
});
