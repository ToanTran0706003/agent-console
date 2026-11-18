import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { Menu } from "./Menu";
import { Modal } from "./Modal";
import { useOverlayStore } from "./overlay";
import modalCss from "./modal.css?raw";
import menuCss from "./menu.css?raw";
import flashCss from "./flash.css?raw";
import primitives from "./primitives.css?raw";
import tokens from "../styles/tokens.css?raw";

test.each(["hover", "active"])("S-GL modal close keeps its %s fill after primitives", state => {
  expect(modalCss.split("\n")[0]).toBe("/* @scale-checked */");
  const rule = modalCss.match(new RegExp(`\\.modal-x:${state}\\s*\\{([^}]+)\\}`))?.[1];
  expect(rule?.match(/background:\s*([^;]+);/)?.[1]).toBe(`var(--${state === "hover" ? "hover" : "active"}-fill)`);
  expect(modalCss).toMatch(/\.modal \.modal-x\.btn-icon-xs \.i\s*\{[^}]*width: 16px; height: 16px;/);
});

// S-GL-4, S-GL-6
test("focus trap, escape closes, overlay registered", async () => {
  const close = vi.fn();
  render(<Modal title="Create worktree" onClose={close}><input aria-label="Name" /><button>Create</button></Modal>);
  expect(screen.getByRole("dialog", { name: "Create worktree" })).toBeInTheDocument();
  expect(screen.getByLabelText("Name")).toHaveFocus();
  expect(useOverlayStore.getState().anyOpen()).toBe(true);
  await userEvent.tab(); await userEvent.tab();
  expect(screen.getByLabelText("Name")).toHaveFocus();
  await userEvent.keyboard("{Escape}");
  expect(close).toHaveBeenCalled();
});

// Extras beyond the plan.
test("a press on the backdrop closes the dialog, a press inside does not", async () => {
  const close = vi.fn();
  render(<Modal title="T" onClose={close}><button>ok</button></Modal>);
  await userEvent.click(screen.getByRole("button", { name: "ok" }));
  expect(close).not.toHaveBeenCalled();
  await userEvent.click(screen.getByRole("dialog").parentElement!);
  expect(close).toHaveBeenCalledTimes(1);
});
test("Shift+Tab wraps to the last element, and focus returns to the opener when the dialog goes away", async () => {
  const opener = document.createElement("button");
  document.body.append(opener);
  opener.focus();
  const { unmount } = render(<Modal title="T" onClose={() => {}}><input aria-label="Name" /><button>Create</button></Modal>);
  expect(screen.getByLabelText("Name")).toHaveFocus();
  await userEvent.tab({ shift: true });
  expect(screen.getByRole("button", { name: "Create" })).toHaveFocus();
  unmount();
  expect(opener).toHaveFocus();
  expect(useOverlayStore.getState().anyOpen()).toBe(false);
  opener.remove();
});
// S-GL-4
test("with a menu open over the dialog, Esc closes only the menu", async () => {
  const closeModal = vi.fn();
  const closeMenu = vi.fn();
  render(
    <>
      <Modal title="T" onClose={closeModal}><button>ok</button></Modal>
      <Menu label="m" point={{ x: 0, y: 0 }} onClose={closeMenu} items={[{ kind: "item", label: "A", onSelect: () => {} }]} />
    </>,
  );
  await userEvent.keyboard("{Escape}");
  expect(closeMenu).toHaveBeenCalled();
  expect(closeModal).not.toHaveBeenCalled();
});

test("headerStart sits before the title and closeLabel adds a ✕ button that closes", async () => {
  const close = vi.fn();
  render(
    <Modal title="Clone" onClose={close} headerStart={<button>Back</button>} closeLabel="Close">
      <input aria-label="Url" />
    </Modal>,
  );
  const head = screen.getByRole("heading", { name: "Clone" }).parentElement!;
  expect([...head.children].map(c => c.textContent || c.getAttribute("aria-label") || c.querySelector("[aria-label]")?.getAttribute("aria-label"))).toEqual(["Back", "Clone", "Close"]);
  expect(screen.getByRole("dialog", { name: "Clone" })).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Close" }));
  expect(close).toHaveBeenCalledTimes(1);
});

// S-GL-6: P7 surfaces share the design scale, including menus opened inside dialogs.
test("P7 overlay surfaces use the ordered z tokens and dialog geometry", () => {
  expect(modalCss).toContain("z-index: var(--z-dialog)");
  expect(menuCss).toContain("z-index: var(--z-menu)");
  expect(primitives).toContain("z-index: var(--z-tooltip)");
  expect(flashCss).toContain("z-index: var(--z-toast)");
  const layers = ["dialog", "popover", "menu", "tooltip", "toast"].map(name => Number(tokens.match(new RegExp(`--z-${name}:\\s*(\\d+)`))?.[1]));
  expect(layers).toEqual([50, 60, 70, 90, 100]);
  expect(modalCss).toContain("padding: var(--space-6)");
  expect(modalCss).toContain("border-radius: var(--radius-lg)");
  expect(modalCss).toContain("background: var(--overlay)");
  expect(modalCss).toContain("box-shadow: var(--shadow-dialog)");
});

test("P7 close uses the 24px ghost primitive and a 16px icon without a native tooltip", () => {
  render(<Modal title="T" closeLabel="Close" onClose={() => {}}>Body</Modal>);
  const close = screen.getByRole("button", { name: "Close" });
  expect(close).toHaveClass("btn", "btn-ghost", "btn-icon-xs");
  expect(close).not.toHaveAttribute("title");
  expect(close.querySelector("svg")).toHaveAttribute("width", "16");
});

test.each([["confirm", 420], ["form", 480], ["list", 520]] as const)("P7 %s dialog has a stable width", (size, width) => {
  render(<Modal title="T" size={size} onClose={() => {}}>Body</Modal>);
  expect(screen.getByRole("dialog")).toHaveStyle({ width: `${width}px` });
});

test("P7 returns focus to the opener even when a field takes autoFocus", () => {
  const opener = document.createElement("button");
  document.body.append(opener);
  opener.focus();
  const { unmount } = render(<Modal title="T" onClose={() => {}}><input aria-label="Name" autoFocus /></Modal>);
  expect(screen.getByLabelText("Name")).toHaveFocus();
  unmount();
  expect(opener).toHaveFocus();
  opener.remove();
});

test("P7 exit waits for the 140ms animation and ignores repeated close requests", async () => {
  const close = vi.fn();
  let finish!: () => void;
  const finished = new Promise<void>(resolve => { finish = resolve; });
  const cancel = vi.fn();
  const animate = vi.fn<HTMLElement["animate"]>(() => ({ finished, cancel } as unknown as Animation));
  const previous = HTMLElement.prototype.animate;
  HTMLElement.prototype.animate = animate;
  try {
    render(<Modal title="T" onClose={close}><button>ok</button></Modal>);
    await userEvent.keyboard("{Escape}{Escape}");
    expect(close).not.toHaveBeenCalled();
    expect(animate).toHaveBeenCalledTimes(1);
    expect(animate.mock.calls[0]?.[1]).toMatchObject({ duration: 140 });
    await act(async () => finish());
    expect(close).toHaveBeenCalledOnce();
    expect(cancel).toHaveBeenCalledOnce();
  } finally { HTMLElement.prototype.animate = previous; }
});
