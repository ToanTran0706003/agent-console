import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { FakeApi } from "../ipc/fake";
import { previewFake } from "../ipc/preview";
import { renderWithApi } from "../test/render";
import App from "./App";

async function ready(api = new FakeApi()) {
  api.seed.settings.language = "en";
  const view = renderWithApi(<App />, api);
  await view.user.click(await screen.findByRole("button", { name: "Accounts" }));
  await view.user.click(screen.getByRole("menuitem", { name: "Settings" }));
  await screen.findByRole("heading", { name: "General" });
  return view;
}

it("gives Data and Network a different icon from General", async () => {
  await ready();
  const navigation = within(screen.getByRole("navigation", { name: "Settings" }));
  const dataIcon = navigation.getByRole("button", { name: /data and network/i }).querySelector("svg");
  expect(dataIcon).toBeVisible();
  expect(dataIcon?.innerHTML).not.toBe(navigation.getByRole("button", { name: "General" }).querySelector("svg")?.innerHTML);
});

it("opens Settings from the command palette and shows one window close button", async () => {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("tablist");
  await user.keyboard("{Control>}k{/Control}settings");
  await user.click(await screen.findByRole("option", { name: /^Settings$/ }));
  const navigation = await screen.findByRole("navigation", { name: "Settings" });
  expect(within(navigation).getByRole("button", { name: "Get started" }).querySelector("svg")).toBeVisible();
  expect(screen.queryByRole("button", { name: "Close settings" })).toBeNull();
  expect(screen.getAllByRole("button", { name: "Close" })).toHaveLength(1);
  await user.click(screen.getByRole("button", { name: "Back to app" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Accounts" })).toHaveFocus());
});

it.each(["permission timeout", "Số phút agent chờ bạn cho phép"])("finds the timeout by %s in English Settings", async (query) => {
  const { user } = await ready();
  const search = screen.getByRole("combobox", { name: "Search settings" });
  await user.type(search, query);
  await user.click(await screen.findByRole("option", { name: /Permission timeout/ }));
  expect(screen.getByRole("spinbutton", { name: "Permission timeout" })).toHaveFocus();
});

it("sends only the changed field, retains a refused draft, then retries", async () => {
  const api = new FakeApi();
  const save = vi.spyOn(api, "settingsSet").mockRejectedValueOnce(new Error("[io] Disk unavailable"));
  const { user } = await ready(api);
  const field = screen.getByRole("spinbutton", { name: "Permission timeout" });
  await user.click(field);
  await user.keyboard("{Enter}");
  expect(save).not.toHaveBeenCalled();
  fireEvent.change(field, { target: { value: "11" } });
  await user.keyboard("{Enter}");
  expect(await screen.findByText(/Could not save this setting/)).toBeVisible();
  expect(field).toHaveValue(11);
  expect(save).toHaveBeenCalledWith({ permission_timeout_secs: 660 });
  await user.keyboard("{Enter}");
  await waitFor(() => expect(api.seed.settings.permission_timeout_secs).toBe(660));
  expect(screen.queryByText(/Could not save this setting/)).toBeNull();
});

it("applies incoming settings and preserves a dirty field on conflict", async () => {
  const { api, user } = await ready();
  const field = screen.getByRole("spinbutton", { name: "Permission timeout" });
  await act(async () => { await api.settingsSet({ permission_timeout_secs: 720 }); });
  expect(field).toHaveValue(12);
  await user.click(field);
  fireEvent.change(field, { target: { value: "13" } });
  await act(async () => { await api.settingsSet({ permission_timeout_secs: 840 }); });
  expect(field).toHaveValue(13);
  expect(screen.getByText(/changed elsewhere/)).toBeVisible();
  await user.keyboard("{Enter}");
  expect(api.seed.settings.permission_timeout_secs).toBe(840);
  await user.keyboard("{Escape}");
  expect(field).toHaveValue(14);
});

it("keeps an offline draft without sending a write", async () => {
  const { api, user } = await ready();
  const write = vi.spyOn(api, "settingsSet");
  const field = screen.getByRole("spinbutton", { name: "Permission timeout" });
  const online = vi.spyOn(navigator, "onLine", "get").mockReturnValue(false);
  await user.click(field);
  fireEvent.change(field, { target: { value: "15" } });
  await user.keyboard("{Enter}");
  expect(await screen.findByText(/Settings are offline/)).toBeVisible();
  expect(write).not.toHaveBeenCalled();
  expect(field).toHaveValue(15);
  online.mockRestore();
});

it("applies saved zoom and the light theme through the frame", async () => {
  const { api, user } = await ready();
  await user.click(screen.getByRole("button", { name: "Appearance" }));
  await user.selectOptions(screen.getByLabelText("Interface scale"), "150");
  await waitFor(() => expect(api.calls).toContainEqual({ name: "setZoom", args: [1.5] }));
  await user.click(screen.getByRole("radio", { name: "Light" }));
  expect(document.documentElement.dataset.theme).toBe("light");
  expect(document.body).toHaveAttribute("data-ui", "next");
});

it("keeps the frame open with Retry when the startup settings read fails", async () => {
  renderWithApi(<App />, previewFake("startup-settings-error"));
  expect(await screen.findByRole("tablist")).toBeVisible();
  const retry = await screen.findByRole("button", { name: /^(Retry load|Thử đọc lại)$/ });
  expect(retry.closest('[role="status"]')).toHaveTextContent(/Saved data could not be loaded|Chưa đọc được dữ liệu đã lưu/);
  expect(screen.queryByText(/sharing violation/i)).toBeNull();
});

it("keeps machine and account preferences in Settings and opens each owning screen", async () => {
  const { user } = await ready();
  const nav = within(screen.getByRole("navigation", { name: "Settings" }));
  await user.click(nav.getByRole("button", { name: "Hosts" }));
  await user.click(screen.getByRole("button", { name: "Open Machines" }));
  const machines = await screen.findByRole("dialog", { name: "Machines" });
  await user.click(within(machines).getByRole("button", { name: "Close" }));
  await user.click(nav.getByRole("button", { name: "Accounts" }));
  await user.click(screen.getByRole("button", { name: "Open provider accounts" }));
  const accounts = await screen.findByRole("dialog", { name: "AI provider accounts" });
  await user.click(within(accounts).getByRole("button", { name: "Close" }));
  expect(screen.getByRole("heading", { name: "AI provider accounts" })).toBeVisible();
});

it("explains a missing installed font and a rejected background image", async () => {
  const api = new FakeApi();
  api.seed.settings.appearance.app_font_family = "Unavailable Font";
  api.nextPickedImage = "C:\\Pictures\\unreadable.png";
  vi.spyOn(api, "backgroundImport").mockRejectedValueOnce({ kind: "invalid", message: "", limit: null, actual: null, width: null, height: null });
  const { user } = await ready(api);
  await user.click(screen.getByRole("button", { name: "Appearance" }));
  await user.click(screen.getByRole("combobox", { name: "Interface font" }));
  expect(await screen.findByText(/Unavailable Font.*isn.t installed/)).toBeVisible();
  await user.keyboard("{Escape}");
  await user.click(screen.getByRole("button", { name: "Choose image..." }));
  expect(await screen.findByText("That path cannot be used.")).toBeVisible();
  expect(api.seed.settings.background.file).toBe("");
});
