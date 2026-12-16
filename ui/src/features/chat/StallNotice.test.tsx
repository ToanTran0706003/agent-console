// S-RS-7: a chat whose agent has said nothing for 5 minutes says since when, with two ways out; a frozen one says so.
import { act, screen, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import type { Session } from "../../bindings/Session";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { renderWithApi } from "../../test/render";
import { ChatView } from "../../next/ChatView";

const ID = "s-stalled";
// 14:21 on the clock of the machine the tests run on, whatever its time zone
const SINCE = new Date(2026, 10, 27, 14, 21, 0).toISOString();
const TEXT = "Agent chưa phản hồi từ 14:21.";
const FROZEN = "Đã đóng băng: tiến trình của phiên đang tạm dừng. Chọn Chạy tiếp trong Giám sát tiến trình của máy.";

/** s-stalled's chat, its agent silent since 14:21 (or as `change` says). */
async function shown(change: Partial<Session> = { stalled_since: SINCE }) {
  setLanguage("vi");
  const api = new FakeApi();
  Object.assign(api.sessions.find(s => s.id === ID)!, change);
  const view = renderWithApi(<ChatView sessionId={ID} />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
  });
  return { ...view, api };
}
/** The session as the core announces it next. */
const changed = (change: Partial<Session>) => act(() => useSessions.getState().upsert({ ...useSessions.getState().byId[ID]!, ...change }));
const notice = () => screen.queryByText(TEXT)?.parentElement ?? null;

// S-RS-7
test("shows_since_and_two_actions", async () => {
  await shown();
  const bar = notice();
  expect(bar).not.toBeNull();
  expect(bar).toBeVisible();
  expect(within(bar!).getByRole("button", { name: "Dừng" })).toBeVisible();
  expect(within(bar!).getByRole("button", { name: "Khởi động lại" })).toBeVisible();
  // above the message box, in a polite live region
  expect(bar!.closest('[role="status"]')).not.toBeNull();
  const box = screen.getByRole("textbox", { name: /nhắn/i });
  expect(bar!.compareDocumentPosition(box) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});

// S-RS-7
test("stop_calls_session_stop", async () => {
  const { api, user } = await shown();
  const stop = vi.spyOn(api, "sessionStop");
  expect(notice()).not.toBeNull();
  await user.click(within(notice()!).getByRole("button", { name: "Dừng" }));
  expect(stop.mock.calls).toEqual([[ID]]);
});

// S-RS-7
test("restart_calls_session_agent_restart", async () => {
  const { api, user } = await shown();
  const restart = vi.spyOn(api, "sessionAgentRestart");
  expect(notice()).not.toBeNull();
  await user.click(within(notice()!).getByRole("button", { name: "Khởi động lại" }));
  expect(restart.mock.calls).toEqual([[ID]]);
});

// S-RS-7
test("focus_goes_to_the_message_box_when_the_notice_goes", async () => {
  const { user } = await shown();
  within(notice()!).getByRole("button", { name: "Dừng" }).focus();
  await user.keyboard("{Enter}");
  // the core's word that it stopped
  changed({ stalled_since: undefined, state: "waiting_input" });
  expect(notice()).toBeNull();
  expect(document.activeElement).toBe(screen.getByRole("textbox", { name: /nhắn/i }));
});

// S-RS-7
test("hides_when_cleared", async () => {
  await shown();
  expect(notice()).not.toBeNull();
  changed({ stalled_since: undefined });
  expect(notice()).toBeNull();
});

// S-RS-7
test("frozen_banner_in_chat", async () => {
  await shown({ watchdog_frozen: true, stalled_since: undefined });
  const banner = screen.queryByText(FROZEN);
  expect(banner).not.toBeNull();
  expect(banner).toBeVisible();
  expect(banner!.closest('[role="status"]')).not.toBeNull();
  const box = screen.getByRole("textbox", { name: /nhắn/i });
  expect(banner!.compareDocumentPosition(box) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  changed({ watchdog_frozen: undefined });
  expect(screen.queryByText(FROZEN)).toBeNull();
});

// S-RS-7
test("announced_once", async () => {
  await shown();
  expect(notice()).not.toBeNull();
  const region = notice()!.closest('[role="status"]')!;
  // the session changes in other ways while its agent stays silent: nothing in the live region is written again
  const observer = new MutationObserver(() => undefined);
  observer.observe(region, { childList: true, subtree: true, characterData: true, attributes: true });
  changed({ updated_at: new Date().toISOString(), title: "Chuyển dữ liệu cũ sang bảng mới" });
  expect(observer.takeRecords()).toEqual([]);
  observer.disconnect();
  expect(screen.getAllByText(TEXT)).toHaveLength(1);
});
