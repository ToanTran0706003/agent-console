import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { setLanguage } from "../i18n";
import { previewFake } from "../ipc/preview";
import { renderWithApi } from "../test/render";
import { FilesView } from "./FilesView";

afterEach(() => vi.useRealTimers());

// S-DT-4, S-DT-5, S-DT-10: shipped UI-R7 layout, consumed proof.
it("files_toolbar_keeps_search_and_tree_separate", async () => {
  const api = previewFake("changes");
  api.seed.filesBySession["s-run"] = { "tracked.txt": "one" };
  api.seed.filesBySession["s-a1"] = { "other.txt": "two" };
  const { user, rerender } = renderWithApi(<FilesView sessionId="s-run" />, api);
  act(() => setLanguage("en"));
  await screen.findByRole("treeitem", { name: "tracked.txt" });
  for (const name of ["Search files", "Collapse all", "Refresh", "More file actions"]) {
    await user.tab();
    expect(screen.getByRole("button", { name })).toHaveFocus();
  }
  await user.click(screen.getByRole("button", { name: "Search files" }));
  await user.type(screen.getByRole("searchbox", { name: "Filter by name" }), "missing");
  const results = within(screen.getByRole("region", { name: "File search results" }));
  expect(await results.findByText("No file matches")).toBeVisible();
  expect(screen.getByRole("treeitem", { name: "tracked.txt", hidden: true })).not.toBeVisible();
  expect(screen.queryByText("Could not load the file list")).not.toBeInTheDocument();
  await user.clear(screen.getByRole("searchbox", { name: "Filter by name" }));
  api.failNext("filesList", "read failed");
  await user.click(screen.getByRole("button", { name: "Refresh" }));
  expect(await screen.findByText("Could not load the file list")).toBeVisible();
  expect(screen.getByRole("treeitem", { name: "tracked.txt" })).toBeVisible();
  expect(screen.queryByText("No file matches")).not.toBeInTheDocument();
  rerender(<FilesView sessionId="s-a1" />);
  expect(await screen.findByRole("treeitem", { name: "other.txt" })).toBeVisible();
  expect(screen.queryByRole("treeitem", { name: "tracked.txt" })).not.toBeInTheDocument();
});

// S-DT-4: file-only changes need a refresh even when Git's XY snapshot stays unchanged.
it("refreshes external files only while visible and stops on unmount", async () => {
  const api = previewFake("changes");
  api.seed.filesBySession["s-run"] = { "tracked.txt": "one" };
  vi.useFakeTimers();
  const { unmount } = renderWithApi(<FilesView sessionId="s-run" />, api);
  act(() => setLanguage("en"));
  await act(() => vi.advanceTimersByTimeAsync(0));
  api.seed.filesBySession["s-run"]!["external.txt"] = "new";
  await act(() => vi.advanceTimersByTimeAsync(2000));
  expect(screen.getByRole("treeitem", { name: "external.txt" })).toBeVisible();
  const count = () => api.calls.filter(c => c.name === "filesList").length;
  const before = count();
  const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
  fireEvent(document, new Event("visibilitychange"));
  await act(() => vi.advanceTimersByTimeAsync(6000));
  expect(count()).toBe(before);
  visibility.mockRestore();
  fireEvent(document, new Event("visibilitychange"));
  await act(() => vi.advanceTimersByTimeAsync(0));
  expect(count()).toBe(before + 1);
  unmount();
  const closed = count();
  await act(() => vi.advanceTimersByTimeAsync(6000));
  expect(count()).toBe(closed);
});
