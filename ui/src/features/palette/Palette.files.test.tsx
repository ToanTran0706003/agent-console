import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import type { FileMatches } from "../../bindings/FileMatches";
import { setLanguage, t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { Palette } from "./Palette";

const sessionId = "s-run";
const file = "src/queries/orders.sql";

async function setup(api = new FakeApi(), withSession = true) {
  setLanguage("vi");
  const result = renderWithApi(<><input aria-label="Editor" /><Palette /></>, api);
  await act(async () => {
    await useSessions.getState().load(api);
    if (withSession) useUi.getState().openSession(sessionId);
  });
  return result;
}

function press(key: string, ctrlKey = false) {
  fireEvent.keyDown(document.activeElement ?? document.body, { key, ctrlKey });
}

function query(value: string) {
  fireEvent.change(screen.getByRole("combobox"), { target: { value } });
}

async function advance(ms: number) {
  await act(async () => { await vi.advanceTimersByTimeAsync(ms); });
}

afterEach(() => vi.useRealTimers());

// S-PA-4
test("Ctrl+P works in a text input, names the session, debounces and opens the file from another view", async () => {
  const api = new FakeApi();
  api.seed.filesBySession[sessionId] = { [file]: "select *" };
  await setup(api);
  act(() => useUi.getState().setView("grid"));
  const title = `Đi tới tệp trong ${useSessions.getState().byId[sessionId]!.title}`;
  const find = vi.spyOn(api, "filesFind");
  vi.useFakeTimers();
  screen.getByRole("textbox", { name: "Editor" }).focus();
  press("p", true);
  expect(screen.getByRole("dialog", { name: title })).toBeInTheDocument();
  expect(screen.getByPlaceholderText(title)).toHaveFocus();
  expect(screen.getByText("Gõ một phần tên tệp")).toBeInTheDocument();
  await advance(100);
  expect(find).not.toHaveBeenCalled();

  query("ord");
  await advance(50);
  query("orders");
  await advance(50);
  expect(find).not.toHaveBeenCalled();
  await advance(50);
  expect(find.mock.calls).toEqual([[sessionId, "orders"]]);
  expect(screen.getByRole("option", { name: "orders.sql · src/queries" })).toBeInTheDocument();
  press("Enter");
  expect(useUi.getState()).toMatchObject({ view: "chat", currentSessionId: sessionId, viewer: { kind: "file", sessionId, path: file } });
  expect(screen.queryByRole("dialog")).toBeNull();
});

// S-PA-4
// M28-T08: the viewer's bar has no Back button; the cursor goes to the file's path, first in that bar
test("opening a file from the composer with Ctrl+P focuses the file's path in the viewer's bar", async () => {
  const api = new FakeApi();
  api.seed.settings.language = "vi";
  api.seed.filesBySession[sessionId] = { [file]: "select *" };
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("button", { name: new RegExp(t("titlebar.commands")) });
  act(() => useUi.getState().openSession(sessionId));

  const composer = await screen.findByRole("textbox", { name: /nhắn/i });
  await user.type(composer, "draft");
  expect(composer).toHaveFocus();
  await user.keyboard("{Control>}p{/Control}orders");
  await screen.findByRole("option", { name: "orders.sql · src/queries" });
  await user.keyboard("{Enter}");

  expect(composer).not.toBeInTheDocument();
  const path = await screen.findByLabelText(file);
  await waitFor(() => expect(path).toHaveFocus());
});

// S-PA-4
test("a late reply cannot replace results for a newer query", async () => {
  const { api } = await setup();
  api.seed.filesBySession[sessionId] = { [file]: "select *" };
  let finish!: (value: FileMatches) => void;
  vi.spyOn(api, "filesFind").mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  vi.useFakeTimers();
  press("p", true);
  query("old");
  await advance(100);
  query("orders");
  await advance(100);
  await act(async () => finish({ paths: ["old.txt"], truncated: true }));
  expect(screen.getAllByRole("option").map(row => row.getAttribute("aria-label"))).toEqual(["orders.sql · src/queries"]);
  expect(screen.queryByText(/Chỉ hiện/)).toBeNull();
});

// S-PA-4
test.each([51, 301])("limits %i matches to 50 and shows the truncation note", async count => {
  const api = new FakeApi();
  api.seed.filesBySession[sessionId] = Object.fromEntries(Array.from({ length: count }, (_, i) => [`src/file-${i}.txt`, ""]));
  await setup(api);
  vi.useFakeTimers();
  press("p", true);
  query("file");
  await advance(100);
  expect(screen.getAllByRole("option")).toHaveLength(50);
  expect(screen.getByText("Chỉ hiện 50 tệp đầu, gõ thêm để thu hẹp")).toBeInTheDocument();
});

// S-PA-4
test("without a session the palette shows the hint and issues no lookup", async () => {
  const { api } = await setup(new FakeApi(), false);
  const find = vi.spyOn(api, "filesFind");
  vi.useFakeTimers();
  press("p", true);
  expect(screen.getByText("Mở một phiên để tìm tệp của nó.")).toBeInTheDocument();
  await advance(100);
  expect(find).not.toHaveBeenCalled();
});

// S-PA-4
test("the Ctrl+K action switches modes in the same dialog and Esc resets it", async () => {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("button", { name: /^Command/ });
  await user.keyboard("{Control>}k{/Control}");
  const dialog = screen.getByRole("dialog");
  const row = within(dialog).getByRole("option", { name: /Go to file…/ });
  expect(within(row).getByText("Ctrl+P")).toBeInTheDocument();
  await user.click(row);
  expect(screen.getByRole("dialog")).toBe(dialog);
  expect(within(dialog).getByText("Open a session to search its files.")).toBeInTheDocument();
  await user.keyboard("{Escape}{Control>}k{/Control}");
  expect(screen.getByRole("dialog", { name: "Jump to…" })).toBeInTheDocument();
});

// S-PA-4
test("Ctrl+P stays silent over another dialog", async () => {
  setLanguage("vi");
  const { user } = renderWithApi(<App />);
  await screen.findByRole("button", { name: new RegExp(t("titlebar.commands")) });
  await user.keyboard("{Control>}n{/Control}");
  const dialog = screen.getByRole("dialog");
  await user.keyboard("{Control>}p{/Control}");
  expect(screen.getByRole("dialog")).toBe(dialog);
  expect(screen.queryByText("Mở một phiên để tìm tệp của nó.")).toBeNull();
});

// S-PA-4
test("files mode says no file matches (not the session/branch hint) and shows a rejected lookup's error", async () => {
  const { api } = await setup();
  vi.useFakeTimers();
  press("p", true);
  query("no-such-file");
  await advance(100);
  expect(screen.getByText("Không có tệp nào khớp")).toBeInTheDocument();
  vi.spyOn(api, "filesFind").mockRejectedValueOnce(new Error("Access denied"));
  query("blocked");
  await advance(100);
  expect(screen.getByRole("alert")).toHaveTextContent("Access denied");
  expect(screen.queryByText("Không có tệp nào khớp")).toBeNull();
});
