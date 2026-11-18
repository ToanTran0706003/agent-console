import { screen, waitFor, within } from "@testing-library/react";
import { expect, test } from "vitest";
import App from "./App";
import { FakeApi } from "../ipc/fake";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";
import css from "./layout.css?raw";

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
