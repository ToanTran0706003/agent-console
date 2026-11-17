import { act, screen } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useProjects } from "../../state/projects";
import { useHosts } from "../../state/hosts";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { CreateWorktreeDialog } from "./CreateWorktreeDialog";

beforeEach(() => setLanguage("en"));
// UI_AUDIT_2 A1: Ctrl+N on a fresh install (no projects yet) opened a dialog that threw and took the whole window down
it("opens without a project instead of crashing", async () => {
  const api = new FakeApi();
  api.seed.projects = []; api.seed.sessions = [];
  renderWithApi(<CreateWorktreeDialog />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    useUi.getState().openCreate({});
  });
  expect(await screen.findByRole("dialog")).toBeInTheDocument();
});
