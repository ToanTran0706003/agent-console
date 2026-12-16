// A file picked in the Files tab opens in the MAIN area, read only, in place of the chat or the terminal (S-DT-7).
import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { ChatView } from "../../next/ChatView";

const SID = "s-run";

afterEach(() => {
  vi.useRealTimers();
});

/** The main area with `path` of `id` open in the viewer. */
async function renderFile(path: string, api = new FakeApi(), id = SID) {
  const r = renderWithApi(<ChatView />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
  });
  act(() => {
    useUi.getState().openSession(id);
    useUi.getState().openViewer({ kind: "file", sessionId: id, path });
  });
  return r;
}
const calls = (api: FakeApi, name: string) => api.calls.filter(c => c.name === name);

// S-DT-7
// M28-T08: the bar has no Back button; the session's own tab (here: opening the session) is the way back to the chat
test("a file takes the place of the chat inside the session view, with its path, and the session's tab goes back", async () => {
  await renderFile("src/queries/orders.sql");
  expect(await screen.findByRole("region", { name: "Nội dung của orders.sql" })).toBeInTheDocument();
  expect(screen.getByRole("region", { name: "Tối ưu truy vấn" })).toBeInTheDocument();
  expect(screen.queryByTestId("chat-body")).toBeNull();
  const bar = screen.getByLabelText("src/queries/orders.sql").closest("header")!;
  expect(within(bar).getByText("src/queries/")).toBeInTheDocument();
  expect(within(bar).getByText("orders.sql")).toBeInTheDocument();
  expect(within(bar).getAllByRole("button").map(b => b.getAttribute("aria-label"))).toEqual(["Mở trong VS Code", "Mở thư mục chứa tệp"]);
  act(() => useUi.getState().openSession(SID));
  expect(useUi.getState().viewer).toBeNull();
  expect(await screen.findByTestId("chat-body")).toBeInTheDocument();
});

// S-DT-7
test("a terminal session's file goes back to its terminal", async () => {
  const api = new FakeApi();
  api.seed.filesBySession["s-sleep"] = { "a.txt": "x" };
  await renderFile("a.txt", api, "s-sleep");
  await screen.findByRole("region", { name: "Nội dung của a.txt" });
  act(() => useUi.getState().openSession("s-sleep"));
  expect(await screen.findByTestId("terminal-slot")).toBeInTheDocument();
});

// S-DT-7
test("code is shown in monospace with a line number for each line, apart from the text so that copying takes only the code", async () => {
  const { container } = await renderFile("src/queries/orders.sql");
  await screen.findByRole("region", { name: "Nội dung của orders.sql" });
  const lines = (await new FakeApi().filesRead(SID, "src/queries/orders.sql")).body;
  const text = lines.type === "text" ? lines.text : "";
  const count = text.replace(/\n$/, "").split("\n").length;
  expect(container.querySelector(".fv-gutter")!.textContent).toBe(Array.from({ length: count }, (_, i) => i + 1).join("\n"));
  expect(container.querySelector(".fv-gutter")).toHaveAttribute("aria-hidden", "true");
  expect(container.querySelector(".fv-text")!.textContent).toBe(text.replace(/\n$/, ""));
  expect(container.querySelector(".fv-text")!.textContent).toContain("SELECT id, total, delivery_date");
});

// S-DT-7
test("Windows line ends do not show, and a file that ends with a line end has no empty last line", async () => {
  const api = new FakeApi();
  api.seed.filesBySession[SID]!["crlf.txt"] = "one\r\ntwo\r\n\r\nfour\r\n";
  const { container } = await renderFile("crlf.txt", api);
  await screen.findByRole("region", { name: "Nội dung của crlf.txt" });
  expect(container.querySelector(".fv-text")!.textContent).toBe("one\ntwo\n\nfour");
  expect(container.querySelector(".fv-gutter")!.textContent).toBe("1\n2\n3\n4");
});

// S-DT-7
test("an empty file shows no lines but is still a file", async () => {
  const api = new FakeApi();
  api.seed.filesBySession[SID]!["empty.txt"] = "";
  const { container } = await renderFile("empty.txt", api);
  await screen.findByRole("region", { name: "Nội dung của empty.txt" });
  expect(container.querySelector(".fv-text")!.textContent).toBe("");
});

// S-DT-7
test("markdown is shown rendered, as the chat shows it, and without line numbers", async () => {
  const { container } = await renderFile("README.md");
  const doc = await screen.findByRole("region", { name: "Nội dung của README.md" });
  expect(within(doc).getByRole("heading", { level: 1, name: "Tối ưu truy vấn" })).toBeInTheDocument();
  expect(within(doc).getByText("thêm chỉ mục theo ngày giao").closest("li")).toBeInTheDocument();
  expect(container.querySelector(".fv-md pre code")!.textContent).toContain("CREATE INDEX ix_orders_delivery_date");
  expect(container.querySelector(".fv-gutter")).toBeNull();
});

// S-DT-7
test("markdown shows no raw HTML, no image from the network, and a link copies its address instead of leaving the app", async () => {
  const api = new FakeApi();
  api.seed.filesBySession[SID]!["x.md"] = '<script>window.__pwned = 1</script>\n\n![logo](https://evil.example/a.png)\n\n[docs](https://example.com/docs)\n';
  const { container, user } = await renderFile("x.md", api);
  await screen.findByRole("region", { name: "Nội dung của x.md" });
  expect(container.querySelector("script")).toBeNull();
  expect(container.querySelector("img")).toBeNull();
  expect(screen.getByText("logo")).toBeInTheDocument();
  const writeText = vi.spyOn(navigator.clipboard, "writeText");
  await user.click(screen.getByRole("link", { name: "docs" }));
  expect(writeText).toHaveBeenCalledWith("https://example.com/docs");
});

// S-DT-7
test("a binary file is refused with a message and its size, and can be opened in VS Code instead", async () => {
  const api = new FakeApi();
  const { user } = await renderFile("assets/app.exe", api);
  expect(await screen.findByText(/tệp nhị phân \(4,0 KB\)/)).toBeInTheDocument();
  expect(screen.queryByRole("region", { name: /Nội dung/ })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Mở trong VS Code" }));
  const root = api.sessions.find(s => s.id === SID)!.cwd;
  expect(calls(api, "openInEditorAt").map(c => c.args)).toEqual([["local", `${root}\\assets\\app.exe`, 1, undefined]]);
});

// S-DT-7
test("a file over 1 MB is refused with a message and its size", async () => {
  await renderFile("data/dump.sql");
  expect(await screen.findByText(/lớn hơn 1 MB \(5,0 MB\)/)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Mở trong VS Code" })).toBeInTheDocument();
});

// S-DT-7
test("a file that is gone says so, in the viewer", async () => {
  await renderFile("src/gone.rs");
  expect(await screen.findByRole("alert")).toHaveTextContent("not found: src/gone.rs");
});

// S-DT-7, S-GL-12
test("a file that cannot be read says why, in the viewer, and the next read works", async () => {
  const api = new FakeApi();
  const read = api.filesRead.bind(api);
  let denied = true;
  // (not failNext: a strict-mode render asks twice, and the first answer is dropped)
  api.filesRead = async (id, path) => {
    if (denied && path === "README.md") throw new Error("[io] Access is denied");
    return read(id, path);
  };
  const { user } = await renderFile("README.md", api);
  const alert = within(await screen.findByRole("alert"));
  expect(alert.getByRole("heading", { name: "Không đọc được tệp" })).toBeInTheDocument();
  await user.click(alert.getByText("Chi tiết", { selector: "summary" }));
  expect(alert.getByText("Access is denied")).toHaveClass("raw-detail");
  denied = false;
  await user.click(alert.getByRole("button", { name: "Thử lại" }));
  expect(await screen.findByRole("region", { name: "Nội dung của README.md" })).toBeInTheDocument();
  act(() => useUi.getState().openViewer({ kind: "file", sessionId: SID, path: "package.json" }));
  expect(await screen.findByRole("region", { name: "Nội dung của package.json" })).toBeInTheDocument();
  expect(screen.queryByRole("alert")).toBeNull();
});

// S-DT-7
test("it says it is reading until the text arrives", async () => {
  const api = new FakeApi();
  let release!: () => void;
  const gate = new Promise<void>(resolve => (release = resolve));
  const read = api.filesRead.bind(api);
  api.filesRead = async (...args) => {
    await gate;
    return read(...args);
  };
  await renderFile("package.json", api);
  expect(screen.getByText("Đang đọc…")).toBeInTheDocument();
  await act(async () => release());
  expect(await screen.findByRole("region", { name: "Nội dung của package.json" })).toBeInTheDocument();
  expect(screen.queryByText("Đang đọc…")).toBeNull();
});

// S-DT-7
test("another file replaces the first one without showing the first one's text under the second one's name", async () => {
  const api = new FakeApi();
  await renderFile("package.json", api);
  await screen.findByRole("region", { name: "Nội dung của package.json" });
  act(() => useUi.getState().openViewer({ kind: "file", sessionId: SID, path: "src/queries/report.sql" }));
  expect(await screen.findByRole("region", { name: "Nội dung của report.sql" })).toBeInTheDocument();
  expect(screen.queryByText(/demo-toi-uu-truy-van/)).toBeNull();
  expect(screen.getByText(/GROUP BY customer_id/)).toBeInTheDocument();
});

// S-DT-7, S-CG-4
test("the file is read again when the worktree's status is, so what the agent wrote shows", async () => {
  vi.useFakeTimers();
  const api = new FakeApi();
  renderWithApi(<ChatView />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useUi.getState().openSession(SID);
    useUi.getState().openViewer({ kind: "file", sessionId: SID, path: "package.json" });
    await vi.advanceTimersByTimeAsync(0);
  });
  expect(screen.getByText(/demo-toi-uu-truy-van/)).toBeInTheDocument();
  api.seed.filesBySession[SID]!["package.json"] = '{ "name": "renamed-by-agent" }\n';
  act(() =>
    api.emit("transcript-appended", { session_id: SID, item: { seq: 9, at: "", event: { type: "file_changed", id: "x", path: "package.json", kind: "edit", diff: null } } }),
  );
  await act(async () => {
    await vi.advanceTimersByTimeAsync(1000);
  });
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
  });
  expect(screen.getByText(/renamed-by-agent/)).toBeInTheDocument();
  expect(calls(api, "filesRead").length).toBeGreaterThanOrEqual(2);
});

// S-DT-7
test("opening any session closes the viewer, and a file of another session is not shown on this one", async () => {
  await renderFile("package.json");
  await screen.findByRole("region", { name: "Nội dung của package.json" });
  act(() => useUi.getState().openSession("s-wait"));
  expect(useUi.getState().viewer).toBeNull();
  expect(screen.queryByRole("region", { name: /Nội dung/ })).toBeNull();
  act(() => useUi.getState().openViewer({ kind: "file", sessionId: SID, path: "package.json" }));
  expect(screen.queryByRole("region", { name: /Nội dung/ })).toBeNull();
});

// S-DT-7
test("English: the reading note and the refusals", async () => {
  setLanguage("en");
  await renderFile("data/dump.sql");
  expect(await screen.findByText(/larger than 1 MB \(5\.0 MB\)/)).toBeInTheDocument();
  act(() => useUi.getState().openViewer({ kind: "file", sessionId: SID, path: "assets/app.exe" }));
  expect(await screen.findByText(/binary file \(4\.0 KB\)/)).toBeInTheDocument();
  act(() => useUi.getState().openViewer({ kind: "file", sessionId: SID, path: "package.json" }));
  expect(await screen.findByRole("region", { name: "Contents of package.json" })).toBeInTheDocument();
});
