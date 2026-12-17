import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { FakeApi } from "../ipc/fake";
import { useSessions } from "../state/sessions";
import { useTabs } from "../state/tabs";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";
import App from "./App";

// S-SH-4, S-DT-3, S-DT-7 (M28-T08): files and diffs open as tabs of their session's workspace.

const README = { kind: "file", sessionId: "s-run", path: "README.md" } as const;
const REPORT = { kind: "diff", sessionId: "s-run", group: "changes", path: "src/queries/report.sql" } as const;
const SESSION = "Tối ưu truy vấn · Claude Code";
/** The strip as drawn: each tab's accessible name. */
const strip = () => screen.queryAllByRole("tab").map(tab => tab.getAttribute("aria-label"));
const selected = () => screen.queryAllByRole("tab").find(tab => tab.getAttribute("aria-selected") === "true")?.getAttribute("aria-label") ?? null;
const tab = (name: string) => screen.getByRole("tab", { name });
const card = (id: string) => document.querySelector<HTMLButtonElement>(`nav.sidebar button[data-session-id="${id}"]`)!;
const ctrlW = () => fireEvent.keyDown(window, { key: "w", code: "KeyW", ctrlKey: true });
/** The calls that end or start a session's process. */
const processCalls = (api: FakeApi) => api.calls.filter(call => /^session(Sleep|Wake|Restart)$/.test(call.name)).map(call => call.name);

async function ready(api = new FakeApi()) {
  renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  await waitFor(() => expect(useTabs.getState().loadState).toBe("ready"));
  return api;
}

/** s-run open, then its README and its report's diff, each as a tab. */
async function withFileTabs(api?: FakeApi) {
  const fake = await ready(api);
  act(() => useUi.getState().openSession("s-run"));
  await waitFor(() => expect(strip()).toEqual([SESSION]));
  act(() => useUi.getState().openViewer(README));
  await waitFor(() => expect(selected()).toBe("Tệp README.md"));
  act(() => useUi.getState().openViewer(REPORT));
  await waitFor(() => expect(selected()).toBe("Diff của src/queries/report.sql"));
  return fake;
}

// S-DT-3, S-DT-7: each opens a tab of the workspace with its own glyph, the file's name, and no agent state; it shows in the main area
test("a_file_and_a_diff_open_as_tabs_of_the_workspace", async () => {
  await withFileTabs();
  expect(strip()).toEqual([SESSION, "Tệp README.md", "Diff của src/queries/report.sql"]);
  expect(await screen.findByRole("region", { name: "Diff của src/queries/report.sql" })).toBeInTheDocument();
  const diff = tab("Diff của src/queries/report.sql");
  expect(diff).toHaveTextContent("report.sql");
  expect(diff.querySelector(".state-glyph")).toBeNull();
  expect(tab("Tệp README.md").querySelector(".state-glyph")).toBeNull();
  fireEvent.click(tab("Tệp README.md"));
  expect(await screen.findByRole("region", { name: "Nội dung của README.md" })).toBeInTheDocument();
  expect(selected()).toBe("Tệp README.md");
  // the session's own tab is the way back to the chat; the file tabs stay
  fireEvent.click(tab(SESSION));
  expect(await screen.findByTestId("chat-body")).toBeInTheDocument();
  expect(selected()).toBe(SESSION);
  expect(strip()).toEqual([SESSION, "Tệp README.md", "Diff của src/queries/report.sql"]);
});

// S-SB-6, S-SH-4: the card returns to the file tab that was active before leaving the workspace.
test("card_click_opens_the_workspace_at_its_last_active_tab", async () => {
  await withFileTabs();
  fireEvent.click(tab("Tệp README.md"));
  await waitFor(() => expect(selected()).toBe("Tệp README.md"));
  fireEvent.click(card("s-a1"));
  await waitFor(() => expect(strip()).toEqual(["Sửa lỗi đơn hàng · Claude Code"]));
  fireEvent.click(card("s-run"));
  await waitFor(() => expect(strip()).toEqual([SESSION, "Tệp README.md", "Diff của src/queries/report.sql"]));
  expect(selected()).toBe("Tệp README.md");
  expect(await screen.findByRole("region", { name: "Nội dung của README.md" })).toBeInTheDocument();
});

// S-SB-6, S-SH-4: a workspace with no tabs starts on the clicked session's own tab.
test("card_click_on_a_session_without_tabs_opens_its_own_tab", async () => {
  await withFileTabs();
  fireEvent.click(card("s-a1"));
  await waitFor(() => expect(strip()).toEqual(["Sửa lỗi đơn hàng · Claude Code"]));
  expect(selected()).toBe("Sửa lỗi đơn hàng · Claude Code");
  expect(await screen.findByTestId("chat-body")).toBeInTheDocument();
});

// S-GL-4: Ctrl W closes the file or diff tab on screen and shows the tab used before it; it never closes a session tab
test("ctrl_w_closes_the_file_tab_on_screen_and_never_a_session_tab", async () => {
  const api = await withFileTabs();
  fireEvent.click(tab("Tệp README.md"));
  await waitFor(() => expect(selected()).toBe("Tệp README.md"));
  ctrlW();
  await waitFor(() => expect(strip()).toEqual([SESSION, "Diff của src/queries/report.sql"]));
  expect(selected()).toBe("Diff của src/queries/report.sql");
  fireEvent.click(tab(SESSION));
  ctrlW();
  expect(strip()).toEqual([SESSION, "Diff của src/queries/report.sql"]);
  expect(useUi.getState()).toMatchObject({ currentSessionId: "s-run", viewer: null });
  expect(processCalls(api)).toEqual([]);
});

// S-SH-4, S-SH-7: the × and the menu's "Đóng tab" close a file tab and sleep nothing; the menu has no session-only item
test("the_x_and_the_menu_close_a_file_tab_without_sleeping", async () => {
  const api = await withFileTabs();
  fireEvent.click(tab("Diff của src/queries/report.sql").querySelector(".session-tab-close")!);
  await waitFor(() => expect(strip()).toEqual([SESSION, "Tệp README.md"]));
  expect(selected()).toBe("Tệp README.md");
  fireEvent.contextMenu(tab("Tệp README.md"));
  const menu = await screen.findByRole("menu");
  expect(within(menu).queryByRole("menuitem", { name: "Hiện trong thanh bên" })).toBeNull();
  expect(within(menu).queryByRole("menuitem", { name: "Đóng các tab khác" })).toBeNull();
  fireEvent.click(within(menu).getByRole("menuitem", { name: "Đóng tab" }));
  await waitFor(() => expect(strip()).toEqual([SESSION]));
  expect(selected()).toBe(SESSION);
  expect(processCalls(api)).toEqual([]);
});

// S-SH-4, S-DT-7: a restart reopens the file tab that was active; a file that is gone shows the read error, nothing breaks
test("a_restart_reopens_a_file_tab_and_a_gone_file_shows_its_error", async () => {
  const api = new FakeApi();
  await api.tabsOpen({ session_id: "s-run", kind: "session", target: null });
  await api.tabsOpen({ session_id: "s-run", kind: "file", target: "README.md" });
  await api.tabsOpen({ session_id: "s-run", kind: "file", target: "gone.txt" });
  await ready(api);
  await waitFor(() => expect(selected()).toBe("Tệp gone.txt"));
  expect(strip()).toEqual([SESSION, "Tệp README.md", "Tệp gone.txt"]);
  expect(await screen.findByText("Không đọc được tệp")).toBeInTheDocument();
  expect(processCalls(api)).toEqual([]);
});
