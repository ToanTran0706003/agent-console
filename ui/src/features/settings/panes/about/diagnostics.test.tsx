import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { setLanguage, t } from "../../../../i18n";
import { FakeApi } from "../../../../ipc/fake";
import { renderWithApi } from "../../../../test/render";
import { SettingsPage } from "../../SettingsPage";
import { buildSettingsIndex, searchSettings } from "../../filter";
import { pane } from "./index";

beforeEach(() => setLanguage("en"));
afterEach(() => vi.useRealTimers());

/**
 * About, on `api`, with the Export button found, and its row: the version rows are `<output>`s, which are `status` too,
 * so what the export says is looked for inside its own row. The button's accessible name is the row's label (the row's
 * `<label for>` names it); its visible text is "Export diagnostics…" and, while the zip is written, "Exporting…".
 * The FakeApi's `exportDiagnostics` resolves with 48213 bytes = 47.1 KB.
 */
async function renderAbout(api = new FakeApi(), name = "Export diagnostics") {
  const view = renderWithApi(<SettingsPage initialSection="about" />, api);
  const button = await screen.findByRole("button", { name });
  return { ...view, button, row: within(button.closest<HTMLElement>("[data-settings-row]")!) };
}
const names = (api: FakeApi) => api.calls.map(call => call.name);

// S-SE-15
it("saves where the dialog says: a dated .zip name, then the size and the file name, and Open folder opens its folder", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 0, 5, 7, 3)); // local time: the name is padded, 20260105-0703
  const api = new FakeApi();
  api.nextPickedSavePath = "D:\\Reports\\bug 12.zip";
  const { user, button, row } = await renderAbout(api);
  await user.click(button);
  expect(await row.findByRole("status")).toHaveTextContent("Saved 47.1 KB to bug 12.zip");
  expect(api.calls.filter(call => call.name === "pickSavePath")).toEqual([
    { name: "pickSavePath", args: ["agent-console-diagnostics-20260105-0703.zip", [{ name: "Zip", extensions: ["zip"] }]] },
  ]);
  expect(api.calls).toContainEqual({ name: "exportDiagnostics", args: ["D:\\Reports\\bug 12.zip"] });
  await user.click(row.getByRole("button", { name: "Open folder" }));
  expect(api.calls).toContainEqual({ name: "openFolder", args: ["D:\\Reports"] });
});

// S-SE-15
it.each([
  ["D:\\Reports\\bug.zip", "D:\\Reports"],
  ["D:/Reports/bug.zip", "D:/Reports"],
  ["D:\\bug.zip", "D:\\"], // a drive root keeps its separator: "D:" would mean the current folder of drive D
  ["\\\\server\\share\\bug.zip", "\\\\server\\share"],
])("Open folder opens the parent folder of %s", async (picked, folder) => {
  const api = new FakeApi();
  api.nextPickedSavePath = picked;
  const { user, button, row } = await renderAbout(api);
  await user.click(button);
  await user.click(await row.findByRole("button", { name: "Open folder" }));
  expect(api.calls).toContainEqual({ name: "openFolder", args: [folder] });
});

// S-SE-15
it("a cancelled save dialog exports nothing and says nothing", async () => {
  const api = new FakeApi(); // nextPickedSavePath is null: the user cancelled
  const { user, button, row } = await renderAbout(api);
  await user.click(button);
  await waitFor(() => expect(names(api)).toContain("pickSavePath"));
  await waitFor(() => expect(button).toBeEnabled());
  expect(names(api)).not.toContain("exportDiagnostics");
  expect(row.queryByRole("status")).toBeNull();
  expect(row.queryByRole("alert")).toBeNull();
  expect(screen.queryByRole("alert")).toBeNull();
});

// S-SE-15
it.each([
  ["D:\\Reports\\diag", "D:\\Reports\\diag.zip"],
  ["D:\\Reports\\diag.txt", "D:\\Reports\\diag.txt.zip"],
  ["D:\\Reports\\diag.zip", "D:\\Reports\\diag.zip"],
  ["D:\\Reports\\DIAG.ZIP", "D:\\Reports\\DIAG.ZIP"],
])("exports the picked path %s as %s", async (picked, exported) => {
  const api = new FakeApi();
  api.nextPickedSavePath = picked;
  const { user, button, row } = await renderAbout(api);
  await user.click(button);
  await row.findByRole("status");
  expect(api.calls.filter(call => call.name === "exportDiagnostics")).toEqual([{ name: "exportDiagnostics", args: [exported] }]);
});

// S-SE-15
it("shows why an export failed next to the button, which stays usable: the same button retries", async () => {
  const api = new FakeApi();
  api.nextPickedSavePath = "D:\\Reports\\diag.zip";
  api.failNext("exportDiagnostics", "There is not enough space on the disk");
  const { user, button, row } = await renderAbout(api);
  await user.click(button);
  const alert = await row.findByRole("alert");
  expect(alert).toHaveTextContent("There is not enough space on the disk");
  expect(alert).toHaveClass("settings-error");
  expect(button).toBeEnabled();
  expect(button).not.toHaveAttribute("aria-busy", "true");
  expect(button).toHaveTextContent("Export diagnostics…");
  expect(button).toHaveAccessibleDescription(/A zip with the logs/);
  expect(row.queryByRole("status")).toBeNull();

  api.nextPickedSavePath = "E:\\Spare\\diag.zip";
  await user.click(button);
  expect(await row.findByRole("status")).toHaveTextContent("Saved 47.1 KB to diag.zip");
  expect(row.queryByRole("alert")).toBeNull();
  expect(api.calls.filter(call => call.name === "exportDiagnostics").map(call => call.args[0])).toEqual(["D:\\Reports\\diag.zip", "E:\\Spare\\diag.zip"]);
});

// S-SE-15
it("while the zip is written the button is disabled and busy, keeps the width of both labels, and cannot start a second export", async () => {
  const api = new FakeApi();
  api.nextPickedSavePath = "D:\\Reports\\diag.zip";
  const { user, button, row } = await renderAbout(api);
  let finish!: (bytes: number) => void;
  const run = vi.spyOn(api, "exportDiagnostics").mockImplementation(() => new Promise<number>(resolve => { finish = resolve; }));
  const sizers = () => [...button.querySelectorAll(".cchip-sizer")].map(sizer => sizer.getAttribute("data-option"));
  expect(button).toHaveTextContent("Export diagnostics…");
  expect(sizers()).toEqual(["Export diagnostics…", "Exporting…"]);

  await user.click(button);
  await waitFor(() => expect(button).toHaveTextContent("Exporting…"));
  expect(button).toBeDisabled();
  expect(button).toHaveAttribute("aria-busy", "true");
  expect(sizers()).toEqual(["Export diagnostics…", "Exporting…"]);
  expect(run).toHaveBeenCalledExactlyOnceWith("D:\\Reports\\diag.zip");
  expect(row.queryByRole("status")).toBeNull();
  await user.click(button);
  expect(run).toHaveBeenCalledTimes(1);

  await act(async () => finish(2 * 1048576));
  expect(await row.findByRole("status")).toHaveTextContent("Saved 2.0 MB to diag.zip");
  expect(button).toBeEnabled();
  expect(button).not.toHaveAttribute("aria-busy", "true");
  expect(button).toHaveTextContent("Export diagnostics…");
});

// S-SE-15
it("finds the row from the settings search in both languages", () => {
  for (const [language, query] of [["en", "diagnostics"], ["vi", "chẩn đoán"], ["en", "zip"], ["en", "support"]] as const) {
    setLanguage(language);
    const index = buildSettingsIndex([pane], { panes: [pane], contributions: [] }, t);
    expect(searchSettings(query, index).some(hit => hit.sectionId === "about.diagnostics"), `${language} ${query}`).toBe(true);
  }
});

// S-SE-15
it("the settings search jumps to the row, which sits right after the logs folder", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "diagnostics");
  await user.keyboard("{Enter}");
  const button = await screen.findByRole("button", { name: "Export diagnostics" });
  const rows = [...document.querySelectorAll("[data-settings-row]")].map(row => row.getAttribute("data-row"));
  expect(rows.indexOf("about.diagnostics")).toBe(rows.indexOf("about.logs") + 1);
  expect(button.closest("[data-settings-row]")).toHaveAttribute("data-row", "about.diagnostics");
});

// S-SE-15
it("speaks Vietnamese, with the decimal comma of the language", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  api.nextPickedSavePath = "D:\\Báo cáo\\chẩn đoán.zip";
  const { user, button, row } = await renderAbout(api, "Xuất chẩn đoán");
  expect(button).toHaveTextContent("Xuất chẩn đoán…");
  await user.click(button);
  expect(await row.findByRole("status")).toHaveTextContent("Đã lưu 47,1 KB vào chẩn đoán.zip");
  expect(row.getByRole("button", { name: "Mở thư mục" })).toBeInTheDocument();
});
