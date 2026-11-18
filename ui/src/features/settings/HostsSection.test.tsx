import { screen } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../i18n";
import { renderWithApi } from "../../test/render";
import { SettingsPage } from "./SettingsPage";

beforeEach(() => setLanguage("en"));
it("wsl hosts are listed as not supported", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="hosts" />);
  expect(await screen.findByText("Ubuntu")).toBeInTheDocument();
  expect(screen.getByText("Not supported yet")).toHaveClass("badge");
  expect(screen.getByText("Enabled")).toHaveClass("badge");
  await user.click(screen.getByRole("button", { name: "Detect again" }));
  expect(api.calls).toContainEqual({ name: "hostsDetect", args: [] });
});
