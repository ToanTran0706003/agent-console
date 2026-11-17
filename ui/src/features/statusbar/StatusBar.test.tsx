import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, test } from "vitest";
import type { UsageSnapshot } from "../../bindings/UsageSnapshot";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { subscribeUsage, useUsage } from "../../state/usage";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { StatusBar } from "./StatusBar";

const codex = (used_percent: number): UsageSnapshot => ({ account_id: "system:codex", provider: "codex", window: "seven_day", used_percent, resets_at: null });

// S-ST-2
test("status_bar_shows_chips_counts_and_cycles_keep_awake", async () => {
  const { api, user } = renderWithApi(<StatusBar />);
  expect(await screen.findByRole("button", { name: /tài khoản Claude/ })).toHaveTextContent("82%");
  expect(screen.getByRole("button", { name: /tài khoản Codex/ })).toHaveTextContent("16%");
  await user.click(screen.getByRole("button", { name: /awake|thức/i }));
  expect(api.calls.find(c => c.name === "settingsSet")?.args[0]).toEqual({ keep_awake: "on" });
});

test("the bar is the page's contentinfo and shows no counts while no session is loaded", async () => {
  renderWithApi(<StatusBar />);
  const bar = screen.getByRole("contentinfo");
  expect(bar).toHaveAccessibleName("Thanh trạng thái");
  await waitFor(() => expect(screen.getByRole("button", { name: /tài khoản Claude/ })).toHaveTextContent("82%"));
  expect(within(bar).queryByText(/cần bạn/)).toBeNull(); // no sessions loaded: no counts
});

// S-ST-2
test("keep awake cycles auto, on, off, auto and saves each step", async () => {
  const { api, user } = renderWithApi(<StatusBar />);
  const awake = () => screen.getByRole("button", { name: /thức/i });
  expect(awake()).toHaveTextContent("Thức: Tự động");
  await user.click(awake());
  await waitFor(() => expect(awake()).toHaveTextContent("Thức: Bật"));
  await user.click(awake());
  await waitFor(() => expect(awake()).toHaveTextContent("Thức: Tắt"));
  await user.click(awake());
  await waitFor(() => expect(awake()).toHaveTextContent("Thức: Tự động"));
  expect(api.calls.filter(c => c.name === "settingsSet").map(c => c.args[0])).toEqual([{ keep_awake: "on" }, { keep_awake: "off" }, { keep_awake: "auto" }]);
});

test("the keep-awake button shows what the settings say, and follows a change from elsewhere", async () => {
  const api = new FakeApi();
  api.seed.settings.keep_awake = "off";
  renderWithApi(<StatusBar />, api);
  await act(async () => useSettings.getState().set(await api.settingsGet()));
  expect(screen.getByRole("button", { name: /thức/i })).toHaveTextContent("Thức: Tắt");
  act(() => useSettings.getState().set({ ...api.seed.settings, keep_awake: "on" }));
  expect(screen.getByRole("button", { name: /thức/i })).toHaveTextContent("Thức: Bật");
});

test("a failed save of keep awake is flashed and leaves the label as it was", async () => {
  const { api, user } = renderWithApi(<StatusBar />);
  api.failNext("settingsSet", "database is locked");
  await user.click(screen.getByRole("button", { name: /thức/i }));
  await waitFor(() => expect(useFlash.getState().text).toBe("database is locked"));
  expect(screen.getByRole("button", { name: /thức/i })).toHaveTextContent("Thức: Tự động");
});

test("session counts: working and needs you, hidden when both are 0", async () => {
  const { api } = renderWithApi(<StatusBar />);
  await act(async () => useSessions.getState().load(api));
  expect(screen.getByText("1 đang làm · 3 cần bạn")).toBeInTheDocument();
  act(() => useSessions.setState({ byId: {} }));
  expect(screen.queryByText(/đang làm ·/)).toBeNull();
});

test("usage_changed_event_updates_chip", async () => {
  const { api } = renderWithApi(<StatusBar />);
  const off = subscribeUsage(api);
  const chip = await screen.findByRole("button", { name: /tài khoản Codex/ });
  expect(chip).not.toHaveClass("warn");
  act(() => api.emit("usage-changed", codex(91)));
  const hot = await screen.findByRole("button", { name: /tài khoản Codex/ });
  expect(hot).toHaveTextContent("91%");
  expect(hot).toHaveClass("warn");
  act(() => api.emit("usage-changed", codex(120)));
  expect(await screen.findByRole("button", { name: /tài khoản Codex/ })).toHaveClass("bad");
  off();
});

test("a provider with no snapshot still has its account chip", async () => {
  const api = new FakeApi();
  api.seed.usage.splice(0, api.seed.usage.length, ...api.seed.usage.filter(s => s.provider === "claude"));
  renderWithApi(<StatusBar />, api);
  expect(await screen.findByRole("button", { name: /tài khoản Claude/ })).toHaveTextContent("82%");
  expect(screen.getByRole("button", { name: /codex/i })).toBeInTheDocument();
});

test("popover_lists_accounts_and_manage_link", async () => {
  const { user } = renderWithApi(<StatusBar />);
  await user.click(await screen.findByRole("button", { name: /tài khoản Claude/ }));
  const menu = await screen.findByRole("menu", { name: "Mức dùng" });
  expect(await within(menu).findByText("System default · 7 ngày")).toBeInTheDocument();
  expect(within(menu).getByText("82%")).toBeInTheDocument();
  expect(within(menu).queryByText("16%")).toBeNull();
  await user.click(within(menu).getByRole("menuitem", { name: "Thêm tài khoản khác…" }));
  expect(useUi.getState().settingsSection).toBe("accounts");
  expect(useUi.getState().view).toBe("settings");
  expect(screen.queryByRole("menu")).toBeNull();
});

test("the popover has a bar per row, as wide as the percent but never wider than the row, and a reset time or the pending word", async () => {
  const api = new FakeApi();
  api.seed.usage.push({ account_id: "system:claude", provider: "claude", window: "five_hour", used_percent: 130, resets_at: "2020-01-01T00:00:00Z" });
  const { user } = renderWithApi(<StatusBar />, api);
  await user.click(await screen.findByRole("button", { name: /tài khoản Claude/ }));
  const menu = await screen.findByRole("menu");
  const row = (await within(menu).findByText("System default · 5 giờ")).closest(".ur")!;
  expect(row.querySelector(".ub i")).toHaveStyle({ width: "100%" });
  expect(row.querySelector(".ub i")).toHaveClass("bad");
  expect(row).toHaveTextContent("đang đặt lại");
  const seven = within(menu).getByText("System default · 7 ngày").closest(".ur")!;
  expect(seven.querySelector(".ub i")).toHaveStyle({ width: "82%" });
  expect(seven.querySelector(".ub i")).toHaveClass("warn");
  expect(seven).toHaveTextContent(/đặt lại \d/);
});

test("an unknown window shows its own name, and a snapshot of an account that is gone shows the account id", async () => {
  const api = new FakeApi();
  api.seed.usage.push({ account_id: "acc-gone", provider: "codex", window: "90m", used_percent: 10, resets_at: null });
  const { user } = renderWithApi(<StatusBar />, api);
  await user.click(await screen.findByRole("button", { name: /tài khoản Codex/ }));
  expect(await screen.findByText("acc-gone · 90m")).toBeInTheDocument();
});

test("Esc closes the popover and gives the focus back to the chip; the chip also closes it", async () => {
  const { user } = renderWithApi(<StatusBar />);
  const chip = await screen.findByRole("button", { name: /tài khoản Claude/ });
  await user.click(chip);
  await screen.findByRole("menu");
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("menu")).toBeNull();
  expect(chip).toHaveFocus();
  await user.click(chip);
  await screen.findByRole("menu");
  await user.click(chip);
  expect(screen.queryByRole("menu")).toBeNull();
});

test("English labels", async () => {
  setLanguage("en");
  const { api } = renderWithApi(<StatusBar />);
  await act(async () => useSessions.getState().load(api));
  expect(screen.getByRole("button", { name: "Awake: Auto" })).toBeInTheDocument();
  expect(screen.getByText("1 working · 3 need you")).toBeInTheDocument();
  await act(async () => useUsage.getState().load());
  expect(screen.getByRole("button", { name: "Open Claude details and account switcher" })).toHaveTextContent("82%");
});
