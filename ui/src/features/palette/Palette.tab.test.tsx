import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { shareWorkspace } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { Palette } from "./Palette";

// Use the same palette the title bar and Ctrl+K mount.
async function setup(api = new FakeApi(), ...tabs: string[]) {
  shareWorkspace(api, api.sessions.map(session => session.id)); // the open tabs are one workspace's (M28-T07)
  const result = renderWithApi(<Palette />, api);
  await act(async () => {
    setLanguage("vi");
    useSettings.getState().set(api.seed.settings);
    await useSessions.getState().load(api);
    for (const id of tabs) {
      useUi.getState().openSession(id);
      await new Promise(resolve => setTimeout(resolve, 0)); // the core's answer places the tab
    }
    useUi.getState().setPaletteOpen(true, "tab");
  });
  return result;
}

const query = (value: string) => fireEvent.change(screen.getByRole("combobox"), { target: { value } });
const enter = () => fireEvent.keyDown(screen.getByRole("combobox"), { key: "Enter" });

// S-SH-6
test("an_open_tab_is_preferred_to_a_duplicate_row", async () => {
  await setup(new FakeApi(), "s-run", "s-a1");
  query("toi uu truy van");
  const result = screen.getAllByRole("option", { name: /^Tối ưu truy vấn/ });
  expect(result).toHaveLength(1);
  expect(within(screen.getByRole("group", { name: "Phiên đang mở" })).getByRole("option")).toBe(result[0]);
  enter();
  expect(useUi.getState().currentSessionId).toBe("s-run");
  expect(useTabs.getState().tabs).toEqual(["s-run", "s-a1"]);
});

// S-SH-6
test("enter_on_a_session_without_a_tab_opens_it_and_its_tab", async () => {
  await setup(new FakeApi(), "s-a1");
  const branch = useSessions.getState().byId["s-run"]!.worktree!.branch;
  query(branch);
  expect(screen.queryByRole("option", { name: /^Tối ưu truy vấn/ })).toBeNull();
  query("toi uu truy van");
  expect(screen.getByRole("option", { name: /^Tối ưu truy vấn/ })).toHaveAttribute("aria-selected", "true");
  enter();
  expect(useUi.getState().currentSessionId).toBe("s-run");
  await waitFor(() => expect(useTabs.getState().tabs).toEqual(["s-a1", "s-run"]));
  expect(screen.queryByRole("combobox")).toBeNull();
});

// S-SH-6
test.each([
  ["Phiên Claude mới", "claude"],
  ["Phiên Codex mới", "codex"],
  ["Terminal mới", "blank"],
])("agent_rows_open_create_with_the_agent_and_the_project (%s)", async (label, agent) => {
  await setup(new FakeApi(), "s-perm");
  fireEvent.click(screen.getByRole("option", { name: label }));
  expect(useUi.getState().createDialog).toMatchObject({ open: true, projectId: "b", agent });
  expect(screen.queryByRole("combobox")).toBeNull();
});

// S-SH-6
test("files_of_the_open_session_open_the_viewer", async () => {
  const api = new FakeApi();
  const path = "src/queries/orders.sql";
  api.seed.filesBySession["s-run"] = { [path]: "select *" };
  api.seed.settings.usage.session_search = true;
  await setup(api, "s-run");
  const find = vi.spyOn(api, "filesFind");
  vi.useFakeTimers();
  try {
    query("ord");
    await act(() => vi.advanceTimersByTimeAsync(50));
    query("orders");
    await act(() => vi.advanceTimersByTimeAsync(99));
    expect(find).not.toHaveBeenCalled();
    await act(() => vi.advanceTimersByTimeAsync(1));
    expect(find.mock.calls).toEqual([["s-run", "orders"]]);
    await act(() => vi.advanceTimersByTimeAsync(250));
    expect(api.calls.filter(call => call.name === "sessionSearch")).toEqual([]);
    expect(screen.getByRole("option", { name: "orders.sql · src/queries" })).toBeInTheDocument();
    enter();
    expect(useUi.getState().viewer).toEqual({ kind: "file", sessionId: "s-run", path });
    expect(screen.queryByRole("combobox")).toBeNull();
  } finally {
    vi.useRealTimers();
  }
});

// S-SH-6
test("empty_query_shows_recent_sessions_without_a_tab_then_the_agents", async () => {
  await setup(new FakeApi(), "s-run");
  const rows = screen.getAllByRole("option");
  expect(rows.map(row => row.querySelector("b")?.textContent)).toEqual([
    "oarfish", "Đẩy nhánh lên remote", "Chuyển dữ liệu cũ", "Phiên Claude mới", "Phiên Codex mới", "Terminal mới", "Phiên mới...",
  ]);
  fireEvent.click(rows.at(-1)!);
  expect(useUi.getState().createDialog).toEqual({ open: true, projectId: "a" });
});

// S-SH-6
test("the_new_tab_palette_action_switches_to_the_omnibox", async () => {
  renderWithApi(<Palette />);
  act(() => useUi.getState().setPaletteOpen(true));
  query("tab moi");
  const action = screen.getByRole("option", { name: "Tab mới · Thao tác" });
  fireEvent.click(action);
  const input = screen.getByPlaceholderText("Tìm tab, phiên, tệp, agent...");
  expect(input).toHaveValue("");
  expect(input).toHaveFocus();
});

// S-SH-7: the palette cannot bypass the unpin-first rule.
test("the_palette_hides_close_tab_for_a_pinned_tab", async () => {
  const api = new FakeApi();
  renderWithApi(<Palette />, api);
  await act(async () => {
    await useSessions.getState().load(api);
    useUi.getState().openSession("s-run");
    useUi.getState().setPaletteOpen(true);
  });
  query("dong tab");
  expect(screen.getByRole("option", { name: "Đóng tab · Thao tác" })).toBeInTheDocument();
  act(() => useTabs.getState().pin("s-run", true));
  expect(screen.queryByRole("option", { name: "Đóng tab · Thao tác" })).toBeNull();
});
