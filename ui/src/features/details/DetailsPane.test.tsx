import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { subscribeSessions, useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import { DetailsPane } from "./DetailsPane";
import detailsCss from "./details.css?raw";
import changesCss from "../changes/changes.css?raw";
import filesCss from "../files/files.css?raw";
import terminalCss from "../terminal/terminal.css?raw";
import viewerCss from "../../ui/viewer.css?raw";

const SID = "s-a1";
const NOT_FOUND = "VS Code's `code` command was not found. In VS Code run: Shell Command: Install 'code' command in PATH.";

afterEach(() => vi.unstubAllGlobals());

async function openDetails(overlay: boolean, sessionId = SID) {
  vi.stubGlobal("innerWidth", overlay ? 1280 : 1440);
  const { api, user } = renderWithApi(<App />);
  await screen.findByText("Xem song song");
  await act(async () => useUi.getState().openSession(sessionId));
  const toggle = await screen.findByRole("button", { name: "Chi tiết" });
  await user.click(toggle);
  await user.click(screen.getByRole("tab", { name: "Chi tiết" }));
  const pane = screen.getByRole("complementary", { name: "Chi tiết phiên" });
  return { api, user, toggle, pane };
}

// S-VI-9: layout and dismissal follow the current window/sidebar dimensions, not a stale breakpoint.
test("Details overlay follows resize, sidebar resizing and collapse without losing the open pane", async () => {
  const { user, pane, toggle } = await openDetails(true);
  const shell = document.querySelector(".app")!;
  expect(shell).toHaveClass("details-overlay");
  act(() => useUi.getState().setSidebarCollapsed(true));
  expect(shell).not.toHaveClass("details-overlay");
  await user.keyboard("{Escape}");
  expect(pane).toBeInTheDocument();
  act(() => useUi.getState().setSidebarCollapsed(false));
  expect(shell).toHaveClass("details-overlay");
  act(() => { vi.stubGlobal("innerWidth", 1440); fireEvent(window, new Event("resize")); });
  expect(shell).not.toHaveClass("details-overlay");
  act(() => useUi.getState().setSidebarWidth(480, false));
  expect(shell).toHaveClass("details-overlay");
  await user.keyboard("{Escape}");
  expect(pane).not.toBeInTheDocument();
  expect(toggle).toHaveFocus();
});

// S-DT-1
test("Escape closes the narrow Details pane before stopping a running agent", async () => {
  const { api, user, toggle, pane } = await openDetails(true, "s-run");
  expect(screen.getByRole("textbox", { name: /nhắn/i })).toHaveValue("");
  screen.getByRole("tab", { name: "Chi tiết" }).focus();
  await user.keyboard("{Escape}");
  expect(api.calls.filter(c => c.name === "sessionStop")).toHaveLength(0);
  expect(pane).not.toBeInTheDocument();
  expect(toggle).toHaveFocus();
});

// S-DT-1
test("the Files context menu copies a path without dismissing narrow Details", async () => {
  const { api, user, pane } = await openDetails(true, "s-run");
  const writeText = vi.spyOn(navigator.clipboard, "writeText");
  await user.click(within(pane).getByRole("tab", { name: "Tệp" }));
  fireEvent.contextMenu(await within(pane).findByRole("treeitem", { name: /package\.json/ }));
  const menu = screen.getByRole("menu", { name: "Tác vụ với tệp" });
  await user.click(within(menu).getByRole("menuitem", { name: "Sao chép đường dẫn" }));
  const root = api.sessions.find(s => s.id === "s-run")!.cwd;
  expect(writeText).toHaveBeenCalledWith(`${root}\\package.json`);
  expect(pane).toBeInTheDocument();
  expect(menu).not.toBeInTheDocument();
});

// S-DT-1, S-SH-2
test("Escape dismisses the narrow Details pane and returns focus to its toggle", async () => {
  const { user, toggle, pane } = await openDetails(true);
  await user.click(within(pane).getByRole("textbox", { name: "Ghi chú" }));
  await user.keyboard("{Escape}");
  expect(pane).not.toBeInTheDocument();
  expect(toggle).toHaveFocus();
});

// S-DT-1, S-SH-2
test("outside pointer-down dismisses narrow Details and focuses its toggle", async () => {
  const { user, toggle, pane } = await openDetails(true);
  await user.click(within(pane).getByRole("textbox", { name: "Ghi chú" }));
  const outside = screen.getByRole("button", { name: "Xem song song" });
  await user.pointer({ target: outside, keys: "[MouseLeft>]" });
  expect(pane).not.toBeInTheDocument();
  expect(toggle).toHaveFocus();
});

// S-DT-1, S-SH-2
test("clicks inside narrow Details leave it open and the toggle still closes it", async () => {
  const { user, toggle, pane } = await openDetails(true);
  await user.click(within(pane).getByRole("textbox", { name: "Ghi chú" }));
  expect(pane).toBeInTheDocument();
  await user.click(toggle);
  expect(pane).not.toBeInTheDocument();
  expect(toggle).toHaveFocus();
});

// S-DT-1, S-SH-2
test("Escape and outside clicks leave wide Details open", async () => {
  const { user, pane } = await openDetails(false);
  await user.keyboard("{Escape}");
  await user.click(screen.getByRole("heading", { name: "Sửa lỗi đơn hàng" }));
  expect(pane).toBeInTheDocument();
});

// S-DT-1, S-GL-4, S-GL-10
test("Escape belongs to the IME or an open palette before narrow Details", async () => {
  const { user, pane } = await openDetails(true);
  const note = within(pane).getByRole("textbox", { name: "Ghi chú" });
  await user.click(note);
  fireEvent.keyDown(note, { key: "Escape", isComposing: true });
  expect(pane).toBeInTheDocument();
  await user.keyboard("{Control>}k{/Control}");
  const palette = await screen.findByRole("dialog");
  await user.keyboard("{Escape}");
  expect(palette).not.toBeInTheDocument();
  expect(pane).toBeInTheDocument();
});

/** The pane with the stores `App` would have loaded. */
async function renderDetails(id: string, api = new FakeApi()) {
  const r = renderWithApi(<DetailsPane sessionId={id} />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useUi.getState().setDetailsTab("details");
  });
  return r;
}

/** The text of the `<dd>` that goes with a `<dt>`. */
const valueOf = (term: string) => screen.getByText(term, { selector: "dt" }).nextElementSibling!;
const has = (term: string) => screen.queryByText(term, { selector: "dt" }) !== null;
const pad = (n: number) => String(n).padStart(2, "0");

// S-DT-1
test("details_shows_fields_and_copies_path", async () => {
  const api = new FakeApi();
  const session = api.sessions.find(s => s.id === SID)!;
  const { user } = await renderDetails(SID, api);
  const writeText = vi.spyOn(navigator.clipboard, "writeText");
  expect(screen.getByRole("complementary", { name: "Chi tiết phiên" })).toBeInTheDocument();
  expect(valueOf("Dự án")).toHaveTextContent("Project A");
  expect(valueOf("Repo")).toHaveTextContent("api");
  expect(valueOf("Worktree")).toHaveTextContent(session.worktree!.path);
  expect(valueOf("Nhánh")).toHaveTextContent("demo/sua-loi-don-hang");
  expect(valueOf("Nhánh gốc")).toHaveTextContent("main");
  expect(valueOf("Máy")).toHaveTextContent("Máy này");
  expect(valueOf("Agent")).toHaveTextContent("Claude Code");
  expect(valueOf("Tài khoản")).toHaveTextContent("Mặc định");
  expect(valueOf("Ticket")).toHaveTextContent("Chưa có");
  const created = new Date(session.created_at);
  expect(valueOf("Tạo lúc")).toHaveTextContent(`${pad(created.getDate())}/${pad(created.getMonth() + 1)}/${created.getFullYear()} ${pad(created.getHours())}:${pad(created.getMinutes())}`);
  await user.click(screen.getByRole("button", { name: "Sao chép đường dẫn" }));
  expect(writeText).toHaveBeenCalledWith(session.worktree!.path);
  await waitFor(() => expect(useFlash.getState().text).toBe("Đã sao chép đường dẫn"));
});

test("the worktree path is in monospace", async () => {
  await renderDetails(SID);
  expect(valueOf("Worktree").querySelector("code")).not.toBeNull();
});

// S-DT-1, S-DT-2: P5 / C1, C6. Layout contracts are checked as CSS because jsdom has no layout.
test("P5 uses line tabs and compact fields without the contact card", async () => {
  const { container, user } = await renderDetails(SID);
  expect(screen.getByRole("tablist")).toHaveClass("tab-line");
  expect(container.querySelector(".dt-head")).toBeNull();
  expect(screen.getByRole("textbox", { name: "Ghi chú" })).toHaveClass("textarea");
  expect(screen.getByRole("button", { name: "Sao chép đường dẫn" })).toHaveClass("btn", "btn-ghost", "btn-icon-xs");
  expect(detailsCss).toMatch(/grid-template-columns:\s*88px minmax\(0, 1fr\)/);
  expect(detailsCss).toMatch(/\.dt-row\s*\{[^}]*height:\s*24px/s);
  expect(detailsCss).toMatch(/\.dt-tabs\s*\{[^}]*height:\s*48px/s);
  screen.getByRole("tab", { name: "Chi tiết" }).focus();
  await user.keyboard("{ArrowRight}");
  expect(screen.getByRole("tab", { name: /Thay đổi/ })).toHaveFocus();
  expect(screen.getByRole("tab", { name: /Thay đổi/ })).toHaveAttribute("aria-selected", "true");
  await user.keyboard("{End}");
  expect(screen.getByRole("tab", { name: "Tệp" })).toHaveFocus();
  await user.keyboard("{ArrowRight}");
  expect(screen.getByRole("tab", { name: "Chi tiết" })).toHaveFocus();
});

// S-DT-1: Windows and POSIX paths retain a fixed basename and an ellipsized directory.
test.each(["C:\\very-long-parent\\worktree", "/very-long-parent/worktree", "worktree"])("P5 splits path %s and exposes the full value", async path => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === SID)!.worktree!.path = path;
  const { user } = await renderDetails(SID, api);
  const code = valueOf("Worktree").querySelector("code")!;
  expect(code.querySelector(".name")).toHaveTextContent("worktree");
  expect(code.textContent).toBe(path);
  expect(code).toHaveAttribute("aria-label", path);
  await user.hover(code);
  expect(await screen.findByRole("tooltip")).toHaveTextContent(path);
});

// S-DT-1, S-CG-1, S-CG-2, S-DT-4: P5 density, stable controls, tokens and scale enrollment.
test("P5 styles enforce density and stable widths with semantic tokens", () => {
  for (const css of [detailsCss, changesCss, filesCss, terminalCss, viewerCss]) {
    expect(css.startsWith("/* @scale-checked */")).toBe(true);
    expect(css).not.toMatch(/var\(--(?:canvas|surface|bg2|bg3|blue|blue-soft|acc|line|line-strong|text|sub|faint|mono|term|termtext|ok|bad|warn|org)(?:-soft)?\)/);
    expect(css).not.toContain("overflow-wrap: anywhere");
  }
  expect(changesCss).toMatch(/\.chg-row\s*\{[^}]*height:\s*28px/s);
  expect(changesCss).toMatch(/\.chg-acts\s*\{[^}]*opacity:\s*0\.6/s);
  expect(changesCss).toMatch(/\.chg-branch\s*\{[^}]*width:\s*100%/s);
  expect(changesCss).toMatch(/\.chg-head > \.tooltip-trigger:first-child\s*\{[^}]*flex:\s*1/s);
  expect(changesCss).toMatch(/\.chg-commit textarea\s*\{[^}]*font:\s*13px\/20px var\(--font-sans\)/s);
  expect(changesCss).toContain("background: var(--diff-add-bg)");
  expect(changesCss).toContain("background: var(--diff-del-bg)");
  expect(filesCss).toMatch(/\.fl-row\s*\{[^}]*height:\s*24px/s);
  expect(changesCss).toMatch(/\.chg-st \.sr-only[^}]*clip-path:\s*inset\(50%\)/s);
  expect(filesCss).toMatch(/\.fl-st \.sr-only[^}]*clip-path:\s*inset\(50%\)/s);
});

// S-DT-1
test("the account is its label, the ticket is the ticket, the agent follows the session", async () => {
  const api = new FakeApi();
  api.seed.accounts.push({ id: "acc-claude", provider: "claude", label: "ada@example.com", config_dir: "D:/managed", is_default: true });
  Object.assign(api.sessions.find(s => s.id === "s-wait")!, { account_id: "acc-claude" });
  await renderDetails("s-wait", api);
  await waitFor(() => expect(valueOf("Tài khoản")).toHaveTextContent("ada@example.com"));
  expect(valueOf("Ticket")).toHaveTextContent("UAT-95");
});

test("a codex terminal session on another project", async () => {
  await renderDetails("s-sleep");
  expect(valueOf("Dự án")).toHaveTextContent("Project C");
  expect(valueOf("Agent")).toHaveTextContent("Codex");
});

// S-DT-1
test("note_saves_on_blur_when_changed", async () => {
  const { api, user } = await renderDetails(SID);
  const note = await screen.findByRole("textbox", { name: /note|ghi chú/i });
  await user.click(note);
  await user.tab();
  expect(api.calls.some(c => c.name === "sessionUpdate")).toBe(false);
  await user.type(note, "x");
  await user.tab();
  expect(api.calls.find(c => c.name === "sessionUpdate")?.args).toEqual([SID, { note: "x" }]);
});

test("the note shows what the session has, follows a change from elsewhere and saves nothing for it", async () => {
  const { api } = await renderDetails("s-wait");
  const off = subscribeSessions(api); // what App's wireStores does
  const note = screen.getByRole("textbox", { name: "Ghi chú" });
  expect(note).toHaveValue("check totals");
  await act(async () => {
    await api.sessionUpdate("s-wait", { note: "from the menu" });
  });
  expect(screen.getByRole("textbox", { name: "Ghi chú" })).toHaveValue("from the menu");
  expect(api.calls.filter(c => c.name === "sessionUpdate")).toHaveLength(1); // only the one the test made
  off();
});

test("a failed save of the note is shown under the field and the text stays", async () => {
  const { api, user } = await renderDetails(SID);
  const note = await screen.findByRole("textbox", { name: "Ghi chú" });
  api.failNext("sessionUpdate", "database is locked");
  await user.type(note, "keep");
  await user.tab();
  expect(await screen.findByRole("alert")).toHaveTextContent("database is locked");
  expect(screen.getByRole("textbox", { name: "Ghi chú" })).toHaveValue("keep");
});

test("open_buttons_call_api_and_flash_errors", async () => {
  const api = new FakeApi();
  const path = api.sessions.find(s => s.id === SID)!.worktree!.path;
  const { user } = await renderDetails(SID, api);
  await user.click(screen.getByRole("button", { name: "Mở trong VS Code" }));
  expect(api.calls.at(-1)).toEqual({ name: "openInEditor", args: [path] });
  await user.click(screen.getByRole("button", { name: "Mở thư mục" }));
  expect(api.calls.at(-1)).toEqual({ name: "openFolder", args: [path] });
  expect(useFlash.getState().text).toBeNull();
  api.failNext("openInEditor", `[vs_code_cli_missing] ${NOT_FOUND}`);
  await user.click(screen.getByRole("button", { name: "Mở trong VS Code" }));
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Không tìm thấy lệnh mở VS Code", detail: NOT_FOUND }));
  api.failNext("openFolder", "[path_missing] Path does not exist");
  await user.click(screen.getByRole("button", { name: "Mở thư mục" }));
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Không tìm thấy đường dẫn", detail: "Path does not exist" }));
});

test("children_links_open_child", async () => {
  const { user } = await renderDetails(SID);
  const children = screen.getByRole("group", { name: "Phiên con" });
  expect(within(children).getAllByRole("button").map(b => b.textContent)).toEqual(["Báo cáo doanh thu", "Tài liệu API"]);
  await user.click(within(children).getByRole("button", { name: "Báo cáo doanh thu" }));
  expect(useUi.getState()).toMatchObject({ view: "chat", currentSessionId: "s-a2" });
});

test("the parent is a link that opens it", async () => {
  const { user } = await renderDetails("s-a2");
  expect(screen.queryByRole("group", { name: "Phiên con" })).toBeNull();
  await user.click(within(screen.getByRole("group", { name: "Phiên cha" })).getByRole("button", { name: "Sửa lỗi đơn hàng" }));
  expect(useUi.getState()).toMatchObject({ view: "chat", currentSessionId: "s-a1" });
});

test("a session with no parent and no children shows neither", async () => {
  await renderDetails("s-run");
  expect(screen.queryByRole("group", { name: "Phiên cha" })).toBeNull();
  expect(screen.queryByRole("group", { name: "Phiên con" })).toBeNull();
});

test("no_worktree_hides_git_fields", async () => {
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-exit")!.worktree = null;
  await renderDetails("s-exit", api);
  expect(has("Dự án")).toBe(true);
  expect(has("Máy")).toBe(true);
  expect(has("Agent")).toBe(true);
  for (const hidden of ["Worktree", "Nhánh", "Nhánh gốc"]) expect(has(hidden), hidden).toBe(false);
  expect(screen.queryByRole("button", { name: "Mở trong VS Code" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Mở thư mục" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Sao chép đường dẫn" })).toBeNull();
});

test("a session that is gone, or not yet loaded, draws nothing", async () => {
  const { container } = await renderDetails("nope");
  expect(container).toBeEmptyDOMElement();
});

test("English labels", async () => {
  setLanguage("en");
  await renderDetails(SID);
  expect(screen.getByRole("complementary", { name: "Session details" })).toBeInTheDocument();
  expect(valueOf("Project")).toHaveTextContent("Project A");
  expect(valueOf("Base")).toHaveTextContent("main");
  expect(valueOf("Host")).toHaveTextContent("This computer");
  expect(valueOf("Account")).toHaveTextContent("Default");
  expect(valueOf("Created")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Open in VS Code" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Open folder" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Copy path" })).toBeInTheDocument();
  expect(screen.getByRole("textbox", { name: "Note" })).toBeInTheDocument();
  expect(screen.getByRole("group", { name: "Child sessions" })).toBeInTheDocument();
});

test("App puts the pane in the right column while Details is on and a chat is open, and takes it away elsewhere", async () => {
  const { user } = renderWithApi(<App />);
  await screen.findByText("Xem song song");
  expect(screen.queryByRole("complementary", { name: "Chi tiết phiên" })).toBeNull();
  await act(async () => useUi.getState().openSession(SID));
  await user.click(await screen.findByRole("button", { name: "Chi tiết" }));
  expect(await screen.findByRole("complementary", { name: "Chi tiết phiên" })).toBeInTheDocument();
  expect(document.querySelector(".app")).toHaveClass("details-open");
  act(() => useUi.getState().setView("grid"));
  expect(screen.queryByRole("complementary", { name: "Chi tiết phiên" })).toBeNull();
  expect(document.querySelector(".app")).not.toHaveClass("details-open");
  act(() => useUi.getState().setView("chat"));
  expect(await screen.findByRole("complementary", { name: "Chi tiết phiên" })).toBeInTheDocument();
});

test("the pane follows the open session", async () => {
  const { user } = renderWithApi(<App />);
  await screen.findByText("Xem song song");
  await act(async () => useUi.getState().openSession(SID));
  await user.click(await screen.findByRole("button", { name: "Chi tiết" }));
  await waitFor(() => expect(valueOf("Nhánh")).toHaveTextContent("demo/sua-loi-don-hang"));
  await act(async () => useUi.getState().openSession("s-wait"));
  await waitFor(() => expect(valueOf("Ticket")).toHaveTextContent("UAT-95"));
});
