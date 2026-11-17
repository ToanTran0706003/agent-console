import { screen, within } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../i18n";
import { renderWithApi } from "../../test/render";
import { SettingsPage } from "./SettingsPage";

beforeEach(() => setLanguage("en"));
it("adds a codex account with a picked folder", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="accounts" />);
  api.nextFolder = "C:\\Users\\me\\.codex-work";
  await user.click(await screen.findByRole("button", { name: "Add account" }));
  await user.selectOptions(screen.getByLabelText("Provider"), "codex");
  await user.type(screen.getByLabelText("Label"), "Work");
  await user.click(screen.getByRole("button", { name: "Browse" }));
  await user.click(screen.getByRole("button", { name: "Save account" }));
  expect(api.calls).toContainEqual({ name: "accountAdd", args: ["codex", "Work", "C:\\Users\\me\\.codex-work"] });
});
it("remove needs two clicks", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="accounts" />);
  const remove = (await screen.findAllByRole("button", { name: "Remove" }))[0]!;
  await user.click(remove);
  expect(api.calls.some(c => c.name === "accountRemove")).toBe(false);
  await user.click(screen.getByRole("button", { name: "Click again to remove" }));
  expect(api.calls.some(c => c.name === "accountRemove")).toBe(true);
});
it("account errors are inline and default can be changed", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="accounts" />);
  await user.click(await screen.findByRole("button", { name: "Add account" }));
  await user.type(screen.getByLabelText("Label"), "Work");
  api.failNext("accountAdd", "folder missing");
  await user.click(screen.getByRole("button", { name: "Save account" }));
  expect(await screen.findByText("folder missing")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Save account" }));
  const row = await screen.findByTestId("account-new-acc-1");
  await user.click(within(row).getByRole("button", { name: "Set default" }));
  expect(await within(row).findByText("Default")).toBeInTheDocument();
});
