import { screen, within } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../i18n";
import { renderWithApi } from "../../test/render";
import { SettingsPage } from "../../next/Settings";

beforeEach(() => setLanguage("en"));
it("lists detected WSL hosts and keeps the local computer enabled", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="hosts" />);
  const ubuntu = await screen.findByRole("group", { name: "Ubuntu" });
  expect(within(ubuntu).getByText("Ubuntu")).toBeInTheDocument();
  expect(within(ubuntu).getByRole("checkbox", { name: "Enabled" })).toBeChecked();
  const local = api.seed.hosts.find(host => host.kind === "local")!;
  const localRow = screen.getByText(local.name, { exact: true }).closest<HTMLElement>("[data-settings-row]")!;
  const enabled = within(localRow).getByRole("checkbox", { name: "Enabled" });
  expect(enabled).toBeChecked();
  expect(enabled).toBeDisabled();
  expect(within(localRow).queryByText("Enabled", { selector: ".badge" })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Detect again" }));
  expect(api.calls).toContainEqual({ name: "hostsDetect", args: [] });
});
