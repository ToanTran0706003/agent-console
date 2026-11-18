import { act, screen, waitFor } from "@testing-library/react";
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
// S-SE-5
it.each(["ask", "run_by_default", "skip_by_default", "ask-checked", "ask-empty"] as const)("S-SE-5 setup policy %s sends the explicit choice only when asked", async policy => {
  const api = new FakeApi();
  api.seed.projects[1]!.config.workflow = { ...api.seed.projects[1]!.config.workflow, setup_script: policy === "ask-empty" ? "" : "echo setup", setup_policy: policy.startsWith("ask") ? "ask" : policy as "run_by_default" | "skip_by_default" };
  const { user } = renderWithApi(<CreateWorktreeDialog />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    useUi.getState().openCreate({ projectId: "b" });
  });
  if (policy === "ask" || policy === "ask-checked") {
    const checkbox = screen.getByRole("checkbox", { name: "Run setup script" });
    expect(checkbox).toBeChecked();
    if (policy === "ask") await user.click(checkbox);
  } else expect(screen.queryByRole("checkbox", { name: "Run setup script" })).toBeNull();
  await user.keyboard("{Control>}{Enter}{/Control}");
  await waitFor(() => expect(api.calls.some(c => c.name === "sessionCreate")).toBe(true));
  const input = api.calls.find(c => c.name === "sessionCreate")!.args[0] as { run_setup?: boolean };
  expect(input.run_setup ?? null).toBe(policy === "ask" ? false : policy === "ask-checked" ? true : null);
});

// S-SE-5
it("S-SE-5 the dialog inherits the project's base branch", async () => {
  const api = new FakeApi();
  api.seed.projects[1]!.config.workflow.base_ref = "feat/login";
  const { user } = renderWithApi(<CreateWorktreeDialog />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    useUi.getState().openCreate({ projectId: "b" });
  });
  expect(await screen.findByText("The new branch starts from feat/login. Change it in Advanced.")).toBeInTheDocument();
  await user.keyboard("{Control>}{Enter}{/Control}");
  await waitFor(() => expect(api.calls.find(c => c.name === "sessionCreate")?.args[0]).toMatchObject({ base_ref: "feat/login" }));
});
