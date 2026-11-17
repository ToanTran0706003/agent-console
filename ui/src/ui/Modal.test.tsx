import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { Menu } from "./Menu";
import { Modal } from "./Modal";
import { useOverlayStore } from "./overlay";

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
  expect([...head.children].map(c => c.textContent || c.getAttribute("aria-label"))).toEqual(["Back", "Clone", "Close"]);
  expect(screen.getByRole("dialog", { name: "Clone" })).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Close" }));
  expect(close).toHaveBeenCalledTimes(1);
});
