import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { previewFake } from "../ipc/preview";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";
import App from "./App";

async function setup(language: "en" | "vi" = "en") {
  const api = previewFake("workspaces");
  api.seed.settings.language = language;
  await api.tabsOpen({ kind: "session", session_id: "s-a2", target: null });
  const result = renderWithApi(<App />, api);
  await screen.findByRole("tab", { name: "Báo cáo doanh thu" });
  return result;
}

it("restores focus on Escape, omits the current destination from recent visits and opens with Enter", async () => {
  const { user } = await setup();
  const opener = screen.getByRole("button", { name: "Sửa lỗi đơn hàng" });
  await user.click(opener);
  await user.keyboard("{Control>}k{/Control}");
  const input = screen.getByRole("combobox");
  expect(input).toHaveFocus();
  const recent = screen.getByRole("group", { name: "Recent" });
  expect(within(recent).queryByText("Sửa lỗi đơn hàng")).toBeNull();
  expect(within(recent).getByText("Báo cáo doanh thu")).toBeVisible();
  const first = input.getAttribute("aria-activedescendant");
  await user.keyboard("{ArrowDown}");
  expect(input.getAttribute("aria-activedescendant")).not.toBe(first);
  await user.keyboard("{ArrowUp}");
  expect(input).toHaveAttribute("aria-activedescendant", first);
  fireEvent.keyDown(input, { key: "Escape", isComposing: true });
  fireEvent.keyDown(input, { key: "Enter", keyCode: 229 });
  expect(input).toHaveFocus();
  await user.keyboard("{Escape}");
  expect(opener).toHaveFocus();
  await user.keyboard("{Control>}k{/Control}bao cao{Enter}");
  expect(useUi.getState().currentSessionId).toBe("s-a2");
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("filters translated action names without accents and explains unavailable actions", async () => {
  const { user } = await setup("vi");
  await user.keyboard("{Control>}k{/Control}doi ten phien");
  expect(screen.getByRole("option", { name: /Đổi tên phiên/ })).toBeVisible();
  await user.clear(screen.getByRole("combobox"));
  await user.type(screen.getByRole("combobox"), "zzzzzz");
  expect(screen.queryAllByRole("option")).toHaveLength(0);
  expect(screen.getByRole("status")).toHaveTextContent("Không tìm thấy");
});

it("scopes Ctrl+P to files and drops a late answer after the session changes", async () => {
  const { user, api } = await setup();
  let finish!: (value: { paths: string[]; truncated: boolean }) => void;
  const find = vi.spyOn(api, "filesFind").mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }))
    .mockResolvedValue({ paths: ["new.ts"], truncated: false });
  await user.keyboard("{Control>}p{/Control}ts");
  await waitFor(() => expect(find).toHaveBeenCalledWith("s-a2", "ts"));
  act(() => useUi.getState().openSession("s-a1"));
  await screen.findByText("new.ts");
  await act(async () => finish({ paths: ["old.ts"], truncated: false }));
  expect(screen.queryByText("old.ts")).toBeNull();
  expect(screen.getAllByRole("option")).toHaveLength(1);
  await user.keyboard("{Enter}");
  expect(useUi.getState().viewer).toEqual({ kind: "file", sessionId: "s-a1", path: "new.ts" });
});

it("retries failed file lookup and reports truncation without leaving file mode", async () => {
  const { api, user } = await setup();
  const find = vi.spyOn(api, "filesFind").mockRejectedValueOnce(new Error("offline"))
    .mockResolvedValueOnce({ paths: ["index.ts"], truncated: true });
  await user.keyboard("{Control>}k{/Control}{Control>}p{/Control}ind");
  await screen.findByRole("alert");
  await user.click(screen.getByRole("button", { name: "Retry" }));
  await screen.findByText("index.ts");
  expect(find).toHaveBeenCalledTimes(2);
  expect(screen.getByRole("status")).toHaveTextContent("Showing the first 1 files");
});

it("invalidates in-flight conversation search on query and scope changes", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  api.seed.settings.usage.session_search = true;
  const status = vi.spyOn(api, "sessionSearchStatus");
  let finish!: (hits: Awaited<ReturnType<typeof api.sessionSearch>>) => void;
  const search = vi.spyOn(api, "sessionSearch").mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }))
    .mockResolvedValue([{ session_id: "s-a1", title: "Sample", snippet: "result unique", at: "" }]);
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("main");
  await user.keyboard("{Control>}k{/Control}oldquery");
  await waitFor(() => expect(search).toHaveBeenCalledWith("oldquery"));
  await user.clear(screen.getByRole("combobox"));
  await user.keyboard("unique");
  await screen.findByText("result unique");
  await act(async () => finish([{ session_id: "s-a2", title: "Sample", snippet: "oldquery unique", at: "" }]));
  expect(screen.queryByText("oldquery unique")).toBeNull();
  expect(status).toHaveBeenCalled();
  await user.keyboard("{Control>}p{/Control}");
  expect(screen.queryByText("result unique")).toBeNull();
  expect(screen.getByRole("status")).toHaveTextContent("Open a session");
});

it("does not query conversation contents when the user disabled indexing", async () => {
  const { api, user } = await setup();
  const search = vi.spyOn(api, "sessionSearch");
  const status = vi.spyOn(api, "sessionSearchStatus");
  await user.keyboard("{Control>}k{/Control}neverfind");
  expect(screen.getByRole("status")).toHaveTextContent("No matches");
  expect(search).not.toHaveBeenCalled();
  expect(status).not.toHaveBeenCalled();
});

it("keeps the current session out of all empty-query destination groups", async () => {
  const { user } = await setup();
  await user.keyboard("{Control>}k{/Control}");
  expect(within(screen.getByRole("listbox")).queryByText("Báo cáo doanh thu")).toBeNull();
  await user.keyboard("bao cao");
  expect(screen.getAllByRole("option", { name: /Báo cáo doanh thu/ }).length).toBeGreaterThan(0);
});

it("keeps a backend content hit even when the snippet elides the matched words", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  api.seed.settings.usage.session_search = true;
  vi.spyOn(api, "sessionSearch").mockResolvedValue([{ session_id: "s-a1", title: "Sample", snippet: "start…", at: "" }]);
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("main");
  await user.keyboard("{Control>}k{/Control}longphrase");
  await screen.findByText("start…");
  await user.keyboard("{Enter}");
  expect(useUi.getState().currentSessionId).toBe("s-a1");
});

it.each(["", "1"])("limits the UI switch to internal builds (%s)", async internal => {
  vi.stubEnv("VITE_INTERNAL_BUILD", internal);
  const reload = vi.fn();
  try {
    const { user } = await setup("vi");
    const footer = screen.queryByRole("button", { name: "Giao diện cũ" });
    expect(Boolean(footer)).toBe(Boolean(internal));
    if (internal) expect(footer).toHaveClass("switch-ui");
    await user.keyboard("{Control>}k{/Control}");
    await user.type(screen.getByRole("combobox"), "Giao diện cũ");
    const item = screen.queryByRole("option", { name: /^Giao diện cũ/ });
    expect(Boolean(item)).toBe(Boolean(internal));
    if (internal) {
      vi.stubGlobal("location", { reload });
      await user.click(item!);
      expect(localStorage.getItem("termplex.internal.ui")).toBe("current");
      expect(reload).toHaveBeenCalledOnce();
      localStorage.removeItem("termplex.internal.ui");
      await user.click(footer!);
      expect(localStorage.getItem("termplex.internal.ui")).toBe("current");
      expect(reload).toHaveBeenCalledTimes(2);
    }
  } finally {
    vi.unstubAllGlobals();
    vi.unstubAllEnvs();
    localStorage.removeItem("termplex.internal.ui");
  }
});
