import { act, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { TranscriptItem } from "../../bindings/TranscriptItem";
import { setLanguage } from "../../i18n";
import { renderWithApi } from "../../test/render";
import { PermissionCard } from "./PermissionCard";

beforeEach(() => setLanguage("en"));
afterEach(() => vi.useRealTimers());
const request = (): TranscriptItem => ({ seq: 1, at: new Date(Date.now() - 12000).toISOString(), event: {
  type: "permission_requested", request_id: "req-look08", tool: "Bash", input: { command: "psql -d shop_dev" },
  reason: "Inspect the query plan", deadline: new Date(Date.now() + 48000).toISOString(),
  choices: [{ type: "allow_always" }, { type: "deny", reason: null }],
} });

// S-CH-7: non-command tools are used; shell commands are run.
test.each([["Bash", { command: "echo hello" }, "wants to run"], ["Edit", { file_path: "note.txt" }, "wants to use"]])(
  "permission_header_describes_%s", async (tool, input, wording) => {
    const item = request();
    if (item.event.type !== "permission_requested") throw new Error("wrong fixture");
    item.event.tool = tool as string;
    item.event.input = input;
    const { container } = renderWithApi(<PermissionCard sessionId="s-perm" request={item} />);
    await act(async () => {});
    expect(container.querySelector(".ph")).toHaveTextContent(wording as string);
  });

// S-VI-5, S-CH-7
test("permission_card_keeps_keys_reason_countdown", async () => {
  const { container } = renderWithApi(<PermissionCard sessionId="s-perm" request={request()} />);
  await act(async () => {});
  const header = container.querySelector(".ph");
  expect(header).toContainElement(screen.getByRole("timer"));
  expect(header?.querySelector('.state-glyph[data-visual="attention"]')).not.toBeNull();
  expect(screen.getByRole("button", { name: /^Allow A/ })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^Deny D/ })).toBeInTheDocument();
  expect(screen.getByRole("textbox", { name: /Reason/ })).toBeInTheDocument();
  expect(screen.getByText(/Inspect the query plan/)).toBeInTheDocument();
  expect(screen.getAllByRole("button").filter(b => b.dataset.permissionAction === "deny")).toHaveLength(1);
});

// S-VI-9, S-CH-7
test("countdown_bar_tracks_time_left", async () => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date("2026-11-30T08:00:00Z"));
  const { container } = renderWithApi(<PermissionCard sessionId="s-perm" request={request()} />);
  await act(async () => {});
  expect(container.querySelector(".pcd-fill rect")).toHaveAttribute("width", "80");
  await act(async () => { await vi.advanceTimersByTimeAsync(12000); });
  expect(container.querySelector(".pcd-fill rect")).toHaveAttribute("width", "60");
  expect(screen.getByRole("timer")).toHaveTextContent("0:36");
});

// S-VI-3, S-CH-7
test("answered_permission_is_one_line", () => {
  const resolved: TranscriptItem = { seq: 2, at: "2026-11-30T08:00:01Z", event: {
    type: "permission_resolved", request_id: "req-look08", decision: { type: "allow" }, auto: false, app_closed: false,
  } };
  const { container } = renderWithApi(<PermissionCard sessionId="s-perm" request={request()} resolved={resolved} />);
  const line = container.querySelector(".tr-sys");
  expect(line).toHaveTextContent(/Allowed by you · Bash · psql -d shop_dev/);
  expect(line?.querySelector('.state-glyph[data-visual="done"]')).not.toBeNull();
  expect(within(container).queryByRole("textbox")).toBeNull();
});
