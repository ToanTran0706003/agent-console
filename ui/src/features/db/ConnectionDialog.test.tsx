import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import type { DbConnection } from "../../bindings/DbConnection";
import { ApiProvider } from "../../ipc/context";
import { FakeApi } from "../../ipc/fake";
import { ConnectionDialog } from "./ConnectionDialog";

function open(api = new FakeApi(), connection: DbConnection | null = null, startWithUri = false) {
  const onSaved = vi.fn();
  const onClose = vi.fn();
  const onDeleted = vi.fn();
  render(<ApiProvider api={api}><ConnectionDialog {...{ connection, startWithUri, onSaved, onClose, onDeleted }} /></ApiProvider>);
  return { api, onSaved, onClose, onDeleted };
}

const field = (name: string) => screen.getByLabelText(name, { exact: true });
const button = (name: string) => screen.getByRole("button", { name });
const click = (name: string) => fireEvent.click(button(name));
const change = (name: string, value: string) => fireEvent.change(field(name), { target: { value } });
const writeSwitch = () => screen.getByRole("switch", { name: "Cho phép ghi" });
const agentSwitch = () => screen.getByRole("switch", { name: "Cho agent truy vấn (chỉ đọc)" });

// S-DB-1, S-VI-1
it("connection_fill_matches_field_height", () => {
  open();
  expect(button("Điền")).toHaveClass("btn-sm");
});

function fill() {
  change("Tên", "Báo cáo");
  change("Máy chủ", "localhost");
  change("Cơ sở dữ liệu", "reports");
  change("Người dùng", "reader");
}

// S-DB-13
it("saves the selected environment and a safe role closes without a warning", async () => {
  const { api, onClose } = open(); fill();
  const save = vi.spyOn(api, "dbConnectionSave");
  change("Môi trường", "prod"); click("Lưu");
  await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
  expect(save).toHaveBeenCalledWith(expect.objectContaining({ environment: "prod" }));
  expect(screen.queryByText(/CREATE ROLE/)).toBeNull();
});

// S-DB-13
it.each(["unsafe", "unchecked"] as const)("keeps the %s role result after Save and reuses the saved id", async kind => {
  const { api, onSaved, onClose } = open(); fill();
  if (kind === "unsafe") change("Người dùng", "postgres");
  else change("Máy chủ", "offline.invalid");
  click("Lưu");
  await waitFor(() => expect(onSaved).toHaveBeenCalledOnce());
  if (kind === "unsafe") expect(screen.getByText(/CREATE ROLE agent_ro/)).toBeVisible();
  else expect(screen.getByText("Chưa kiểm tra được quyền của vai trò (không kết nối được). Kết nối vẫn được lưu.")).toBeVisible();
  expect(onClose).not.toHaveBeenCalled();
  const saved = onSaved.mock.calls[0]![0] as DbConnection;
  const save = vi.spyOn(api, "dbConnectionSave"); click("Lưu");
  await waitFor(() => expect(save).toHaveBeenCalledWith(expect.objectContaining({ id: saved.id, password: null })));
  expect(api.seed.dbConnections.filter(c => c.name === "Báo cáo")).toHaveLength(1);
});

// S-DB-13
it("disables enabling agent access with the coming-soon badge and description", () => {
  open(); expect(agentSwitch()).toBeDisabled();
  expect(screen.getByText("Sắp có")).toBeVisible();
  expect(agentSwitch()).toHaveAccessibleDescription("Agent chưa dùng được kết nối này; tính năng sẽ có trong bản sau.");
  fireEvent.click(agentSwitch()); expect(agentSwitch()).not.toBeChecked();
});

// S-DB-13
it("allows an existing on agent switch to turn off once", async () => {
  const api = new FakeApi(); const connection = { ...(await api.dbConnectionsList())[0]!, agent_access: true };
  open(api, connection); expect(agentSwitch()).toBeChecked(); expect(agentSwitch()).toBeEnabled();
  fireEvent.click(agentSwitch()); expect(agentSwitch()).not.toBeChecked(); expect(agentSwitch()).toBeDisabled();
  fireEvent.click(agentSwitch()); expect(agentSwitch()).not.toBeChecked();
});

// S-DB-1
it("creates a connection with the typed password and closes after reporting the save", async () => {
  const { api, onSaved, onClose } = open();
  const save = vi.spyOn(api, "dbConnectionSave");
  expect(field("Tên")).toHaveFocus();
  expect(field("Cổng")).toHaveValue(5432);
  fill();
  change("Mật khẩu", "typed-secret");
  click("Lưu");
  await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
  expect(save).toHaveBeenCalledWith(expect.objectContaining({ id: null, name: "Báo cáo", password: "typed-secret", write_enabled: false }));
  expect(onSaved).toHaveBeenCalledWith(expect.objectContaining({ name: "Báo cáo", has_password: true }));
  expect(onSaved.mock.invocationCallOrder[0]).toBeLessThan(onClose.mock.invocationCallOrder[0]!);
});

// S-DB-1
it.each([
  ["keep", null], ["replace", "replacement"], ["remove", ""], ["leave the replacement blank", null],
] as const)("can %s a stored password", async (action, password) => {
  const api = new FakeApi();
  const [connection] = await api.dbConnectionsList();
  const { onSaved } = open(api, connection!);
  const save = vi.spyOn(api, "dbConnectionSave");
  expect(screen.getByText("Đã lưu")).toBeVisible();
  expect(screen.queryByLabelText("Mật khẩu", { exact: true })).toBeNull();
  if (action === "replace" || action === "leave the replacement blank") {
    click("Đổi");
    expect(field("Mật khẩu")).toHaveValue("");
    if (action === "replace") change("Mật khẩu", "replacement");
  }
  if (action === "remove") click("Xoá mật khẩu");
  click("Lưu");
  await waitFor(() => expect(onSaved).toHaveBeenCalledOnce());
  expect(save).toHaveBeenCalledWith(expect.objectContaining({ id: connection!.id, password }));
});

// S-DB-1
it("focuses the URI field and fills the connection on paste, including TLS and credentials", async () => {
  const { api, onSaved } = open(new FakeApi(), null, true);
  const save = vi.spyOn(api, "dbConnectionSave");
  const uri = field("Dán chuỗi kết nối");
  expect(uri).toHaveFocus();
  const value = "postgresql://reader:p%40ss@db.example:5433/sales?sslmode=verify-full";
  fireEvent.paste(uri, { clipboardData: { getData: () => value } });
  await waitFor(() => expect(field("Tên")).toHaveValue("sales@db.example"));
  expect(field("Máy chủ")).toHaveValue("db.example");
  expect(field("Cổng")).toHaveValue(5433);
  expect(field("Cơ sở dữ liệu")).toHaveValue("sales");
  expect(field("Người dùng")).toHaveValue("reader");
  expect(field("SSL")).toHaveValue("verify-full");
  expect(field("Mật khẩu")).toHaveAttribute("type", "password");
  expect(uri).toHaveValue("");
  click("Lưu");
  await waitFor(() => expect(onSaved).toHaveBeenCalledOnce());
  expect(save).toHaveBeenCalledWith(expect.objectContaining({ password: "p@ss", sslmode: "verify-full", port: 5433 }));
});

// S-DB-1
it("shows the URI error inline on Enter and can retry with the Fill button", async () => {
  open();
  const uri = field("Dán chuỗi kết nối");
  change("Dán chuỗi kết nối", "junk");
  fireEvent.keyDown(uri, { key: "Enter" });
  const error = await screen.findByRole("alert");
  expect(error).toHaveTextContent("Thông tin chưa hợp lệ");
  expect(error).toHaveTextContent("Expected a postgres:// or postgresql:// URI");
  expect(uri).toHaveAttribute("aria-invalid", "true");
  expect(uri.getAttribute("aria-describedby")).toBe(error.id);
  change("Dán chuỗi kết nối", "postgres://reader@localhost/sales");
  click("Điền");
  await waitFor(() => expect(field("Cơ sở dữ liệu")).toHaveValue("sales"));
  expect(screen.queryByRole("alert")).toBeNull();
});

// S-DB-1
it("requires a second action to enable writing and disables it in one click", () => {
  open();
  fireEvent.click(writeSwitch());
  expect(writeSwitch()).not.toBeChecked();
  let confirm = screen.getByRole("alert");
  expect(confirm).toHaveTextContent("Truy vấn có thể sửa hoặc xoá dữ liệu");
  fireEvent.click(within(confirm).getByRole("button", { name: "Huỷ" }));
  expect(screen.queryByRole("alert")).toBeNull();
  fireEvent.click(writeSwitch());
  confirm = screen.getByRole("alert");
  fireEvent.click(within(confirm).getByRole("button", { name: "Bật ghi" }));
  expect(writeSwitch()).toBeChecked();
  expect(screen.getByText("GHI")).toBeVisible();
  fireEvent.click(writeSwitch());
  expect(writeSwitch()).not.toBeChecked();
  expect(screen.queryByText("GHI")).toBeNull();
  expect(screen.queryByRole("alert")).toBeNull();
});

// S-DB-1
it("shows the test button as busy and reports the server version or raw authentication error", async () => {
  const { api } = open();
  api.dbLatencyMs = 20;
  fill();
  click("Kiểm tra kết nối");
  expect(button("Kiểm tra kết nối")).toBeDisabled();
  expect(button("Kiểm tra kết nối")).toHaveAttribute("aria-busy", "true");
  expect(await screen.findByText("Đã kết nối · PostgreSQL 18.4 · người dùng reader")).toBeVisible();
  change("Mật khẩu", "sai");
  click("Kiểm tra kết nối");
  const error = await screen.findByRole("alert");
  expect(error).toHaveTextContent("Sai tên đăng nhập hoặc mật khẩu");
  expect(error).toHaveTextContent('password authentication failed for user "reader"');
});

// S-GL-13
it.each([["", "Lỗi nội bộ"], ["[process] ", "Lỗi nội bộ"], ["[project_name_taken] ", "Đã có dự án tên này"]])(
  "shows the connection test title and keeps the IPC code with prefix %j", async (prefix, title) => {
    const user = userEvent.setup();
    const { api } = open();
    vi.spyOn(api, "dbConnectionTest").mockRejectedValueOnce(new Error(`${prefix}connection failed`));
    fill();
    click("Kiểm tra kết nối");
    const alert = within(await screen.findByRole("alert"));
    expect(alert.getByRole("heading", { name: title })).toBeVisible();
    await user.click(alert.getByRole("button", { name: "Sao chép chi tiết" }));
    expect(await navigator.clipboard.readText()).toBe(`${title}\n\n${prefix}connection failed`);
  },
);

// S-DB-1
it("highlights the role warning with agent access and copies the read-only role SQL", async () => {
  userEvent.setup(); // Provide a clipboard in jsdom, as in the other UI clipboard tests.
  const writeText = vi.spyOn(navigator.clipboard, "writeText");
  try {
    const api = new FakeApi();
    const connection = { ...(await api.dbConnectionsList())[0]!, username: "postgres", agent_access: true };
    open(api, connection);
    fill();
    change("Người dùng", "postgres");
    click("Kiểm tra kết nối");
    expect(await screen.findByText(/Vai trò này có quyền ghi \(superuser\)/)).toBeVisible();
    const warning = screen.getByRole("alert");
    expect(warning).toHaveTextContent("an toàn nhất là dùng một vai trò chỉ đọc");
    expect(within(warning).getByText(/CREATE ROLE agent_ro/)).toBeVisible();
    fireEvent.click(within(warning).getByRole("button", { name: "Sao chép SQL" }));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith("CREATE ROLE agent_ro LOGIN PASSWORD '…';\nGRANT pg_read_all_data TO agent_ro;"));
  } finally {
    writeText.mockRestore();
  }
});

// S-DB-1
it("validates required fields and port before making a save call", () => {
  const { api } = open();
  const save = vi.spyOn(api, "dbConnectionSave");
  change("Cổng", "65536");
  click("Lưu");
  expect(screen.getAllByText("Bắt buộc")).toHaveLength(4);
  expect(field("Tên")).toHaveFocus();
  expect(field("Tên")).toHaveAccessibleDescription("Bắt buộc");
  expect(field("Cổng")).toHaveAttribute("aria-invalid", "true");
  expect(field("Cổng")).toHaveAccessibleDescription("Cổng phải từ 1 đến 65535.");
  expect(save).not.toHaveBeenCalled();
});

// S-DB-1
it("shows a rejected save at the top and focuses the invalid field", async () => {
  const { api, onSaved } = open();
  fill();
  api.dbFailNext = { kind: "invalid", message: "host must not be empty", sqlstate: null, detail: null, hint: null, position: null, rejection: null };
  click("Lưu");
  expect(await screen.findByRole("alert")).toHaveTextContent("Thông tin chưa hợp lệ");
  expect(field("Máy chủ")).toHaveFocus();
  expect(field("Máy chủ")).toHaveAccessibleDescription(/Thông tin chưa hợp lệ/);
  expect(screen.getAllByText("host must not be empty").every(detail => !detail.closest("details")?.open)).toBe(true);
  expect(onSaved).not.toHaveBeenCalled();
});

// S-DB-1, S-DB-13
it("confirms deletion inside the dialog before reporting the deleted id", async () => {
  const api = new FakeApi();
  const [connection] = await api.dbConnectionsList();
  const { onDeleted } = open(api, connection!);
  const remove = vi.spyOn(api, "dbConnectionDelete");
  click("Xoá kết nối");
  const confirm = screen.getByRole("alert");
  expect(confirm.querySelector(".db-environment-prod")).toHaveTextContent("PROD");
  expect(confirm).toHaveTextContent(`Xoá kết nối “${connection!.name}”? Mật khẩu đã lưu và lịch sử truy vấn của nó cũng bị xoá.`);
  expect(remove).not.toHaveBeenCalled();
  fireEvent.click(within(confirm).getByRole("button", { name: "Xoá" }));
  await waitFor(() => expect(onDeleted).toHaveBeenCalledWith(connection!.id));
  expect(remove).toHaveBeenCalledWith(connection!.id);
});
