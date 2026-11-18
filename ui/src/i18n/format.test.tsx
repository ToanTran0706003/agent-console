import { act, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import * as i18n from "./index";
import { ContextChip } from "../features/chat/AgentControls";
import { SettingsPage } from "../features/settings/SettingsPage";
import { FakeApi } from "../ipc/fake";
import { renderWithApi } from "../test/render";
import { useUi } from "../state/ui";
import { formatSize } from "../features/files/tree";
import { formatReset } from "../features/statusbar/chips";

afterEach(() => vi.restoreAllMocks());

// S-SE-8
test.each([
  ["vi-VN", "vi", "Hiện thêm 4.976 phiên", "4,0 KB", "đang đặt lại"],
  ["en-US", "en", "Show 4,976 more sessions", "4.0 KB", "resetting"],
] as const)("System supplies only a resolved language to formatters, files and chips (%s)", (locale, expected, count, size, reset) => {
  vi.spyOn(navigator, "language", "get").mockReturnValue(locale);
  i18n.setLanguage("system");
  const language = useUi.getState().language;
  expect(language).toBe(expected);
  expect(i18n.t("grid.more", { n: 4976 })).toBe(count);
  expect(formatSize(4096, language)).toBe(size);
  expect(formatReset("2026-01-01T00:00:00Z", new Date("2026-01-02T00:00:00Z"), language)).toBe(reset);
});

// S-GL-1
test.each([
  ["vi", "Hiện thêm 4.976 phiên"],
  ["en", "Show 4,976 more sessions"],
] as const)("%s groups numeric quantities", (language, expected) => {
  i18n.setLanguage(language);
  expect(i18n.t("grid.more", { n: 4976 })).toBe(expected);
});

// S-GL-1
test.each([
  ["en", "Show 1 more session"],
  ["vi", "Hiện thêm 1 phiên"],
] as const)("%s selects the singular session copy", (language, expected) => {
  i18n.setLanguage(language);
  expect(i18n.t("grid.more", { n: 1 })).toBe(expected);
});

// S-GL-1
test.each([
  ["en", 1, "1 line"],
  ["en", 10000, "10,000 lines"],
  ["vi", 10000, "10.000 dòng"],
] as const)("%s formats %s lines", (language, count, expected) => {
  i18n.setLanguage(language);
  expect(i18n.t("settings.t.lines", { count })).toBe(expected);
});

// S-GL-1
test.each(["vi", "en"] as const)("%s preserves string exit codes", language => {
  i18n.setLanguage(language);
  expect(i18n.t("terminal.exitedCode", { code: "3221225786" })).toContain("3221225786");
});

// S-GL-1
test.each([["vi", "0,12 US$"], ["en", "$0.12"]] as const)("%s formats the context cost", (language, expected) => {
  i18n.setLanguage(language);
  const api = new FakeApi();
  const session = { ...api.sessions.find(s => s.id === "s-wait")!, cost_usd: 0.1234,
    context_usage: { used_tokens: 45231, max_tokens: 200000, percent: 23 } };
  renderWithApi(<ContextChip session={session} />, api);
  act(() => screen.getByRole("button").focus());
  expect(screen.getByRole("tooltip")).toHaveTextContent(expected);
  expect(screen.getByRole("tooltip")).toHaveTextContent(language === "vi" ? "45.231 / 200.000" : "45,231 / 200,000");
});

// S-GL-1
test("formats local date-time and preserves invalid input", () => {
  expect(i18n.formatDateTime("2026-11-18T09:05:00")).toBe("18/11/2026 09:05");
  expect(i18n.formatDateTime("invalid date")).toBe("invalid date");
});

// S-GL-1
test.each(["vi", "en"] as const)("%s uses the shared terminal date-time format", async language => {
  i18n.setLanguage(language);
  const api = new FakeApi();
  vi.spyOn(api, "ptyList").mockResolvedValue([{ id: "terminal", title: "Terminal", pid: 123,
    started_at: "2026-11-18T09:05:00" }]);
  renderWithApi(<SettingsPage initialSection="terminal" />, api);
  const time = await screen.findByText("18/11/2026 09:05");
  expect(time.tagName).toBe("TIME");
  expect(time).toHaveAttribute("dateTime", "2026-11-18T09:05:00");
});
