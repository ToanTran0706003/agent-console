import { act, screen, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSettings } from "../../state/settings";
import { renderWithApi } from "../../test/render";
import { ChangesView } from "../../next/ChangesView";

function setup(options: { enabled?: boolean; agent?: "none" | "claude" | "codex"; order?: "changes_first" | "staged_first" } = {}) {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.settings.source_control = structuredClone(api.seed.settings.source_control);
  api.seed.settings.source_control.ai_enabled = options.enabled ?? true;
  api.seed.settings.source_control.group_order = options.order ?? "changes_first";
  api.seed.settings.source_control.recipes.commit_message.agent = options.agent ?? "claude";
  api.seed.gitStatusBySession["s-run"] = { branch: "demo/task", upstream: null, ahead: 0, behind: 0, files: [
    { path: "a.txt", index: "M", worktree: "M", renamed_from: null },
    { path: "new.txt", index: "?", worktree: "?", renamed_from: null },
  ] };
  const result = renderWithApi(<ChangesView sessionId="s-run" />, api);
  act(() => useSettings.getState().set(structuredClone(api.seed.settings)));
  return result;
}

// S-SE-12
it.each(["changes_first", "staged_first"] as const)("orders Changes groups using %s", async order => {
  setup({ order });
  await screen.findByRole("group", { name: "Staged" });
  expect(screen.getAllByRole("group").map(g => g.getAttribute("aria-label"))).toEqual(order === "changes_first" ? ["Changes", "Staged", "Untracked"] : ["Staged", "Changes", "Untracked"]);
});

// S-SE-12
it("AI suggestion uses the session id, disables duplicate requests, and fills the message", async () => {
  const { api, user } = setup();
  let finish!: (message: string) => void;
  const suggest = vi.fn(() => new Promise<string>(resolve => { finish = resolve; }));
  Object.assign(api, { commitMessageSuggest: suggest });
  const box = await screen.findByRole("textbox", { name: "Commit message" });
  await user.type(box, "old draft");
  const button = screen.getByRole("button", { name: "Generate commit message with AI" });
  await user.click(button);
  expect(suggest).toHaveBeenCalledWith("s-run");
  expect(button).toBeDisabled();
  expect(button).toHaveAttribute("aria-busy", "true");
  await act(async () => finish("feat: update staged files"));
  await waitFor(() => expect(box).toHaveValue("feat: update staged files"));
  expect(button).toBeEnabled();
});

// S-SE-12
it("AI errors stay inline and leave the commit draft untouched", async () => {
  const { api, user } = setup({ agent: "codex" });
  Object.assign(api, { commitMessageSuggest: vi.fn().mockRejectedValue("Codex text generation is not supported") });
  const box = await screen.findByRole("textbox", { name: "Commit message" });
  await user.type(box, "my draft");
  await user.click(screen.getByRole("button", { name: "Generate commit message with AI" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Codex text generation is not supported");
  expect(box).toHaveValue("my draft");
});

// S-SE-12
it("switching sessions does not apply the previous session's pending suggestion", async () => {
  const { api, user, rerender } = setup();
  let finish!: (message: string) => void;
  Object.assign(api, { commitMessageSuggest: vi.fn(() => new Promise<string>(resolve => { finish = resolve; })) });
  await screen.findByRole("textbox", { name: "Commit message" });
  await user.click(screen.getByRole("button", { name: "Generate commit message with AI" }));
  api.seed.gitStatusBySession["s-wait"] = structuredClone(api.seed.gitStatusBySession["s-run"]!);
  rerender(<ChangesView sessionId="s-wait" />);
  const box = await screen.findByRole("textbox", { name: "Commit message" });
  await user.type(box, "other session");
  await act(async () => finish("old session suggestion"));
  expect(box).toHaveValue("other session");
});

// S-SE-12
it.each([{ enabled: false, agent: "claude" as const }, { enabled: true, agent: "none" as const }])("hides AI actions for %j", async options => {
  setup(options);
  await screen.findByRole("textbox", { name: "Commit message" });
  expect(screen.queryByRole("button", { name: "Generate commit message with AI" })).toBeNull();
});
