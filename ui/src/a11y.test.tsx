// M9-T06: the app, in every view and with every kind of overlay open, is checked for the things a keyboard or a screen
// reader user trips on. `audit()` returns what is wrong as readable lines, so a failure says which element and why.
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { computeAccessibleName } from "dom-accessibility-api";
import { describe, expect, it } from "vitest";
import App from "./app/App";
import settingsCss from "./features/settings/settings.css?raw";
import base from "./styles/base.css?raw";
import { contrast, themeTokens } from "./test/colour";
import { FakeApi } from "./ipc/fake";
import { useAccounts } from "./state/accounts";
import { useSessions } from "./state/sessions";
import { useUi, type View } from "./state/ui";
import { renderWithApi } from "./test/render";
import { flash } from "./ui/flash";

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
  it("every pane is named, chat replies are labelled, and terminal panes have a named Open terminal button instead of a disabled input", async () => {
    await ready();
    act(() => useUi.setState({ view: "grid" }));
    await settle();
    await waitFor(() => expect(document.querySelectorAll(".gridv [role=group]").length).toBeGreaterThan(3));
    const panes = [...document.querySelectorAll(".gridv [role=group]")];
    for (const pane of panes) {
      expect(computeAccessibleName(pane).trim(), short(pane)).not.toBe("");
      const reply = pane.querySelector("input.gp-reply");
      if (reply) expect(computeAccessibleName(reply).trim(), short(reply)).not.toBe("");
      else expect(pane.querySelector("button.gp-open"), short(pane)).toHaveAccessibleName("Mở terminal");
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
    expect(screen.queryByRole("button", { name: "Quay lại chat" })).toBeNull(); // M28-T08: the session's tab is the way back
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
    act(() => useUi.getState().openViewer({ kind: "file", sessionId: "s-run", path: "assets/app.exe" }));
    await screen.findByText(/tệp nhị phân/);
    await settle();
    expect(audit()).toEqual([]);
    // S-DT-9: a picture, with its controls
    act(() => useUi.getState().openViewer({ kind: "file", sessionId: "s-run", path: "assets/logo.png" }));
    await screen.findByRole("img", { name: "logo.png" });
    expect(screen.getByRole("group", { name: "Điều khiển ảnh" })).toBeInTheDocument();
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
    await user.click(screen.getByRole("button", { name: "Thêm lệnh và thao tác" }));
    await user.click(screen.getByRole("menuitem", { name: "Bảng lệnh" }));
    await user.click(await screen.findByRole("option", { name: /Chuyển sang tiếng Anh/ }));
    await waitFor(() => expect(document.documentElement.lang).toBe("en"));
    await user.click(screen.getByRole("button", { name: "Commands and actions" }));
    await user.click(screen.getByRole("menuitem", { name: "Command palette" }));
    await user.click(await screen.findByRole("option", { name: /Switch to Vietnamese/ }));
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
    expect(await screen.findByRole("dialog", { name: "Bắt đầu với Termplex" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getAllByRole("listitem").length).toBeGreaterThanOrEqual(3));
    await settle();
    expect(audit()).toEqual([]);
  });

  // S-AC-7
  it("the account removal confirmation", async () => {
    const api = new FakeApi();
    api.seed.accounts.push({ id: "acc-work", provider: "claude", label: "Work", config_dir: "D:\\w", is_default: false });
    const { user } = await ready(api);
    act(() => useUi.getState().openSettings("accounts"));
    await user.click(await screen.findByRole("button", { name: "Xoá" }));
    expect(await screen.findByRole("dialog", { name: "Xoá tài khoản Claude?" })).toBeInTheDocument();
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
    await user.click(await screen.findByRole("button", { name: /chuyển tài khoản Claude/ }));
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

// --- UI_AUDIT_3 (docs/design/UI_AUDIT_3.md) ------------------------------------------------------------------------------

const sheets = import.meta.glob("./**/*.css", { query: "?raw", import: "default", eager: true }) as Record<string, string>;

// S-GL-9, S-VI-1, S-VI-3
describe("colour contrast, computed from tokens.css", () => {
  const drawnToken = (file: string, selector: string, property: string) => {
    const body = [...sheets[file]!.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)]
      .find(([, rule]) => rule!.trim() === selector)?.[2] ?? "";
    return new RegExp(`(?:^|;)\\s*${property}:\\s*var\\((--[\\w-]+)\\)`).exec(body)?.[1] ?? `missing ${file}: ${selector} ${property}`;
  };
  /** The rules of a stylesheet, comments out: [the selectors of its list, the body]. */
  const rulesOf = (file: string) =>
    [...sheets[file]!.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)].map(([, list, body]) => [list!.split(",").map(s => s.trim().replace(/\s+/g, " ")), body!] as const);
  /** The `--token` the last rule that lists `selector` draws `property` in; "" when no rule does. */
  const tokenOf = (file: string, selector: string, property: string) =>
    rulesOf(file)
      .filter(([list]) => list.includes(selector))
      .map(([, body]) => new RegExp(`(?:^|;)\\s*${property}:\\s*var\\((--[\\w-]+)\\)`).exec(body)?.[1])
      .filter((token): token is string => !!token)
      .at(-1) ?? "";
  /** Every surface text and marks are drawn on: panes, shell, menus, selected rows (sidebar-accent, accent) and hovered rows. */
  const SURFACES = ["--background", "--card", "--popover", "--sidebar", "--sidebar-accent", "--accent", "--muted", "--secondary", "--hover-fill", "--chrome", "--code-surface", "--need-surface"];
  /** What is drawn, the surfaces it is drawn on, and the minimum: text 4.5:1 (WCAG 1.4.3); the focus ring and status marks 3:1 (1.4.11). */
  const PAIRS: [string, string[], number][] = [
    // S-VI-1, S-GL-9: measure the ink actually used by feature rules, rather than assuming primary is text-safe.
    [drawnToken("./features/sidebar/cards.css", ".wdev", "color"), ["--sidebar", "--sidebar-accent"], 4.5],
    [drawnToken("./features/sidebar/cards.css", ".wfrozen", "color"), ["--sidebar", "--sidebar-accent"], 4.5],
    [drawnToken("./features/hosts/host-panel.css", ".host-panel svg", "color"), ["--popover"], 3],
    [drawnToken("./features/hosts/host-panel.css", ".host-core-bar > span", "background"), ["--popover", "--hover-fill"], 3],
    [drawnToken("./features/settings/panes/setup-guide/setup-guide.css", ".setup-progress-value", "stroke"), ["--sidebar", "--background"], 3],
    [drawnToken("./features/settings/panes/setup-guide/setup-guide.css", '.setup-guide-agents .setup-guide-agent-option .setup-guide-agent-tile[aria-checked="true"]', "border-color"), ["--background", "--card"], 3],
    ["--foreground", SURFACES, 4.5],
    ["--muted-foreground", SURFACES, 4.5],
    ["--meta-foreground", SURFACES, 4.5],
    // error text, also on the error banners' own tint (.fl-error, .term-exit.bad, .settings-confirm)
    ["--destructive-text", [...SURFACES, "color-mix(in srgb, var(--destructive) 14%, var(--card))"], 4.5],
    ["--agent-question-text", SURFACES, 4.5],
    ["--status-warning-text", SURFACES, 4.5],
    ["--agent-working", ["--background", "--card"], 4.5],
    ["--status-success", ["--background", "--card", "--hover-fill"], 4.5],
    // links (.md a, .btn-link), and the R of a renamed file on hovered and selected rows of Changes and Files
    ["--link", SURFACES, 4.5],
    ["--primary-foreground", ["--primary"], 4.5],
    ["--need-ink", ["--need-fill"], 4.5],
    ["--accent-foreground", ["--accent"], 4.5],
    ["--destructive-foreground", ["--destructive"], 4.5],
    ["--ring", SURFACES, 3],
    ["--agent-question", SURFACES, 3],
    ["--destructive", SURFACES, 3],
    ["--agent-working", SURFACES, 3],
    ["--status-success", SURFACES, 3],
    ["--status-warning", SURFACES, 3],
    ["--agent-sleeping", SURFACES, 3],
    ["--selection-mark", SURFACES, 3],
  ];
  // Accepted, DESIGN_SYSTEM.md §2: --border and --input are decorative (a field is known by its label and fill), and the
  // --status-warning dot and bar always sit next to the percentage they mark.
  it.each(["light", "dark"] as const)("%s", theme => {
    const vars = themeTokens(theme);
    for (const token of [...SURFACES, ...PAIRS.map(([fg]) => fg)]) expect(vars[token.slice(2)], token).toBeDefined();
    const low = PAIRS.flatMap(([fg, surfaces, min]) =>
      surfaces
        .map(bg => [bg, contrast(fg, bg, bg === "--sidebar-accent" ? { ...vars, card: vars.sidebar! } : vars)] as const)
        .filter(([, ratio]) => ratio < min)
        .map(([bg, ratio]) => `${fg} on ${bg}: ${ratio.toFixed(2)}:1, needs ${min}:1`),
    );
    expect(low).toEqual([]);
  });

  // The Mac fills (M20 Appendix G; M20-T20). They are surfaces too, but not panes: a field, the composer, a user bubble and a key cap carry every ink; the selected
  // fills (a selected card, palette row or settings page, the selected tab and segment, the current row of Needs you) are tints that muted ink falls under 4.5:1 on
  // in dark (3.51:1 on --selection-fill), so the text drawn on them is --foreground (S-GL-9) and only marks stay muted.
  const FIELD_FILLS = ["--field", "--field-raised", "--composer-bg", "--chat-user-bg", "--kbd-bg", "--fill"];
  const SELECTED_FILLS = ["--selection-fill", "--tab-on", "--segment-on", "--active-fill"];
  const MAC_PAIRS: [string, string[], number][] = [
    ["--foreground", [...FIELD_FILLS, ...SELECTED_FILLS], 4.5],
    ["--muted-foreground", FIELD_FILLS, 4.5], // a placeholder, a label, a key cap
    ["--meta-foreground", FIELD_FILLS, 4.5],
    ["--muted-foreground", SELECTED_FILLS, 3], // the icons of a selected row are marks; its text is held to 4.5:1 below
    ["--ring", [...FIELD_FILLS, ...SELECTED_FILLS], 3],
  ];
  it.each(["light", "dark"] as const)("the Mac fills carry their ink: %s", theme => {
    const vars = themeTokens(theme);
    for (const token of [...FIELD_FILLS, ...SELECTED_FILLS]) expect(vars[token.slice(2)], token).toBeDefined();
    const low = MAC_PAIRS.flatMap(([fg, fills, min]) =>
      fills
        .map(bg => [bg, contrast(fg, bg, vars)] as const)
        .filter(([, ratio]) => ratio < min)
        .map(([bg, ratio]) => `${fg} on ${bg}: ${ratio.toFixed(2)}:1, needs ${min}:1`),
    );
    expect(low).toEqual([]);
  });

  /** [stylesheet, the selected row, the text inside it, the same text outside it, what a see-through fill lies on]. One selector per rule, no `:is()`. */
  const SELECTED_ROW_TEXT: [string, string, string, string, string?][] = [
    ["./features/sidebar/cards.css", ".ns.on", ".ns.on .session-time", ".session-time"],
    ["./features/sidebar/cards.css", ".ns.on", ".ns.on .w2", ".w2"],
    ["./features/sidebar/cards.css", ".ns.on", ".ns.on .wpj", ".wpj"],
    ["./features/sidebar/cards.css", ".ns.on", ".ns.on .cache-timer", ".cache-timer"],
    ["./features/sidebar/cards.css", ".ns.on", ".ns.on .wbp", ".wbp"],
    ["./features/sidebar/cards.css", ".ns.on", ".ns.on .wlimit", ".wlimit"],
    ["./features/sidebar/cards.css", ".ns.on", ".ns.on .wfrozen", ".wfrozen"],
    ["./features/sidebar/cards.css", ".ns.on", ".ns.on .wdev", ".wdev"],
    ["./features/palette/palette.css", '.palette-row[aria-selected="true"]', '.palette-row[aria-selected="true"] .palette-text small', ".palette-text small"],
    ["./features/palette/palette.css", ".palette-row:hover", ".palette-row:hover .palette-text small", ".palette-text small"],
    ["./features/settings/settings.css", '.settings-search-result[aria-selected="true"]', '.settings-search-result[aria-selected="true"] small', ".settings-search-result small"],
    ["./features/needs/needs.css", '.needs-row[aria-current="true"]', '.needs-row[aria-current="true"] .needs-detail', ".needs-detail", "--popover"],
  ];
  it.each(["light", "dark"] as const)("text inside a selected row is drawn in an ink that holds 4.5:1 on the row's fill: %s", theme => {
    const vars = themeTokens(theme);
    const low = SELECTED_ROW_TEXT.flatMap(([file, row, inRow, plain, under]) => {
      const fill = tokenOf(file, row, "background");
      const ink = tokenOf(file, inRow, "color") || tokenOf(file, plain, "color");
      expect(fill, `${file}: ${row} background`).toMatch(/^--/);
      expect(ink, `${file}: ${plain} color`).toMatch(/^--/);
      const ratio = contrast(ink, fill, under ? { ...vars, card: vars[under.slice(2)]! } : vars);
      return ratio < 4.5 ? [`${inRow}: ${ink} on ${fill}: ${ratio.toFixed(2)}:1, needs 4.5:1`] : [];
    });
    expect(low).toEqual([]);
  });

  // S-VI-2, S-GL-9: state marks need 3:1 on selected cards and tabs too (CEO ruling 03/12).
  const GLYPH_VISUALS = ["work", "attention", "done", "fail", "idle"];
  it.each(["light", "dark"] as const)("the state glyphs on a selected card and tab hold 3:1: %s", theme => {
    const vars = themeTokens(theme);
    const low = GLYPH_VISUALS.flatMap(visual => {
      const glyph = `.state-glyph[data-visual="${visual}"]`;
      const selectors = [glyph, `:where(.ns.on, .session-tab.selected) ${glyph}`];
      const ink = [...sheets["./ui/StateGlyph.css"]!.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)]
        .filter(([, selector]) => selectors.includes(selector!.trim()))
        .map(([, , body]) => /(?:^|;)\s*color:\s*([^;]+)/.exec(body!)?.[1])
        .filter((value): value is string => !!value).at(-1)!;
      return ["--selection-fill", "--tab-on"]
        .map(bg => [bg, contrast(ink, bg, vars)] as const)
        .filter(([, ratio]) => ratio < 3)
        .map(([bg, ratio]) => `${visual} on ${bg}: ${ratio.toFixed(2)}:1`);
    });
    expect(low).toEqual([]);
  });
});

// S-GL-9
it("error text is drawn in --destructive-text: --destructive itself is under 4.5:1 on hovered, selected and tinted rows", () => {
  const drawn = Object.entries(sheets).flatMap(([file, css]) =>
    [...css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)]
      // icons and state glyphs are marks (3:1 is enough; PAIRS checks --destructive at 3:1); the menu's danger item mixes its own colour
      .filter(([, selector, body]) => /(?:^|[;\s])color:\s*var\(--destructive\)/.test(body!) && !selector!.split(",").every(s => /\.i\s*$/.test(s.trim()) || s.trim() === '.state-glyph[data-visual="fail"]' || s.includes(".menu-item.danger")))
      .map(([, selector]) => `${file}: ${selector!.trim()}`),
  );
  expect(drawn).toEqual([]);
});

// S-GL-9
it("reduced motion also stops ::before and ::after, and the Settings search target keeps a still highlight", () => {
  expect(base).toMatch(/@media \(prefers-reduced-motion: reduce\)\s*\{\s*\*,\s*::before,\s*::after\s*\{[^}]*animation:\s*none/);
  expect(settingsCss).toMatch(/@media \(prefers-reduced-motion: reduce\)\s*\{\s*\.settings-target-highlight\s*\{[^}]*background(?:-color)?:\s*var\(--accent\)/);
});

// S-GL-8
describe("what changes is spoken", () => {
  const region = () => document.querySelector<HTMLElement>("[data-announcer]");

  it("a session that starts to need you is announced in a polite region that was on the page before it", async () => {
    const { api } = await ready();
    expect(region()).toHaveAttribute("aria-live", "polite");
    expect(region()).toHaveTextContent(""); // loading the sessions says nothing
    const sleeping = useSessions.getState().byId["s-sleep"]!;
    act(() => api.emit("session-changed", { ...sleeping, state: "needs_permission" }));
    expect(region()).toHaveTextContent("Dò lỗi bằng terminal: Cần cho phép");
    const starting = useSessions.getState().byId["s-start"]!;
    act(() => api.emit("session-changed", { ...starting, state: "error" }));
    expect(region()).toHaveTextContent("oarfish: Lỗi");
  });

  it("every state change of the open session is announced; another session's only when it starts to need you", async () => {
    const { api } = await ready();
    const run = useSessions.getState().byId["s-run"]!;
    act(() => api.emit("session-changed", { ...run, state: "sleeping" }));
    expect(region()).toHaveTextContent(""); // not open, and it does not need you
    act(() => useUi.getState().openSession("s-run"));
    act(() => api.emit("session-changed", { ...run, state: "working" }));
    expect(region()).toHaveTextContent("Tối ưu truy vấn: Đang chạy");
    act(() => api.emit("session-changed", { ...run, state: "waiting_input", unread: false }));
    expect(region()).toHaveTextContent("Tối ưu truy vấn: Chờ bạn");
  });

  it("toasts are spoken: their polite region is on the page before the first toast, and an error is an alert", async () => {
    await ready();
    const stack = document.querySelector<HTMLElement>(".flash-stack");
    expect(stack).toHaveAttribute("aria-live", "polite");
    act(() => flash("Đã lưu"));
    expect(document.querySelector(".flash-stack")).toBe(stack);
    expect(within(stack!).getByText("Đã lưu")).toBeInTheDocument();
    act(() => flash("Không lưu được", { kind: "error" }));
    expect(within(stack!).getByRole("alert")).toHaveTextContent("Không lưu được");
  });
});

// S-SE-2
it("closing Settings gives the focus to the sidebar's Settings entry, not to the page", async () => {
  const { user } = await ready();
  const entry = () => within(document.querySelector<HTMLElement>(".sidebar")!).getByRole("button", { name: "Cài đặt" });
  await user.click(entry());
  expect(await screen.findByRole("combobox", { name: "Tìm cài đặt" })).toHaveFocus();
  await user.keyboard("{Escape}");
  await waitFor(() => expect(entry()).toHaveFocus());
});
