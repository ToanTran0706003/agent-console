import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useTabs } from "../../state/tabs";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { ChatView } from "../chat/ChatView";

const SID = "s-run";

beforeEach(() => setLanguage("en"));

async function openDiff(api = new FakeApi(), order: "changes_first" | "staged_first" = "changes_first") {
  api.seed.settings.source_control.group_order = order;
  api.seed.gitStatusBySession[SID] = {
    branch: "main", upstream: null, ahead: 0, behind: 0,
    files: [
      { path: "a.sql", index: "M", worktree: ".", renamed_from: null },
      { path: "b.sql", index: ".", worktree: "M", renamed_from: null },
      { path: "c.sql", index: "?", worktree: "?", renamed_from: null },
    ],
  };
  const result = renderWithApi(<><input aria-label="Outside field" /><ChatView /></>, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    useUi.getState().openSession(SID);
    useUi.getState().openViewer({ kind: "diff", sessionId: SID, group: "changes", path: "b.sql" });
  });
  const view = await screen.findByRole("region", { name: "Diff of b.sql" });
  const bar = within(view.closest(".vw")!.querySelector("header")!);
  await expectDiffTab("changes:b.sql");
  return { ...result, view, bar };
}

async function expectDiffTab(target: string) {
  await waitFor(() => {
    const { current, strip, workspaces } = useTabs.getState();
    const diffs = strip.filter(tab => tab.kind === "diff");
    expect(diffs.map(tab => tab.target)).toEqual([target]);
    expect(workspaces.find(workspace => workspace.key === current)?.active).toBe(diffs[0]!.id);
  });
}

// S-DT-3
test("bar_moves_to_the_next_and_previous_changed_file", async () => {
  const { user, bar } = await openDiff();
  const previous = bar.getByRole("button", { name: "Previous file" });
  const next = bar.getByRole("button", { name: "Next file" });
  expect(previous).toBeDisabled();
  await user.click(next);
  expect(await screen.findByRole("region", { name: "Diff of a.sql" })).toBeInTheDocument();
  await expectDiffTab("staged:a.sql");
  await user.click(next);
  expect(await screen.findByRole("region", { name: "Diff of c.sql" })).toBeInTheDocument();
  await expectDiffTab("untracked:c.sql");
  expect(next).toBeDisabled();
  await user.click(previous);
  expect(await screen.findByRole("region", { name: "Diff of a.sql" })).toBeInTheDocument();
  await expectDiffTab("staged:a.sql");
});

// S-DT-3
test("bracket_keys_move_between_files_outside_fields", async () => {
  const { user, view } = await openDiff(new FakeApi(), "staged_first");
  const field = screen.getByRole("textbox", { name: "Outside field" });
  await user.type(field, "[BracketLeft][BracketRight]");
  expect(field).toHaveValue("[]");
  expect(view).toHaveAttribute("aria-label", "Diff of b.sql");
  act(() => view.focus());
  fireEvent.keyDown(view, { key: "[", isComposing: true });
  await user.keyboard("{Control>}[BracketLeft]{/Control}");
  expect(view).toHaveAttribute("aria-label", "Diff of b.sql");
  await user.keyboard("[BracketLeft]");
  expect(await screen.findByRole("region", { name: "Diff of a.sql" })).toHaveFocus();
  await expectDiffTab("staged:a.sql");
  await user.keyboard("[BracketRight]");
  expect(await screen.findByRole("region", { name: "Diff of b.sql" })).toHaveFocus();
  await expectDiffTab("changes:b.sql");
});

// S-DT-3
test("alt_arrows_move_between_hunks", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "gitDiff").mockResolvedValue("@@ -1 +1 @@ first\n-a\n+b\n@@ -40 +40 @@ second\n-c\n+d\n@@ -90 +90 @@ third\n-e\n+f\n");
  const { bar, user, view } = await openDiff(api);
  const hunks = Array.from(view.querySelectorAll<HTMLElement>(".dl.hunk"));
  expect(hunks).toHaveLength(3);
  hunks.forEach((hunk, index) => Object.defineProperty(hunk, "offsetTop", { value: 4 + index * 500 }));
  act(() => view.focus());
  await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
  expect(view.scrollTop).toBe(504);
  await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
  expect(view.scrollTop).toBe(1004);
  expect(bar.getByRole("button", { name: "Next hunk" })).toBeDisabled();
  await user.keyboard("{Alt>}{ArrowUp}{/Alt}");
  expect(view.scrollTop).toBe(504);
  await user.click(bar.getByRole("button", { name: "Previous hunk" }));
  expect(view.scrollTop).toBe(4);
});

// S-DT-3
test.each([["ArrowDown", 3004], ["ArrowUp", 2004]])("alt_arrows_start_from_the_hunk_scrolled_to: Alt+%s", async (key, top) => {
  const api = new FakeApi();
  vi.spyOn(api, "gitDiff").mockResolvedValue(Array.from({ length: 8 }, (_, i) => `@@ -${i * 50 + 1} +${i * 50 + 1} @@ h${i}\n-a\n+b\n`).join(""));
  const { user, view } = await openDiff(api);
  const hunks = Array.from(view.querySelectorAll<HTMLElement>(".dl.hunk"));
  expect(hunks).toHaveLength(8);
  hunks.forEach((hunk, index) => Object.defineProperty(hunk, "offsetTop", { value: 4 + index * 500 }));
  // The wheel, not the keys, brings hunk 6 of 8 to the top; the next and previous hunks are 7 and 5.
  act(() => {
    view.scrollTop = 2504 + 120;
    fireEvent.scroll(view);
  });
  act(() => view.focus());
  await user.keyboard(`{Alt>}{${key}}{/Alt}`);
  expect(view.scrollTop).toBe(top);
});

// S-DT-3
test("the bar's file buttons leave the focus on the bar", async () => {
  const { user, bar } = await openDiff();
  const next = bar.getByRole("button", { name: "Next file" });
  await user.click(next);
  const view = await screen.findByRole("region", { name: "Diff of a.sql" });
  expect(view).not.toHaveFocus();
  expect(next).toHaveFocus();
});

// S-DT-3
test("stage_button_stages_this_file_and_the_diff_follows", async () => {
  const { api, bar, user, view } = await openDiff();
  await user.click(bar.getByRole("button", { name: "Stage" }));
  expect(api.calls.filter(call => call.name === "gitStage").at(-1)?.args).toEqual([SID, ["b.sql"]]);
  await waitFor(() => expect(api.calls.filter(call => call.name === "gitDiff").at(-1)?.args).toEqual([SID, "b.sql", true]));
  expect(view).toBeInTheDocument();
  await expectDiffTab("changes:b.sql"); // the already-open tab follows the file
  await user.click(await bar.findByRole("button", { name: "Unstage" }));
  expect(api.calls.filter(call => call.name === "gitUnstage").at(-1)?.args).toEqual([SID, ["b.sql"]]);
  await waitFor(() => expect(api.calls.filter(call => call.name === "gitDiff").at(-1)?.args).toEqual([SID, "b.sql", false]));
});

// S-DT-3
test("a stage failure is shown above the current diff and can be retried", async () => {
  const { api, bar, user, view } = await openDiff();
  api.failNext("gitStage", "[git] index is locked");
  await user.click(bar.getByRole("button", { name: "Stage" }));
  const alert = within(await screen.findByRole("alert"));
  await user.click(alert.getByText("Details", { selector: "summary" }));
  expect(alert.getByText("index is locked")).toBeInTheDocument();
  expect(view).toHaveTextContent("second line (edited)");
  await user.click(bar.getByRole("button", { name: "Stage" }));
  expect(await bar.findByRole("button", { name: "Unstage" })).toBeInTheDocument();
  expect(screen.queryByRole("alert")).toBeNull();
});

// S-CG-2
test("bar_shows_the_line_totals", async () => {
  const { bar } = await openDiff();
  expect(await bar.findByLabelText("Lines added: 2, removed: 1")).toHaveTextContent("+2 −1");
});
