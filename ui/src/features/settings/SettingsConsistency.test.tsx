// Settings consistency audit (docs/design/SETTINGS_AUDIT.md): every pane uses the one row anatomy.
import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { SettingsPage } from "../../next/Settings";
import { settingsRegistry } from "./registry";

const PANE_CSS = import.meta.glob(["./panes/**/*.css", "../../next/settings/panes/**/*.css"], { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const rules = (css: string) => [...css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^}]*)\}/g)].map(([, selector, body]) => ({ selector: selector!.trim(), body: body! }));

beforeEach(() => setLanguage("vi"));

it("no pane stylesheet re-sizes the control column or cuts a description (findings 1, 2)", () => {
  const offenders = Object.entries(PANE_CSS).flatMap(([file, css]) => rules(css)
    // the dialog form stacks label over control; the prompt template is a full-width editor
    .filter(r => !/quick-form|source-control-template/.test(r.selector))
    .filter(r => (/\.settings-control(?![\w-])(?!\s*>)/.test(r.selector) && /(^|[;\s])(width|flex|flex-basis)\s*:/.test(r.body))
      // saved quick commands show their command text, which may be cut; copy never is
      || (/\.settings-description/.test(r.selector) && !/quick-list/.test(r.selector) && /white-space\s*:\s*nowrap/.test(r.body)))
    .map(r => `${file.replace("./panes/", "")}: ${r.selector.replace(/\s+/g, " ")}`));
  expect(offenders).toEqual([]);
});

it.each(settingsRegistry.panes.map(p => p.id))("%s: row and heading actions are small, every row has a description (findings 5, 7, 11)", async pane => {
  const api = new FakeApi();
  // Project C has a ledger, so its pane shows the template row and its reset action
  renderWithApi(<SettingsPage initialSection={pane === "projects" ? `repo-${api.seed.projects[2]!.id}` : pane} />, api);
  await screen.findByRole("heading", { level: 2 });
  const root = document.querySelector(".settings-content")!;
  await waitFor(() => expect(root.querySelector("[data-settings-row], .setup-guide-list")).not.toBeNull());
  await new Promise(r => setTimeout(r, 50)); // async rows (hosts, versions) settle
  const large = [...root.querySelectorAll(".settings-group-card button.btn, .settings-group-heading button.btn")]
    .filter(b => !/\bbtn-(sm|xs|icon-sm|icon-xs)\b/.test(b.className)).map(b => b.textContent);
  expect(large).toEqual([]);
  const bare = [...root.querySelectorAll("[data-settings-row]")]
    .filter(row => row.querySelector(":scope > .settings-label") && !row.querySelector(":scope > .settings-label .settings-description"))
    .map(row => row.getAttribute("data-row"))
    .filter(row => !row?.startsWith("terminal.color.")); // colour cells are named swatches, as the reference app's ColorField
  expect(bare).toEqual([]);
});

it.each([
  ["quick-commands", /^Chưa lưu lệnh nhanh nào/],
  ["cleanup", /^Chưa có lần dọn dẹp nào/],
  ["stats", /^Bật Claude hoặc Codex/],
])("%s: an empty list is one muted line inside its card (finding 6)", async (pane, text) => {
  renderWithApi(<SettingsPage initialSection={pane} />);
  const empty = (await screen.findByText(text, { selector: "p.settings-empty" })).closest("p")!;
  expect(empty).toHaveClass("settings-description", "settings-empty");
  expect(empty.closest(".settings-group-card")).not.toBeNull();
  // the list's own empty line: no extra heading, no buttons that repeat the switches above it
  expect(empty.parentElement!.querySelector("h3, button")).toBeNull();
});

it("saved quick commands keep mono descriptions, the empty line stays in the UI font (finding 6)", () => {
  const css = PANE_CSS["../../next/settings/panes/quick-commands/quick-commands.css"]!;
  const mono = rules(css).filter(r => /font-family\s*:\s*var\(--font-mono\)/.test(r.body)).map(r => r.selector);
  expect(mono.some(s => /\.quick-list \.settings-description(?![\w-])/.test(s))).toBe(false);
});

it("lists keep shortcut keys in one column and versions in a bounded CLI header (findings 8, 10)", () => {
  const shortcuts = rules(PANE_CSS["../../next/settings/panes/shortcuts/shortcuts.css"]!);
  expect(shortcuts.find(r => r.selector === ".shortcuts-combos")?.body).toMatch(/flex-direction:\s*row/);
  expect(shortcuts.find(r => r.selector === ".shortcuts-pane .settings-shortcuts td")?.body).toMatch(/width:\s*auto/);
  const header = rules(PANE_CSS["../../next/settings/panes/agents/agents.css"]!);
  const installation = header.find(r => r.selector === ".agents-installation")?.body;
  expect(installation).toMatch(/flex:\s*1/);
  expect(installation).toMatch(/min-width:\s*0/);
  const versionBox = header.find(r => r.selector === ".agents-installation > .tooltip-trigger")?.body;
  expect(versionBox).toMatch(/max-width:\s*164px/);
  expect(versionBox).toMatch(/min-width:\s*0/);
  const version = header.find(r => r.selector === ".agents-version")?.body;
  expect(version).toMatch(/min-width:\s*0/);
  expect(version).toMatch(/text-overflow:\s*ellipsis/);
});

it("Máy chủ: host types stay visible and detecting is the group action (finding 11)", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="hosts" />);
  const ubuntu = within(await screen.findByRole("group", { name: "Ubuntu" })).getByText("Ubuntu").closest<HTMLElement>("[data-settings-row]")!;
  expect(ubuntu.querySelector(".settings-description")).toHaveTextContent("WSL");
  expect(within(ubuntu).getByRole("checkbox", { name: "Đã bật" })).toBeChecked();
  const local = screen.getByText(api.seed.hosts.find(h => h.kind === "local")!.name).closest<HTMLElement>("[data-settings-row]")!;
  expect(local.querySelector(".settings-description")).toHaveTextContent("Máy cục bộ");
  expect(within(local).getByRole("checkbox", { name: "Đã bật" })).toBeChecked();
  expect(within(local).getByRole("checkbox", { name: "Đã bật" })).toBeDisabled();
  expect(document.body.textContent).not.toMatch(/—/);
  const detect = screen.getByRole("button", { name: "Dò lại" });
  expect(detect.closest(".settings-group-heading")).not.toBeNull();
  await user.click(detect);
  expect(api.calls).toContainEqual({ name: "hostsDetect", args: [] });
});

it("Chung: the timeout unit sits in the field like every other unit; plain copy (findings 12, 13)", async () => {
  renderWithApi(<SettingsPage initialSection="general" />);
  const row = (await screen.findByLabelText("Thời gian chờ cấp quyền")).closest("[data-settings-row]")!;
  expect(row.querySelector(".settings-number-unit")).toHaveTextContent("phút");
  expect(row.textContent).not.toMatch(/\(phút\)/);
  expect(screen.getByText(/Hỏi trước khi cho ngủ/)).toBeInTheDocument();
});

it("Giao diện: the app font joins the first card instead of sitting alone (finding 14)", async () => {
  renderWithApi(<SettingsPage initialSection="appearance" />);
  await screen.findByLabelText("Phông chữ giao diện");
  expect(document.querySelector(".settings-group")!.querySelector('[data-row="appearance.font"]')).not.toBeNull();
});
