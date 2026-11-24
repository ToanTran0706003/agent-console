import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { useEffect } from "react";
import { beforeEach, expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useProjects } from "../../state/projects";
import { subscribeSessions, useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { Announcer } from "../../ui/announce";
import { Flash } from "../../ui/flash";
import { Sidebar } from "./Sidebar";

beforeEach(() => setLanguage("vi"));

async function setup(api = new FakeApi()) {
  function TestSidebar() {
    useEffect(() => subscribeSessions(api), []);
    return <><Sidebar /><Flash /><Announcer /></>;
  }
  const r = renderWithApi(<TestSidebar />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useSessions.getState().load(api)]);
    useUi.setState({ openProjects: new Set(["a", "b", "c"]) });
  });
  return r;
}

const card = (id: string) => document.querySelector<HTMLButtonElement>(`button[data-session-id="${id}"]`)!;
const selected = () => screen.queryAllByRole("button", { pressed: true }).flatMap(el => el.dataset.sessionId ? [el.dataset.sessionId] : []);
const button = (name: string) => screen.getByRole("button", { name });

// S-SE-10
test.each([true, false])("S-SE-10 bulk Sleep confirms only if a selected agent is busy (%s)", async busy => {
  const { api, user } = await setup();
  setLanguage("en");
  const settings = await api.settingsGet();
  settings.general.confirm_close_running = true;
  act(() => useSettings.getState().set(settings));
  // Idle agents can sleep without stopping an in-flight turn.
  if (!busy) act(() => {
    for (const id of ["s-run", "s-sleep"]) {
      useSessions.getState().upsert({ ...api.sessions.find(s => s.id === id)!, state: "waiting_input" });
    }
  });
  fireEvent.click(card("s-run"), { ctrlKey: true });
  fireEvent.click(card("s-sleep"), { ctrlKey: true });
  if (!busy) expect(button("Sleep")).toBeEnabled();
  await user.click(button("Sleep"));
  if (busy) {
    expect(screen.getByRole("dialog")).toHaveTextContent("1 running agent");
    expect(api.calls.filter(c => c.name === "sessionSleep")).toHaveLength(0);
    await user.click(button("Cancel"));
    expect(api.calls.filter(c => c.name === "sessionSleep")).toHaveLength(0);
    await user.click(button("Sleep"));
    await user.click(button("Stop and sleep"));
    expect(api.calls.filter(c => c.name === "sessionSleep")).toHaveLength(1);
  } else {
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() => expect(api.calls.filter(c => c.name === "sessionSleep").map(c => c.args)).toEqual([["s-run"], ["s-sleep"]]));
  }
});

// S-SE-10
test("S-SE-10 bulk Sleep skips confirmation when the setting is off", async () => {
  const { api, user } = await setup();
  const settings = await api.settingsGet();
  settings.general.confirm_close_running = false;
  act(() => useSettings.getState().set(settings));
  fireEvent.click(card("s-run"), { ctrlKey: true });
  await user.click(button("Cho ngủ"));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(api.calls).toContainEqual({ name: "sessionSleep", args: ["s-run"] });
});

// S-SB-11
test("Ctrl toggles, Shift uses sidebar order, plain click opens, and Space and Esc manage selection", async () => {
  const { user } = await setup();
  await user.keyboard("{Control>}");
  await user.click(card("s-a1"));
  expect(selected()).toEqual(["s-a1"]);
  expect(useUi.getState().currentSessionId).toBeNull();
  await user.click(card("s-a1"));
  await user.keyboard("{/Control}{Shift>}");
  expect(selected()).toEqual([]);
  await user.click(card("s-run"));
  await user.keyboard("{/Shift}");
  expect(selected()).toEqual(["s-a1", "s-a2", "s-run"]);
  await user.click(card("s-a2"));
  expect(selected()).toEqual([]);
  expect(useUi.getState().currentSessionId).toBe("s-a2");
  await user.keyboard("{Shift>}");
  await user.click(card("s-run"));
  await user.keyboard("{/Shift}");
  expect(selected()).toEqual(["s-a2", "s-run"]);
  await user.keyboard(" ");
  expect(selected()).toEqual(["s-a2"]);
  await user.keyboard("{Escape}");
  expect(selected()).toEqual([]);
});

// S-SB-11
test.each(["term-host", "xterm"])("Escape inside .%s belongs to the terminal", async className => {
  const { container } = await setup();
  fireEvent.click(card("s-a1"), { ctrlKey: true });
  const terminal = document.createElement("div");
  const input = document.createElement("textarea");
  terminal.className = className;
  terminal.append(input);
  container.append(terminal);
  input.focus();
  const event = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
  const received = { escape: false };
  input.addEventListener("keydown", () => { received.escape = true; });
  fireEvent(input, event);
  expect(event.defaultPrevented).toBe(false);
  expect(received.escape).toBe(true);
  expect(selected()).toEqual(["s-a1"]);
});

// S-SB-11
test("keyboard activation of Clear selection returns focus to the filter", async () => {
  const { user } = await setup();
  fireEvent.click(card("s-a1"), { ctrlKey: true });
  button("Bỏ chọn").focus();
  await user.keyboard("{Enter}");
  expect(selected()).toEqual([]);
  expect(document.activeElement).toBe(screen.getByRole("searchbox", { name: "Lọc phiên…" }));
});

// S-SB-11
test("a selected session exposes pressed state on its named button", async () => {
  await setup();
  const name = card("s-a1").getAttribute("aria-label")!;
  fireEvent.click(screen.getByRole("button", { name, pressed: false }), { ctrlKey: true });
  expect(screen.getByRole("button", { name, pressed: true })).not.toHaveAttribute("aria-selected");
});

// S-SB-11
test("Shift starts from the clicked copy of a pinned card repeated inside its project", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-sleep")!.pinned = true;
  api.seed.settings.appearance.show_pinned_in_groups = true;
  const { user } = await setup(api);
  const settings = await api.settingsGet();
  act(() => useSettings.getState().set(settings));
  const copies = document.querySelectorAll<HTMLButtonElement>('button[data-session-id="s-a1"]');
  expect(copies).toHaveLength(2);
  await user.keyboard("{Control>}");
  await user.click(copies[1]!);
  await user.keyboard("{/Control}{Shift>}");
  await user.click(card("s-run"));
  await user.keyboard("{/Shift}");
  expect(selected()).toEqual(["s-a1", "s-a1", "s-a2", "s-run"]);
});

// S-SB-11
test.each([false, true])("bulk sleep skips sleeping sessions and flashes once (failure: %s)", async fail => {
  const { api, user, container } = await setup();
  if (fail) api.failNext("sessionSleep", "[session_busy] Session is busy");
  await user.keyboard("{Control>}");
  await user.click(card("s-run"));
  await user.click(card("s-wait"));
  await user.keyboard("{/Control}");
  expect(within(screen.getByRole("navigation")).getByText("Đã chọn 2 phiên")).toBeVisible();
  expect(container.querySelector("[data-selection-announcer]")).toHaveTextContent("Đã chọn 2 phiên");
  await user.keyboard("{Control>}");
  await user.click(card("s-sleep"));
  await user.keyboard("{/Control}");
  await user.click(button("Cho ngủ"));
  await user.click(button("Dừng và cho ngủ"));
  const message = fail ? "Không làm được với 1 phiên: Phiên đang bận" : "Đã cho ngủ 2 phiên";
  expect(await screen.findByText(message)).toBeVisible();
  if (fail) {
    const notice = within(screen.getByRole("alert"));
    await user.click(notice.getByText("Chi tiết", { selector: "summary" }));
    expect(notice.getByText("Session is busy")).toBeVisible();
  }
  expect(document.querySelectorAll(".flash")).toHaveLength(1);
  expect(api.calls.filter(c => c.name === "sessionSleep").map(c => c.args)).toEqual([["s-run"], ["s-wait"]]);
  expect(selected()).toEqual(["s-sleep"]);
});

// S-SB-11
test("bulk sleep keeps a session selected while its request is pending", async () => {
  const api = new FakeApi();
  const sleep = api.sessionSleep.bind(api);
  let complete!: () => void;
  const pending = new Promise<void>(resolve => { complete = resolve; });
  api.sessionSleep = async id => { await pending; return sleep(id); };
  const { user } = await setup(api);
  fireEvent.click(card("s-run"), { ctrlKey: true });
  await user.click(button("Cho ngủ"));
  await user.click(button("Dừng và cho ngủ"));
  fireEvent.click(card("s-wait"), { ctrlKey: true });
  expect(selected()).toEqual(["s-run", "s-wait"]);
  await act(async () => complete());
  expect(selected()).toEqual(["s-wait"]);
});

// S-SB-11
test("bulk delete gives Escape to the dialog, cancels without deleting, and passes the branch choice", async () => {
  const { api, user } = await setup();
  await user.keyboard("{Control>}");
  await user.click(card("s-a1"));
  await user.click(card("s-a2"));
  await user.keyboard("{/Control}");
  await user.click(button("Xoá…"));
  expect(screen.getAllByRole("dialog")).toHaveLength(1);
  for (const id of ["s-a1", "s-a2"]) expect(within(screen.getByRole("dialog")).getByText(api.sessions.find(s => s.id === id)!.title)).toBeVisible();
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(selected()).toEqual(["s-a1", "s-a2"]);
  await user.click(button("Xoá…"));
  await user.click(button("Huỷ"));
  expect(api.calls.filter(c => c.name === "sessionDelete")).toEqual([]);
  await user.click(button("Xoá…"));
  await user.click(screen.getByRole("checkbox"));
  await user.click(button("Xoá 2 phiên"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(api.calls.filter(c => c.name === "sessionDelete").map(c => c.args)).toEqual([["s-a1", true], ["s-a2", true]]);
  expect(selected()).toEqual([]);
});

// S-SB-11
test("successful bulk delete returns focus to the filter", async () => {
  const { user } = await setup();
  fireEvent.click(card("s-a1"), { ctrlKey: true });
  await user.click(button("Xoá…"));
  await user.click(button("Xoá 1 phiên"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(document.activeElement).toBe(screen.getByRole("searchbox", { name: "Lọc phiên…" }));
});

// S-SB-11
test("bulk delete keeps a session selected while its request is pending", async () => {
  const api = new FakeApi();
  const remove = api.sessionDelete.bind(api);
  let complete!: () => void;
  const pending = new Promise<void>(resolve => { complete = resolve; });
  api.sessionDelete = async (id, branch) => { await pending; return remove(id, branch); };
  const { user } = await setup(api);
  fireEvent.click(card("s-a1"), { ctrlKey: true });
  await user.click(button("Xoá…"));
  await user.click(button("Xoá 1 phiên"));
  act(() => useUi.getState().toggleSelected("s-run"));
  await act(async () => complete());
  expect(selected()).toEqual(["s-run"]);
});

// S-SB-11
test("bulk mark read skips read sessions and drops sessions deleted elsewhere", async () => {
  const { api, user } = await setup();
  await user.keyboard("{Control>}");
  for (const id of ["s-run", "s-wait", "s-a2"]) await user.click(card(id));
  await user.keyboard("{/Control}");
  await act(() => api.sessionDelete("s-a2", false));
  expect(selected()).toEqual(["s-run", "s-wait"]);
  await user.click(button("Đánh dấu đã đọc"));
  expect(await screen.findByText("Đã đánh dấu 1 phiên là đã đọc")).toBeVisible();
  expect(api.calls.filter(c => c.name === "sessionMarkRead").map(c => c.args)).toEqual([["s-wait"]]);
  expect(selected()).toEqual(["s-run"]);
});

// S-SB-11
test("filter matches title, full branch and ticket across accents and hides empty projects", async () => {
  const api = new FakeApi();
  const session = api.sessions.find(s => s.id === "s-a1")!;
  session.worktree!.branch = "fix/Đơn-Hàng";
  session.ticket = "PAY-227";
  const { user } = await setup(api);
  await user.click(screen.getByRole("button", { name: /^Project B/ }));
  const filter = screen.getByRole("searchbox", { name: "Lọc phiên…" });
  await user.type(filter, "LAM TRON");
  expect(card("s-wait")).toBeVisible();
  expect(card("s-run")).toBeNull();
  expect(screen.queryByRole("button", { name: /^Project A/ })).toBeNull();
  await user.clear(filter);
  await user.type(filter, "fix/don-hang");
  expect(card("s-a1")).toBeVisible();
  await user.clear(filter);
  await user.type(filter, "pay-227");
  expect(card("s-a1")).toBeVisible();
  await user.type(filter, "x");
  expect(screen.getByText("Không có phiên nào khớp")).toBeVisible();
  await user.keyboard("{Escape}");
  expect(filter).toHaveValue("");
  expect(card("s-run")).toBeVisible();
  expect(card("s-wait")).toBeNull();
  await user.type(filter, "pay-227");
  await user.click(button("Xoá bộ lọc"));
  expect(filter).toHaveFocus();
  expect(filter).toHaveValue("");
});
