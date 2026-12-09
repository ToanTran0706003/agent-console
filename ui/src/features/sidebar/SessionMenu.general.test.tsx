import { act, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { Session } from "../../bindings/Session";
import type { GeneralSettings } from "../../bindings/GeneralSettings";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { SETTINGS_BLOCK_DEFAULTS } from "../../ipc/seed";
import { useSettings } from "../../state/settings";
import { mkSession, mkWorktree } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { SessionMenu } from "./SessionMenu";

beforeEach(() => setLanguage("en"));

async function open(general: Partial<GeneralSettings>, s: Session = mkSession({ id: "s1", title: "T", cwd: "C:\wt\t", state: "working", worktree: mkWorktree({ branch: "me/t" }) })) {
  const api = new FakeApi();
  api.seed.settings.general = { ...SETTINGS_BLOCK_DEFAULTS.general, ...general };
  const settings = await api.settingsGet();
  // the render helper resets every store, so the settings go in after it
  const r = renderWithApi(<SessionMenu session={s} x={10} y={10} onClose={vi.fn()} />, api);
  act(() => useSettings.getState().set(settings));
  return { ...r, api };
}

// S-SE-10
test("S-SE-10 the session menu lists the Open in apps and opens the folder with the one picked", async () => {
  const { api, user } = await open({ open_in: [
    { id: "cursor", label: "Cursor", program: "cursor", args: ["{path}"] },
    { id: "zed", label: "Zed", program: "zed", args: ["{path}"] },
  ] });
  expect(screen.queryByRole("menuitem", { name: "Open in VS Code" })).toBeNull();
  await user.click(screen.getByRole("menuitem", { name: "Open in Zed" }));
  expect(api.calls).toContainEqual({ name: "openIn", args: ["zed", "C:\wt\t"] });
});

// S-SE-10
test("S-SE-10 with no apps added the menu keeps today's Open in VS Code", async () => {
  await open({ open_in: [] });
  expect(screen.getByRole("menuitem", { name: "Open in VS Code" })).toBeInTheDocument();
});

// S-SE-10
test("S-SE-10 delete skips the dialog when the confirmation is off (the branch is kept)", async () => {
  const { api, user } = await open({ confirm_delete_worktree: false });
  await user.click(screen.getByRole("menuitem", { name: "Delete…" }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "sessionDelete", args: ["s1", false] }));
  expect(screen.queryByRole("dialog")).toBeNull();
});

// S-SB-7
test("delete_without_confirmation_opens_the_dialog_for_local_only_files", async () => {
  const seeded = new FakeApi().sessions.find(x => x.id === "s-a3")!;
  const { api, user } = await open({ confirm_delete_worktree: false }, seeded);
  api.setDeletePreview("s-a3", { local_files: { paths: [".env", "local.db"], total: 2, complete: true } });
  await user.click(screen.getByRole("menuitem", { name: "Delete…" }));
  expect(await screen.findByRole("dialog", { name: "Delete session" })).toBeVisible();
  expect(await screen.findByText("local.db")).toBeVisible();
  expect(api.calls).toContainEqual({ name: "sessionDelete", args: ["s-a3", false] });
  expect(api.sessions.some(x => x.id === "s-a3")).toBe(true);
});

// S-SE-10
test("S-SE-10 putting a working agent to sleep asks first when the confirmation is on", async () => {
  const { api, user } = await open({ confirm_close_running: true });
  const sleepIcon = screen.getByRole("menuitem", { name: "Sleep" }).querySelector("svg")!.innerHTML;
  await user.click(screen.getByRole("menuitem", { name: "Sleep" }));
  const dialog = await screen.findByRole("dialog");
  expect(api.calls.some(c => c.name === "sessionSleep")).toBe(false);
  const confirm = screen.getByRole("button", { name: "Stop and sleep" });
  expect(confirm).toHaveClass("btn-destructive");
  expect(confirm.firstChild?.nodeName).toBe("svg");
  expect(confirm.querySelector("svg")?.innerHTML).toBe(sleepIcon);
  await user.click(confirm);
  await waitFor(() => expect(api.calls).toContainEqual({ name: "sessionSleep", args: ["s1"] }));
  expect(dialog).toHaveTextContent("Stop the running agent?");
});

// S-SE-10
test("S-SE-10 with the confirmation off, or an idle agent, Sleep acts at once", async () => {
  const { api, user } = await open({ confirm_close_running: false });
  await user.click(screen.getByRole("menuitem", { name: "Sleep" }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "sessionSleep", args: ["s1"] }));
  expect(screen.queryByRole("dialog")).toBeNull();
});
