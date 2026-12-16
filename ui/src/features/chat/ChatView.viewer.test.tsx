// The main area shows the session as it was made (chat or terminal) unless a viewer - a file's diff, or a file - takes it over.
// The way back is the session's own tab (M28-T08), here `openSession`. A and D must not answer a request nobody can see.
import { act, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { GitFileStatus } from "../../bindings/GitFileStatus";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useTranscript } from "../../state/transcript";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { ChatView } from "../../next/ChatView";

afterEach(() => {
  vi.useRealTimers();
});

const changed = (path: string): GitFileStatus => ({ path, index: ".", worktree: "M", renamed_from: null });

/** The chat view with `id` open and one changed file on its worktree, so a diff of `b.txt` stays open. */
async function renderOpen(id: string, api = new FakeApi()) {
  api.seed.gitStatusBySession[id] = { branch: "demo/x", upstream: null, ahead: 0, behind: 0, files: [changed("b.txt")] };
  const view = renderWithApi(<ChatView />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useSessions.getState().load(api)]);
    await useTranscript.getState().fetch(api, id);
  });
  act(() => useUi.getState().openSession(id));
  return view;
}
const openDiff = (id: string) => act(() => useUi.getState().openViewer({ kind: "diff", sessionId: id, group: "changes", path: "b.txt" }));
const answers = (api: FakeApi) => api.calls.filter(c => c.name === "sessionPermission");

// S-DT-3
test("a diff takes the place of the chat inside the session view, and the session's tab brings the chat back with what was typed", async () => {
  const { user } = await renderOpen("s-wait");
  const box = await screen.findByRole("textbox", { name: /nhắn/i });
  await user.type(box, "draft");
  openDiff("s-wait");
  expect(await screen.findByRole("region", { name: "Diff của b.txt" })).toBeInTheDocument();
  expect(screen.getByRole("region", { name: "UAT-95 làm tròn tiền" })).toBeInTheDocument(); // still the session's view (no header since M22-T01n)
  expect(screen.queryByTestId("chat-body")).toBeNull();
  expect(screen.queryByRole("textbox", { name: /nhắn/i })).toBeNull();
  expect(screen.queryByRole("button", { name: "Quay lại chat" })).toBeNull();
  act(() => useUi.getState().openSession("s-wait"));
  expect(screen.queryByRole("region", { name: "Diff của b.txt" })).toBeNull();
  expect(screen.getByRole("textbox", { name: /nhắn/i })).toHaveValue("draft");
});

// S-DT-3
test("a diff of another session is not shown on this one", async () => {
  await renderOpen("s-wait");
  act(() => useUi.getState().openViewer({ kind: "diff", sessionId: "s-run", group: "changes", path: "b.txt" }));
  expect(screen.getByTestId("chat-body")).toBeInTheDocument();
  expect(screen.queryByRole("region", { name: "Diff của b.txt" })).toBeNull();
});

// S-CH-7, S-DT-3
test("the keys do not answer a request from behind a diff; they do again once the chat is back", async () => {
  const { api, user } = await renderOpen("s-perm");
  await screen.findByRole("group", { name: "Claude Code cần quyền chạy Bash" });
  openDiff("s-perm");
  await screen.findByRole("region", { name: "Diff của b.txt" });
  await user.keyboard("a");
  await user.keyboard("d");
  expect(answers(api)).toHaveLength(0);
  act(() => useUi.getState().openSession("s-perm"));
  await user.keyboard("aa"); // risky permission still needs confirmation after returning from the viewer
  await waitFor(() => expect(answers(api)).toHaveLength(1));
  expect(answers(api)[0]!.args).toEqual(["s-perm", "req-1", { type: "allow" }]);
});

// S-DT-3, S-TM-2
test("a terminal session shows its terminal, a diff over it goes back to it, and no tab offers a shell", async () => {
  const { api } = await renderOpen("s-sleep");
  expect(await screen.findByTestId("terminal-slot")).toBeInTheDocument();
  expect(screen.queryByRole("tab")).toBeNull();
  openDiff("s-sleep");
  await screen.findByRole("region", { name: "Diff của b.txt" });
  expect(screen.queryByTestId("terminal-slot")).toBeNull();
  act(() => useUi.getState().openSession("s-sleep"));
  expect(await screen.findByTestId("terminal-slot")).toBeInTheDocument();
  expect(api.calls.filter(c => c.name === "ptyOpen").every(c => c.args[0] === "s-sleep")).toBe(true);
});

// S-DT-3 (M28-T08): the diff's bar has no Back button in either language; the session's tab is the way back
test("English: no Back to chat button", async () => {
  setLanguage("en");
  await renderOpen("s-wait");
  openDiff("s-wait");
  expect(await screen.findByRole("region", { name: "Diff of b.txt" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Back to chat" })).toBeNull();
});

// S-CH-7, S-DT-7
test("a file open in the viewer hides the chat the same way: the keys do not answer, and the session's tab brings the request back", async () => {
  const api = new FakeApi();
  api.seed.filesBySession["s-perm"] = { "a.txt": "hello" };
  const { user } = await renderOpen("s-perm", api);
  await screen.findByRole("group", { name: "Claude Code cần quyền chạy Bash" });
  act(() => useUi.getState().openViewer({ kind: "file", sessionId: "s-perm", path: "a.txt" }));
  await screen.findByRole("region", { name: "Nội dung của a.txt" });
  expect(screen.queryByTestId("chat-body")).toBeNull();
  await user.keyboard("a");
  await user.keyboard("d");
  expect(answers(api)).toHaveLength(0);
  act(() => useUi.getState().openSession("s-perm"));
  await user.keyboard("aa");
  await waitFor(() => expect(answers(api)).toHaveLength(1));
});
