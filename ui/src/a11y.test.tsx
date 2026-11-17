// M9-T06: the app, in every view and with every kind of overlay open, is checked for the things a keyboard or a screen
// reader user trips on. `audit()` returns what is wrong as readable lines, so a failure says which element and why.
import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { computeAccessibleName } from "dom-accessibility-api";
import { describe, expect, it } from "vitest";
import App from "./app/App";
import base from "./styles/base.css?raw";
import { FakeApi } from "./ipc/fake";
import { useAccounts } from "./state/accounts";
import { useSessions } from "./state/sessions";
import { useUi, type View } from "./state/ui";
import { renderWithApi } from "./test/render";

/** Elements a person presses or picks: each needs a name. */
const NAMED = [
  "button",
  "a[href]",
  "summary",
  "[role=button]",
  "[role=tab]",
  "[role=menuitem]",
  "[role=menuitemradio]",
  "[role=menuitemcheckbox]",
  "[role=option]",
  "[role=checkbox]",
  "[role=switch]",
  "[role=radio]",
  "[role=combobox]",
  "[role=textbox]",
  "input:not([type=hidden])",
  "select",
  "textarea",
].join(",");
/** The ones that are not focusable by themselves: with a role like this they need a tabindex. */
const NEEDS_FOCUS = "[role=button],[role=tab],[role=menuitem],[role=menuitemradio],[role=menuitemcheckbox],[role=checkbox],[role=switch],[role=radio]";

const short = (el: Element) => el.outerHTML.replace(/\s+/g, " ").slice(0, 140);

export function audit(root: ParentNode = document.body): string[] {
  const found: string[] = [];
  for (const el of root.querySelectorAll(NAMED)) {
    if (el.closest("[aria-hidden=true],[hidden]")) continue;
    if (computeAccessibleName(el).trim() === "") found.push(`no accessible name: ${short(el)}`);
  }
  for (const el of root.querySelectorAll("[tabindex]")) {
    const n = Number(el.getAttribute("tabindex"));
    if (n > 0) found.push(`positive tabindex ${n}: ${short(el)}`);
  }
  for (const el of root.querySelectorAll(NEEDS_FOCUS)) {
    const native = el instanceof HTMLButtonElement || el instanceof HTMLInputElement || el instanceof HTMLAnchorElement;
    if (!native && !el.hasAttribute("tabindex")) found.push(`a ${el.getAttribute("role")} that the keyboard cannot reach: ${short(el)}`);
  }
  for (const el of root.querySelectorAll("[role=dialog],[role=alertdialog]")) {
    if (computeAccessibleName(el).trim() === "") found.push(`dialog without a name: ${short(el)}`);
    if (el.getAttribute("aria-modal") !== "true") found.push(`dialog that is not aria-modal: ${short(el)}`);
  }
  for (const el of root.querySelectorAll("svg")) {
    if (el.closest("[aria-hidden=true]") || el.getAttribute("aria-hidden") === "true") continue;
    if (el.getAttribute("role") !== "img" || computeAccessibleName(el).trim() === "") found.push(`an icon that is neither hidden nor named: ${short(el)}`);
  }
  for (const el of root.querySelectorAll("img")) if (!el.hasAttribute("alt")) found.push(`img without alt: ${short(el)}`);
  const ids = new Map<string, number>();
  for (const el of root.querySelectorAll("[id]")) ids.set(el.id, (ids.get(el.id) ?? 0) + 1);
  for (const [id, n] of ids) if (n > 1) found.push(`id "${id}" is used ${n} times`);
  for (const attr of ["aria-labelledby", "aria-controls", "aria-describedby"]) {
    for (const el of root.querySelectorAll(`[${attr}]`)) {
      // a collapsed disclosure may name the region it opens before that region exists (the same exception axe makes)
      if (attr === "aria-controls" && el.getAttribute("aria-expanded") === "false") continue;
      for (const id of el.getAttribute(attr)!.split(/\s+/).filter(Boolean)) {
        if (!document.getElementById(id)) found.push(`${attr}="${id}" points at nothing: ${short(el)}`);
      }
    }
  }
  return found;
}

/** The app ready on the default seed, the sessions loaded. */
async function ready(api = new FakeApi()) {
  const r = renderWithApi(<App />, api);
  await screen.findByText("Xem song song");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  return { ...r, api };
}
const settle = () => act(async () => {});

// S-GL-6
describe.each(["chat", "grid", "settings"] as const satisfies readonly View[])("view %s", view => {
  it("every_button_has_accessible_name", async () => {
    await ready();
    act(() => useUi.setState({ view }));
    await settle();
    expect(screen.getAllByRole("button").length).toBeGreaterThan(3);
    expect(audit()).toEqual([]);
  });

  it("no_positive_tabindex", async () => {
    await ready();
    act(() => useUi.setState({ view }));
    await settle();
    expect(document.querySelectorAll("[tabindex]:not([tabindex='0']):not([tabindex='-1'])")).toHaveLength(0);
  });
});

// S-GL-6, S-SV-3
describe("the split view", () => {
  it("every pane is a named group with a named reply box, and the keyboard button has a name", async () => {
    await ready();
    act(() => useUi.setState({ view: "grid" }));
    await settle();
    await waitFor(() => expect(document.querySelectorAll(".gridv [role=group]").length).toBeGreaterThan(3));
    const panes = [...document.querySelectorAll(".gridv [role=group]")];
    for (const pane of panes) {
      expect(computeAccessibleName(pane).trim(), short(pane)).not.toBe("");
      const reply = pane.querySelector("input.gp-reply");
      expect(reply, short(pane)).not.toBeNull();
      expect(computeAccessibleName(reply!).trim(), short(reply!)).not.toBe("");
    }
    expect(screen.getByRole("button", { name: "Phím tắt" })).toBeInTheDocument();
    expect(audit()).toEqual([]);
  });
});

// S-GL-6
describe("the chat view with a session open", () => {
  it.each([
    ["s-perm", "a permission card"],
    ["s-run", "a working session"],
    ["s-a1", "a parent with children"],
    ["s-sleep", "a sleeping terminal session"],
  ] as const)("%s (%s) is accessible", async (id, _what) => {
    await ready();
    await act(async () => useUi.getState().openSession(id));
    await settle();
    expect(audit()).toEqual([]);
  });

  it("with the Details pane open", async () => {
    await ready();
    await act(async () => useUi.getState().openSession("s-wait"));
    act(() => useUi.getState().setDetailsOpen(true));
    await settle();
    expect(screen.getByRole("complementary")).toBeInTheDocument();
    expect(audit()).toEqual([]);
  });

  // S-DT-2, S-DT-3
  it("with the Details pane on its Changes tab, and with a file's diff open in the main area", async () => {
    await ready();
    await act(async () => useUi.getState().openSession("s-run"));
    act(() => useUi.getState().openDetails("changes"));
    await screen.findByRole("group", { name: "Đã stage" });
    await settle();
    expect(screen.getByRole("tablist", { name: "Mục của bảng chi tiết" })).toBeInTheDocument();
    expect(audit()).toEqual([]);
    act(() => useUi.getState().openViewer({ kind: "diff", sessionId: "s-run", group: "changes", path: "src/queries/report.sql" }));
    await screen.findByRole("region", { name: "Diff của src/queries/report.sql" });
    await settle();
    expect(screen.getByRole("button", { name: "Quay lại chat" })).toBeInTheDocument();
    expect(audit()).toEqual([]);
  });

  // S-DT-4, S-DT-6, S-DT-7
  it("with the Details pane on its Files tab (a tree, a folder open), and with a file open in the main area", async () => {
    await ready();
    await act(async () => useUi.getState().openSession("s-run"));
    act(() => useUi.getState().openDetails("files"));
    fireEvent.click(await screen.findByRole("treeitem", { name: "src" }));
    await screen.findByRole("treeitem", { name: "queries" });
    await settle();
    expect(screen.getByRole("tree", { name: "Tệp của phiên" })).toBeInTheDocument();
    expect(audit()).toEqual([]);
    act(() => useUi.getState().openViewer({ kind: "file", sessionId: "s-run", path: "src/queries/orders.sql" }));
    await screen.findByRole("region", { name: "Nội dung của orders.sql" });
    await settle();
    expect(audit()).toEqual([]);
    act(() => useUi.getState().openViewer({ kind: "file", sessionId: "s-run", path: "assets/logo.png" }));
    await screen.findByText(/tệp nhị phân/);
    await settle();
    expect(audit()).toEqual([]);
    act(() => useUi.getState().openViewer({ kind: "file", sessionId: "s-run", path: "README.md" }));
    await screen.findByRole("region", { name: "Nội dung của README.md" });
    await settle();
    expect(audit()).toEqual([]);
  });

  // S-CH-10
  it("with the list of slash commands open: a named listbox of named options that the box points at", async () => {
    const { user } = await ready();
    await act(async () => useUi.getState().openSession("s-wait"));
    await settle();
    const box = screen.getByRole("textbox", { name: /nhắn/i });
    await user.click(box);
    await user.keyboard("/");
    const list = screen.getByRole("listbox", { name: "Lệnh của agent" });
    expect(screen.getAllByRole("option").length).toBeGreaterThan(3);
    expect(box).toHaveAttribute("aria-controls", list.id);
    expect(audit()).toEqual([]);
  });

  it("the page has one main region and a status bar", async () => {
    await ready();
    expect(document.querySelectorAll("main")).toHaveLength(1);
    expect(screen.getByRole("contentinfo")).toBeInTheDocument();
  });

  it("the page language follows the interface language, so a screen reader speaks it right (S-GL-1)", async () => {
    const { user } = await ready();
    expect(document.documentElement.lang).toBe("vi");
    await user.click(screen.getByRole("button", { name: "EN" }));
    await waitFor(() => expect(document.documentElement.lang).toBe("en"));
    await user.click(screen.getByRole("button", { name: "VI" }));
    await waitFor(() => expect(document.documentElement.lang).toBe("vi"));
  });
});

// S-GL-6
describe("every section of Settings", () => {
  it.each(["general", "agents", "accounts", "notifications", "git", "projects", "hosts", "shortcuts", "about"] as const)("%s", async section => {
    await ready();
    act(() => useUi.getState().openSettings(section));
    await settle();
    expect(audit()).toEqual([]);
  });
});

// S-GL-6
it("every form control has a label", async () => {
  await ready();
  act(() => useUi.getState().openSettings("general"));
  await settle();
  for (const section of ["general", "agents", "accounts", "notifications", "git", "projects", "hosts"] as const) {
    act(() => useUi.getState().openSettings(section));
    await settle();
    const controls = document.querySelectorAll("input:not([type=hidden]), select, textarea");
    for (const c of controls) expect(computeAccessibleName(c).trim(), short(c)).not.toBe("");
  }
});

// S-GL-6
describe("overlays", () => {
  it("the Create worktree dialog", async () => {
    await ready();
    act(() => useUi.getState().openCreate({}));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    expect(audit()).toEqual([]);
  });

  it("the palette", async () => {
    await ready();
    act(() => useUi.getState().setPaletteOpen(true));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    expect(audit()).toEqual([]);
  });

  it("the Add project dialog", async () => {
    await ready();
    act(() => useUi.getState().openDialog({ kind: "addProject" }));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    expect(audit()).toEqual([]);
  });

  // S-OB-3
  it("the welcome flow, with the tools and the logins listed", async () => {
    await ready();
    act(() => useAccounts.getState().openSetup());
    expect(await screen.findByRole("dialog", { name: "Thiết lập tài khoản AI" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getAllByRole("listitem").length).toBeGreaterThanOrEqual(5));
    await settle();
    expect(audit()).toEqual([]);
  });

  // S-AC-7
  it("the sign-in dialog, with its terminal named", async () => {
    await ready();
    act(() => useAccounts.getState().openDialog({ kind: "login", provider: "claude", configDir: null, label: "Claude" }));
    expect(await screen.findByRole("dialog", { name: "Đăng nhập Claude" })).toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Dòng lệnh đăng nhập" })).toBeInTheDocument();
    expect(audit()).toEqual([]);
  });

  // S-AC-3
  it("the dialog for another account", async () => {
    await ready();
    act(() => useAccounts.getState().openDialog({ kind: "add" }));
    expect(await screen.findByRole("dialog", { name: "Đăng nhập tài khoản khác" })).toBeInTheDocument();
    expect(audit()).toEqual([]);
  });

  // S-AC-11
  it("the account picker, a named group of radio buttons", async () => {
    const api = new FakeApi();
    api.seed.accounts.push({ id: "acc-work", provider: "claude", label: "Work", config_dir: "D:\\w", is_default: false });
    await ready(api);
    act(() => useAccounts.getState().openDialog({ kind: "pick", provider: "claude" }));
    expect(await screen.findByRole("dialog", { name: "Đổi tài khoản Claude" })).toBeInTheDocument();
    expect(screen.getByRole("radiogroup", { name: "Tài khoản" })).toBeInTheDocument();
    expect(audit()).toEqual([]);
  });

  it("a session's context menu", async () => {
    await ready();
    act(() => useUi.getState().toggleProject("a"));
    fireEvent.contextMenu(await screen.findByText("Sửa lỗi đơn hàng"));
    expect(await screen.findByRole("menu")).toBeInTheDocument();
    expect(audit()).toEqual([]);
  });

  it("a project's menu", async () => {
    const { user } = await ready();
    await user.click((await screen.findAllByRole("button", { name: /^Tuỳ chọn cho / }))[0]!);
    expect(await screen.findByRole("menu")).toBeInTheDocument();
    expect(audit()).toEqual([]);
  });

  it("the usage popover of the status bar", async () => {
    const { user } = await ready();
    await user.click(await screen.findByRole("button", { name: /^Claude \d+%/ }));
    expect(await screen.findByRole("menu")).toBeInTheDocument();
    expect(audit()).toEqual([]);
  });
});

it("reduced motion disables the working spinner animation", () => {
  expect(base).toMatch(/@media \(prefers-reduced-motion: reduce\)[\s\S]*animation:\s*none/);
});

// S-GL-6
it("focus ring is visible", () => {
  expect(base).toMatch(/:focus-visible\s*\{[^}]*outline:\s*2px/);
});
