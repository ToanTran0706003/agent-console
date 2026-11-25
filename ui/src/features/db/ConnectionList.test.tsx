import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import App from "../../app/App";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { ApiProvider } from "../../ipc/context";
import { ConnectionList } from "./ConnectionList";
import "./DbView";

async function open(api = new FakeApi()) {
  localStorage.removeItem("ac.db.workspace");
  renderWithApi(<App />, api);
  fireEvent.click(await screen.findByRole("button", { name: "Cơ sở dữ liệu" }));
  await screen.findByRole("button", { name: "Kho bán hàng (production)" });
  return api;
}
const menu = () => fireEvent.click(screen.getByRole("button", { name: "Thao tác với Kho bán hàng (production)" }));

// S-DB-13
test("status comes from dbConnectionStatus with environment colour and text", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "dbConnectionStatus").mockResolvedValue([
    { id: "db-production", status: "connected" }, { id: "db-local", status: { failed: { kind: "connect" } } },
  ]);
  await open(api);
  const list = await screen.findByRole("region", { name: "Kết nối" });
  expect(await within(list).findByText("Đã kết nối")).toBeVisible();
  expect(within(list).getByText("Lỗi kết nối")).toBeVisible();
  expect(within(list).getByText("PROD")).toHaveClass("db-environment-prod");
  expect(api.dbConnectionStatus).toHaveBeenCalled();
});

// S-DB-13
test("row menu connects disconnects and edits without running SQL", async () => {
  const api = await open();
  const disconnect = vi.spyOn(api, "dbDisconnect");
  menu(); fireEvent.click(screen.getByRole("menuitem", { name: "Ngắt kết nối" }));
  await waitFor(() => expect(disconnect).toHaveBeenCalledWith("db-production"));
  menu(); fireEvent.click(screen.getByRole("menuitem", { name: "Kết nối" }));
  await waitFor(() => expect(api.calls.filter(c => c.name === "dbConnectionStatus").length).toBeGreaterThan(1));
  menu(); fireEvent.click(screen.getByRole("menuitem", { name: "Sửa kết nối…" }));
  expect(await screen.findByRole("dialog", { name: "Sửa kết nối" })).toBeVisible();
  expect(api.calls.some(c => c.name === "dbRun")).toBe(false);
});

// S-DB-13
test("a non-current connection reports disconnect failure and retries the same row", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "dbConnectionStatus").mockResolvedValue([
    { id: "db-production", status: "connected" }, { id: "db-local", status: "connected" },
  ]);
  await open(api);
  const disconnect = vi.spyOn(api, "dbDisconnect").mockRejectedValueOnce(new Error("disconnect failed"));
  fireEvent.click(screen.getByRole("button", { name: "Thao tác với Thử nghiệm cục bộ" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Ngắt kết nối" }));
  await waitFor(() => expect(disconnect).toHaveBeenCalledWith("db-local"));
  await waitFor(() => expect(screen.queryByRole("alert")).not.toBeNull());
  expect(screen.getByRole("button", { name: "Kho bán hàng (production)" })).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(within(screen.getByRole("alert")).getByRole("button", { name: "Thử lại" }));
  await waitFor(() => expect(disconnect).toHaveBeenCalledTimes(2));
  expect(disconnect).toHaveBeenLastCalledWith("db-local");
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
});

// S-DB-13
test("duplicate selects the localized copy with writing and agent access off and focuses it", async () => {
  const api = await open(); const duplicate = vi.spyOn(api, "dbConnectionDuplicate");
  menu(); fireEvent.click(screen.getByRole("menuitem", { name: "Nhân bản" }));
  const copy = await screen.findByRole("button", { name: "Kho bán hàng (production) (bản sao)" });
  await waitFor(() => expect(copy).toHaveAttribute("aria-pressed", "true"));
  await waitFor(() => expect(copy).toHaveFocus());
  expect(duplicate).toHaveBeenCalledWith("db-production", "Kho bán hàng (production) (bản sao)");
  expect(api.seed.dbConnections.find(c => c.name.endsWith("(bản sao)"))).toMatchObject({ write_enabled: false, agent_access: false });
});

// S-DB-13
test("delete takes two presses then selects and focuses a surviving connection", async () => {
  const api = await open(); const remove = vi.spyOn(api, "dbConnectionDelete");
  menu(); fireEvent.click(screen.getByRole("menuitem", { name: "Xoá kết nối" }));
  expect(remove).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("menuitem", { name: "Xoá kết nối này" }));
  await waitFor(() => expect(remove).toHaveBeenCalledWith("db-production"));
  const remaining = screen.getByRole("button", { name: "Thử nghiệm cục bộ" });
  await waitFor(() => expect(remaining).toHaveAttribute("aria-pressed", "true"));
  await waitFor(() => expect(remaining).toHaveFocus());
});

// S-DB-13
test("deleting the last connection focuses Add in the empty list", async () => {
  const api = new FakeApi(); api.seed.dbConnections = [api.seed.dbConnections[0]!];
  await open(api); menu();
  fireEvent.click(screen.getByRole("menuitem", { name: "Xoá kết nối" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Xoá kết nối này" }));
  const add = await screen.findByRole("button", { name: "Thêm kết nối PostgreSQL" });
  await waitFor(() => expect(add).toHaveFocus());
});

// S-DB-13
test("empty connection list offers add and paste", async () => {
  const api = new FakeApi(); api.seed.dbConnections = [];
  renderWithApi(<App />, api);
  fireEvent.click(await screen.findByRole("button", { name: "Cơ sở dữ liệu" }));
  const list = await screen.findByRole("region", { name: "Kết nối" });
  fireEvent.click(within(list).getByRole("button", { name: "Dán chuỗi kết nối" }));
  expect(await screen.findByLabelText("Dán chuỗi kết nối", { selector: "input" })).toHaveFocus();
  fireEvent.click(screen.getByRole("button", { name: "Huỷ" }));
  fireEvent.click(within(list).getByRole("button", { name: "Thêm kết nối PostgreSQL" }));
  expect(await screen.findByRole("dialog", { name: "Kết nối mới" })).toBeVisible();
  await act(async () => {});
});

// S-DB-13
test("failed duplicate retries the same action and never selects an unsaved copy", async () => {
  const api = await open();
  const duplicate = vi.spyOn(api, "dbConnectionDuplicate").mockRejectedValueOnce(new Error("copy failed"));
  menu(); fireEvent.click(screen.getByRole("menuitem", { name: "Nhân bản" }));
  const error = within(await screen.findByRole("alert"));
  expect(screen.getByRole("button", { name: "Kho bán hàng (production)" })).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(error.getByRole("button", { name: "Thử lại" }));
  await waitFor(() => expect(duplicate).toHaveBeenCalledTimes(2));
  expect(await screen.findByRole("button", { name: "Kho bán hàng (production) (bản sao)" })).toHaveAttribute("aria-pressed", "true");
});

// S-DB-13
test("a pending mutation prevents target changes and duplicate submissions", async () => {
  const api = await open();
  const original = api.dbConnectionDuplicate.bind(api); let finish!: () => void;
  const duplicate = vi.spyOn(api, "dbConnectionDuplicate").mockImplementationOnce(async (...args) => {
    await new Promise<void>(resolve => { finish = resolve; }); return original(...args);
  });
  menu(); fireEvent.click(screen.getByRole("menuitem", { name: "Nhân bản" }));
  try {
    expect(screen.getByRole("button", { name: "Thử nghiệm cục bộ" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Thêm kết nối…" })).toBeDisabled();
    expect(duplicate).toHaveBeenCalledTimes(1);
  } finally { await act(async () => finish()); }
  expect(await screen.findByRole("button", { name: "Kho bán hàng (production) (bản sao)" })).toHaveAttribute("aria-pressed", "true");
});

// S-DB-13
test("failed status read stops loading and can retry without running SQL", async () => {
  const api = new FakeApi();
  const status = vi.spyOn(api, "dbConnectionStatus").mockRejectedValue(new Error("status unavailable"));
  await open(api);
  const list = within(screen.getByRole("region", { name: "Kết nối" }));
  const error = within(await list.findByRole("alert"));
  expect(list.queryAllByText("Đang đọc trạng thái…")).toHaveLength(0);
  expect(list.getAllByText("Chưa đọc được trạng thái")).toHaveLength(2);
  status.mockResolvedValue([{ id: "db-production", status: "connected" }, { id: "db-local", status: "idle" }]);
  fireEvent.click(error.getByRole("button", { name: "Thử lại" }));
  expect(await list.findByText("Đã kết nối")).toBeVisible();
  expect(list.queryByRole("alert")).toBeNull();
  expect(api.calls.some(call => call.name === "dbRun")).toBe(false);
});

// S-DB-13
test("polls cached status every 30 seconds only while the list is visible", async () => {
  const api = new FakeApi(); const connections = await api.dbConnectionsList();
  const status = vi.spyOn(api, "dbConnectionStatus").mockResolvedValue([]);
  const props = { connections, disconnectedIds: new Set<string>(), onSelect: vi.fn(), onAdd: vi.fn(), onEdit: vi.fn(), onDuplicate: vi.fn(), onDeleted: vi.fn(), onConnect: vi.fn(), onDisconnect: vi.fn() };
  vi.useFakeTimers();
  try {
    const view = (visible: boolean) => <ApiProvider api={api}><ConnectionList {...props} visible={visible} /></ApiProvider>;
    const { rerender } = render(view(true));
    await act(async () => {}); expect(status).toHaveBeenCalledTimes(1);
    await act(async () => { await vi.advanceTimersByTimeAsync(30_000); }); expect(status).toHaveBeenCalledTimes(2);
    rerender(view(false));
    await act(async () => { await vi.advanceTimersByTimeAsync(60_000); }); expect(status).toHaveBeenCalledTimes(2);
    rerender(view(true)); await act(async () => {}); expect(status).toHaveBeenCalledTimes(3);
    Object.defineProperty(document, "hidden", { configurable: true, value: true });
    await act(async () => { await vi.advanceTimersByTimeAsync(30_000); }); expect(status).toHaveBeenCalledTimes(3);
    Object.defineProperty(document, "hidden", { configurable: true, value: false });
    fireEvent(document, new Event("visibilitychange")); await act(async () => {}); expect(status).toHaveBeenCalledTimes(4);
  } finally { Reflect.deleteProperty(document, "hidden"); vi.useRealTimers(); }
});
