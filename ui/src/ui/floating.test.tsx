// M28-T02: menus, dialogs, popovers, toasts and tooltips have edges, depth and motion.
import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { StrictMode, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { Menu } from "./Menu";
import { Modal } from "./Modal";
import { Tooltip } from "./Tooltip";
import tokens from "../styles/tokens.css?raw";
import menuCss from "./menu.css?raw";
import modalCss from "./modal.css?raw";
import flashCss from "./flash.css?raw";
import primitives from "./primitives.css?raw";
import { contrast, themeTokens } from "../test/colour";

/** The declarations of every rule whose selector list has `selector`, later rules winning. */
function rule(css: string, selector: string): Record<string, string> {
  const blocks = [...css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)];
  return Object.assign({}, ...blocks.filter(b => b[1]!.split(/,(?![^()]*\))/).some(s => s.trim() === selector))
    .map(b => Object.fromEntries([...b[2]!.matchAll(/([\w-]+)\s*:\s*([^;]+);?/g)].map(m => [m[1]!, m[2]!.trim()]))));
}
const themes = { light: themeTokens("light"), dark: themeTokens("dark") };
/** contrast() lays a see-through colour on --card; a floating surface's own background is --popover. */
const onPopover = (vars: Record<string, string>) => ({ ...vars, card: vars.popover! });

describe("edges and depth", () => {
  test("dark floating edges stand out from their own surface: menus about 1.28:1, dialogs about 1.5:1", () => {
    const dark = onPopover(themes.dark);
    expect(contrast("--menu-border", "--popover", dark)).toBeGreaterThanOrEqual(1.25);
    expect(contrast("--menu-border", "--popover", dark)).toBeLessThan(1.35);
    expect(contrast("--dialog-border", "--popover", dark)).toBeGreaterThanOrEqual(1.45);
    expect(contrast("--dialog-border", "--popover", dark)).toBeLessThan(1.6);
    for (const edge of ["--menu-border", "--dialog-border"]) expect(themes.dark[edge.slice(2)], edge).toMatch(/^rgb\(255 255 255 \/ 0\.\d+\)$/);
    // light keeps its opaque edges, which already stand out from white
    for (const edge of ["--menu-border", "--dialog-border"]) expect(contrast(edge, "--popover", onPopover(themes.light))).toBeGreaterThanOrEqual(1.2);
  });

  test("each role has its own shadow, with a thin top highlight in dark only", () => {
    for (const vars of Object.values(themes)) expect(new Set([vars["shadow-menu"], vars["shadow-dialog"], vars["shadow-toast"]]).size).toBe(3);
    for (const name of ["shadow-menu", "shadow-dialog", "shadow-toast"]) {
      expect(themes.dark[name], `dark --${name}`).toMatch(/, inset 0 1px 0 rgb\(255 255 255 \/ 0\.06\)$/);
      expect(themes.light[name], `light --${name}`).not.toMatch(/inset/);
    }
  });

  test("menus, dialogs and toasts draw their own edge, radius and shadow", () => {
    expect(tokens).toMatch(/--radius-menu:\s*12px/);
    expect(tokens).toMatch(/--radius-lg:\s*10px/);
    expect(rule(primitives, ".menu-surface")).toMatchObject({ border: "1px solid var(--menu-border)", "border-radius": "var(--radius-menu)", "box-shadow": "var(--shadow-menu)" });
    expect(rule(modalCss, ".modal")).toMatchObject({ border: "1px solid var(--dialog-border)", "border-radius": "var(--radius-lg)", "box-shadow": "var(--shadow-dialog)" });
    expect(rule(flashCss, ".flash")).toMatchObject({ border: "1px solid var(--dialog-border)", "border-radius": "var(--radius-lg)", "box-shadow": "var(--shadow-toast)" });
  });
});

describe("menu", () => {
  test("a see-through highlight with no cyan ring", () => {
    expect(themes.dark["focus-fill-menu"]).toMatch(/^rgb\(255 255 255 \/ /);
    expect(themes.light["focus-fill-menu"]).toMatch(/^rgb\(0 0 0 \/ /);
    for (const state of [":hover", ":focus-visible"]) expect(rule(menuCss, `.menu-item${state}`).background, state).toBe("var(--focus-fill-menu)");
    expect(rule(menuCss, ".menu-item:focus-visible")["box-shadow"]).toBeUndefined();
  });

  // S-GL-9: muted and red ink fall under 4.5:1 on the dark highlight, so a highlighted row draws its text in --foreground
  // (a two-step confirm row keeps its red fill and ink).
  test.each(["light", "dark"] as const)("%s: every ink of a highlighted row keeps its contrast", theme => {
    const vars = onPopover(themes[theme]);
    expect(rule(menuCss, ".menu-item:not(.confirm):is(:hover, :focus-visible) :is(small, .menu-kbd)").color).toBe("var(--foreground)");
    expect(rule(menuCss, ".menu-item.danger:not(.confirm):is(:hover, :focus-visible)").color).toBe("var(--foreground)");
    expect(contrast("--foreground", "--focus-fill-menu", vars)).toBeGreaterThanOrEqual(4.5);
    // the icons are marks (3:1); the red one stays red
    for (const mark of ["--muted-foreground", "--destructive-text"]) expect(contrast(mark, "--focus-fill-menu", vars), mark).toBeGreaterThanOrEqual(3);
  });

  test("full-width separators, bold section labels and shortcuts as plain text", () => {
    expect(rule(menuCss, ".menu-sep")).toMatchObject({ margin: "var(--space-1h) calc(-1 * var(--space-1h))", "border-top": "1px solid var(--menu-border)" });
    expect(rule(menuCss, ".menu-head").font).toMatch(/^600 11px\/16px /);
    render(<Menu label="Session" point={{ x: 10, y: 10 }} onClose={() => {}} items={[
      { kind: "head", label: "Session" },
      { kind: "item", label: "Find", kbd: "Ctrl+F", keyShortcuts: "Control+F", onSelect: () => {} },
    ]} />);
    const shortcut = screen.getByText("Ctrl+F");
    expect(shortcut).toHaveClass("menu-kbd");
    expect(shortcut).not.toHaveClass("kbd");
    expect(shortcut).toHaveAttribute("aria-hidden", "true");
    expect(screen.getByRole("menuitem", { name: "Find" })).toHaveAttribute("aria-keyshortcuts", "Control+F");
    expect(rule(menuCss, ".menu-kbd")).toMatchObject({ "margin-left": "auto", "padding-left": "var(--space-4)", color: "var(--muted-foreground)" });
  });
});

describe("dialog", () => {
  test.each([["confirm", true], ["form", true], ["list", false], [undefined, false]] as const)("size %s is compact: %s", (size, compact) => {
    render(<Modal title="T" size={size} onClose={() => {}}>Body</Modal>);
    expect(screen.getByRole("dialog").classList.contains("modal-compact")).toBe(compact);
  });

  test("compact: padding 20, title 15, description 13, footer buttons 32", () => {
    expect(rule(modalCss, ".modal-compact")).toMatchObject({ padding: "var(--space-5)", gap: "var(--space-3)" });
    expect(rule(modalCss, ".modal-compact .modal-title")).toMatchObject({ "font-size": "15px", "line-height": "21px" });
    expect(rule(modalCss, ".modal-compact .modal-description")).toMatchObject({ "font-size": "13px", "line-height": "18px" });
    expect(rule(modalCss, '.modal-compact .modal-footer .btn:not([class*="btn-icon"])')).toMatchObject({ height: "var(--h-sm)", "font-size": "13px" });
  });

  test("fields use the field border colour and no darker fill inside dialogs", () => {
    for (const field of [".input", ".textarea", ".select"]) expect(rule(primitives, field).border, field).toBe("1px solid var(--input)");
    expect(rule(modalCss, '.modal :is(.input, .textarea, .select):not(.input-compact, .select-compact, [type="search"])')["background-color"]).toBe("transparent");
  });
});

describe("motion", () => {
  test("menus, dialogs and tooltips animate in and out with the motion tokens", () => {
    expect(rule(menuCss, ".menu").animation).toBe("menu-enter var(--dur-base) var(--ease-out)");
    expect(rule(menuCss, ".menu[data-closing]").animation).toBe("menu-exit var(--dur-exit) var(--ease-in) forwards");
    expect(rule(modalCss, ".modal-backdrop").animation).toBe("backdrop-enter var(--dur-enter) var(--ease-out)");
    for (const backdrop of [".modal-backdrop[data-closing]", ".palette-backdrop[data-closing]"]) {
      expect(rule(modalCss, backdrop).animation, backdrop).toBe("backdrop-exit var(--dur-exit) var(--ease-in) forwards");
    }
    expect(rule(modalCss, "[data-closing] > :is(.modal, .palette)").animation).toBe("modal-exit var(--dur-exit) var(--ease-in) forwards");
    expect(rule(primitives, ".tooltip").animation).toBe("tooltip-enter var(--dur-base) var(--ease-out)");
    expect(rule(primitives, ".tooltip[data-closing]").animation).toBe("tooltip-exit var(--dur-exit) var(--ease-in) forwards");
  });

  describe("a closing surface stays until its animation ends", () => {
    // jsdom runs no animation; this stands in for the exit rules of the real stylesheets.
    let style: HTMLStyleElement;
    beforeEach(() => {
      style = document.createElement("style");
      style.textContent = "[data-closing] { animation-name: closing; }";
      document.head.append(style);
    });
    afterEach(() => {
      style.remove();
      for (const left of document.querySelectorAll("[data-closing]")) left.remove();
      vi.unstubAllGlobals();
    });

    const settle = () => act(async () => {});
    const closings = () => document.querySelectorAll<HTMLElement>("[data-closing]");
    const menu = (open: boolean) => open ? <Menu label="Session" point={{ x: 10, y: 10 }} onClose={() => {}} items={[{ kind: "item", label: "Pin", onSelect: () => {} }]} /> : null;
    const dialog = (open: boolean) => open ? <Modal title="Rename" closeLabel="Close" onClose={() => {}}><input aria-label="Name" /></Modal> : null;
    const cases: [string, "menu" | "dialog", (open: boolean) => ReactNode][] = [["menu", "menu", menu], ["dialog", "dialog", dialog]];

    test.each(cases)("%s: an inert copy marked closing, out of the accessibility tree, gone on animationend", async (_name, role, view) => {
      const { rerender } = render(<>{view(true)}</>);
      if (role === "dialog") await userEvent.type(screen.getByLabelText("Name"), "abc");
      rerender(<>{view(false)}</>);
      await settle();
      const [copy, ...more] = closings();
      expect(more).toEqual([]);
      expect(copy).toBeDefined();
      expect(copy).toHaveAttribute("aria-hidden", "true");
      expect(copy).toHaveAttribute("inert");
      expect(copy!.id).toBe("");
      expect(copy!.querySelector("[id]")).toBeNull();
      expect(screen.queryByRole(role)).toBeNull();
      if (role === "dialog") {
        expect(copy!.querySelector("input")!.value).toBe("abc");
        // the dialog inside the backdrop ends its own animation first; only the copy's own end removes it
        fireEvent.animationEnd(copy!.firstElementChild!);
        expect(closings()).toHaveLength(1);
      }
      fireEvent.animationEnd(copy!);
      expect(closings()).toHaveLength(0);
    });

    test("tooltip: the copy stays until animationend", async () => {
      render(<Tooltip content="Copy path"><button>Copy</button></Tooltip>);
      const trigger = screen.getByRole("button");
      act(() => trigger.focus());
      expect(screen.getByRole("tooltip")).toBeInTheDocument();
      act(() => trigger.blur());
      await settle();
      expect(screen.queryByRole("tooltip")).toBeNull();
      const [copy] = closings();
      expect(copy).toBeDefined();
      expect(copy).toHaveClass("tooltip");
      expect(copy).toHaveAttribute("aria-hidden", "true");
      expect(copy!.id).toBe("");
      fireEvent.animationEnd(copy!);
      expect(closings()).toHaveLength(0);
    });

    test.each(cases)("%s: reduced motion leaves nothing behind", async (_name, _role, view) => {
      vi.stubGlobal("matchMedia", (query: string) => ({ matches: query === "(prefers-reduced-motion: reduce)", media: query, addEventListener() {}, removeEventListener() {} }));
      const { rerender } = render(<>{view(true)}</>);
      rerender(<>{view(false)}</>);
      await settle();
      expect(closings()).toHaveLength(0);
    });

    test("a copy whose animation never reports its end is gone after a fixed bound", async () => {
      vi.useFakeTimers();
      try {
        const { rerender } = render(<>{menu(true)}</>);
        rerender(<>{menu(false)}</>);
        await settle();
        expect(closings()).toHaveLength(1);
        act(() => vi.advanceTimersByTime(999));
        expect(closings()).toHaveLength(1);
        act(() => vi.advanceTimersByTime(1));
        expect(closings()).toHaveLength(0);
      } finally { vi.useRealTimers(); }
    });

    test("no animation, no copy: a surface without an exit rule closes at once", async () => {
      style.remove();
      const { rerender } = render(<>{menu(true)}</>);
      rerender(<>{menu(false)}</>);
      await settle();
      expect(closings()).toHaveLength(0);
    });

    test("StrictMode's second effect run on open leaves no copy", async () => {
      render(<StrictMode>{menu(true)}{dialog(true)}</StrictMode>);
      await settle();
      expect(closings()).toHaveLength(0);
    });

    test("a dialog that closes itself asks its owner at once; the copy carries the motion", async () => {
      const close = vi.fn();
      // an animation that never ends: the owner must not wait for one
      const animate = vi.fn(() => ({ finished: new Promise(() => {}), cancel() {} }) as unknown as Animation);
      const previous = HTMLElement.prototype.animate;
      HTMLElement.prototype.animate = animate;
      try {
        render(<Modal title="T" onClose={close}><button>ok</button></Modal>);
        await userEvent.keyboard("{Escape}");
        expect(close).toHaveBeenCalledOnce();
        expect(animate).not.toHaveBeenCalled();
      } finally { HTMLElement.prototype.animate = previous; }
    });
  });
});
