// The Files tab's tree in the style of VS Code (S-DT-10): a folder whose only entry is a folder is one row, "web/app/ui", and a
// button at the top shuts every open folder.
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { renderWithApi } from "../../test/render";
import { FilesView } from "../../next/FilesView";

const SID = "s-run";

/** The seed's folder plus a chain of folders that each hold only the next one: web > app > ui, and ui holds two files. */
function chainApi() {
  const api = new FakeApi();
  const files = api.seed.filesBySession[SID]!;
  files["web/app/ui/Button.tsx"] = "export {};\n";
  files["web/app/ui/Input.tsx"] = "export {};\n";
  return api;
}

async function renderFiles(api = chainApi()) {
  const r = renderWithApi(<FilesView sessionId={SID} />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useSessions.getState().load(api)]);
  });
  return r;
}
const calls = (api: FakeApi, name: string) => api.calls.filter(c => c.name === name);
const listed = (api: FakeApi) => calls(api, "filesList").map(c => c.args[1]);
const item = (name: string | RegExp) => screen.getByRole("treeitem", { name });
const names = () => screen.queryAllByRole("treeitem").map(e => e.querySelector(".fl-name")?.textContent);

// S-DT-10
test("a folder is read when it is opened, and one whose only entry is a folder merges with it into one row, down the chain", async () => {
  const { api, user } = await renderFiles();
  expect(item("web")).toHaveAttribute("aria-expanded", "false"); // not read yet: nothing is known of what is inside
  await user.click(item("web"));
  const merged = await screen.findByRole("treeitem", { name: "web/app/ui" });
  expect(screen.queryByRole("treeitem", { name: "web" })).toBeNull();
  expect(screen.queryByRole("treeitem", { name: "app" })).toBeNull();
  expect(merged).toHaveAttribute("aria-level", "1");
  expect(merged).toHaveAttribute("aria-expanded", "true");
  expect(await screen.findByRole("treeitem", { name: /Button\.tsx/ })).toHaveAttribute("aria-level", "2");
  expect(names().slice(names().indexOf("web/app/ui"), names().indexOf("web/app/ui") + 3)).toEqual(["web/app/ui", "Button.tsx", "Input.tsx"]);
  expect(listed(api)).toEqual(["", "web", "web/app", "web/app/ui"]);
});

// S-DT-10
test("the merged row opens and shuts the deepest folder, which stays read; a row that has been read shows merged even when shut", async () => {
  const { api, user } = await renderFiles();
  await user.click(item("web"));
  await user.click(await screen.findByRole("treeitem", { name: "web/app/ui" }));
  expect(item("web/app/ui")).toHaveAttribute("aria-expanded", "false");
  expect(screen.queryByRole("treeitem", { name: /Button\.tsx/ })).toBeNull();
  await user.click(item("web/app/ui"));
  expect(item("web/app/ui")).toHaveAttribute("aria-expanded", "true");
  expect(await screen.findByRole("treeitem", { name: /Button\.tsx/ })).toBeInTheDocument();
  expect(listed(api)).toEqual(["", "web", "web/app", "web/app/ui"]); // asked once each
});

// S-DT-10
test("a folder with two entries, or whose one entry is a file, is not merged", async () => {
  const { user } = await renderFiles();
  await user.click(item("src")); // seed: src holds queries and index.ts
  expect(await screen.findByRole("treeitem", { name: "queries" })).toHaveAttribute("aria-level", "2");
  expect(item("src")).toHaveAttribute("aria-expanded", "true");
  await user.click(item("docs")); // docs holds one file
  expect(await screen.findByRole("treeitem", { name: /ghi chú truy vấn\.md/ })).toHaveAttribute("aria-level", "2");
  expect(item("docs")).toBeInTheDocument();
});

// S-DT-6, S-DT-10
test("from the keyboard the merged row works as any folder, and the focus stays on it when its name grows", async () => {
  const { user } = await renderFiles();
  await screen.findByRole("treeitem", { name: "web" });
  item("web").focus();
  await user.keyboard("{Enter}");
  const merged = await screen.findByRole("treeitem", { name: "web/app/ui" });
  expect(merged).toHaveFocus(); // the row that had the focus is the same row, with a longer name
  await user.keyboard("{ArrowRight}");
  expect(await screen.findByRole("treeitem", { name: /Button\.tsx/ })).toHaveFocus(); // an open folder: into its first entry
  await user.keyboard("{ArrowLeft}");
  expect(merged).toHaveFocus();
  await user.keyboard("{ArrowLeft}"); // an open folder shuts
  expect(merged).toHaveAttribute("aria-expanded", "false");
  await user.keyboard("{ArrowRight}");
  expect(merged).toHaveAttribute("aria-expanded", "true");
  expect(screen.getAllByRole("treeitem").filter(e => e.getAttribute("tabindex") === "0")).toHaveLength(1);
});

// S-DT-8, S-DT-10
test("the menu of a merged row is the menu of the deepest folder: its full path", async () => {
  const { api, user } = await renderFiles();
  await user.click(item("web"));
  const writeText = vi.spyOn(navigator.clipboard, "writeText");
  fireEvent.contextMenu(await screen.findByRole("treeitem", { name: "web/app/ui" }), { clientX: 30, clientY: 40 });
  await user.click(within(screen.getByRole("menu")).getByRole("menuitem", { name: "Sao chép đường dẫn" }));
  const root = api.sessions.find(s => s.id === SID)!.cwd;
  expect(writeText).toHaveBeenCalledWith(`${root}\\web\\app\\ui`);
});

// S-DT-10
test("when the folder changes under it the merge follows: a new sibling of the middle folder splits the row, and the open folders stay open", async () => {
  const { api, user } = await renderFiles();
  await user.click(item("web"));
  await screen.findByRole("treeitem", { name: "web/app/ui" });
  api.seed.filesBySession[SID]!["web/app/extra.txt"] = "x";
  await user.click(screen.getByRole("button", { name: "Làm mới" }));
  const row = await screen.findByRole("treeitem", { name: "web/app" });
  expect(row).toHaveAttribute("aria-expanded", "true");
  expect(item("ui")).toHaveAttribute("aria-expanded", "true");
  expect(item("ui")).toHaveAttribute("aria-level", "2");
  expect(item(/extra\.txt/)).toHaveAttribute("aria-level", "2");
});

// S-DT-10
test("Collapse all is a button with a name and a tooltip at the top of the tree", async () => {
  const { user } = await renderFiles();
  const button = screen.getByRole("button", { name: "Thu gọn tất cả" });
  expect(within(button.closest("header")!).getByRole("searchbox", { name: "Lọc theo tên" })).toBeInTheDocument();
  expect(button.querySelector("svg")).toHaveAttribute("aria-hidden", "true");
  await user.hover(button);
  expect(await screen.findByRole("tooltip")).toHaveTextContent("Thu gọn tất cả");
});

// S-DT-10
test("Collapse all shuts every open folder, nested ones included, without asking the core again; opening one again shows what was read", async () => {
  const { api, user } = await renderFiles();
  await user.click(item("src"));
  await user.click(await screen.findByRole("treeitem", { name: "queries" }));
  await user.click(item("docs"));
  await user.click(item("web"));
  await screen.findByRole("treeitem", { name: "web/app/ui" });
  const asked = listed(api).length;
  await user.click(screen.getByRole("button", { name: "Thu gọn tất cả" }));
  expect(screen.queryAllByRole("treeitem").filter(e => e.getAttribute("aria-expanded") === "true")).toEqual([]);
  expect(names()).toEqual(["assets", "data", "dist", "docs", "node_modules", "src", "web/app/ui", ".gitignore", "package.json", "README.md"]);
  expect(listed(api)).toHaveLength(asked);
  await user.click(item("src"));
  expect(await screen.findByRole("treeitem", { name: "queries" })).toHaveAttribute("aria-expanded", "false"); // shut with the rest
  expect(listed(api)).toHaveLength(asked);
});

// S-DT-10
test("Collapse all does nothing when nothing is open, and keeps the focus on itself", async () => {
  const { api, user } = await renderFiles();
  await screen.findByRole("treeitem", { name: "web" });
  const button = screen.getByRole("button", { name: "Thu gọn tất cả" });
  await user.click(button);
  expect(button).toHaveFocus();
  expect(button).toBeEnabled();
  expect(listed(api)).toEqual([""]);
});

// S-DT-10
test("English: Collapse all", async () => {
  setLanguage("en");
  await renderFiles();
  expect(await screen.findByRole("button", { name: "Collapse all" })).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("treeitem", { name: "web" })).toBeInTheDocument());
});
