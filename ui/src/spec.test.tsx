// M9-T06: statements of docs/product/SPEC.md that no test of a single component can see, because they are about the
// sources and the stylesheets as a whole, or about measurements the design fixes. A failure names the file to look at.
import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import App from "./app/App";
import { useSessions } from "./state/sessions";
import { renderWithApi } from "./test/render";

/** Every interface source that ships (no test files, no generated bindings), as text. */
const sources = import.meta.glob(["./**/*.ts", "./**/*.tsx", "!./**/*.test.ts", "!./**/*.test.tsx", "!./bindings/**"], {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;
const styles = import.meta.glob("./**/*.css", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const style = (path: string) => styles[path] ?? "";
const withoutComments = (css: string) => css.replace(/\/\*[\s\S]*?\*\//g, "");

describe("the interface sources", () => {
  it("S-GL-3 write the product name once, as APP_NAME", () => {
    const files = Object.entries(sources)
      .filter(([, text]) => text.includes("Termplex"))
      .map(([file]) => file);
    expect(files).toEqual(["./app/constants.ts"]);
  });

  it("S-GL-5 never ask the browser for alert, confirm or prompt", () => {
    const calls = /(?<![\w.$])(?:window\.)?(?:alert|confirm|prompt)\s*\(/;
    expect(Object.entries(sources).filter(([, text]) => calls.test(text)).map(([file]) => file)).toEqual([]);
  });
});

describe("the stylesheets", () => {
  // A rule that takes the default outline away must put another ring in its place, or a keyboard user loses the cursor.
  // These few are not tab stops of their own: a container that script focuses, a chip that draws its ring on :focus-within,
  // and the palette's one input, which has the caret and the dialog around it.
  // M27-T03: the "+" menu's create row is reached by the arrow keys; its focus is the lit icon (`.ntm-icon.on`).
  const NOT_A_TAB_STOP = new Set([".menu", ".modal", ".cw-chip select", ".palette-input input", ".ntm-create"]);

  // M28-T02: a menu row is no Tab stop (the arrow keys move between rows); its focus is the menu's see-through highlight.
  const HIGHLIGHT_FOCUS = new Set([".menu-item:hover, .menu-item:focus-visible"]);

  it("S-GL-6 give every focus style that removes the outline a ring of its own", () => {
    const bare: string[] = [];
    for (const [file, raw] of Object.entries(styles)) {
      for (const [, selector, body] of withoutComments(raw).matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
        if (!/outline\s*:\s*(?:none|0)\b/.test(body!)) continue;
        const name = selector!.trim().replace(/\s+/g, " ");
        const hasRing = /box-shadow|border-color|outline-color/.test(body!)
          || (HIGHLIGHT_FOCUS.has(name) && /background:\s*var\(--focus-fill-menu\)/.test(body!));
        if (/:focus/.test(name) ? !hasRing : !NOT_A_TAB_STOP.has(name)) bare.push(`${file}: ${name}`);
      }
    }
    expect(bare).toEqual([]);
  });

  it("S-SH-2 lay the window out as 272 px sidebar (60 px rail), main, 340 px details, with 36 px and 24 px bars", () => {
    const css = withoutComments(style("./app/layout.css"));
    // S-SB-12: 272 px is the default of the draggable width, `var(--sidebar-w, 272px)`
    expect(css).toMatch(/\.app\s*\{[^}]*--railw:\s*var\(--sidebar-w,\s*272px\)/);
    expect(css).toMatch(/\.app\.sidebar-collapsed\s*\{[^}]*--railw:\s*60px/);
    expect(css).toMatch(/\.app\.details-open\s*\{[^}]*grid-template-columns:\s*var\(--railw\)\s+minmax\(0,\s*1fr\)\s+340px/);
    expect(css).toMatch(/\.app\s*\{[^}]*--titlebar-height:\s*36px/);
    expect(css).toMatch(/\.app\s*\{[^}]*grid-template-rows:\s*var\(--titlebar-height\)\s+minmax\(0,\s*1fr\)\s+24px/);
  });

  it("S-SV-1 makes every row as tall as the tallest pane of the whole grid", () => {
    const css = withoutComments(style("./features/grid/grid.css"));
    expect(css).toMatch(/\.gridv\s*\{[^}]*grid-auto-rows:\s*1fr;/);
    expect(css).not.toMatch(/grid-auto-rows:\s*min-content/);
  });

  it("S-SV-1 panes share one height (reply boxes line up across the grid), with a stable status line and a compact minimum", () => {
    const css = withoutComments(style("./features/grid/grid.css"));
    expect(css).not.toMatch(/\.gridv\s*\{[^}]*align-items:\s*start;/);
    expect(css).toMatch(/\.gp\s*\{[^}]*min-height:\s*88px;/);
    expect(css).toMatch(/\.gp-chip\s*\{[^}]*line-height:\s*16px;\s*white-space:\s*nowrap;/);
    expect(css).toMatch(/\.gp-act\s*\{[^}]*margin-top:\s*auto;/);
  });

  it("S-SV-1 clamps every block of a pane, so the shared height stays small", () => {
    const css = withoutComments(style("./features/grid/grid.css"));
    expect(css).toMatch(/\.gp-text\s*\{[^}]*-webkit-line-clamp:\s*3;/);
    expect(css).toMatch(/\.gp-err\s*\{[^}]*-webkit-line-clamp:\s*3;/);
    expect(css).toMatch(/\.gp-cmd > span\s*\{[^}]*-webkit-line-clamp:\s*2;/);
    expect(css).toMatch(/\.gp-terminal > div\s*\{[^}]*white-space:\s*pre;/);
    expect(css.match(/\.gp-need\s*\{([^}]*)\}/)?.[1]).not.toMatch(/flex:\s*1|max-height/);
  });

  it("S-SV-3 clamp the preview at 3 lines, pair the title with metadata and put state on the next line", () => {
    const css = withoutComments(style("./features/grid/grid.css"));
    expect(css).toMatch(/\.gp-text\s*\{[^}]*-webkit-line-clamp:\s*3\b/);
    expect(css).toMatch(/\.gp-head\s*\{[^}]*display:\s*grid/);
    // the title takes the free width of its line, the metadata only what it needs
    expect(css).toMatch(/\.gp-head\s*\{[^}]*grid-template-columns:\s*minmax\(0,\s*1fr\)\s+auto;/);
    expect(css).toMatch(/\.gp-chip\s*\{[^}]*grid-column:\s*1\s*\/\s*-1/);
  });

  it("S-SB-2 keep room for four digits in a host's count", () => {
    const css = withoutComments(style("./features/sidebar/sidebar.css"));
    expect(css).toMatch(/\.nv\.nh \.hc\s*\{[^}]*width:\s*4ch/);
  });
});

describe("the window", () => {
  it("S-SH-1 has a 36 px bar to drag by: session tabs, new session, the commands menu and window buttons", async () => {
    renderWithApi(<App />);
    await screen.findByText("Xem song song");
    await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
    const bar = screen.getByRole("banner");
    expect(bar).toHaveAttribute("data-tauri-drag-region");
    // M20-T27: the logo is a glyph (the name stays in the window title); the search field became the Command button
    // S-VI-19: the logo now belongs to the sidebar's full-height chrome.
    expect(bar.querySelector(".brand")).toBeNull();
    // M22-T01o: the app icon leads the sidebar while it is open
    expect(document.querySelector(".sidebar-top img.app-icon")).toHaveAttribute("alt", "Termplex");
    expect(bar.querySelector("img")).toBeNull();
    expect(bar).not.toHaveTextContent("Termplex");
    // M22-T01m: the Command button became the "…" commands menu after "+"
    expect(bar.querySelector(".tb-command")).toBeNull();
    expect(within(bar).getByRole("button", { name: "Thêm lệnh và thao tác" })).toHaveAttribute("aria-haspopup", "menu");
    expect(bar.querySelector(".gsearch")).toBeNull();
    expect(within(bar).getByRole("tablist", { name: "Tab của không gian làm việc" })).toBeInTheDocument();
    const names = [...bar.querySelectorAll("button")].map(b => b.getAttribute("aria-label") ?? b.textContent);
    expect(names).toEqual(expect.arrayContaining(["Tab mới", "Thu nhỏ", "Phóng to", "Đóng"]));
    expect(names).not.toContain("VI");
    expect(names).not.toContain("EN");
    // Settings is the sidebar's, the needs-you queue the status bar's: the bar keeps only the window controls on the right
    expect(names).not.toContain("Cài đặt");
    expect(names.filter(n => /Chủ đề/.test(n ?? ""))).toHaveLength(0);
  });
});
