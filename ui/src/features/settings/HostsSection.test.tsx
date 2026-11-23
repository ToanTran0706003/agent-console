import { screen, within } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../i18n";
import { renderWithApi } from "../../test/render";
import { SettingsPage } from "./SettingsPage";

beforeEach(() => setLanguage("en"));
it("lists detected WSL hosts and keeps the local computer enabled", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="hosts" />);
  expect(within(await screen.findByRole("group", { name: "Ubuntu" })).getByText("Ubuntu")).toBeInTheDocument();
  expect(screen.getByRole("checkbox", { name: "Enabled" })).toBeChecked();
  expect(screen.getByText("Enabled", { selector: ".badge" })).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Detect again" }));
  expect(api.calls).toContainEqual({ name: "hostsDetect", args: [] });
});
