import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { SettingsPage } from "./SettingsPage";

beforeEach(() => setLanguage("en"));

it("shows tool versions and a missing-tool warning", async () => {
  const api = new FakeApi();
  api.health = { git: "git version 2.54.0", claude: null, codex: null, webview: "157.0" };
  renderWithApi(<SettingsPage initialSection="about" />, api);
  expect(await screen.findByText("git version 2.54.0")).toBeInTheDocument();
  expect(screen.getByText("No agent CLI found: install Claude Code or Codex")).toBeInTheDocument();
  expect(screen.getAllByText("Not found")).toHaveLength(2);
  expect(screen.getByText("157.0")).toBeInTheDocument();
});

it("opens the logs folder using the backend path and reports failures", async () => {
  const api = new FakeApi();
  api.logsPath = "D:\\data with spaces\\logs";
  const { user } = renderWithApi(<SettingsPage initialSection="about" />, api);
  const button = await screen.findByRole("button", { name: "Open logs folder" });
  await waitFor(() => expect(button).toBeEnabled());
  await user.click(button);
  expect(api.calls).toContainEqual({ name: "openFolder", args: [api.logsPath] });
  api.failNext("openFolder", "cannot open logs");
  await user.click(button);
  expect(await screen.findByRole("alert")).toHaveTextContent("cannot open logs");
});

it("finds health rows through settings search", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "WebView2");
  await user.keyboard("{Enter}");
  expect(await screen.findByLabelText("WebView2")).toBeInTheDocument();
  expect(screen.queryByLabelText("Theme")).not.toBeInTheDocument();
});

it("reports missing Git", async () => {
  const api = new FakeApi();
  api.health = { git: null, claude: "claude 1", codex: "codex 1", webview: null };
  renderWithApi(<SettingsPage initialSection="about" />, api);
  expect(await screen.findByText("Git not found: install Git")).toBeInTheDocument();
  expect(within(screen.getByLabelText("Git", { selector: "output" })).getByText("Not found")).toBeInTheDocument();
});

// S-HD-2
it("states that no usage data leaves the computer, in both languages", async () => {
  renderWithApi(<SettingsPage initialSection="about" />);
  expect(await screen.findByText("Agent Console sends no usage data or machine information anywhere.")).toBeInTheDocument();
  setLanguage("vi");
  expect(await screen.findByText("Agent Console không gửi dữ liệu sử dụng hay thông tin máy đi đâu.")).toBeInTheDocument();
});
