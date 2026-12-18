import { act, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import App from "./App";
import LegacyApp from "../app/App";
import { FakeApi } from "../ipc/fake";
import { useHosts } from "../state/hosts";
import { useProjects } from "../state/projects";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";
import { AddProject } from "./AddProject";
import css from "./Projects.css?raw";

// S-AP-1, S-VI-1
test.each([
  [/Clone từ URL/, "Chọn thư mục"],
  [/Tạo dự án mới/, "Đổi"],
] as const)("folder_picker_matches_field_height in %s", async (mode, button) => {
  renderWithApi(<AddProject onDone={() => {}} onClose={() => {}} />);
  await userEvent.click(screen.getByRole("button", { name: mode }));
  expect(screen.getByRole("button", { name: button })).toHaveClass("btn-sm");
});

// S-AP-1, S-AP-2
test("browse a multi-repo folder and import as group", async () => {
  const api = new FakeApi();
  api.nextFolder = "C:\\code\\suite";
  api.seed.scans["C:\\code\\suite"] = {
    kind: "multi_repo",
    path: "C:\\code\\suite",
    name: "suite",
    repos: [
      { name: "api", path: "C:\\code\\suite\\api", default_branch: "main" },
      { name: "web", path: "C:\\code\\suite\\web", default_branch: "main" },
    ],
  };
  const onDone = vi.fn();
  renderWithApi(<AddProject onDone={onDone} onClose={() => {}} />, api);
  await userEvent.click(screen.getByRole("button", { name: /Duyệt thư mục/ }));
  expect(await screen.findByText(/Tìm thấy 2 repo trong suite/)).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Có, nhập thành nhóm" }));
  expect(api.calls).toContainEqual({ name: "projectAdd", args: [{ path: "C:\\code\\suite", mode: "group" }] });
  expect(onDone).toHaveBeenCalled();
});

// S-AP-2
// S-GL-13
test("duplicate_name_shows_translated_title_and_detail", async () => {
  const api = new FakeApi();
  api.nextFolder = "C:\\elsewhere\\Project B";
  api.seed.scans["C:\\elsewhere\\Project B"] = { kind: "no_git", path: "C:\\elsewhere\\Project B", name: "Project B", repos: [] };
  renderWithApi(<AddProject onDone={() => {}} onClose={() => {}} />, api);
  await userEvent.click(screen.getByRole("button", { name: /Duyệt thư mục/ }));
  await userEvent.click(await screen.findByRole("button", { name: "Vẫn mở, không dùng Git" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Đã có dự án tên này");
  await userEvent.click(screen.getByText("Chi tiết", { selector: "summary" }));
  expect(screen.getByText('A project named "Project B" already exists')).toBeVisible();
  expect(screen.getByRole("dialog")).toBeInTheDocument();
});

// S-AP-1, S-AP-3
test("clone needs url and destination, shows git errors", async () => {
  const api = new FakeApi();
  api.nextFolder = "C:\\code";
  renderWithApi(<AddProject onDone={() => {}} onClose={() => {}} />, api);
  await userEvent.click(screen.getByRole("button", { name: /Clone từ URL/ }));
  const go = screen.getByRole("button", { name: "Clone" });
  const url = screen.getByLabelText("Git URL");
  const destination = screen.getByRole("button", { name: "Chọn thư mục" });
  expect(url).toHaveFocus();
  expect(url.compareDocumentPosition(destination)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  expect(go).toBeDisabled();
  await userEvent.type(url, "https://host/org/missing.git");
  await userEvent.click(destination);
  expect(go).toBeEnabled();
  await userEvent.click(go);
  expect(await screen.findByRole("alert")).toHaveTextContent("repository not found");
});

// S-AP-1, S-AP-4
test("create validates the name", async () => {
  const api = new FakeApi();
  api.nextFolder = "C:\\code";
  renderWithApi(<AddProject onDone={() => {}} onClose={() => {}} />, api);
  await userEvent.click(screen.getByRole("button", { name: /Tạo dự án mới/ }));
  await userEvent.type(screen.getByLabelText("Tên"), "bad/name");
  await userEvent.click(screen.getByRole("button", { name: "Đổi" }));
  await userEvent.click(screen.getByRole("button", { name: "Tạo dự án" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Invalid project name");
});

// Extras beyond the plan.
function suite(api: FakeApi) {
  api.nextFolder = "C:\\code\\suite";
  api.seed.scans["C:\\code\\suite"] = {
    kind: "multi_repo",
    path: "C:\\code\\suite",
    name: "suite",
    repos: [
      { name: "api", path: "C:\\code\\suite\\api", default_branch: "main" },
      { name: "web", path: "C:\\code\\suite\\web", default_branch: "main" },
    ],
  };
}

// S-AP-2
test("a folder that is one repo is added at once, by the repo's own path; a cancelled picker changes nothing", async () => {
  const api = new FakeApi();
  const repo = { name: "solo", path: "C:\\code\\wrapper\\solo", default_branch: "main" };
  api.seed.scans["C:\\code\\wrapper"] = { kind: "repo", path: "C:\\code\\wrapper", name: "wrapper", repos: [repo] };
  const onDone = vi.fn();
  renderWithApi(<AddProject onDone={onDone} onClose={() => {}} />, api);
  await userEvent.click(screen.getByRole("button", { name: /Duyệt thư mục/ }));
  expect(api.calls.map(c => c.name)).toEqual(["pickFolder"]);
  expect(screen.getByRole("button", { name: /Duyệt thư mục/ })).toBeEnabled();
  api.nextFolder = "C:\\code\\wrapper";
  await userEvent.click(screen.getByRole("button", { name: /Duyệt thư mục/ }));
  await vi.waitFor(() => expect(onDone).toHaveBeenCalled());
  expect(api.calls).toContainEqual({ name: "projectAdd", args: [{ path: repo.path, mode: "repo" }] });
  expect(onDone.mock.calls[0]?.[0]).toMatchObject([{ name: "solo", kind: "repo" }]);
});

test("the group question can be answered No (separate) or Open as Folder; Back returns to the start", async () => {
  const api = new FakeApi();
  suite(api);
  renderWithApi(<AddProject onDone={() => {}} onClose={() => {}} />, api);
  await userEvent.click(screen.getByRole("button", { name: /Duyệt thư mục/ }));
  expect(await screen.findByText("api")).toBeInTheDocument();
  expect(screen.getByText("web")).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Quay lại" }));
  expect(screen.getByRole("button", { name: /Duyệt thư mục/ })).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: /Duyệt thư mục/ }));
  await userEvent.click(await screen.findByRole("button", { name: "Không, nhập riêng từng repo" }));
  expect(api.calls).toContainEqual({ name: "projectAdd", args: [{ path: "C:\\code\\suite", mode: "separate" }] });
});

test("a folder without Git offers Open as Folder and another folder", async () => {
  const api = new FakeApi();
  api.nextFolder = "C:\\code\\notes";
  api.seed.scans["C:\\code\\notes"] = { kind: "no_git", path: "C:\\code\\notes", name: "notes", repos: [] };
  api.seed.scans["C:\\code\\other"] = { kind: "no_git", path: "C:\\code\\other", name: "other", repos: [] };
  const onDone = vi.fn();
  renderWithApi(<AddProject onDone={onDone} onClose={() => {}} />, api);
  await userEvent.click(screen.getByRole("button", { name: /Duyệt thư mục/ }));
  expect(await screen.findByText("Thư mục này chưa có Git.")).toBeInTheDocument();
  api.nextFolder = "C:\\code\\other";
  await userEvent.click(screen.getByRole("button", { name: "Chọn thư mục khác" }));
  await vi.waitFor(() => expect(api.calls.filter(c => c.name === "projectScanFolder")).toHaveLength(2));
  await userEvent.click(screen.getByRole("button", { name: "Vẫn mở, không dùng Git" }));
  expect(api.calls).toContainEqual({ name: "projectAdd", args: [{ path: "C:\\code\\other", mode: "folder" }] });
  await vi.waitFor(() => expect(onDone).toHaveBeenCalled());
});

test("a scan that fails shows its message on the start step", async () => {
  const api = new FakeApi();
  api.nextFolder = "C:\\gone";
  renderWithApi(<AddProject onDone={() => {}} onClose={() => {}} />, api);
  await userEvent.click(screen.getByRole("button", { name: /Duyệt thư mục/ }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Folder does not exist: C:\\gone");
  expect(screen.getByRole("button", { name: /Clone từ URL/ })).toBeInTheDocument();
});

// S-AP-3, S-AP-4
test("clone and create send what was typed, disable the form while running, and finish with the new project", async () => {
  const api = new FakeApi();
  api.nextFolder = "C:\\code";
  let finish: () => void = () => {};
  const real = api.projectClone.bind(api);
  api.projectClone = (url, dest) => new Promise(resolve => (finish = () => resolve(real(url, dest))));
  const onDone = vi.fn();
  renderWithApi(<AddProject onDone={onDone} onClose={() => {}} />, api);
  await userEvent.click(screen.getByRole("button", { name: /Clone từ URL/ }));
  await userEvent.type(screen.getByLabelText("Git URL"), "  https://host/org/shiny.git ");
  await userEvent.click(screen.getByRole("button", { name: "Chọn thư mục" }));
  expect(screen.getByLabelText("Thư mục đích")).toHaveValue("C:\\code");
  await userEvent.click(screen.getByLabelText("Git URL"));
  await userEvent.keyboard("{Enter}"); // Enter in the form submits like the Clone button
  expect(await screen.findByRole("button", { name: "Đang clone…" })).toBeDisabled();
  expect(screen.getByLabelText("Git URL")).toBeDisabled();
  finish();
  await vi.waitFor(() => expect(onDone).toHaveBeenCalled());
  expect(api.calls).toContainEqual({ name: "projectClone", args: ["https://host/org/shiny.git", "C:\\code"] });
  expect(onDone.mock.calls[0]?.[0]).toMatchObject([{ name: "shiny", root_path: "C:\\code\\shiny" }]);
});

// S-AP-4
test("create passes the trimmed name and the chosen parent folder", async () => {
  const api = new FakeApi();
  api.nextFolder = "C:\\code";
  const onDone = vi.fn();
  renderWithApi(<AddProject onDone={onDone} onClose={() => {}} />, api);
  await userEvent.click(screen.getByRole("button", { name: /Tạo dự án mới/ }));
  expect(screen.getByRole("button", { name: "Tạo dự án" })).toBeDisabled();
  await userEvent.type(screen.getByLabelText("Tên"), " my-project ");
  await userEvent.click(screen.getByRole("button", { name: "Đổi" }));
  await userEvent.click(screen.getByRole("button", { name: "Tạo dự án" }));
  await vi.waitFor(() => expect(onDone).toHaveBeenCalled());
  expect(api.calls).toContainEqual({ name: "projectCreate", args: ["my-project", "C:\\code"] });
});

test("Esc and the close button close the dialog, and a call that ends after it closed opens nothing", async () => {
  const api = new FakeApi();
  api.nextFolder = "C:\\code";
  let finish: () => void = () => {};
  const real = api.projectClone.bind(api);
  api.projectClone = (url, dest) => new Promise(resolve => (finish = () => resolve(real(url, dest))));
  const onClose = vi.fn();
  const onDone = vi.fn();
  const { unmount } = renderWithApi(<AddProject onDone={onDone} onClose={onClose} />, api);
  await userEvent.keyboard("{Escape}");
  expect(onClose).toHaveBeenCalledTimes(1);
  await userEvent.click(screen.getByRole("button", { name: "Đóng" }));
  expect(onClose).toHaveBeenCalledTimes(2);
  await userEvent.click(screen.getByRole("button", { name: /Clone từ URL/ }));
  await userEvent.type(screen.getByLabelText("Git URL"), "https://host/org/shiny.git");
  await userEvent.click(screen.getByRole("button", { name: "Chọn thư mục" }));
  await userEvent.click(screen.getByRole("button", { name: "Clone" }));
  unmount();
  finish();
  await new Promise(r => setTimeout(r, 20));
  expect(onDone).not.toHaveBeenCalled();
});

function oneRepoAt(api: FakeApi, path: string) {
  api.nextFolder = path;
  api.seed.scans[path] = { kind: "repo", path, name: "fresh", repos: [{ name: "fresh", path, default_branch: "main" }] };
}

test("in the app: adding a project closes the dialog and shows the empty project heading", async () => {
  const api = new FakeApi();
  oneRepoAt(api, "C:\\code\\fresh");
  const { user } = renderWithApi(<App />, api);
  await user.click(await screen.findByRole("button", { name: "Tài khoản" }));
  await user.click(screen.getByRole("menuitem", { name: "Dự án" }));
  await user.click(screen.getByRole("button", { name: "Thêm dự án" }));
  expect(screen.getByRole("dialog", { name: "Thêm dự án" })).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: /Duyệt thư mục/ }));
  await user.keyboard("{Escape}");
  expect(await screen.findByRole("heading", { name: /^fresh/ })).toBeVisible();
  expect(screen.queryByRole("button", { name: /^fresh/ })).not.toBeInTheDocument();
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  expect(useUi.getState().dialog).toBeNull();
  expect(useUi.getState().createDialog.open).toBe(false);
});

test("in the app: opened from Create worktree, it hands the new project back to that dialog", async () => {
  const api = new FakeApi();
  oneRepoAt(api, "C:\\code\\fresh");
  const { user } = renderWithApi(<LegacyApp />, api);
  await screen.findByRole("button", { name: /^Project A/ });
  act(() => useUi.getState().openDialog({ kind: "addProject", returnTo: "createWorktree" }));
  await user.click(await screen.findByRole("button", { name: /Duyệt thư mục/ }));
  await vi.waitFor(() => expect(useUi.getState().createDialog.open).toBe(true));
  const fresh = (await api.projectsList()).find(p => p.name === "fresh");
  expect(useUi.getState().createDialog).toEqual({ open: true, projectId: fresh?.id });
  expect(useUi.getState().dialog).toBeNull();
});

// S-AP-1
test("the start step offers local and remote options even without projects", async () => {
  renderWithApi(<AddProject onDone={() => {}} onClose={() => {}} />);
  for (const [name, help] of [
    [/Duyệt thư mục/, /repo Git, hoặc thư mục chứa nhiều repo/],
    [/Thêm repo từ máy khác/, /repo Git có sẵn trên máy SSH hoặc WSL/],
    [/Clone từ URL/, /Clone một repo Git từ xa/],
    [/Tạo dự án mới/, /thư mục trống/],
  ] as const) {
    expect(screen.getByRole("button", { name })).toHaveTextContent(help);
  }
});
test.each(["empty", "populated"])("remote_between_clone_and_create (%s)", async projects => {
  const api = new FakeApi();
  if (projects === "empty") api.seed.projects = [];
  renderWithApi(<AddProject onDone={() => {}} onClose={() => {}} />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api)]);
  });

  const options = screen.getAllByRole("button").filter(button => button !== screen.getByRole("button", { name: "Đóng" }));
  expect(options.map(button => button.textContent)).toEqual([
    expect.stringContaining("Duyệt thư mục"),
    expect.stringContaining("Clone từ URL"),
    expect.stringContaining("Thêm repo từ máy khác"),
    expect.stringContaining("Tạo dự án mới"),
    ...(projects === "populated" ? [expect.stringContaining("Đăng ký trên máy")] : []),
  ]);
  expect(options[0]).toHaveFocus();
  const label = screen.getByText("Cách khác để thêm");
  const secondary = screen.getByRole("list", { name: "Cách khác để thêm" });
  const browse = screen.getByRole("button", { name: /Duyệt thư mục/ });
  const clone = screen.getByRole("button", { name: /Clone từ URL/ });
  expect(browse.compareDocumentPosition(label)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  expect(label.compareDocumentPosition(clone)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  const rows = within(secondary).getAllByRole("listitem");
  expect(rows.map(row => within(row).getByRole("button"))).toEqual(options.slice(1));
});
test("arrow keys move and wrap focus across the start actions", async () => {
  const { user } = renderWithApi(<AddProject onDone={() => {}} onClose={() => {}} />);
  const browse = screen.getByRole("button", { name: /Duyệt thư mục/ });
  const clone = screen.getByRole("button", { name: /Clone từ URL/ });
  const create = screen.getByRole("button", { name: /Tạo dự án mới/ });
  expect(browse).toHaveFocus();
  await user.keyboard("{ArrowDown}");
  expect(clone).toHaveFocus();
  await user.keyboard("{ArrowUp}");
  expect(browse).toHaveFocus();
  await user.keyboard("{ArrowUp}");
  expect(create).toHaveFocus();
  await user.keyboard("{ArrowDown}");
  expect(browse).toHaveFocus();
});

// S-AP-1, S-AP-3: P7 keeps native form controls while using the shared primitives.
test("P7 form uses a stable 480px dialog and primitive controls", async () => {
  const { user } = renderWithApi(<AddProject onDone={() => {}} onClose={() => {}} />);
  expect(screen.getByRole("dialog")).toHaveStyle({ width: "480px" });
  await user.click(screen.getByRole("button", { name: /Clone từ URL/ }));
  expect(screen.getByLabelText("Git URL")).toHaveClass("input");
  expect(screen.getByRole("button", { name: "Clone" })).toHaveClass("btn", "btn-default");
});

// S-AP-1 (C4): the start options share one left edge; `.btn` (inline-flex, centred) must not win over the grid
test("Add project options lay out as a grid that beats the button's centring", () => {
  expect(css).toMatch(/\.btn\.ap-opt\s*\{[^}]*display:\s*grid/);
});
