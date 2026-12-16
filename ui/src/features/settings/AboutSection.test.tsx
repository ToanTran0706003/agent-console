import { screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { setLanguage, t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useAccounts } from "../../state/accounts";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { SettingsPage } from "../../next/Settings";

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
  expect(await screen.findByText("Termplex sends no usage data or machine information anywhere.")).toBeInTheDocument();
  setLanguage("vi");
  expect(await screen.findByText("Termplex không gửi dữ liệu sử dụng hay thông tin máy đi đâu.")).toBeInTheDocument();
});

// ---- M20-T18: "Copy info" ----
const WINDOWS_UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36 Edg/130.0.0.0";
const WINDOWS_11 = { platform: "Windows", getHighEntropyValues: async () => ({ platformVersion: "19.0.0", architecture: "x86", bitness: "64" }) };
/** What the page can read about the machine: the WebView's user agent and its user-agent data, never a native call. */
function webview(userAgentData: unknown = WINDOWS_11, userAgent = WINDOWS_UA) {
  vi.spyOn(navigator, "userAgent", "get").mockReturnValue(userAgent);
  Object.defineProperty(navigator, "userAgentData", { configurable: true, value: userAgentData });
}
afterEach(() => { vi.restoreAllMocks(); Reflect.deleteProperty(navigator, "userAgentData"); });
async function copyButton(api: FakeApi, name = "Copy info") {
  const view = renderWithApi(<SettingsPage initialSection="about" />, api);
  const copy = await screen.findByRole("button", { name });
  await waitFor(() => expect(copy).toBeEnabled());
  return { ...view, copy };
}

// S-SE-1, M20-T18: the same values the pane shows, one line each, ready to paste into a bug report.
it("about_copies_diagnostics: Copy info puts the version, OS, CLI versions and data folder on the clipboard", async () => {
  webview();
  const api = new FakeApi();
  const { user, copy } = await copyButton(api);
  await screen.findByText("git version 2.54.0");
  await user.click(copy);
  expect(await navigator.clipboard.readText()).toBe([
    "Termplex 0.1.0",
    "Operating system: Windows 11 (x64)",
    "Git: git version 2.54.0",
    "Claude Code: Claude Code 2.1.0",
    "Codex: codex-cli 0.5.0",
    "WebView2: 157.0",
    `Data folder: ${api.seed.appInfo.data_dir}`,
  ].join("\n"));
  await waitFor(() => expect(useFlash.getState().text).toBe("Info copied"));
  expect(screen.queryByRole("alert")).toBeNull();
  // The row says what it copies, the data folder included, so the user knows before pasting it anywhere.
  expect(copy).toHaveAccessibleDescription(/data folder/i);
});

it("a missing CLI reads Not found, and health that never answered reads Unavailable, never a blank", async () => {
  webview(null, "jsdom"); // null, not undefined: undefined would pick the default Windows 11 data
  const api = new FakeApi();
  api.health = { git: "git version 2.54.0", claude: null, codex: null, webview: "157.0" };
  const first = await copyButton(api);
  await first.user.click(first.copy);
  const text = await navigator.clipboard.readText();
  expect(text).toContain("Claude Code: Not found");
  expect(text).toContain("Codex: Not found");
  expect(text).toContain("Operating system: Unavailable");
  first.unmount();
  const failing = new FakeApi();
  vi.spyOn(failing, "healthCheck").mockRejectedValue(new Error("probe failed"));
  const second = await copyButton(failing);
  expect(await screen.findByRole("alert")).toHaveTextContent("probe failed");
  await second.user.click(second.copy);
  const lines = (await navigator.clipboard.readText()).split("\n");
  expect(lines).toEqual(expect.arrayContaining(["Git: Unavailable", "Claude Code: Unavailable", "Codex: Unavailable", "WebView2: Unavailable"]));
  expect(lines[0]).toBe("Termplex 0.1.0");
  expect(lines.at(-1)).toBe(`Data folder: ${failing.seed.appInfo.data_dir}`);
});

// S-SE-1, M20-T18: a refusal says so and never claims it copied.
it("a refused or missing clipboard shows an alert and never says Info copied; the next try works", async () => {
  webview();
  const { user, copy } = await copyButton(new FakeApi());
  vi.spyOn(navigator.clipboard, "writeText").mockRejectedValueOnce(new Error("denied"));
  await user.click(copy);
  expect(await screen.findByRole("alert")).toHaveTextContent("Could not copy the info.");
  expect(useFlash.getState().text).not.toBe("Info copied");
  await user.click(copy);
  await waitFor(() => expect(useFlash.getState().text).toBe("Info copied"));
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  const real = Object.getOwnPropertyDescriptor(navigator, "clipboard");
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: undefined });
  try {
    useFlash.setState({ text: null, messages: [] });
    await user.click(copy);
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not copy the info.");
    expect(useFlash.getState().text).toBeNull();
  } finally {
    if (real) Object.defineProperty(navigator, "clipboard", real); else Reflect.deleteProperty(navigator, "clipboard");
  }
});

it("Copy info is waiting for the app info, and its labels follow the language", async () => {
  webview();
  setLanguage("vi");
  // The app info is the first line of the text, so the button waits for it: held back here, then let through.
  useAccounts.setState({ appInfo: null });
  const api = new FakeApi();
  const known = await api.appInfo();
  let arrive: () => void = () => undefined;
  vi.spyOn(api, "appInfo").mockImplementation(() => new Promise<typeof known>(resolve => { arrive = () => resolve(known); }));
  const view = renderWithApi(<SettingsPage initialSection="about" />, api);
  const copy = await screen.findByRole("button", { name: "Sao chép thông tin" });
  expect(copy).toBeDisabled();
  arrive();
  await waitFor(() => expect(copy).toBeEnabled());
  expect(copy).toHaveAccessibleName("Sao chép thông tin");
  const { user } = view;
  await user.click(copy);
  const lines = (await navigator.clipboard.readText()).split("\n");
  expect(lines[0]).toBe("Termplex 0.1.0");
  expect(lines[1]).toBe(`${t("settings.look18.os")}: Windows 11 (x64)`);
  expect(lines.at(-1)).toBe(`${t("settings.about.data")}: ${api.seed.appInfo.data_dir}`);
  await waitFor(() => expect(useFlash.getState().text).toBe("Đã sao chép thông tin"));
});
