import { act, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { FakeApi } from "../../ipc/fake";
import { useProjects } from "../../state/projects";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { CreateWorktreeDialog } from "./CreateWorktreeDialog";

// S-CW-4, S-CW-7
test.each(["claude", "codex"] as const)("missing %s blocks chat creation and keyboard submission", async agent => {
  const api = new FakeApi();
  api.seed.appInfo[`${agent}_version`] = null;
  const { user } = renderWithApi(<CreateWorktreeDialog />, api);
  await act(async () => {
    await useProjects.getState().load(api);
    useUi.getState().openCreate({ projectId: "b" });
  });
  await user.selectOptions(screen.getByLabelText("Agent"), agent);
  expect(await screen.findByText(`${agent === "claude" ? "Claude Code" : "Codex"} chưa được cài trên máy này.`)).toHaveClass("settings-description");
  expect(screen.getByRole("button", { name: "Tạo" })).toBeDisabled();
  await user.keyboard("{Control>}{Enter}{/Control}");
  expect(api.calls.some(c => c.name === "sessionCreate")).toBe(false);
  await user.click(screen.getByRole("radio", { name: "Terminal" }));
  expect(screen.getByRole("button", { name: "Tạo" })).toBeEnabled();
  await user.selectOptions(screen.getByLabelText("Agent"), "blank");
  expect(screen.queryByText(/chưa được cài trên máy này/)).toBeNull();
  expect(screen.getByRole("button", { name: "Tạo" })).toBeEnabled();
});
