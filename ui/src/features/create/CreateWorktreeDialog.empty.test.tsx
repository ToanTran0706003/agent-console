import { act, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { setLanguage, t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useProjects } from "../../state/projects";
import { useHosts } from "../../state/hosts";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { CreateWorktreeDialog } from "./CreateWorktreeDialog";

// UI_AUDIT_2 A1: Ctrl+N on a fresh install (no projects yet) opened a dialog that threw and took the whole window down
it.each(["vi", "en"] as const)("opens without a project instead of crashing in %s", async language => {
  setLanguage(language);
  const api = new FakeApi();
  api.seed.projects = []; api.seed.sessions = [];
  renderWithApi(<CreateWorktreeDialog />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    useUi.getState().openCreate({});
  });
  expect(await screen.findByRole("dialog")).toBeInTheDocument();
  expect(screen.queryByRole("combobox", { name: t("create.project") })).toBeNull();
  expect(screen.getByText(t("create.noProjects"))).toBeVisible();
  if (language === "vi") expect(screen.getByText("Hãy thêm một dự án trước khi tạo worktree.")).toBeVisible();
  expect(screen.getByRole("button", { name: t("create.addProject") })).toHaveTextContent(t("create.addProject"));
  expect(screen.getByRole("button", { name: t("create.submit") })).toBeDisabled();
  expect(screen.getByLabelText(new RegExp(t("create.from")))).toBeVisible();
});
