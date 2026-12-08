import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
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
import css from "./statusbar.css?raw";
import primitivesCss from "../../ui/primitives.css?raw";

const codex = (used_percent: number): UsageSnapshot => ({ account_id: "system:codex", provider: "codex", window: "seven_day", used_percent, resets_at: null });

// S-VI-6
test("status_bar_segments_have_no_borders", () => {
  expect(css.match(/\.statusbar\s*\{[^}]*\}/)?.[0]).not.toMatch(/border-top\s*:/);
  expect(css).not.toMatch(/\.statusbar[^{}]*\{[^}]*border-(?:left|right)\s*:\s*1px/);
});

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
  expect(awake()).toHaveTextContent(/^Giữ máy thức: Tự động$/);
  await user.click(awake());
  await waitFor(() => expect(awake()).toHaveTextContent(/^Giữ máy thức: Bật$/));
  await user.click(awake());
  await waitFor(() => expect(awake()).toHaveTextContent(/^Giữ máy thức: Tắt$/));
  await user.click(awake());
  await waitFor(() => expect(awake()).toHaveTextContent(/^Giữ máy thức: Tự động$/));
  expect(api.calls.filter(c => c.name === "settingsSet").map(c => c.args[0])).toEqual([{ keep_awake: "on" }, { keep_awake: "off" }, { keep_awake: "auto" }]);
});

test("the keep-awake button shows what the settings say, and follows a change from elsewhere", async () => {
  const api = new FakeApi();
  api.seed.settings.keep_awake = "off";
  renderWithApi(<StatusBar />, api);
  await act(async () => useSettings.getState().set(await api.settingsGet()));
  expect(screen.getByRole("button", { name: /thức/i })).toHaveTextContent(/^Giữ máy thức: Tắt$/);
  act(() => useSettings.getState().set({ ...api.seed.settings, keep_awake: "on" }));
  expect(screen.getByRole("button", { name: /thức/i })).toHaveTextContent(/^Giữ máy thức: Bật$/);
});

test("a failed save of keep awake is flashed and leaves the label as it was", async () => {
  const { api, user } = renderWithApi(<StatusBar />);
  api.failNext("settingsSet", "database is locked");
  await user.click(screen.getByRole("button", { name: /thức/i }));
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Đã xảy ra lỗi", detail: "database is locked" }));
  expect(screen.getByRole("button", { name: /thức/i })).toHaveTextContent(/^Giữ máy thức: Tự động$/);
});

test("session counts: working and needs you, hidden when both are 0", async () => {
  const { api } = renderWithApi(<StatusBar />);
  await act(async () => useSessions.getState().load(api));
  expect(screen.getByRole("button", { name: "2 đang chạy" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "1 lỗi" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "3 cần bạn" })).toBeInTheDocument();
  act(() => useSessions.setState({ byId: {} }));
  expect(screen.queryByRole("button", { name: /đang chạy|lỗi|cần bạn/i })).toBeNull();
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

// S-ST-1 — a Codex reading only arrives when a Codex Chat session runs; until then the chip says so instead of showing a bare name.
test.each([["vi", /Chưa có số liệu mức dùng của Codex/], ["en", /No Codex usage reading yet/]] as const)("%s a provider with no reading shows a dash and says why in its tooltip", async (language, reason) => {
  setLanguage(language);
  const api = new FakeApi();
  api.seed.usage.splice(0, api.seed.usage.length, ...api.seed.usage.filter(s => s.provider === "claude"));
  renderWithApi(<StatusBar />, api);
  const off = subscribeUsage(api);
  const claude = await screen.findByRole("button", { name: /Claude/ });
  await waitFor(() => expect(claude).toHaveTextContent("82%"));
  const chip = screen.getByRole("button", { name: /Codex/ });
  expect(chip).toHaveClass("sbi-provider", "no-data");
  expect(chip).toHaveTextContent(/^Codex—$/);
  expect(chip.querySelector(".sbi-percent")).toHaveTextContent("—");
  expect(chip.querySelector(".provider-track i")).toBeNull();
  expect(chip).toHaveAccessibleName(reason);
  act(() => chip.focus());
  const tip = await screen.findByRole("tooltip");
  expect(tip).toHaveTextContent(reason);
  // the tooltip says only the state; the action words stay in the accessible name
  expect(tip).not.toHaveTextContent(language === "vi" ? /Mở chi tiết/ : /Open Codex details/);
  act(() => api.emit("usage-changed", codex(16)));
  expect(chip).toHaveTextContent(/^Codex16%$/);
  expect(chip.querySelector(".provider-track i")).toHaveClass("ok");
  off();
});

test("popover_lists_accounts_and_manage_link", async () => {
  const { user } = renderWithApi(<StatusBar />);
  await user.click(await screen.findByRole("button", { name: /tài khoản Claude/ }));
  const menu = await screen.findByRole("menu", { name: "Mức dùng" });
  expect(await within(menu).findByText("7 ngày")).toBeInTheDocument();
  expect(within(menu).getByText("82%")).toBeInTheDocument();
  expect(within(menu).queryByText("16%")).toBeNull();
  await user.click(within(menu).getByRole("menuitem", { name: "Thêm tài khoản khác…" }));
  expect(useUi.getState().settingsSection).toBe("accounts");
  expect(useUi.getState().view).toBe("settings");
  expect(screen.queryByRole("menu")).toBeNull();
});

test("S-GL-12 the usage popover shows account load diagnostics and retries from the keyboard", async () => {
  const api = new FakeApi();
  api.failNext("accountsList", "[database] accounts database is locked");
  const { user } = renderWithApi(<StatusBar />, api);
  await user.click(await screen.findByRole("button", { name: /tài khoản Claude/ }));
  const menu = within(await screen.findByRole("menu"));
  const alert = within(await menu.findByRole("alert"));
  expect(alert.getByRole("heading", { name: "Không tải được tài khoản nhà cung cấp." })).toBeInTheDocument();
  await user.tab();
  expect(alert.getByText("Chi tiết", { selector: "summary" })).toHaveFocus();
  await user.keyboard("{Enter}");
  expect(alert.getByText("accounts database is locked")).toHaveClass("raw-detail");
  await user.tab();
  await user.tab();
  expect(alert.getByRole("button", { name: "Thử lại" })).toHaveFocus();
  await user.keyboard("{Enter}");
  await waitFor(() => expect(api.calls.filter(c => c.name === "accountsList")).toHaveLength(2));
  expect(menu.queryByRole("alert")).toBeNull();
  expect(menu.getByRole("menuitemradio", { name: "Mặc định của hệ thống" })).toHaveFocus();
});

// S-GL-12
test("a failed keyboard retry restores focus to the new usage retry button", async () => {
  const api = new FakeApi();
  api.failNext("accountsList", "initial account error");
  const { user } = renderWithApi(<StatusBar />, api);
  await user.click(await screen.findByRole("button", { name: /tài khoản Claude/ }));
  const menu = within(await screen.findByRole("menu"));
  const retry = within(await menu.findByRole("alert")).getByRole("button", { name: "Thử lại" });
  let rejectRetry!: (reason: Error) => void;
  const pending = new Promise<never>((_, reject) => { rejectRetry = reject; });
  vi.spyOn(api, "accountsList").mockReturnValueOnce(pending);

  retry.focus();
  await user.keyboard("{Enter}");
  const focusedDuringRetry = document.activeElement;
  await act(async () => { rejectRetry(new Error("account retry failed")); });

  const newAlert = within(await menu.findByRole("alert"));
  expect(newAlert.getByText("account retry failed")).toBeInTheDocument();
  expect(newAlert.getByRole("button", { name: "Thử lại" })).toHaveFocus();
  expect(focusedDuringRetry).toBe(menu.getByRole("menuitemradio", { name: "Mặc định của hệ thống" }));
});

// S-GL-12
test("usage error details keep their scrolling keys and menu items keep arrow navigation", async () => {
  const api = new FakeApi();
  api.failNext("accountsList", "[database] accounts database is locked");
  const { user } = renderWithApi(<StatusBar />, api);
  await user.click(await screen.findByRole("button", { name: /tài khoản Claude/ }));
  const menu = within(await screen.findByRole("menu"));
  await user.click(await menu.findByText("Chi tiết", { selector: "summary" }));
  const detail = await menu.findByText("accounts database is locked");
  detail.focus();
  for (const key of ["ArrowDown", "ArrowUp", "Home", "End"]) {
    expect(fireEvent.keyDown(detail, { key })).toBe(true);
    expect(detail).toHaveFocus();
  }

  const system = menu.getByRole("menuitemradio", { name: "Mặc định của hệ thống" });
  system.focus();
  await user.keyboard("{ArrowDown}");
  expect(menu.getByRole("menuitem", { name: "Thêm tài khoản khác…" })).toHaveFocus();
  await user.keyboard("{ArrowUp}");
  expect(system).toHaveFocus();
});

test("the popover has a bar per row, as wide as the percent but never wider than the row, and a reset time or the pending word", async () => {
  const api = new FakeApi();
  api.seed.usage.push({ account_id: "system:claude", provider: "claude", window: "five_hour", used_percent: 130, resets_at: "2020-01-01T00:00:00Z" });
  const { user } = renderWithApi(<StatusBar />, api);
  await user.click(await screen.findByRole("button", { name: /tài khoản Claude/ }));
  const menu = await screen.findByRole("menu");
  const row = (await within(menu).findByText("5 giờ")).closest(".ur")!;
  expect(row.querySelector(".ub i")).toHaveStyle({ width: "100%" });
  expect(row.querySelector(".ub i")).toHaveClass("bad");
  expect(row).toHaveTextContent("đang đặt lại");
  const seven = within(menu).getByText("7 ngày").closest(".ur")!;
  expect(seven.querySelector(".ub i")).toHaveStyle({ width: "82%" });
  expect(seven.querySelector(".ub i")).toHaveClass("warn");
  expect(seven).toHaveTextContent(/đặt lại \d/);
});

test("an unknown window shows its own name, and a snapshot of an account that is gone shows the account id", async () => {
  const api = new FakeApi();
  api.seed.usage.push({ account_id: "acc-gone", provider: "codex", window: "90m", used_percent: 10, resets_at: null });
  const { user } = renderWithApi(<StatusBar />, api);
  await user.click(await screen.findByRole("button", { name: /tài khoản Codex/ }));
  const group = (await screen.findByText("acc-gone")).closest(".usage-account")!;
  expect(group).toHaveTextContent("90m");
  expect(group.querySelector(".badge")).toBeNull();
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
  expect(screen.getByRole("button", { name: "Keep awake: Auto" })).toHaveTextContent(/^Keep awake: Auto$/);
  expect(screen.getByRole("button", { name: "2 working" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "1 error" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "3 need you" })).toBeInTheDocument();
  await act(async () => useUsage.getState().load());
  expect(screen.getByRole("button", { name: /Open Claude details and account switcher/ })).toHaveTextContent("82%");
});

// S-ST-1, S-ST-2 — P8: C1, C2, C5, C6, C9.
test.each(["vi", "en"] as const)("%s chips size to longest options, with value-only copy and accessible tooltips", async language => {
  setLanguage(language);
  const { api, user } = renderWithApi(<StatusBar />);
  const provider = await screen.findByRole("button", { name: /Claude/ });
  await waitFor(() => expect(provider).toHaveTextContent("82%"));
  expect(provider).toHaveClass("btn", "btn-ghost", "btn-xs", "sbi-provider");
  expect(provider.querySelector("b")).toBeNull();
  expect(provider.querySelectorAll("svg")).toHaveLength(1);
  expect(provider.querySelector("svg")).toHaveAttribute("width", "12");
  expect(provider.querySelector(".provider-track")).toBeInTheDocument();
  expect(provider.lastElementChild).toHaveClass("sbi-percent");
  expect(provider.querySelector(".sbi-percent")).toHaveTextContent("82%");
  expect(provider.querySelector(".provider-track i")).toHaveClass("warn");
  expect(provider).toHaveAccessibleName(language === "vi" ? /gần hết/ : /nearly used up/);
  for (const percent of [0, 79, 80, 94, 95, 99, 100, 1000]) {
    act(() => useUsage.setState({ byKey: { claude: { ...codex(percent), provider: "claude", account_id: "system:claude" } } }));
    expect(provider).toHaveClass("sbi-provider");
    expect(provider.querySelector(".sbi-percent")).toHaveTextContent(`${percent}%`);
    expect(provider.querySelector(".provider-track i")).toHaveClass(percent >= 100 ? "bad" : percent >= 80 ? "warn" : "ok");
  }
  act(() => useUsage.setState({ byKey: { codex: codex(100) } }));
  expect(provider).toHaveClass("sbi-provider", "no-data");
  expect(provider).toHaveTextContent(/^Claude—$/);
  expect(provider.querySelector(".provider-track i")).toBeNull();
  const codexChip = screen.getByRole("button", { name: /Codex/ });
  expect(codexChip).toHaveClass("sbi-provider", "bad");
  expect(codexChip.querySelector(".sbi-percent")).toHaveTextContent("100%");
  const awake = screen.getByRole("button", { name: /thức|Keep awake/ });
  for (const value of language === "vi" ? ["Tự động", "Bật", "Tắt"] : ["Auto", "On", "Off"]) {
    expect(awake).toHaveClass("btn", "btn-ghost", "btn-xs", "sbi-awake");
    expect([...awake.querySelectorAll(".cchip-sizer")].map(sizer => sizer.getAttribute("data-option"))).toEqual(language === "vi" ? ["Giữ máy thức: Tự động", "Giữ máy thức: Bật", "Giữ máy thức: Tắt"] : ["Keep awake: Auto", "Keep awake: On", "Keep awake: Off"]);
    expect(awake).toHaveTextContent(new RegExp(`^${language === "vi" ? "Giữ máy thức" : "Keep awake"}: ${value}$`));
    expect(awake).toHaveAccessibleName(new RegExp(value));
    expect(awake.querySelector("svg")).toBeNull();
    await user.click(awake);
  }
  await act(async () => useSessions.getState().load(api));
  expect(screen.getByRole("button", { name: language === "vi" ? "2 đang chạy" : "2 working" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: language === "vi" ? "1 lỗi" : "1 error" })).toBeInTheDocument();
  expect(document.querySelectorAll(".sbi[title]")).toHaveLength(0);
  expect(document.querySelectorAll(".tooltip-trigger > .sbi")).toHaveLength(4);
  fireEvent.focus(awake);
  expect(await screen.findByRole("tooltip")).toHaveTextContent(awake.getAttribute("aria-label")!);
  expect(css.startsWith("/* @scale-checked */")).toBe(true);
  expect(css).not.toMatch(/\.sbi-provider\s*\{[^}]*\bwidth:/s);
  expect(css).toMatch(/\.sbi-percent\s*\{[^}]*width:\s*4ch/s);
  expect(css).not.toContain("data-language");
  expect(css).not.toMatch(/\.statusbar \.sbi\.static\s*\{[^}]*\bwidth:/s);
  expect(primitivesCss).toMatch(/\.cchip-sizer::after\s*\{[^}]*content:\s*attr\(data-option\)/);
  expect(css).toMatch(/\.statusbar\s*\{[^}]*height:\s*24px/s);
  expect(css).toMatch(/\.statusbar \.sbi\s*\{[^}]*height:\s*auto[^}]*padding:\s*0 8px[^}]*border-radius:\s*0/s);
  expect(css).toMatch(/\.sbi:focus-visible\s*\{[^}]*box-shadow:\s*inset 0 0 0 2px var\(--ring\)/s);
  expect(css).toMatch(/font-variant-numeric:\s*tabular-nums/);
});

// S-ST-1 — P8: one account heading with plan, windows, accessible levels and 4px tracks.
test("usage groups windows by account, shows its plan, and uses the same 80/100 thresholds", async () => {
  const api = new FakeApi();
  api.seed.usage.push({ account_id: "system:claude", provider: "claude", window: "five_hour", used_percent: 95, resets_at: null });
  const { user } = renderWithApi(<StatusBar />, api);
  const chip = await screen.findByRole("button", { name: /tài khoản Claude/ });
  await waitFor(() => expect(chip).toHaveTextContent("95%"));
  expect(chip).toHaveAccessibleName(/gần hết/);
  await user.click(chip);
  const menu = await screen.findByRole("menu");
  expect(menu).toHaveClass("usage-popover");
  expect(await within(menu).findByText("max")).toHaveClass("badge", "badge-outline");
  expect(menu.querySelectorAll(".usage-account")).toHaveLength(1);
  expect(menu.querySelectorAll(".usage-account .ur")).toHaveLength(2);
  const progress = within(menu).getAllByRole("progressbar");
  expect(progress.find(p => p.getAttribute("aria-valuenow") === "95")).toHaveAccessibleName(/5 giờ.*gần hết/);
  expect(progress.find(p => p.getAttribute("aria-valuenow") === "95")?.querySelector("i")).toHaveClass("warn");
  expect(css).toMatch(/\.ub\s*\{[^}]*height:\s*4px/s);
  expect(css).toMatch(/\.usage-popover\s*\{[^}]*width:\s*288px/s);
  expect(css).toMatch(/\.provider-track i\.bad[^}]*var\(--agent-working\)/s);
  expect(css).toMatch(/\.provider-track i\.warn[^}]*var\(--agent-working\)/s);
});

test.each(["vi", "en"] as const)("%s account choices use left-aligned menu rows and sentence-case section labels", async language => {
  setLanguage(language);
  const { user } = renderWithApi(<StatusBar />);
  await user.click(await screen.findByRole("button", { name: /Claude/ }));
  const menu = await screen.findByRole("menu");
  const system = within(menu).getByRole("menuitemradio", { name: language === "vi" ? "Mặc định của hệ thống" : "System default" });
  expect(system).toHaveClass("menu-item");
  expect(system).not.toHaveClass("btn");
  expect(system.firstElementChild).toHaveClass("ck");
  expect(system.querySelector("svg")).toHaveAttribute("width", "15");
  expect(within(menu).getByText(language === "vi" ? "Tài khoản Claude" : "Claude account")).toHaveClass("menu-head");
});

// S-ST-1 — P8: tall popovers stay above the bar and reposition on resize.
test("popover aligns to the clicked chip, clamps to the viewport, and never covers the chip row", async () => {
  const { user } = renderWithApi(<StatusBar />);
  const chip = await screen.findByRole("button", { name: /tài khoản Codex/ });
  const rect = vi.spyOn(chip, "getBoundingClientRect").mockReturnValue(new DOMRect(400, 500, 144, 24));
  const height = vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (this: HTMLElement) {
    return Math.min(700, parseFloat(this.style.maxHeight) || 700);
  });
  const width = vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(288);
  try {
    await user.click(chip);
    const menu = await screen.findByRole("menu");
    expect(menu.style.left).toBe("400px");
    expect(menu.style.maxHeight).toBe("488px");
    expect(parseFloat(menu.style.top) + menu.offsetHeight).toBeLessThanOrEqual(496);
    rect.mockReturnValue(new DOMRect(window.innerWidth - 20, 300, 144, 24));
    fireEvent(window, new Event("resize"));
    expect(menu.style.left).toBe(`${window.innerWidth - 288 - 8}px`);
    expect(menu.style.maxHeight).toBe("288px");
    expect(parseFloat(menu.style.top) + menu.offsetHeight).toBeLessThanOrEqual(296);
    await user.click(document.body);
    expect(screen.queryByRole("menu")).toBeNull();
    expect(chip).toHaveAttribute("aria-expanded", "false");
    expect(chip).toHaveFocus();
  } finally {
    rect.mockRestore(); height.mockRestore(); width.mockRestore();
  }
});

// S-ST-1, S-ST-2 — P8: every interactive chip is reachable in row order.
test("Tab reaches provider and keep-awake chips; Enter opens usage and Escape returns focus", async () => {
  const { user } = renderWithApi(<StatusBar />);
  const claude = await screen.findByRole("button", { name: /tài khoản Claude/ });
  const codexChip = screen.getByRole("button", { name: /tài khoản Codex/ });
  const awake = screen.getByRole("button", { name: /thức/i });
  await user.tab();
  expect(claude).toHaveFocus();
  await user.tab();
  expect(codexChip).toHaveFocus();
  await user.tab();
  expect(awake).toHaveFocus();
  await user.tab({ shift: true });
  await user.keyboard("{Enter}");
  expect(await screen.findByRole("menu")).toBeInTheDocument();
  expect(codexChip).toHaveAttribute("aria-expanded", "true");
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("menu")).toBeNull();
  expect(codexChip).toHaveFocus();
});
