import { screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { Sidebar } from "./Sidebar";

beforeEach(() => setLanguage("en"));

// S-SB-9
it.each([
  [{ git: null, claude: "claude", codex: null, webview: null }, "1 health issue"],
  [{ git: null, claude: null, codex: null, webview: null }, "2 health issues"],
])("settings item shows a dot when health has issues", async (health, description) => {
  const api = new FakeApi();
  api.health = health;
  renderWithApi(<Sidebar />, api);
  await waitFor(() => expect(screen.getByRole("button", { name: "Settings" })).toHaveAccessibleDescription(description));
  expect(screen.getByTestId("settings-health-dot")).toBeInTheDocument();
});

// S-SB-9
it("shows no dot for healthy tools", async () => {
  const api = new FakeApi();
  renderWithApi(<Sidebar />, api);
  await waitFor(() => expect(api.calls).toContainEqual({ name: "healthCheck", args: [] }));
  expect(screen.getByRole("button", { name: "Settings" })).not.toHaveAttribute("aria-describedby");
  expect(screen.queryByTestId("settings-health-dot")).not.toBeInTheDocument();
});
