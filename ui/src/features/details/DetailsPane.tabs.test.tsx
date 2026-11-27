// The Details pane has tabs (user decision 17/11/2026): Details | Changes | Files. The Changes tab is what used to be the chat
// view's Changes tab; its file count shows on the tab whichever tab is open. The Files tab is the session's folder (S-DT-4).
import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { GitFileStatus } from "../../bindings/GitFileStatus";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { DetailsPane } from "./DetailsPane";

const SID = "s-run";
const file = (path: string, index: string, worktree: string): GitFileStatus => ({ path, index, worktree, renamed_from: null });

afterEach(() => {
  vi.useRealTimers();
});

function fakeWithStatus(files: GitFileStatus[] = [file("a.txt", "M", "M"), file("b.txt", ".", "M"), file("n.txt", "?", "?")]): FakeApi {
  const api = new FakeApi();
  api.seed.gitStatusBySession[SID] = { branch: "demo/toi-uu", upstream: "origin/demo/toi-uu", ahead: 2, behind: 1, files };
  return api;
}

async function renderPane(api = fakeWithStatus(), id = SID) {
  const r = renderWithApi(<DetailsPane sessionId={id} />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
  });
  return r;
}
const tab = (name: RegExp | string) => screen.getByRole("tab", { name });
const calls = (api: FakeApi, name: string) => api.calls.filter(c => c.name === name);

// S-DT-2, S-DT-4
test("the pane has a named tablist with Details, Changes and Files, and opens on Details", async () => {
  await renderPane();
  const list = screen.getByRole("tablist", { name: "Mục của bảng chi tiết" });
  expect(within(list).getAllByRole("tab").map(t => t.textContent?.replace(/\d+$/, ""))).toEqual(["Chi tiết", "Thay đổi", "Tệp"]);
  expect(tab("Chi tiết")).toHaveAttribute("aria-selected", "true");
  expect(tab(/^Thay đổi/)).toHaveAttribute("aria-selected", "false");
  expect(screen.getByRole("textbox", { name: "Ghi chú" })).toBeVisible(); // the fields of S-DT-1 are on this tab
  expect(screen.getByRole("tabpanel", { name: "Chi tiết" })).toBeVisible();
  expect(screen.queryByRole("tabpanel", { name: /^Thay đổi/ })).toBeNull(); // hidden: it is not exposed
});

// S-DT-2
test("each tab controls its own panel, and only the selected panel is shown", async () => {
  const { user } = await renderPane();
  for (const name of ["Chi tiết", /^Thay đổi/, "Tệp"]) {
    const t = tab(name);
    const panel = document.getElementById(t.getAttribute("aria-controls")!);
    expect(panel, String(name)).not.toBeNull();
    expect(panel).toHaveAttribute("role", "tabpanel");
    expect(panel).toHaveAttribute("aria-labelledby", t.id);
  }
  await user.click(tab(/^Thay đổi/));
  expect(tab(/^Thay đổi/)).toHaveAttribute("aria-selected", "true");
  expect(useUi.getState().detailsTab).toBe("changes");
  expect(await screen.findByRole("group", { name: /staged|đã stage/i })).toBeInTheDocument();
  expect(screen.getByRole("textbox", { name: "Nội dung commit" })).toBeInTheDocument();
  expect(screen.queryByRole("textbox", { name: "Ghi chú" })).toBeNull(); // the Details panel is hidden now
  await user.click(tab("Chi tiết"));
  expect(screen.getByRole("textbox", { name: "Ghi chú" })).toBeVisible();
  expect(screen.queryByRole("group", { name: /staged|đã stage/i })).toBeNull();
});

// S-DT-2
test("the Changes tab shows how many files changed, from the first moment and while the Details tab is open", async () => {
  const { api } = await renderPane();
  expect(useUi.getState().detailsTab).toBe("details");
  await waitFor(() => expect(within(tab(/^Thay đổi/)).getByText("3")).toBeInTheDocument());
  expect(calls(api, "gitStatus").map(c => c.args[0])).toEqual([SID]); // one status for the pane, for the badge and the list alike
});

// S-DT-2
test("the badge follows the status: a discard lowers it, a clean worktree shows none", async () => {
  const { user } = await renderPane();
  await waitFor(() => expect(within(tab(/^Thay đổi/)).getByText("3")).toBeInTheDocument());
  await user.click(tab(/^Thay đổi/));
  await user.click(await screen.findByRole("button", { name: "Bỏ thay đổi ở n.txt" }));
  await user.click(screen.getByRole("button", { name: /bấm lần nữa để bỏ n\.txt/i }));
  await waitFor(() => expect(within(tab(/^Thay đổi/)).getByText("2")).toBeInTheDocument());
  await user.click(screen.getByRole("button", { name: "Stage b.txt" })); // staging moves a file, it does not add one
  await waitFor(() => expect(within(screen.getByRole("group", { name: /staged|đã stage/i })).getByText("b.txt")).toBeInTheDocument());
  expect(within(tab(/^Thay đổi/)).getByText("2")).toBeInTheDocument();
});

test("a clean worktree has no badge, and neither has a session that has no worktree", async () => {
  const clean = await renderPane(fakeWithStatus([]));
  await waitFor(() => expect(clean.api.calls.some(c => c.name === "gitStatus")).toBe(true));
  await act(async () => {});
  expect(tab(/^Thay đổi/).textContent).toBe("Thay đổi");
  clean.unmount();
  const api = new FakeApi();
  api.sessions.find(s => s.id === "s-exit")!.worktree = null;
  await renderPane(api, "s-exit");
  await act(async () => {});
  expect(tab(/^Thay đổi/).textContent).toBe("Thay đổi");
});

// S-DT-2, S-DT-3
test("a file picked on the Changes tab opens its diff in the main area: the pane only keeps the selection", async () => {
  const { container, user } = await renderPane();
  await user.click(tab(/^Thay đổi/));
  await user.click(within(await screen.findByRole("group", { name: /^thay đổi/i })).getByText("b.txt"));
  expect(useUi.getState().viewer).toEqual({ kind: "diff", sessionId: SID, group: "changes", path: "b.txt" });
  expect(container.querySelector(".dl")).toBeNull();
  expect(screen.queryByRole("region", { name: "Diff của b.txt" })).toBeNull(); // nobody renders the main area here
});

// S-DT-2, S-CG-4
test("the Changes tab refreshes one second after a file the agent changed, even while it is not the open tab", async () => {
  vi.useFakeTimers();
  const api = fakeWithStatus();
  renderWithApi(<DetailsPane sessionId={SID} />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    await vi.advanceTimersByTimeAsync(0);
  });
  const before = calls(api, "gitStatus").length;
  api.seed.gitStatusBySession[SID]!.files.push(file("new.txt", "?", "?"));
  act(() =>
    api.emit("transcript-appended", { session_id: SID, item: { seq: 9, at: "", event: { type: "file_changed", id: "x", path: "new.txt", kind: "add", diff: null } } }),
  );
  await act(async () => {
    await vi.advanceTimersByTimeAsync(1000);
  });
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0); // the answer to that status
  });
  expect(calls(api, "gitStatus")).toHaveLength(before + 1);
  expect(within(tab(/^Thay đổi/)).getByText("4")).toBeInTheDocument();
});

// S-DT-2
test("another session starts with its own count", async () => {
  const api = fakeWithStatus();
  const { rerender } = await renderPane(api);
  await waitFor(() => expect(within(tab(/^Thay đổi/)).getByText("3")).toBeInTheDocument());
  rerender(<DetailsPane sessionId="s-a1" />);
  await act(async () => {});
  expect(tab(/^Thay đổi/).textContent).toBe("Thay đổi");
  rerender(<DetailsPane sessionId={SID} />);
  await waitFor(() => expect(within(tab(/^Thay đổi/)).getByText("3")).toBeInTheDocument());
});

test("English labels", async () => {
  setLanguage("en");
  await renderPane();
  expect(screen.getByRole("tablist", { name: "Details pane sections" })).toBeInTheDocument();
  expect(tab("Details")).toBeInTheDocument();
  expect(tab(/^Changes/)).toBeInTheDocument();
  expect(tab("Files")).toBeInTheDocument();
});

// S-DT-4
test("the Files tab shows the session's folder as a tree, asks for nothing before it is opened, and keeps the others' panels hidden", async () => {
  const { api, user } = await renderPane();
  expect(calls(api, "filesList")).toHaveLength(0); // opening the pane is not asking for files
  await user.click(tab("Tệp"));
  expect(tab("Tệp")).toHaveAttribute("aria-selected", "true");
  expect(useUi.getState().detailsTab).toBe("files");
  expect(await screen.findByRole("tree", { name: "Tệp của phiên" })).toBeVisible();
  expect(screen.getByRole("tabpanel", { name: "Tệp" })).toBeVisible();
  expect(screen.queryByRole("textbox", { name: "Ghi chú" })).toBeNull();
  expect(screen.queryByRole("textbox", { name: "Nội dung commit" })).toBeNull();
  expect(calls(api, "filesList").map(c => c.args)).toEqual([[SID, ""]]);
  await user.click(tab("Chi tiết"));
  expect(screen.queryByRole("tree")).toBeNull(); // shut: the tree is not kept on screen
  await user.click(tab("Tệp"));
  expect(await screen.findByRole("tree", { name: "Tệp của phiên" })).toBeVisible();
});

// S-DT-4
test("the tree is not forgotten by changing tabs: the folder that was open is open when the tab comes back", async () => {
  const { user } = await renderPane();
  await user.click(tab("Tệp"));
  await user.click(await screen.findByRole("treeitem", { name: "src" }));
  await screen.findByRole("treeitem", { name: "queries" });
  await user.click(tab(/^Thay đổi/));
  await user.click(tab("Tệp"));
  expect(await screen.findByRole("treeitem", { name: "queries" })).toBeInTheDocument();
});
