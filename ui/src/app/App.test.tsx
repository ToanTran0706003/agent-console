import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import App from "./App";
import { renderWithApi } from "../test/render";
import type { EventName, EventPayload } from "../ipc/api";
import { FakeApi } from "../ipc/fake";
import { useUi } from "../state/ui";

// S-GL-3, S-SH-1: the name is not in the title bar any more (the logo is a glyph, the name stays in the window title)
test("renders the shell once the settings have loaded", async () => {
  renderWithApi(<App />);
  // the shell appears once the settings have loaded
  expect(await screen.findByRole("banner")).toBeInTheDocument();
});

test.each(["plus", "option", "empty"] as const)("Add project from %s suspends one modal and cancel restores the entire draft and focus", async entry => {
  const api = new FakeApi();
  if (entry === "empty") { api.seed.projects = []; api.seed.sessions = []; }
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("banner");
  act(() => useUi.getState().openCreate({ projectId: "a", agent: "codex" }));
  let create = await screen.findByRole("dialog", { name: "Phiên mới" });
  if (entry !== "empty") await user.selectOptions(within(create).getByLabelText("Dự án"), "b");
  await user.click(within(create).getByRole("tab", { name: "Tên" }));
  await user.type(within(create).getByLabelText(/Tạo từ/), "draft workspace");
  await user.click(within(create).getByRole("button", { name: /Nâng cao/ }));
  if (entry !== "empty") await user.type(within(create).getByLabelText("Tên nhánh"), "feature/draft");
  await user.type(within(create).getByLabelText("Ghi chú"), "keep this note");
  await user.click(within(create).getByRole("checkbox", { name: "Nhóm agent" }));
  if (entry === "option") await user.selectOptions(within(create).getByLabelText("Dự án"), "__add");
  else await user.click(within(create).getByRole("button", { name: "Thêm dự án" }));
  const add = await screen.findByRole("dialog", { name: "Thêm dự án" });
  expect(screen.getAllByRole("dialog", { hidden: true })).toHaveLength(1);
  expect(document.querySelectorAll(".modal-backdrop")).toHaveLength(1);
  expect(add).toContainElement(document.activeElement as HTMLElement);
  await user.keyboard("{Control>}{Enter}{/Control}");
  expect(api.calls.some(c => c.name === "sessionCreate")).toBe(false);
  await user.keyboard("{Escape}");
  create = await screen.findByRole("dialog", { name: "Phiên mới" });
  expect(screen.getAllByRole("dialog", { hidden: true })).toHaveLength(1);
  expect(document.querySelectorAll(".modal-backdrop")).toHaveLength(1);
  expect(create).toContainElement(document.activeElement as HTMLElement);
  if (entry !== "empty") expect(within(create).getByLabelText("Dự án")).toHaveValue("b");
  expect(within(create).getByLabelText(/Tạo từ/)).toHaveValue("draft workspace");
  if (entry !== "empty") expect(within(create).getByLabelText("Tên nhánh")).toHaveValue("feature/draft");
  expect(within(create).getByLabelText("Ghi chú")).toHaveValue("keep this note");
  expect(within(create).getByLabelText("Agent")).toHaveValue("codex");
  expect(within(create).getByRole("checkbox", { name: "Nhóm agent" })).toBeChecked();
});

test.each(["plus", "option", "empty"] as const)("Add project from %s resumes a single Create modal with the new project selected", async entry => {
  const api = new FakeApi();
  if (entry === "plus") {
    const emit = api.emit.bind(api);
    vi.spyOn(api, "emit").mockImplementation(<E extends EventName>(event: E, payload: EventPayload[E]) => {
      if (event !== "projects-changed") emit<E>(event, payload);
    });
  }
  const branchDraft = entry === "option";
  api.nextFolder = "C:\\fixtures\\new-repo";
  api.seed.scans[api.nextFolder] = {
    kind: "repo", path: api.nextFolder, name: "new-repo",
    repos: [{ name: "new-repo", path: api.nextFolder, default_branch: "main" }],
  };
  if (entry === "empty") { api.seed.projects = []; api.seed.sessions = []; }
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("banner");
  act(() => useUi.getState().openCreate({ projectId: "a", agent: "codex" }));
  let create = await screen.findByRole("dialog", { name: "Phiên mới" });
  await user.click(within(create).getByRole("tab", { name: branchDraft ? "Nhánh" : "Tên" }));
  await user.type(within(create).getByLabelText(/Tạo từ/), branchDraft ? "feature/old-repo" : "retained name");
  await user.click(within(create).getByRole("button", { name: /Nâng cao/ }));
  if (entry !== "empty") await user.type(within(create).getByLabelText("Tên nhánh"), "old-repo-branch");
  if (entry === "option") await user.selectOptions(within(create).getByLabelText("Dự án"), "__add");
  else await user.click(within(create).getByRole("button", { name: "Thêm dự án" }));
  const add = await screen.findByRole("dialog", { name: "Thêm dự án" });
  expect(screen.getAllByRole("dialog", { hidden: true })).toHaveLength(1);
  await user.click(within(add).getByRole("button", { name: /Duyệt thư mục/ }));
  // FakeApi's folder picker and projectAdd run in memory; no filesystem or service is used.
  create = await screen.findByRole("dialog", { name: "Phiên mới" });
  const added = api.calls.find(c => c.name === "projectAdd");
  expect(added).toBeDefined();
  const newProject = api.seed.projects.at(-1)!;
  await waitFor(() => expect(within(create).getByLabelText("Dự án")).toHaveValue(newProject.id));
  expect(screen.getAllByRole("dialog", { hidden: true })).toHaveLength(1);
  expect(document.querySelectorAll(".modal-backdrop")).toHaveLength(1);
  expect(create).toContainElement(document.activeElement as HTMLElement);
  expect(within(create).getByLabelText(/Tạo từ/)).toHaveValue(branchDraft ? "" : "retained name");
  expect(within(create).getByLabelText("Agent")).toHaveValue("codex");
  expect(within(create).getByLabelText("Tên nhánh")).toHaveValue("");
});

test("closing Create worktree after cancelling Add project returns focus to the original opener", async () => {
  const { user } = renderWithApi(<App />);
  const opener = await screen.findByRole("button", { name: "Tạo phiên mới cho Project A" });
  await user.click(opener);
  const create = await screen.findByRole("dialog", { name: "Phiên mới" });
  await user.click(within(create).getByRole("button", { name: "Thêm dự án" }));
  await screen.findByRole("dialog", { name: "Thêm dự án" });
  await user.keyboard("{Escape}");
  await screen.findByRole("dialog", { name: "Phiên mới" });
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(opener).toHaveFocus();
});
