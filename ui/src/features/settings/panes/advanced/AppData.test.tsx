import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../../../next/Settings";

beforeEach(() => setLanguage("en"));

const row = (name: string) => screen.getByText(name).closest("[data-row]") as HTMLElement;

// S-HD-5
it("app_data_shows_sizes", async () => {
  renderWithApi(<SettingsPage initialSection="advanced" />, new FakeApi());
  expect(await screen.findByText("175.5 MB")).toBeInTheDocument();
  expect(within(row("Backups")).getByText("91.6 MB")).toBeInTheDocument();
  expect(within(row("Free space")).getByText("38.2 GB")).toBeInTheDocument();
});

// S-HD-5
it("compact_shows_freed", async () => {
  const api = new FakeApi();
  const { user } = renderWithApi(<SettingsPage initialSection="advanced" />, api);
  await screen.findByText("175.5 MB");
  await user.click(screen.getByRole("button", { name: "Compact" }));
  expect(await screen.findByText("Freed 114.4 MB")).toBeInTheDocument();
  expect(await screen.findByText("61.0 MB")).toBeInTheDocument();
  expect(api.calls.map(c => c.name)).toContain("storageCompact");
});

// S-HD-5
it("compact_nothing_to_do", async () => {
  const api = new FakeApi();
  api.compactedBytes = api.storage.db_bytes;
  const { user } = renderWithApi(<SettingsPage initialSection="advanced" />, api);
  await screen.findByText("175.5 MB");
  await user.click(screen.getByRole("button", { name: "Compact" }));
  expect(await screen.findByText("Nothing to compact")).toBeInTheDocument();
});

// S-HD-5
it("compact_space_error_translated", async () => {
  const api = new FakeApi();
  api.storage = { ...api.storage, free_bytes: 1 };
  const { user } = renderWithApi(<SettingsPage initialSection="advanced" />, api);
  await screen.findByText("175.5 MB");
  await user.click(screen.getByRole("button", { name: "Compact" }));
  expect(await within(row("Compact data")).findByText(/Not enough free disk space to compact/)).toBeInTheDocument();
});

// S-HD-5
it("open_folder_uses_the_data_folder", async () => {
  const api = new FakeApi();
  const { user } = renderWithApi(<SettingsPage initialSection="advanced" />, api);
  await screen.findByText("175.5 MB");
  await user.click(screen.getByRole("button", { name: "Open folder" }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "openFolder", args: [api.storage.folder] }));
});

// S-HD-5
it("shows the Vietnamese labels", async () => {
  setLanguage("vi");
  renderWithApi(<SettingsPage initialSection="advanced" />, new FakeApi());
  expect(await screen.findByText("Dữ liệu ứng dụng")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Thu gọn" })).toBeInTheDocument();
});
