import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test, vi } from "vitest";
import App from "./App";
import { FakeApi } from "../ipc/fake";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";

afterEach(() => vi.restoreAllMocks());

// S-SE-8
test.each([["vi-VN", "Xem song song", "vi"], ["en-US", "Split view", "en"]] as const)("System renders the app in %s at startup", async (locale, text, language) => {
  vi.spyOn(navigator, "language", "get").mockReturnValue(locale);
  const api = new FakeApi();
  api.seed.settings.language = "system";
  renderWithApi(<App />, api);
  expect(await screen.findByText(text)).toBeInTheDocument();
  expect(document.documentElement.lang).toBe(language);
  expect(useUi.getState().language).toBe(language);
  expect(api.calls.filter(call => call.name === "settingsSet")).toEqual([]);
});

// S-SE-8
test("System follows languagechange live but an explicit choice ignores it and unmount removes the listener", async () => {
  const locale = vi.spyOn(navigator, "language", "get").mockReturnValue("en-US");
  const api = new FakeApi();
  api.seed.settings.language = "system";
  const { unmount } = renderWithApi(<App />, api);
  await screen.findByText("Split view");
  locale.mockReturnValue("vi-VN");
  fireEvent(window, new Event("languagechange"));
  expect(await screen.findByText("Xem song song")).toBeInTheDocument();
  expect(document.documentElement.lang).toBe("vi");
  act(() => useUi.getState().setLanguage("en"));
  fireEvent(window, new Event("languagechange"));
  expect(await screen.findByText("Split view")).toBeInTheDocument();
  act(() => useUi.getState().setLanguage("system"));
  expect(await screen.findByText("Xem song song")).toBeInTheDocument();
  unmount();
  locale.mockReturnValue("en-US");
  fireEvent(window, new Event("languagechange"));
  expect(useUi.getState().language).toBe("vi");
});

// S-GL-1, S-SH-1
test("palette language action switches strings and persists (D4)", async () => {
  const { api } = renderWithApi(<App />);
  await screen.findByText("Xem song song");
  await userEvent.click(screen.getByRole("button", { name: /Tìm phiên/ }));
  await userEvent.click(screen.getByRole("option", { name: /Chuyển sang tiếng Anh/ }));
  expect(await screen.findByText("Split view")).toBeInTheDocument();
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ language: "en" }] });
});

// S-SH-1
test("window buttons call the api", async () => {
  const { api } = renderWithApi(<App />);
  await userEvent.click(await screen.findByRole("button", { name: "Thu nhỏ" }));
  await userEvent.click(screen.getByRole("button", { name: "Đóng" }));
  expect(api.calls.map(c => c.name)).toEqual(expect.arrayContaining(["windowMinimize", "windowClose"]));
});

// S-SB-9, S-SH-2
test("collapse persists sidebar.collapsed", async () => {
  const { api } = renderWithApi(<App />);
  await userEvent.click(await screen.findByRole("button", { name: "Thu gọn" }));
  await waitFor(() => expect(document.querySelector(".app")).toHaveClass("sidebar-collapsed"));
  const set = api.calls.filter(c => c.name === "settingsSet").at(-1);
  expect((set!.args[0] as { sidebar: { collapsed: boolean } }).sidebar.collapsed).toBe(true);
});

// S-GL-12
test("a late app info failure leaves the ready shell visible", async () => {
  const api = new FakeApi();
  let rejectInfo!: (reason: string) => void;
  api.appInfo = () => new Promise((_, reject) => { rejectInfo = reject; });
  renderWithApi(<App />, api);
  const sidebar = await screen.findByRole("navigation");
  await act(async () => { rejectInfo("[io] Version information is unavailable"); });
  expect(sidebar).toBeInTheDocument();
  expect(screen.queryByRole("alert")).toBeNull();
});

// Extras beyond the plan: the App's start-up and the shell's navigation.
// S-GL-1, S-GL-2, S-SH-2
test("saved settings apply on start: language, theme and collapsed sidebar", async () => {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  api.seed.settings.theme = "dark";
  api.seed.settings.sidebar.collapsed = true;
  renderWithApi(<App />, api);
  expect(await screen.findByText("Split view")).toBeInTheDocument();
  await waitFor(() => expect(document.documentElement.dataset.theme).toBe("dark"));
  expect(document.querySelector(".app")).toHaveClass("sidebar-collapsed");
});

// S-GL-2, S-SH-1
test("theme button cycles system, light, dark and saves each choice", async () => {
  const { api, user } = renderWithApi(<App />);
  const button = await screen.findByRole("button", { name: /^Giao diện:/ });
  await user.click(button);
  await user.click(button);
  await waitFor(() => expect(document.documentElement.dataset.theme).toBe("dark"));
  await user.click(button);
  const saved = api.calls.filter(c => c.name === "settingsSet").map(c => c.args[0]);
  expect(saved).toEqual([{ theme: "light" }, { theme: "dark" }, { theme: "system" }]);
});

// S-SB-1
test("search pill opens the palette; Split view and Settings switch the view", async () => {
  const { user } = renderWithApi(<App />);
  await user.click(await screen.findByRole("button", { name: /Tìm phiên/ }));
  expect(useUi.getState().paletteOpen).toBe(true);
  await user.click(screen.getByRole("button", { name: "Xem song song" }));
  expect(useUi.getState().view).toBe("grid");
  expect(screen.getByRole("button", { name: "Xem song song" })).toHaveAttribute("aria-current", "page");
  await user.click(screen.getByRole("button", { name: "Cài đặt" }));
  expect(useUi.getState().view).toBe("settings");
});

test("a failing settings_get shows the error panel, and its Close button closes the frameless window", async () => {
  vi.spyOn(navigator, "language", "get").mockReturnValue("vi-VN");
  const api = new FakeApi();
  api.settingsGet = () => Promise.reject("unable to open database file");
  const { user } = renderWithApi(<App />, api);
  const alert = await screen.findByRole("alert");
  expect(alert).toHaveTextContent("Đã xảy ra lỗi");
  await user.click(within(alert).getByText("Chi tiết", { selector: "summary" }));
  expect(within(alert).getByText("unable to open database file")).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Đóng" }));
  expect(api.calls.map(c => c.name)).toContain("windowClose");
});

// S-GL-4, S-SH-2
test("ctrl+b toggles the sidebar and saves it", async () => {
  const { api } = renderWithApi(<App />);
  await screen.findByText("Xem song song");
  fireEvent.keyDown(window, { key: "b", ctrlKey: true });
  await waitFor(() => expect(document.querySelector(".app")).toHaveClass("sidebar-collapsed"));
  fireEvent.keyDown(window, { key: "B", ctrlKey: true });
  await waitFor(() => expect(document.querySelector(".app")).not.toHaveClass("sidebar-collapsed"));
  await waitFor(() => expect(api.calls.filter(c => c.name === "settingsSet")).toHaveLength(2));
});
