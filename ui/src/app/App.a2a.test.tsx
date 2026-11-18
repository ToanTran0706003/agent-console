import { screen, waitFor, within } from "@testing-library/react";
import { expect, test } from "vitest";
import App from "./App";
import { FakeApi } from "../ipc/fake";
import { previewFake } from "../ipc/preview";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";
import css from "./layout.css?raw";

async function startOnboarding(api: FakeApi) {
  const view = renderWithApi(<App />, api);
  await view.user.click(await screen.findByRole("button", { name: "Bắt đầu" }));
  return view;
}

// S-OB-1
test("Get started on an empty install opens Add project, and the added project is preselected for the first session", async () => {
  const api = previewFake("empty");
  const { user } = await startOnboarding(api);

  const add = await screen.findByRole("dialog", { name: "Thêm dự án" });
  await user.click(within(add).getByRole("button", { name: /Duyệt thư mục/ }));

  expect(api.calls.map(c => c.name)).toContain("pickFolder");
  await waitFor(() => expect(api.seed.projects).toHaveLength(1));
  const dialog = await screen.findByRole("dialog", { name: "Tạo worktree" });
  expect(within(dialog).getByLabelText("Dự án")).toHaveValue(api.seed.projects[0]!.id);
});

// S-OB-1
test("closing Add project on first run leaves the empty shell, no create dialog", async () => {
  const api = previewFake("empty");
  const { user } = await startOnboarding(api);

  await screen.findByRole("dialog", { name: "Thêm dự án" });
  await user.keyboard("{Escape}");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(api.calls.map(c => c.name)).not.toContain("projectAdd");
  expect(screen.getByTestId("shell-empty")).toBeVisible();
  // the Bắt đầu button is gone with the welcome dialog: focus lands on the empty screen's own Add project
  expect(within(screen.getByTestId("shell-empty")).getByRole("button", { name: "Thêm dự án" })).toHaveFocus();
});

// S-OB-1
test.each([false, true])("with existing projects Get started only finishes onboarding (hidden: %s)", async hidden => {
  const api = new FakeApi();
  api.seed.settings.onboarding_done = false;
  api.seed.projects = api.seed.projects.map(project => ({ ...project, hidden }));
  await startOnboarding(api);

  expect(api.seed.settings.onboarding_done).toBe(true);
  expect(api.calls.map(c => c.name)).not.toContain("pickFolder");
  expect(screen.queryByRole("dialog")).toBeNull();
});

// S-SH-2, S-OB-3
test("Git warning and recheck share a responsive row", () => {
  expect(css).toMatch(/\.main-git-warning\s*\{[^}]*flex-direction:\s*row/);
});

// S-SH-2
test.each([false, true])("first project action also handles hidden projects (%s)", async hidden => {
  const api = new FakeApi();
  api.seed.projects = hidden ? api.seed.projects.map(p => ({ ...p, hidden: true })) : [];
  const { user } = renderWithApi(<App />, api);
  const empty = await screen.findByTestId("shell-empty");
  expect(await within(empty).findByRole("heading", { name: "Thêm dự án đầu tiên" })).toBeInTheDocument();
  expect(within(empty).getByText("Agent Console làm việc trong thư mục mã nguồn của bạn. Thêm một thư mục để bắt đầu phiên đầu tiên.")).toBeInTheDocument();
  expect(within(empty).queryByText("Ctrl N")).toBeNull();
  await user.click(within(empty).getByRole("button", { name: "Thêm dự án" }));
  expect(useUi.getState().dialog).toEqual({ kind: "addProject" });
});

// S-SH-2, S-OB-3
test.each([false, true])("missing Git can be checked again with projects present (%s)", async projects => {
  const api = new FakeApi();
  if (!projects) api.seed.projects = [];
  api.seed.appInfo.git_version = null;
  const { user } = renderWithApi(<App />, api);
  const empty = await screen.findByTestId("shell-empty");
  expect(await within(empty).findByText("Không tìm thấy Git. Cài Git để tạo worktree.")).toBeInTheDocument();
  if (projects) expect(within(empty).getByText("Ctrl N")).toBeInTheDocument();
  api.seed.appInfo.git_version = "git version 2.54.0";
  await user.click(within(empty).getByRole("button", { name: "Kiểm tra lại" }));
  await waitFor(() => expect(within(empty).queryByText("Không tìm thấy Git. Cài Git để tạo worktree.")).toBeNull());
  expect(api.calls.filter(c => c.name === "appInfo").length).toBeGreaterThan(1);
});
