import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { Profiler } from "react";
import { expect, it, vi } from "vitest";
import { setLanguage } from "../i18n";
import { FakeApi } from "../ipc/fake";
import { previewFake } from "../ipc/preview";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";
import App from "./App";
import { SettingsPage } from "./Settings";

async function ready(api = new FakeApi()) {
  api.seed.settings.language = "en";
  const view = renderWithApi(<App />, api);
  await view.user.click(await screen.findByRole("button", { name: "Accounts" }));
  await view.user.click(screen.getByRole("menuitem", { name: "Settings" }));
  await screen.findByRole("heading", { name: "General" });
  return view;
}
it("pending_search_blocks_stale_selection", async () => {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  const sample = api.seed.projects[0]!;
  api.seed.projects = Array.from({ length: 53 }, (_, i) => ({
    ...sample, id: `search-project-${i}`, name: `Needle ${i}`, sort: i,
  }));
  api.seed.sessions = [];
  setLanguage("en");
  let pending: { busy: string | null; disabled: boolean; active: string | null; announcement: string | null } | undefined;
  const inspectPending = () => {
    const search = screen.queryByRole<HTMLInputElement>("combobox", { name: "Search settings" });
    if (search?.value !== "Needle" || pending) return;
    const list = screen.getByRole("listbox");
    const stale = within(list).queryByRole<HTMLButtonElement>("option", { name: "Terminal" });
    if (!stale) return;
    pending = {
      busy: list.getAttribute("aria-busy"), disabled: stale.disabled,
      active: search.getAttribute("aria-activedescendant"), announcement: screen.queryByText(/more matches/)
        ?.textContent ?? null,
    };
    stale.click();
    search.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
  };
  renderWithApi(<Profiler id="settings-search" onRender={inspectPending}><SettingsPage next /></Profiler>, api);
  await screen.findByRole("heading", { name: "General" });
  await screen.findByRole("button", { name: "Project settings 53" });
  const search = screen.getByRole("combobox", { name: "Search settings" });
  fireEvent.change(search, { target: { value: "Terminal" } });
  fireEvent.keyDown(search, { key: "ArrowDown" });
  expect(search).toHaveAttribute("aria-activedescendant");
  fireEvent.change(search, { target: { value: "Needle" } });
  expect(pending).toEqual({ busy: "true", disabled: true, active: null, announcement: null });
  expect(screen.getByRole("heading", { name: "General" })).toBeVisible();
  const list = screen.getByRole("listbox");
  expect(list).toHaveAttribute("aria-busy", "false");
  expect(within(list).getAllByRole("option")).toHaveLength(50);
  expect(screen.getByText("3 more matches. Keep typing to narrow your search.")).toHaveAttribute("role", "status");
  fireEvent.keyDown(search, { key: "Enter" });
  expect(await screen.findByRole("heading", { name: "Needle 0" })).toBeVisible();
});

it("gives Data and Network a different icon from General", async () => {
  await ready();
  const navigation = within(screen.getByRole("navigation", { name: "Settings" }));
  const dataIcon = navigation.getByRole("button", { name: /data and network/i }).querySelector("svg");
  expect(dataIcon).toBeVisible();
  expect(dataIcon?.innerHTML).not.toBe(navigation.getByRole("button", { name: "General" }).querySelector("svg")?.innerHTML);
});

it("opens Settings from the command palette and shows one window close button", async () => {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("tablist");
  await user.keyboard("{Control>}k{/Control}settings");
  await user.click(await screen.findByRole("option", { name: /^Settings$/ }));
  expect((await screen.findByRole("button", { name: /^Get started ·/ })).querySelector("svg")).toBeVisible();
  expect(screen.queryByRole("button", { name: "Close settings" })).toBeNull();
  expect(screen.getAllByRole("button", { name: "Close" })).toHaveLength(1);
  await user.click(screen.getByRole("button", { name: "Back to app" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Accounts" })).toHaveFocus());
});
it("footer_stays_below_scrolling_nav", async () => {
  const api = new FakeApi();
  const sample = api.seed.projects[0]!;
  api.seed.projects = Array.from({ length: 24 }, (_, i) => ({ ...sample, id: `project-${i + 1}`, name: `Project ${i + 1}`, sort: i }));
  api.seed.sessions = [];
  const { user } = await ready(api);
  const nav = screen.getByRole("navigation", { name: "Settings" });
  expect(within(nav).getByRole("button", { name: "Project 24" })).toBeVisible();
  const projects = screen.getByRole("button", { name: "Project settings 24" });
  const disclosureIcon = within(nav).getByRole("button", { name: "Projects" }).querySelector("svg");
  const footerIcon = projects.querySelector("svg");
  expect(disclosureIcon).toBeVisible();
  expect(footerIcon).toBeVisible();
  expect(footerIcon?.innerHTML).not.toBe(disclosureIcon?.innerHTML);
  const footer = projects.closest<HTMLElement>(".settings-nav-footer")!;
  const setup = within(footer).getByRole("button", { name: /^Get started · \d\/7$/ });
  expect(nav).not.toContainElement(footer);
  expect(nav.compareDocumentPosition(footer) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(within(footer).getAllByRole("button")).toEqual([projects, setup]);
  expect(within(nav).queryByRole("button", { name: /Get started/ })).toBeNull();

  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "get started");
  expect(await screen.findByRole("option", { name: "Get started" })).toBeVisible();
  expect(screen.getByRole("listbox")).not.toContainElement(footer);
  expect(projects).toBeVisible();
  expect(setup).toBeVisible();
  await user.click(setup);
  expect(await screen.findByRole("heading", { name: "Get started", level: 2 })).toBeVisible();
  expect(setup).toHaveAttribute("aria-current", "page");
  await user.click(projects);
  expect(await screen.findByRole("region", { name: "Projects" })).toBeVisible();
  expect(projects).toHaveAttribute("aria-current", "page");
});
it("keeps project disclosure local and reveals a hidden project from search", async () => {
  const api = new FakeApi();
  const hidden = api.seed.projects[0]!;
  hidden.name = "Hidden Alpha";
  hidden.hidden = true;
  const { user } = await ready(api);
  const { openProjects, expandedSessionProjects, sidebarCollapsed } = useUi.getState();
  const disclosure = screen.getByRole("button", { name: "Projects" });
  expect(disclosure).toHaveAttribute("aria-expanded", "true");
  const row = screen.getByRole("button", { name: "Hidden Alpha (hidden)" });
  expect(row.querySelector(".mono")).toHaveTextContent("H");
  await user.click(row);
  expect(await screen.findByDisplayValue("Hidden Alpha")).toBeVisible();

  await user.click(disclosure);
  expect(disclosure).toHaveAttribute("aria-expanded", "false");
  expect(screen.queryByRole("button", { name: "Hidden Alpha (hidden)" })).toBeNull();
  const search = screen.getByRole("combobox", { name: "Search settings" });
  await user.type(search, "hidden alpha");
  await user.keyboard("{Escape}");
  expect(within(screen.getByRole("navigation", { name: "Settings" })).getByRole("button", { name: "Projects" })).toHaveAttribute("aria-expanded", "false");
  await user.type(search, "hidden alpha");
  await user.click(await screen.findByRole("option", { name: "Hidden Alpha (hidden)" }));
  await user.keyboard("{Escape}");
  expect(await screen.findByRole("button", { name: "Hidden Alpha (hidden)" })).toHaveAttribute("aria-current", "page");
  expect(useUi.getState()).toMatchObject({ openProjects, expandedSessionProjects, sidebarCollapsed });
});
it("shows zero projects and keeps the overview reachable", async () => {
  const api = new FakeApi();
  api.seed.projects = [];
  api.seed.sessions = [];
  const { user } = await ready(api);
  expect(screen.getByText("No projects added yet.")).toBeVisible();
  expect(screen.queryByRole("button", { name: "Projects" })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Project settings 0" }));
  expect(await screen.findByRole("button", { name: "Add project" })).toBeVisible();
});
it("hides completed setup progress and keeps the guide searchable", async () => {
  const api = new FakeApi();
  api.seed.projects[0]!.config.workflow.setup_script = "echo ready";
  const readSignIn = vi.spyOn(api, "authStatus");
  const { user } = await ready(api);
  await waitFor(() => expect(readSignIn).toHaveBeenCalledWith("claude", null));
  expect(screen.queryByRole("button", { name: /^Get started ·/ })).toBeNull();
  const search = screen.getByRole("combobox", { name: "Search settings" });
  await user.type(search, "get started");
  await user.click(await screen.findByRole("option", { name: "Get started" }));
  expect(await screen.findByText("You're all set.")).toBeVisible();
  expect(screen.queryByRole("button", { name: /^Get started ·/ })).toBeNull();
  expect(screen.getByRole("button", { name: /^Project settings \d+$/ })).toBeVisible();
});
it("keeps the legacy setup entry in the navigation", async () => {
  setLanguage("en");
  renderWithApi(<SettingsPage initialSection="general" />);
  const nav = within(screen.getByRole("navigation", { name: "Settings" }));
  expect(nav.getByRole("button", { name: "Get started" }).querySelector("svg")).toBeVisible();
});

it.each(["permission timeout", "Số phút agent chờ bạn cho phép"])("finds the timeout by %s in English Settings", async (query) => {
  const { user } = await ready();
  const search = screen.getByRole("combobox", { name: "Search settings" });
  await user.type(search, query);
  await user.click(await screen.findByRole("option", { name: /Permission timeout/ }));
  expect(screen.getByRole("spinbutton", { name: "Permission timeout" })).toHaveFocus();
});

it("sends only the changed field, retains a refused draft, then retries", async () => {
  const api = new FakeApi();
  const save = vi.spyOn(api, "settingsSet").mockRejectedValueOnce(new Error("[io] Disk unavailable"));
  const { user } = await ready(api);
  const field = screen.getByRole("spinbutton", { name: "Permission timeout" });
  await user.click(field);
  await user.keyboard("{Enter}");
  expect(save).not.toHaveBeenCalled();
  fireEvent.change(field, { target: { value: "11" } });
  await user.keyboard("{Enter}");
  expect(await screen.findByText(/Could not save this setting/)).toBeVisible();
  expect(field).toHaveValue(11);
  expect(save).toHaveBeenCalledWith({ permission_timeout_secs: 660 });
  await user.keyboard("{Enter}");
  await waitFor(() => expect(api.seed.settings.permission_timeout_secs).toBe(660));
  expect(screen.queryByText(/Could not save this setting/)).toBeNull();
});

it("applies incoming settings and preserves a dirty field on conflict", async () => {
  const { api, user } = await ready();
  const field = screen.getByRole("spinbutton", { name: "Permission timeout" });
  await act(async () => { await api.settingsSet({ permission_timeout_secs: 720 }); });
  expect(field).toHaveValue(12);
  await user.click(field);
  fireEvent.change(field, { target: { value: "13" } });
  await act(async () => { await api.settingsSet({ permission_timeout_secs: 840 }); });
  expect(field).toHaveValue(13);
  expect(screen.getByText(/changed elsewhere/)).toBeVisible();
  await user.keyboard("{Enter}");
  expect(api.seed.settings.permission_timeout_secs).toBe(840);
  await user.keyboard("{Escape}");
  expect(field).toHaveValue(14);
});

it("keeps an offline draft without sending a write", async () => {
  const { api, user } = await ready();
  const write = vi.spyOn(api, "settingsSet");
  const field = screen.getByRole("spinbutton", { name: "Permission timeout" });
  const online = vi.spyOn(navigator, "onLine", "get").mockReturnValue(false);
  await user.click(field);
  fireEvent.change(field, { target: { value: "15" } });
  await user.keyboard("{Enter}");
  expect(await screen.findByText(/Settings are offline/)).toBeVisible();
  expect(write).not.toHaveBeenCalled();
  expect(field).toHaveValue(15);
  online.mockRestore();
});

it("applies saved zoom and the light theme through the frame", async () => {
  const { api, user } = await ready();
  await user.click(screen.getByRole("button", { name: "Appearance" }));
  await user.selectOptions(screen.getByLabelText("Interface scale"), "150");
  await waitFor(() => expect(api.calls).toContainEqual({ name: "setZoom", args: [1.5] }));
  await user.click(screen.getByRole("radio", { name: "Light" }));
  expect(document.documentElement.dataset.theme).toBe("light");
  expect(document.body).toHaveAttribute("data-ui", "next");
});

it("keeps the frame open with Retry when the startup settings read fails", async () => {
  renderWithApi(<App />, previewFake("startup-settings-error"));
  expect(await screen.findByRole("tablist")).toBeVisible();
  const retry = await screen.findByRole("button", { name: /^(Retry load|Thử đọc lại)$/ });
  expect(retry.closest('[role="status"]')).toHaveTextContent(/Saved data could not be loaded|Chưa đọc được dữ liệu đã lưu/);
  expect(screen.queryByText(/sharing violation/i)).toBeNull();
});

it("keeps machine and account preferences in Settings and opens each owning screen", async () => {
  const { user } = await ready();
  const nav = within(screen.getByRole("navigation", { name: "Settings" }));
  await user.click(nav.getByRole("button", { name: "Hosts" }));
  await user.click(screen.getByRole("button", { name: "Open Machines" }));
  const machines = await screen.findByRole("dialog", { name: "Machines" });
  await user.click(within(machines).getByRole("button", { name: "Close" }));
  await user.click(nav.getByRole("button", { name: "Accounts" }));
  await user.click(screen.getByRole("button", { name: "Open provider accounts" }));
  const accounts = await screen.findByRole("dialog", { name: "AI provider accounts" });
  await user.click(within(accounts).getByRole("button", { name: "Close" }));
  expect(screen.getByRole("heading", { name: "AI provider accounts" })).toBeVisible();
});

it("explains a missing installed font and a rejected background image", async () => {
  const api = new FakeApi();
  api.seed.settings.appearance.app_font_family = "Unavailable Font";
  api.nextPickedImage = "C:\\Pictures\\unreadable.png";
  vi.spyOn(api, "backgroundImport").mockRejectedValueOnce({ kind: "invalid", message: "", limit: null, actual: null, width: null, height: null });
  const { user } = await ready(api);
  await user.click(screen.getByRole("button", { name: "Appearance" }));
  await user.click(screen.getByRole("combobox", { name: "Interface font" }));
  expect(await screen.findByText(/Unavailable Font.*isn.t installed/)).toBeVisible();
  await user.keyboard("{Escape}");
  await user.click(screen.getByRole("button", { name: "Choose image..." }));
  expect(await screen.findByText("That path cannot be used.")).toBeVisible();
  expect(api.seed.settings.background.file).toBe("");
});
