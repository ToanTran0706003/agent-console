import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import App from "../../app/App";
import type { Session } from "../../bindings/Session";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { Flash } from "../../ui/flash";
import { DeleteSessionDialog } from "./DeleteSessionDialog";
import { EditDetails } from "./EditDetails";
import { SessionMenu } from "./SessionMenu";
import { Sidebar } from "./Sidebar";

const open = async (s = mkSession({ id: "s1", title: "T", cwd: "C:\\wt\\t", worktree: mkWorktree({ branch: "me/t" }) }), onClose = vi.fn()) => {
  const r = renderWithApi(
    <>
      <SessionMenu session={s} x={10} y={10} onClose={onClose} />
      <Flash />
    </>,
  );
  return { ...r, s, onClose };
};
const labels = () => [...document.querySelectorAll('[role^="menuitem"]')].map(i => i.textContent);

// S-SB-7
test("items in order", async () => {
  await open();
  expect(screen.getByRole("menu", { name: "T" })).toBeInTheDocument();
  expect(labels()).toEqual([
    "Đánh dấu chưa đọc",
    "Sửa chi tiết…",
    "Ghim",
    "Cần làm",
    "Đang chạy",
    "Đang review",
    "Xong",
    "Mở trong VS Code",
    "Sao chép đường dẫn",
    "Sao chép tên nhánh",
    "Phiên con mới…",
    "Cho ngủ",
    "Xoá…",
  ]);
  expect(screen.getByText("Chuyển trạng thái")).toBeInTheDocument();
  expect(screen.getByRole("menuitem", { name: "Xoá…" }).className).toMatch(/danger/);
});

/** The label of the open menu's Sleep or Wake item, or `null` when it has neither. */
const sleepWakeLabel = () => {
  const names = ["Cho ngủ", "Đánh thức", "Sleep", "Wake"];
  return names.find(n => screen.queryByRole("menuitem", { name: n })) ?? null;
};

// S-SB-7
test("sleep_wake_item_follows_state", async () => {
  const cases: [Session["state"], string | null][] = [
    ["starting", "Cho ngủ"],
    ["working", "Cho ngủ"],
    ["needs_permission", "Cho ngủ"],
    ["waiting_input", "Cho ngủ"],
    ["sleeping", "Đánh thức"],
    ["exited", "Đánh thức"],
    ["error", null],
    ["done", null],
  ];
  for (const [state, label] of cases) {
    const { unmount } = await open(mkSession({ id: "s1", state }));
    expect(sleepWakeLabel(), state).toBe(label);
    unmount();
  }
});

// S-SE-10: waiting for input has no turn in flight.
test("Sleep and Wake call the api for the session, in English too", async () => {
  const sleeping = await open(mkSession({ id: "s1", state: "waiting_input" }));
  await sleeping.user.click(screen.getByRole("menuitem", { name: "Cho ngủ" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(sleeping.api.calls.at(-1)).toEqual({ name: "sessionSleep", args: ["s1"] });
  expect(sleeping.onClose).toHaveBeenCalled();
  sleeping.unmount();
  setLanguage("en");
  const waking = await open(mkSession({ id: "s2", state: "sleeping" }));
  await waking.user.click(screen.getByRole("menuitem", { name: "Wake" }));
  expect(waking.api.calls.at(-1)).toEqual({ name: "sessionWake", args: ["s2"] });
  waking.unmount();
  const again = await open(mkSession({ id: "s3", state: "waiting_input" }));
  expect(screen.getByRole("menuitem", { name: "Sleep" })).toBeInTheDocument();
  again.unmount();
});

test("a refused sleep or wake is flashed", async () => {
  const sleeping = await open(mkSession({ id: "s1", state: "waiting_input" }));
  sleeping.api.failNext("sessionSleep", "session service is closed");
  await sleeping.user.click(screen.getByRole("menuitem", { name: "Cho ngủ" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(await screen.findByRole("status")).toHaveTextContent("session service is closed");
  sleeping.unmount();
  const waking = await open(mkSession({ id: "s2", state: "exited" }));
  waking.api.failNext("sessionWake", "could not start claude");
  await waking.user.click(screen.getByRole("menuitem", { name: "Đánh thức" }));
  expect(await screen.findByText("could not start claude")).toBeInTheDocument();
});

test("mark read/unread calls the right api", async () => {
  const { api, user } = await open();
  await user.click(screen.getByRole("menuitem", { name: /chưa đọc|unread/i }));
  expect(api.calls.at(-1)!.name).toBe("sessionMarkUnread");
});

test("an unread session offers Mark read, a pinned one Unpin, and the current status is checked", async () => {
  const { api, user } = await open(mkSession({ id: "s1", unread: true, pinned: true, work_status: "in_review" }));
  expect(screen.getByRole("menuitemradio", { name: "Đang review" })).toHaveAttribute("aria-checked", "true");
  expect(screen.getByRole("menuitemradio", { name: "Đang chạy" })).toHaveAttribute("aria-checked", "false");
  expect(screen.getByRole("menuitem", { name: "Bỏ ghim" })).toBeInTheDocument();
  await user.click(screen.getByRole("menuitem", { name: "Đánh dấu đã đọc" }));
  expect(api.calls.at(-1)).toMatchObject({ name: "sessionMarkRead", args: ["s1"] });
});

test("pin toggles via sessionUpdate", async () => {
  const { api, user } = await open();
  await user.click(screen.getByRole("menuitem", { name: /Ghim|Pin/ }));
  expect(api.calls.at(-1)).toMatchObject({ name: "sessionUpdate", args: ["s1", { pinned: true }] });
});

test("move to status", async () => {
  const { api, user } = await open();
  await user.click(screen.getByRole("menuitemradio", { name: /Đang review|In review/ }));
  expect(api.calls.at(-1)).toMatchObject({ name: "sessionUpdate", args: ["s1", { work_status: "in_review" }] });
});

test("copy path writes clipboard and says so", async () => {
  const { user } = await open();
  const w = vi.spyOn(navigator.clipboard, "writeText");
  await user.click(screen.getByRole("menuitem", { name: /Sao chép đường dẫn|Copy path/ }));
  expect(w).toHaveBeenCalledWith("C:\\wt\\t");
  expect(await screen.findByRole("status")).toHaveTextContent("Đã sao chép: C:\\wt\\t");
});

test("copy branch name", async () => {
  const { user } = await open();
  const w = vi.spyOn(navigator.clipboard, "writeText");
  await user.click(screen.getByRole("menuitem", { name: "Sao chép tên nhánh" }));
  expect(w).toHaveBeenCalledWith("me/t");
});

test("open in VS Code", async () => {
  const { api, user } = await open();
  await user.click(screen.getByRole("menuitem", { name: /VS Code/ }));
  expect(api.calls.at(-1)).toMatchObject({ name: "openInEditor", args: ["C:\\wt\\t"] });
});

test("a failed open in VS Code is flashed", async () => {
  const { api, user } = await open();
  api.failNext("openInEditor", "VS Code (code) not found on PATH");
  await user.click(screen.getByRole("menuitem", { name: /VS Code/ }));
  expect(await screen.findByRole("status")).toHaveTextContent("VS Code (code) not found on PATH");
});

test("new child opens create dialog with parent", async () => {
  const { user } = await open();
  await user.click(screen.getByRole("menuitem", { name: /Phiên con|child session/i }));
  expect(useUi.getState().createDialog).toMatchObject({ open: true, parentId: "s1" });
});

test("the menu closes after an item, and on Escape", async () => {
  const first = await open();
  await first.user.click(screen.getByRole("menuitem", { name: "Ghim" }));
  expect(first.onClose).toHaveBeenCalled();
  const second = await open();
  await second.user.keyboard("{Escape}");
  expect(second.onClose).toHaveBeenCalled();
});

test("edit details saves title and note", async () => {
  const { api, user } = renderWithApi(<EditDetails session={mkSession({ id: "s1", title: "T" })} onClose={vi.fn()} />);
  await user.clear(screen.getByLabelText(/Tên hiển thị|Display name/));
  await user.type(screen.getByLabelText(/Tên hiển thị|Display name/), "Mới");
  await user.type(screen.getByLabelText(/Ghi chú|Notes/), "gc");
  await user.click(screen.getByRole("button", { name: /Lưu|Save/ }));
  expect(api.calls.at(-1)).toMatchObject({ name: "sessionUpdate", args: ["s1", { title: "Mới", note: "gc" }] });
});

test("edit details sends only what changed, so a note alone does not stop the automatic rename", async () => {
  const { api, user } = renderWithApi(<EditDetails session={mkSession({ id: "s1", title: "triton", auto_named: true })} onClose={vi.fn()} />);
  await user.type(screen.getByLabelText(/Ghi chú|Notes/), "n");
  await user.click(screen.getByRole("button", { name: "Lưu" }));
  expect(api.calls.at(-1)).toEqual({ name: "sessionUpdate", args: ["s1", { note: "n" }] });
});

test("edit details: nothing changed saves nothing and just closes", async () => {
  const onClose = vi.fn();
  const { api, user } = renderWithApi(<EditDetails session={mkSession({ id: "s1", title: "T", note: "N" })} onClose={onClose} />);
  await user.click(screen.getByRole("button", { name: "Lưu" }));
  expect(api.calls.some(c => c.name === "sessionUpdate")).toBe(false);
  expect(onClose).toHaveBeenCalledTimes(1);
});

test("edit details: an empty name keeps the old one, and Enter in the name saves", async () => {
  const { api, user } = renderWithApi(<EditDetails session={mkSession({ id: "s1", title: "T" })} onClose={vi.fn()} />);
  await user.clear(screen.getByLabelText("Tên hiển thị"));
  await user.type(screen.getByLabelText("Ghi chú"), "x");
  await user.click(screen.getByLabelText("Tên hiển thị"));
  await user.keyboard("{Enter}");
  expect(api.calls.at(-1)).toEqual({ name: "sessionUpdate", args: ["s1", { note: "x" }] });
});

test("edit details: Cancel and Esc just close", async () => {
  const onClose = vi.fn();
  const { api, user } = renderWithApi(<EditDetails session={mkSession({ id: "s1", title: "T" })} onClose={onClose} />);
  await user.type(screen.getByLabelText("Ghi chú"), "x");
  await user.click(screen.getByRole("button", { name: "Huỷ" }));
  await user.keyboard("{Escape}");
  expect(onClose).toHaveBeenCalledTimes(2);
  expect(api.calls.some(c => c.name === "sessionUpdate")).toBe(false);
});

test("a failed save is flashed and the form stays", async () => {
  const { api, user } = renderWithApi(
    <>
      <EditDetails session={mkSession({ id: "s1", title: "T" })} onClose={vi.fn()} />
      <Flash />
    </>,
  );
  api.failNext("sessionUpdate", "database is locked");
  await user.type(screen.getByLabelText("Ghi chú"), "x");
  await user.click(screen.getByRole("button", { name: "Lưu" }));
  expect(await screen.findByRole("status")).toHaveTextContent("database is locked");
  expect(screen.getByRole("dialog")).toBeInTheDocument();
});

// S-GL-5
test("delete is two-step with branch checkbox", async () => {
  const s = mkSession({ id: "s1", cwd: "C:\\wt\\t", worktree: mkWorktree({ branch: "me/t", path: "C:\\wt\\t" }) });
  const { api, user } = renderWithApi(<DeleteSessionDialog session={s} onClose={vi.fn()} />);
  expect(screen.getByText(/C:\\wt\\t/)).toBeInTheDocument();
  expect(screen.getByRole("checkbox", { name: /me\/t/ })).not.toBeChecked();
  await user.click(screen.getByRole("checkbox"));
  await user.click(screen.getByRole("button", { name: /^(Xoá phiên|Delete session)$/ }));
  expect(api.calls.at(-1)).toMatchObject({ name: "sessionDelete", args: ["s1", true] });
});

test("delete_error_is_flashed", async () => {
  const { api, user } = renderWithApi(
    <>
      <DeleteSessionDialog session={mkSession({ id: "s1" })} onClose={vi.fn()} />
      <Flash />
    </>,
  );
  api.failNext("sessionDelete", "contains modified or untracked files");
  await user.click(screen.getByRole("button", { name: /^(Gỡ phiên|Remove session)$/ }));
  expect(await screen.findByRole("alert")).toHaveTextContent("modified or untracked");
  expect(screen.getByRole("dialog")).toBeInTheDocument();
});

test("Shift+F10 on a card opens the menu", async () => {
  const api = new FakeApi();
  const { user } = renderWithApi(<Sidebar />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    useUi.setState({ openProjects: new Set(["a"]) });
  });
  const card = document.querySelector<HTMLElement>("[data-session-id]")!;
  card.focus();
  await user.keyboard("{Shift>}{F10}{/Shift}");
  expect(screen.getByRole("menu")).toBeInTheDocument();
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("menu")).toBeNull();
  expect(card).toHaveFocus();
});

// Extras beyond the plan.
test("delete: the text names the worktree folder, Cancel does nothing, success says Deleted and closes", async () => {
  const api = new FakeApi();
  const onClose = vi.fn();
  const { user } = renderWithApi(
    <>
      <DeleteSessionDialog session={api.sessions.find(s => s.id === "s-a3")!} onClose={onClose} />
      <Flash />
    </>,
    api,
  );
  expect(screen.getByText(/Xoá phiên “.*” và worktree C:\\code\\project-a\\\.worktrees\\api\\tai-lieu-api\?/)).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Huỷ" }));
  expect(onClose).toHaveBeenCalledTimes(1);
  expect(api.calls.some(c => c.name === "sessionDelete")).toBe(false);
  await user.click(screen.getByRole("button", { name: "Xoá phiên" }));
  expect(api.calls.at(-1)).toEqual({ name: "sessionDelete", args: ["s-a3", false] });
  expect(await screen.findByRole("status")).toHaveTextContent("Đã xoá");
  expect(onClose).toHaveBeenCalledTimes(2);
});

test("delete with the branch box ticked says when the branch was kept", async () => {
  const api = new FakeApi();
  const s = { ...api.sessions.find(x => x.id === "s-a3")!, worktree: mkWorktree({ branch: "demo/x" }) };
  api.sessionDelete = async () => false; // git said "not fully merged"
  const { user } = renderWithApi(
    <>
      <DeleteSessionDialog session={s} onClose={vi.fn()} />
      <Flash />
    </>,
    api,
  );
  await user.click(screen.getByRole("checkbox"));
  await user.click(screen.getByRole("button", { name: "Xoá phiên" }));
  expect(await screen.findByRole("status")).toHaveTextContent("Giữ lại nhánh: chưa merge hết");
});

test("a session without a worktree (a folder project) is only taken out of the app, and has no branch box", async () => {
  const { api, user } = renderWithApi(<DeleteSessionDialog session={mkSession({ id: "s1", title: "Ghi chú", cwd: "C:\\notes" })} onClose={vi.fn()} />);
  expect(screen.queryByRole("checkbox")).toBeNull();
  expect(screen.getByText(/C:\\notes/)).toBeInTheDocument();
  expect(screen.getByText(/giữ nguyên/)).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Gỡ phiên" }));
  expect(api.calls.at(-1)).toMatchObject({ name: "sessionDelete", args: ["s1", false] });
});

test("through the menu: Edit details… and Delete… open their dialogs after the menu is gone", async () => {
  const api = new FakeApi();
  const onClose = vi.fn();
  const s = api.sessions.find(x => x.id === "s-run")!;
  const { user } = renderWithApi(<SessionMenu session={s} x={5} y={5} onClose={onClose} />, api);
  await user.click(screen.getByRole("menuitem", { name: "Sửa chi tiết…" }));
  expect(screen.queryByRole("menu")).toBeNull();
  expect(screen.getByRole("dialog", { name: "Sửa chi tiết" })).toBeInTheDocument();
  expect(onClose).not.toHaveBeenCalled();
  expect(screen.getByLabelText("Tên hiển thị")).toHaveValue("Tối ưu truy vấn");
  await user.click(screen.getByRole("button", { name: "Huỷ" }));
  expect(onClose).toHaveBeenCalledTimes(1);
});

test("through the menu: Delete… opens the confirmation", async () => {
  const api = new FakeApi();
  const onClose = vi.fn();
  const s = api.sessions.find(x => x.id === "s-run")!;
  const { user } = renderWithApi(<SessionMenu session={s} x={5} y={5} onClose={onClose} />, api);
  await user.click(screen.getByRole("menuitem", { name: "Xoá…" }));
  expect(screen.queryByRole("menu")).toBeNull();
  expect(screen.getByRole("dialog", { name: "Xoá phiên" })).toBeInTheDocument();
  expect(onClose).not.toHaveBeenCalled();
});

test("right click on a card in the app opens its menu at the pointer; Pin moves it up; deleting the open session clears the chat", async () => {
  const api = new FakeApi();
  const { user } = renderWithApi(<App />, api);
  await screen.findByText("Xem song song");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  act(() => useUi.setState({ openProjects: new Set(["a"]), view: "chat", currentSessionId: "s-run" }));
  const card = () => document.querySelector<HTMLElement>('[data-session-id="s-run"]')!;
  fireEvent.contextMenu(card(), { clientX: 120, clientY: 160 });
  const menu = await screen.findByRole("menu", { name: "Tối ưu truy vấn" });
  expect(menu.style.left).toBe("120px");
  expect(menu.style.top).toBe("160px");
  await user.click(within(menu).getByRole("menuitem", { name: "Ghim" }));
  await waitFor(() => expect(card().querySelector("svg")).not.toBeNull()); // the pin shows
  fireEvent.contextMenu(card(), { clientX: 120, clientY: 160 });
  await user.click(await screen.findByRole("menuitem", { name: "Xoá…" }));
  await user.click(screen.getByRole("button", { name: "Xoá phiên" }));
  await waitFor(() => expect(document.querySelector('[data-session-id="s-run"]')).toBeNull());
  expect(useUi.getState().currentSessionId).toBeNull();
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("English labels", async () => {
  setLanguage("en");
  await open();
  expect(labels()).toEqual([
    "Mark unread",
    "Edit details…",
    "Pin",
    "Todo",
    "In progress",
    "In review",
    "Done",
    "Open in VS Code",
    "Copy path",
    "Copy branch name",
    "New child session…",
    "Sleep",
    "Delete…",
  ]);
});
