import { screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { ChangesView } from "../../next/ChangesView";
import css from "./changes.css?raw";

// S-CG-1, S-CG-4, S-GL-12
test("git failure has an explanatory state and a working retry", async () => {
  const api = new FakeApi();
  api.seed.gitStatusBySession["s-run"] = { branch: "main", upstream: null, ahead: 0, behind: 0, files: [] };
  api.failNext("gitStatus", "[git] fatal: not a git repository");
  const { user } = renderWithApi(<ChangesView sessionId="s-run" />, api);
  const error = await screen.findByRole("alert");
  expect(within(error).getByRole("heading", { name: "Không tải được danh sách thay đổi" })).toBeInTheDocument();
  await user.click(within(error).getByText("Chi tiết", { selector: "summary" }));
  expect(within(error).getByText("fatal: not a git repository")).toHaveClass("raw-detail");
  expect(within(error).getByText("fatal: not a git repository")).toHaveAttribute("translate", "no");
  await user.click(within(error).getByRole("button", { name: "Thử lại" }));
  expect(await screen.findByText("Không có thay đổi")).toBeInTheDocument();
  expect(screen.queryByRole("alert")).toBeNull();
});

// S-CG-1
test("branch consumes remaining header width instead of a fixed cap", () => {
  expect(css).toMatch(/\.chg-head > \.tooltip-trigger:first-child\s*\{[^}]*flex:\s*1[^}]*min-width:\s*0/);
  expect(css).toMatch(/\.chg-branch\s*\{[^}]*width:\s*100%/);
  expect(css).not.toMatch(/\.chg-branch\s*\{[^}]*width:\s*136px/);
});
