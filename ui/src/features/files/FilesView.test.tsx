// The Details pane's Files tab (S-DT-4..6, S-DT-8): the session's folder as a tree that opens a folder when asked, marks what
// changed, filters by name, and works from the keyboard.
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { useFlash } from "../../ui/flash";
import * as icons from "../../ui/Icon";
import * as tooltips from "../../ui/Tooltip";
import { renderWithApi } from "../../test/render";
import primitives from "../../ui/primitives.css?raw";
import filesCss from "./files.css?raw";
import { FilesView } from "../../next/FilesView";

const SID = "s-run";

// S-DT-6
test("folder paging keeps keyboard focus on the first newly shown file", async ({ onTestFinished }) => {
  // Exercise all 1,200 real tree rows without mounting a tooltip and SVG for each file.
  const icon = vi.spyOn(icons, "Icon").mockImplementation(() => <></>);
  const tooltip = vi.spyOn(tooltips, "Tooltip").mockImplementation(({ children }) => children);
  onTestFinished(() => {
    tooltip.mockRestore();
    icon.mockRestore();
  });
  setLanguage("vi");
  const api = new FakeApi();
  api.seed.filesBySession[SID] = Object.fromEntries(Array.from({ length: 1200 }, (_, i) => [`flat/f${String(i).padStart(4, "0")}.txt`, "x"]));
  const { user } = await renderFiles(api);
  await user.click(await screen.findByRole("treeitem", { name: "flat" }));
  const more = await screen.findByText("Hiện thêm 500 tệp");
  const tree = screen.getByRole("tree");
  // Count mounted rows without recomputing styles for every file.
  const rows = () => tree.querySelectorAll('[role="treeitem"]');
  expect(rows()).toHaveLength(502);
  expect(more).toHaveRole("treeitem");
  expect(more).toHaveAttribute("aria-level", "2");
  expect(more).not.toHaveAttribute("aria-expanded");
  expect(more).not.toHaveAttribute("aria-selected");
  screen.getByLabelText("f0499.txt").focus();
  await user.keyboard("{ArrowDown}");
  expect(more).toHaveFocus();
  await user.keyboard("{ArrowRight}{ContextMenu}{Shift>}{F10}{/Shift}");
  expect(screen.queryByRole("menu")).toBeNull();
  await user.keyboard("{Enter}");
  expect(rows()).toHaveLength(1002);
  const firstNew = screen.getByLabelText("f0500.txt");
  await waitFor(() => expect(firstNew).toHaveFocus());
  expect(firstNew).toBeVisible();
  expect(firstNew).toHaveAttribute("tabindex", "0");
  const remaining = screen.getByText("Hiện thêm 200 tệp");
  expect(remaining).toHaveRole("treeitem");
  await user.click(remaining);
  expect(rows()).toHaveLength(1201);
  expect(screen.getByLabelText("f1199.txt")).toBeVisible();
  expect(screen.queryByText(/Hiện thêm/)).toBeNull();
});

// S-DT-6
test("folder paging names the more row in English", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.filesBySession[SID] = Object.fromEntries(Array.from({ length: 1200 }, (_, i) => [`flat/f${i}.txt`, "x"]));
  const { user } = await renderFiles(api);
  await user.click(await screen.findByRole("treeitem", { name: "flat" }));
  expect(item("Show 500 more files")).toBeInTheDocument();
});

afterEach(() => {
  vi.useRealTimers();
});

async function renderFiles(api = new FakeApi(), id = SID) {
  const r = renderWithApi(<FilesView sessionId={id} />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useSessions.getState().load(api)]);
  });
  return r;
}
const calls = (api: FakeApi, name: string) => api.calls.filter(c => c.name === name);
const listed = (api: FakeApi) => calls(api, "filesList").map(c => c.args[1]);
const item = (name: string | RegExp) => screen.getByRole("treeitem", { name });
const names = () => screen.queryAllByRole("treeitem").map(e => e.querySelector(".fl-name")?.textContent);
async function openSearch(user: Awaited<ReturnType<typeof renderFiles>>["user"]) {
  await user.click(screen.getByRole("button", { name: "Tìm tệp" }));
  return screen.getByRole("searchbox", { name: "Lọc theo tên" });
}

// S-SE-8
test("ignored files and folders hide live when off and reappear dimmed when on without reloading", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "filesList").mockResolvedValue([
    { name: "dist", path: "dist", kind: "dir", ignored: true },
    { name: "build.log", path: "build.log", kind: "file", ignored: true },
    { name: "keep.txt", path: "keep.txt", kind: "file", ignored: false },
  ]);
  await renderFiles(api);
  await screen.findByRole("treeitem", { name: "keep.txt" });
  act(() => useSettings.getState().set({ ...api.seed.settings, appearance: { ...api.seed.settings.appearance, show_git_ignored: false } }));
  expect(screen.queryByRole("treeitem", { name: /^dist/ })).toBeNull();
  expect(screen.queryByRole("treeitem", { name: /^build\.log/ })).toBeNull();
  expect(item("keep.txt")).not.toHaveClass("ignored");
  const before = vi.mocked(api.filesList).mock.calls.length;
  act(() => useSettings.getState().set(api.seed.settings));
  expect(item(/^dist/)).toHaveClass("ignored");
  expect(item(/^build\.log/)).toHaveClass("ignored");
  expect(vi.mocked(api.filesList).mock.calls).toHaveLength(before);
});

// S-SE-8
test("ignored entries are dimmed by default and remain available to open", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "filesList").mockResolvedValue([
    { name: "build.log", path: "build.log", kind: "file", ignored: true },
  ]);
  const { user } = await renderFiles(api);
  // colour is not the only cue: the accessible name says it too
  const log = await screen.findByRole("treeitem", { name: "build.log · bị Git bỏ qua" });
  expect(log).toHaveClass("ignored");
  await user.click(log);
  expect(useUi.getState().viewer).toEqual({ kind: "file", sessionId: SID, path: "build.log" });
});

test("Files overflow uses the existing Git-ignored setting and local root editor action", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "filesList").mockResolvedValue([
    { name: "build.log", path: "build.log", kind: "file", ignored: true },
  ]);
  const { user } = await renderFiles(api);
  const ignoredFile = await screen.findByRole("treeitem", { name: /build\.log/ });
  const more = screen.getByRole("button", { name: "Thao tác khác với tệp" });
  await user.click(more);
  const menu = within(screen.getByRole("menu", { name: "Thao tác khác với tệp" }));
  const ignored = menu.getByRole("menuitemradio", { name: "Hiện tệp bị Git bỏ qua" });
  expect(ignored).toHaveAttribute("aria-checked", "true");
  await user.click(ignored);
  await waitFor(() => expect(ignoredFile).not.toBeInTheDocument());
  expect(api.seed.settings.appearance.show_git_ignored).toBe(false);
  await user.click(more);
  await user.click(within(screen.getByRole("menu")).getByRole("menuitem", { name: /VS Code/ }));
  expect(calls(api, "openInEditor").at(-1)?.args).toEqual([useSessions.getState().byId[SID]?.cwd]);
});

// S-DT-4, S-DT-5: P5 filter primitive, 12px indentation and non-colour git state.
test("P5 files uses compact filter and accessible git letters", async () => {
  const { container, user } = await renderFiles();
  expect(await openSearch(user)).toHaveClass("input", "input-compact");
  await user.click(await screen.findByRole("treeitem", { name: "src" }));
  expect(await screen.findByRole("treeitem", { name: "queries" })).toHaveStyle({ paddingLeft: "min(20px, 50%)" });
  await user.click(item("queries"));
  const orders = await screen.findByRole("treeitem", { name: /orders\.sql/ });
  expect(orders.querySelector(".sr-only")).toHaveTextContent("Đã sửa");
  expect(container.querySelector("[title]")).toBeNull();
});

// S-VI-9, S-DT-4 (M20-T20): the filter's icon is drawn on the field's first 28 px, so the field's own padding must be the rule that wins over the primitive's
test("files_filter_keeps_its_text_clear_of_its_icon", async () => {
  const { user } = await renderFiles();
  const field = await openSearch(user);
  expect(field.parentElement).toHaveClass("fl-search");
  expect(field.previousElementSibling).toHaveClass("i");
  const rules = (css: string) => [...css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)].map(([, list, body]) => ({ selectors: list!.split(",").map(s => s.trim()), body: body! }));
  /** Specificity as one number (ids ignored: none here): attributes, classes and pseudo-classes count 100 each, element types 1. */
  const weight = (selector: string) => {
    const bare = selector.replace(/"[^"]*"/g, '""');
    const marks = (bare.match(/\[[^\]]*\]|\.[\w-]+|(?<!:):[\w-]+/g) ?? []).length;
    const types = (bare.replace(/\[[^\]]*\]/g, "").match(/(?:^|[\s>+~])[a-z][\w-]*/gi) ?? []).length;
    return marks * 100 + types;
  };
  // what the primitive gives every search field: padding-inline, from `.input[type="search"]` (and `.input-compact`, which this field also has)
  const primitive = rules(primitives).find(rule => rule.selectors.includes('.input[type="search"]') && /padding-inline/.test(rule.body));
  expect(primitive, "primitives.css: .input[type=search] padding-inline").toBeDefined();
  const primitiveWeight = Math.max(...primitive!.selectors.filter(s => s === '.input[type="search"]' || s === ".input-compact").map(weight));
  // what the Files tab gives it: 28 px to clear the icon, 32 px to clear the clear button
  const own = rules(filesCss).find(rule => /padding-(?:left|inline)\s*:\s*28px/.test(rule.body));
  expect(own, "files.css: the filter's left padding").toBeDefined();
  expect(own!.body).toMatch(/32px/);
  expect(Math.max(...own!.selectors.map(weight))).toBeGreaterThan(primitiveWeight);
});

// S-DT-4
test("the tree shows the folder's own entries first: folders, then files, and asks for nothing else", async () => {
  const { api } = await renderFiles();
  await screen.findByRole("treeitem", { name: /README\.md/ });
  expect(screen.getByRole("tree", { name: "Tệp của phiên" })).toBeInTheDocument();
  expect(names()).toEqual(["assets", "data", "dist", "docs", "node_modules", "src", ".gitignore", "package.json", "README.md"]);
  for (const folder of ["assets", "data", "docs", "src"]) {
    expect(item(folder)).toHaveAttribute("aria-expanded", "false");
    expect(item(folder)).toHaveAttribute("aria-level", "1");
  }
  expect(item(/README\.md/)).not.toHaveAttribute("aria-expanded");
  expect(listed(api)).toEqual([""]);
});

// S-DT-4
test("a folder loads when it is opened: its entries appear under it, one level deeper, and it asks once", async () => {
  const { api, user } = await renderFiles();
  await user.click(await screen.findByRole("treeitem", { name: "src" }));
  expect(await screen.findByRole("treeitem", { name: "queries" })).toHaveAttribute("aria-level", "2");
  expect(item("src")).toHaveAttribute("aria-expanded", "true");
  await user.click(item("queries"));
  expect(await screen.findByRole("treeitem", { name: /orders\.sql/ })).toHaveAttribute("aria-level", "3");
  expect(names()).toEqual(["assets", "data", "dist", "docs", "node_modules", "src", "queries", "orders.sql", "report.sql", "index.ts", ".gitignore", "package.json", "README.md"]);
  expect(listed(api)).toEqual(["", "src", "src/queries"]);
  await user.click(item("src")); // shut: the folders below go with it
  expect(names()).toEqual(["assets", "data", "dist", "docs", "node_modules", "src", ".gitignore", "package.json", "README.md"]);
  await user.click(item("src")); // open again: from what it knows
  expect(names()).toContain("orders.sql");
  expect(listed(api)).toEqual(["", "src", "src/queries"]);
});

// S-DT-4
test("S-GL-12 a failed files load shows diagnostics and retry restores the tree", async () => {
  const api = new FakeApi();
  api.failNext("filesList", "[io] Access is denied");
  const { user } = await renderFiles(api);
  const alert = within(await screen.findByRole("alert"));
  expect(alert.getByRole("heading", { name: "Không tải được danh sách tệp" })).toBeInTheDocument();
  await user.click(alert.getByText("Chi tiết", { selector: "summary" }));
  expect(alert.getByText("Access is denied")).toHaveClass("raw-detail");
  expect(screen.queryAllByRole("treeitem")).toHaveLength(0);
  await user.click(alert.getByRole("button", { name: "Thử lại" }));
  await screen.findByRole("treeitem", { name: /README\.md/ });
  expect(screen.queryByRole("alert")).toBeNull();
  expect(listed(api)).toEqual(["", ""]);
});

// S-GL-12
test("a late failed Files retry cannot overwrite a newer successful refresh", async () => {
  const api = new FakeApi();
  api.failNext("filesList", "initial error");
  const { user } = await renderFiles(api);
  const retry = within(await screen.findByRole("alert")).getByRole("button", { name: "Thử lại" });
  let rejectRetry!: (reason: Error) => void;
  const pending = new Promise<never>((_, reject) => { rejectRetry = reject; });
  vi.spyOn(api, "filesList").mockReturnValueOnce(pending);

  await user.click(retry);
  const busy = retry.getAttribute("aria-busy");
  const disabled = (retry as HTMLButtonElement).disabled;
  await user.click(screen.getByRole("button", { name: "Làm mới" }));
  await screen.findByRole("treeitem", { name: /README\.md/ });
  await act(async () => { rejectRetry(new Error("stale error")); });

  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  expect(screen.getByRole("treeitem", { name: /README\.md/ })).toBeInTheDocument();
  expect({ busy, disabled }).toEqual({ busy: "true", disabled: true });
});

test("S-GL-12 a failed folder load retries that folder without clearing the tree", async () => {
  const { api, user } = await renderFiles();
  const folder = await screen.findByRole("treeitem", { name: "src" });
  api.failNext("filesList", "[io] folder is locked");
  await user.click(folder);
  const alert = within(await screen.findByRole("alert"));
  expect(alert.getByRole("heading", { name: "Không tải được thư mục" })).toBeInTheDocument();
  expect(item(/README\.md/)).toBeInTheDocument();
  await user.click(alert.getByRole("button", { name: "Thử lại" }));
  expect(await screen.findByRole("treeitem", { name: "queries" })).toBeInTheDocument();
  expect(listed(api)).toEqual(["", "src", "src"]);
});

test("S-GL-12 a failed file search retries the current query", async () => {
  const { api, user } = await renderFiles();
  await screen.findByRole("treeitem", { name: /README\.md/ });
  api.failNext("filesFind", "[io] search index is locked");
  await user.type(await openSearch(user), "orders");
  const alert = within(await screen.findByRole("alert"));
  expect(alert.getByRole("heading", { name: "Không tìm kiếm được tệp" })).toBeInTheDocument();
  await user.click(alert.getByRole("button", { name: "Thử lại" }));
  expect(await screen.findByRole("treeitem", { name: /orders\.sql/ })).toBeInTheDocument();
  expect(screen.queryByRole("alert")).toBeNull();
  expect(calls(api, "filesFind").map(c => c.args)).toEqual([[SID, "orders"], [SID, "orders"]]);
});

// S-DT-4
test("an empty folder says so; a session with no worktree shows the project's folder like any other", async () => {
  await renderFiles(new FakeApi(), "s-a1");
  expect(await screen.findByText("Thư mục này trống")).toBeInTheDocument();
});

// S-DT-4
test("Refresh asks again for every folder that was loaded and shows what changed on disk", async () => {
  const { api, user } = await renderFiles();
  await user.click(await screen.findByRole("treeitem", { name: "src" }));
  await screen.findByRole("treeitem", { name: "queries" });
  api.calls.length = 0;
  api.seed.filesBySession[SID]!["src/new.rs"] = "fn main() {}";
  await user.click(screen.getByRole("button", { name: "Làm mới" }));
  await screen.findByRole("treeitem", { name: /new\.rs/ });
  expect(listed(api).sort()).toEqual(["", "src"]);
});

// S-DT-4, S-CG-4
test("the tree follows the agent: when the changed files are not the same one second after a file_changed, the folders are read again", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  renderWithApi(<FilesView sessionId={SID} />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useSessions.getState().load(api)]);
    await vi.advanceTimersByTimeAsync(0);
  });
  expect(names()).not.toContain("new.txt");
  const before = listed(api).length;
  api.seed.filesBySession[SID]!["new.txt"] = "x";
  api.seed.gitStatusBySession[SID]!.files.push({ path: "new.txt", index: "?", worktree: "?", renamed_from: null }); // a new file shows in the status
  act(() =>
    api.emit("transcript-appended", { session_id: SID, item: { seq: 9, at: "", event: { type: "file_changed", id: "x", path: "new.txt", kind: "add", diff: null } } }),
  );
  await act(async () => {
    await vi.advanceTimersByTimeAsync(1000);
  });
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
  });
  expect(listed(api).length).toBeGreaterThan(before);
  expect(names()).toContain("new.txt");
});

// S-DT-5
test("a changed file has its status letter and colour as in the Changes tab, and the folders above it are marked", async () => {
  const { user } = await renderFiles();
  await screen.findByRole("treeitem", { name: /README\.md/ });
  await user.click(item("src"));
  await user.click(await screen.findByRole("treeitem", { name: "queries" }));
  await user.click(item("docs"));
  const orders = await screen.findByRole("treeitem", { name: /orders\.sql/ });
  expect(orders).toHaveClass("mod");
  expect(within(orders).getByText("M")).toBeInTheDocument();
  expect(orders).toHaveAccessibleName("orders.sql, Đã sửa");
  const note = await screen.findByRole("treeitem", { name: /ghi chú truy vấn/ });
  expect(note).toHaveClass("add");
  expect(within(note).getByText("U")).toBeInTheDocument();
  expect(note).toHaveAccessibleName("ghi chú truy vấn.md, Chưa theo dõi");
  expect(item(/README\.md/)).not.toHaveClass("mod", "add", "del");
  expect(within(item(/README\.md/)).queryByText("M")).toBeNull();
  for (const folder of ["src", "queries", "docs"]) expect(item(folder), folder).toHaveClass("dirty");
  for (const folder of ["assets", "data"]) expect(item(folder), folder).not.toHaveClass("dirty");
});

// S-DT-5
test("the colours follow the worktree: a file staged and then committed loses its letter", async () => {
  const { api, user } = await renderFiles();
  await user.click(await screen.findByRole("treeitem", { name: "src" }));
  await user.click(await screen.findByRole("treeitem", { name: "queries" }));
  expect(await screen.findByRole("treeitem", { name: /report\.sql/ })).toHaveClass("mod");
  api.seed.gitStatusBySession[SID]!.files = [];
  await user.click(screen.getByRole("button", { name: "Làm mới" }));
  await waitFor(() => expect(item(/report\.sql/)).not.toHaveClass("mod"));
});

// S-DT-5
test("files_search_results_are_separate_from_tree", async () => {
  const { user } = await renderFiles();
  await user.click(await screen.findByRole("treeitem", { name: "src" }));
  await screen.findByRole("treeitem", { name: "queries" });
  const navigation = screen.getByRole("tree");
  const box = await openSearch(user);
  await user.type(box, "orders");
  const results = within(await screen.findByRole("region", { name: "Kết quả tìm tệp" }));
  expect(await results.findByRole("treeitem", { name: /orders\.sql/ })).toBeVisible();
  expect(navigation).toBeInTheDocument();
  expect(navigation).not.toBeVisible();
  await user.clear(box);
  expect(screen.getByRole("tree")).toBe(navigation);
  expect(item("src")).toHaveAttribute("aria-expanded", "true");
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("searchbox")).toBeNull();
  expect(screen.getByRole("button", { name: "Tìm tệp" })).toHaveFocus();
});
// S-DT-5
test("the filter box shows the matches from the whole folder as a tree, folders open, after a short pause in typing", async () => {
  const { api, user } = await renderFiles();
  await screen.findByRole("treeitem", { name: /README\.md/ });
  await user.type(await openSearch(user), "queries");
  expect(await screen.findByRole("treeitem", { name: /orders\.sql/ })).toHaveAttribute("aria-level", "3");
  expect(names()).toEqual(["src", "queries", "orders.sql", "report.sql"]);
  expect(item("src")).toHaveAttribute("aria-expanded", "true");
  expect(calls(api, "filesFind").map(c => c.args)).toEqual([[SID, "queries"]]); // typed in one go: one question
  expect(screen.queryByRole("treeitem", { name: /README\.md/ })).toBeNull();
});

// S-DT-5
test("the colours show in the matches too; an open file is still marked", async () => {
  const { user } = await renderFiles();
  await user.type(await openSearch(user), "orders");
  expect(await screen.findByRole("treeitem", { name: /orders\.sql/ })).toHaveClass("mod");
  await user.click(item(/orders\.sql/));
  expect(item(/orders\.sql/)).toHaveAttribute("aria-selected", "true");
});

// S-DT-5
test("no match says so, a long list says it was cut, and clearing the box brings the tree back as it was", async () => {
  const { api, user } = await renderFiles();
  await user.click(await screen.findByRole("treeitem", { name: "src" }));
  await screen.findByRole("treeitem", { name: "queries" });
  const box = await openSearch(user);
  await user.type(box, "zzz");
  expect(await screen.findByText("Không có tệp nào khớp")).toBeInTheDocument();
  await user.clear(box);
  await user.type(box, "file");
  for (let n = 0; n < 305; n++) api.seed.filesBySession[SID]![`many/file${String(n).padStart(4, "0")}.txt`] = "x";
  await user.type(box, "{backspace}e");
  expect(await screen.findByText(/Chỉ hiện 300 tệp đầu/)).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Xoá bộ lọc" }));
  expect(box).toHaveValue("");
  await waitFor(() => expect(names()).toContain("README.md"));
  expect(item("src")).toHaveAttribute("aria-expanded", "true"); // the folder that was open is still open
  expect(screen.queryByText(/Chỉ hiện 300 tệp đầu/)).toBeNull();
});

// S-DT-7
test("a file row opens the file in the main area, and is the one marked as open", async () => {
  const { user } = await renderFiles();
  await user.click(await screen.findByRole("treeitem", { name: /README\.md/ }));
  expect(useUi.getState().viewer).toEqual({ kind: "file", sessionId: SID, path: "README.md" });
  expect(item(/README\.md/)).toHaveAttribute("aria-selected", "true");
  expect(item(/package\.json/)).toHaveAttribute("aria-selected", "false");
  expect(item("src")).not.toHaveAttribute("aria-selected"); // a folder is not "open"
  act(() => useUi.getState().closeViewer());
  expect(item(/README\.md/)).toHaveAttribute("aria-selected", "false");
  act(() => useUi.getState().openViewer({ kind: "file", sessionId: "s-wait", path: "README.md" }));
  expect(item(/README\.md/)).toHaveAttribute("aria-selected", "false"); // another session's file
});

// S-DT-6
test("it is a tree for assistive technology: one stop for Tab, a name, a level, and open or shut on folders", async () => {
  await renderFiles();
  await screen.findByRole("treeitem", { name: /README\.md/ });
  const stops = screen.getAllByRole("treeitem").filter(e => e.getAttribute("tabindex") === "0");
  expect(stops).toHaveLength(1);
  expect(stops[0]).toBe(screen.getAllByRole("treeitem")[0]);
  for (const row of screen.getAllByRole("treeitem")) {
    expect(row).toHaveAccessibleName();
    expect(row).toHaveAttribute("aria-level");
  }
});

// S-DT-6
test("arrow keys move over the rows; Home and End go to the first and the last", async () => {
  const { user } = await renderFiles();
  await screen.findByRole("treeitem", { name: /README\.md/ });
  item("assets").focus();
  await user.keyboard("{ArrowDown}");
  expect(item("data")).toHaveFocus();
  expect(item("data")).toHaveAttribute("tabindex", "0");
  expect(item("assets")).toHaveAttribute("tabindex", "-1");
  await user.keyboard("{ArrowUp}{ArrowUp}");
  expect(item("assets")).toHaveFocus(); // the first row: nowhere further up
  await user.keyboard("{End}");
  expect(item(/README\.md/)).toHaveFocus();
  await user.keyboard("{ArrowDown}");
  expect(item(/README\.md/)).toHaveFocus();
  await user.keyboard("{Home}");
  expect(item("assets")).toHaveFocus();
});

// S-DT-6
test("Right opens a folder, then goes into it; Left goes back to the folder, and shuts it", async () => {
  const { user } = await renderFiles();
  await screen.findByRole("treeitem", { name: /README\.md/ });
  item("src").focus();
  await user.keyboard("{ArrowRight}");
  expect(await screen.findByRole("treeitem", { name: "queries" })).toBeInTheDocument();
  expect(item("src")).toHaveAttribute("aria-expanded", "true");
  expect(item("src")).toHaveFocus(); // opening does not move
  await user.keyboard("{ArrowRight}");
  expect(item("queries")).toHaveFocus(); // an open folder: into its first entry
  await user.keyboard("{ArrowLeft}");
  expect(item("src")).toHaveFocus(); // from an entry: to the folder it is in
  expect(item("src")).toHaveAttribute("aria-expanded", "true");
  await user.keyboard("{ArrowLeft}");
  expect(item("src")).toHaveAttribute("aria-expanded", "false"); // on an open folder: shut it
  expect(screen.queryByRole("treeitem", { name: "queries" })).toBeNull();
  await user.keyboard("{ArrowLeft}");
  expect(item("src")).toHaveFocus(); // top level and shut: nothing further
});

// S-DT-6
test("Enter and Space open a folder or a file", async () => {
  const { user } = await renderFiles();
  await screen.findByRole("treeitem", { name: /README\.md/ });
  item("docs").focus();
  await user.keyboard("{Enter}");
  expect(await screen.findByRole("treeitem", { name: /ghi chú truy vấn/ })).toBeInTheDocument();
  await user.keyboard(" ");
  expect(screen.queryByRole("treeitem", { name: /ghi chú truy vấn/ })).toBeNull();
  item(/package\.json/).focus();
  await user.keyboard("{Enter}");
  expect(useUi.getState().viewer).toEqual({ kind: "file", sessionId: SID, path: "package.json" });
  act(() => useUi.getState().closeViewer());
  await user.keyboard(" ");
  expect(useUi.getState().viewer).toEqual({ kind: "file", sessionId: SID, path: "package.json" });
});

// S-DT-6
test("focus stays on the row that has it when the tree changes, and the stop falls back to the first row if its row is gone", async () => {
  const { user } = await renderFiles();
  await user.click(await screen.findByRole("treeitem", { name: "src" }));
  await user.click(await screen.findByRole("treeitem", { name: "queries" }));
  item(/orders\.sql/).focus();
  await user.keyboard("{ArrowDown}");
  expect(item(/report\.sql/)).toHaveFocus();
  await user.click(item("src")); // shut with the focus row inside it
  expect(screen.getAllByRole("treeitem").filter(e => e.getAttribute("tabindex") === "0")).toHaveLength(1);
});

// S-DT-8
test("the right-click menu of a file copies its full path", async () => {
  const { api, user } = await renderFiles();
  const writeText = vi.spyOn(navigator.clipboard, "writeText");
  await user.click(await screen.findByRole("treeitem", { name: "src" }));
  await user.click(await screen.findByRole("treeitem", { name: "queries" }));
  fireEvent.contextMenu(await screen.findByRole("treeitem", { name: /orders\.sql/ }), { clientX: 30, clientY: 40 });
  const menu = screen.getByRole("menu", { name: "Tác vụ với tệp" });
  expect(within(menu).getAllByRole("menuitem").map(e => e.textContent)).toEqual(["Sao chép đường dẫn", "Mở trong VS Code"]);
  await user.click(within(menu).getByRole("menuitem", { name: "Sao chép đường dẫn" }));
  const root = api.sessions.find(s => s.id === SID)!.cwd;
  expect(writeText).toHaveBeenCalledWith(`${root}\\src\\queries\\orders.sql`);
  await waitFor(() => expect(useFlash.getState().text).toBe("Đã sao chép đường dẫn"));
  expect(screen.queryByRole("menu")).toBeNull();
});

// S-DT-8
test("the menu opens a file in VS Code by its full path, and a folder the same way", async () => {
  const { api, user } = await renderFiles();
  const root = api.sessions.find(s => s.id === SID)!.cwd;
  fireEvent.contextMenu(await screen.findByRole("treeitem", { name: /package\.json/ }));
  await user.click(screen.getByRole("menuitem", { name: "Mở trong VS Code" }));
  expect(calls(api, "openInEditorAt").map(c => c.args)).toEqual([["local", `${root}\\package.json`, 1, undefined]]);
  fireEvent.contextMenu(item("src"));
  await user.click(screen.getByRole("menuitem", { name: "Mở trong VS Code" }));
  expect(calls(api, "openInEditor").at(-1)!.args).toEqual([`${root}\\src`]);
  expect(useUi.getState().viewer).toBeNull(); // a right click opens nothing
});

// S-DT-8
test("the menu key and Shift+F10 open the menu from the keyboard, and Esc gives the focus back to the row", async () => {
  const { user } = await renderFiles();
  await screen.findByRole("treeitem", { name: /README\.md/ });
  item(/README\.md/).focus();
  await user.keyboard("{ContextMenu}");
  expect(screen.getByRole("menu", { name: "Tác vụ với tệp" })).toBeInTheDocument();
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("menu")).toBeNull();
  expect(item(/README\.md/)).toHaveFocus();
  await user.keyboard("{Shift>}{F10}{/Shift}");
  expect(screen.getByRole("menu")).toBeInTheDocument();
});

// S-DT-8
test("a failure to open the editor is told in a flash, not a dialog", async () => {
  const api = new FakeApi();
  api.failNext("openInEditorAt", "[vs_code_cli_missing] VS Code's `code` command was not found.");
  const { user } = await renderFiles(api);
  fireEvent.contextMenu(await screen.findByRole("treeitem", { name: /package\.json/ }));
  await user.click(screen.getByRole("menuitem", { name: "Mở trong VS Code" }));
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "Không tìm thấy lệnh mở VS Code", detail: expect.stringMatching(/not found/i) }));
});

test("English labels", async () => {
  setLanguage("en");
  const { user } = await renderFiles();
  await screen.findByRole("treeitem", { name: /README\.md/ });
  expect(screen.getByRole("tree", { name: "Session files" })).toBeInTheDocument();
  fireEvent.contextMenu(item(/README\.md/));
  const menu = screen.getByRole("menu", { name: "File actions" });
  expect(within(menu).getAllByRole("menuitem").map(e => e.textContent)).toEqual(["Copy path", "Open in VS Code"]);
  await user.keyboard("{Escape}");
  await user.click(screen.getByRole("button", { name: "Search files" }));
  await user.type(screen.getByRole("searchbox", { name: "Filter by name" }), "zzz");
  expect(await screen.findByText("No file matches")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Clear filter" }));
  expect(screen.getByRole("button", { name: "Refresh" })).toBeInTheDocument();
});
