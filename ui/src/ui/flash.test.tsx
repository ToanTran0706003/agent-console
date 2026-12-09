import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { resetters } from "../state/registry";
import { Flash, flash, useFlash } from "./flash";
import css from "./flash.css?raw";

afterEach(() => vi.useRealTimers());
beforeEach(() => { for (const reset of resetters) reset(); });

// S-UX-9
test("toast_stack_sits_above_the_status_bar", () => {
  expect(css).toMatch(/\.flash-stack\s*\{[^}]*bottom:\s*calc\(24px \+ var\(--space-3\)\)/);
});

test("every_toast_has_a_close_button", () => {
  render(<Flash />);
  act(() => {
    flash("Saved", { kind: "success" });
    flash("Undo available", { action: { label: "Undo", onClick() {} } });
    flash("Cannot continue", { kind: "error", persistent: true });
  });
  for (const toast of [...screen.getAllByRole("status"), screen.getByRole("alert")]) {
    expect(within(toast).getByRole("button", { name: "Đóng thông báo" })).toBeInTheDocument();
  }
  fireEvent.click(within(screen.getAllByRole("status")[0]!).getByRole("button", { name: "Đóng thông báo" }));
  expect(screen.queryByText("Saved")).toBeNull();
});

test("timer_pauses_while_the_pointer_or_focus_is_on_the_toast", () => {
  vi.useFakeTimers();
  render(<Flash />);
  act(() => flash("Undo available", { action: { label: "Undo", onClick() {} } }));
  act(() => vi.advanceTimersByTime(3000));
  const toast = screen.getByRole("status");
  const action = within(toast).getByRole("button", { name: "Undo" });
  fireEvent.pointerEnter(toast);
  act(() => vi.advanceTimersByTime(10000));
  expect(toast).toBeInTheDocument();
  act(() => action.focus());
  fireEvent.pointerLeave(toast);
  act(() => vi.advanceTimersByTime(10000));
  expect(toast).toBeInTheDocument();
  act(() => action.blur());
  act(() => vi.advanceTimersByTime(4999));
  expect(toast).toBeInTheDocument();
  act(() => vi.advanceTimersByTime(1));
  expect(screen.queryByRole("status")).toBeNull();
});

test("timer_resumes_when_keyed_update_removes_the_focused_action", () => {
  vi.useFakeTimers();
  render(<Flash />);
  act(() => flash("Undo available", { key: "same", action: { label: "Undo", onClick() {} } }));
  act(() => screen.getByRole("button", { name: "Undo" }).focus());
  act(() => flash("Saved", { key: "same" }));
  expect(screen.getByRole("status")).toHaveTextContent("Saved");
  act(() => vi.advanceTimersByTime(4999));
  expect(screen.getByRole("status")).toBeInTheDocument();
  act(() => vi.advanceTimersByTime(1));
  expect(screen.queryByRole("status")).toBeNull();
});

test("only_three_toasts_show_with_a_more_row", () => {
  render(<Flash />);
  act(() => {
    for (const text of ["First", "Second", "Third", "Fourth", "Fifth"]) flash(text, { persistent: true });
  });
  const visible = () => screen.getAllByRole("status").map(toast => toast.textContent);
  expect(visible()).toEqual(["Third", "Fourth", "Fifth"]);
  expect(screen.getByText("+2 thông báo khác")).toBeVisible();
  fireEvent.click(within(screen.getAllByRole("status")[2]!).getByRole("button", { name: "Đóng thông báo" }));
  expect(visible()).toEqual(["Second", "Third", "Fourth"]);
  expect(screen.getByText("+1 thông báo khác")).toBeVisible();
});

test("closing_toast_stays_until_its_animation_ends", async () => {
  expect(css).toMatch(/\.flash\[data-closing\]\s*\{[^}]*animation:\s*flash-out var\(--dur-exit\)/);
  const style = document.createElement("style");
  // jsdom does not resolve the exit animation's tokenized shorthand.
  style.textContent = ".flash[data-closing] { animation-name: flash-out; }";
  document.head.append(style);
  try {
    render(<Flash />);
    act(() => flash("Closing", { persistent: true }));
    const toast = screen.getByRole("status");
    vi.spyOn(toast, "getBoundingClientRect").mockReturnValue(new DOMRect(100, 600, 400, 52));
    await act(async () => screen.getByRole("button").click());
    const copy = document.querySelector(".flash[data-closing]");
    expect(copy).toHaveTextContent("Closing");
    expect(copy).toHaveAttribute("inert");
    expect(copy).toHaveAttribute("aria-hidden", "true");
    expect(screen.queryByRole("status")).toBeNull();
    fireEvent.animationEnd(copy!);
    expect(copy).not.toBeInTheDocument();
  } finally {
    document.querySelector(".flash[data-closing]")?.remove();
    style.remove();
  }
});

// S-RS-18
test("same_key_replaces_instead_of_stacking", () => {
  vi.useFakeTimers();
  render(<Flash />);
  act(() => { flash("unrelated"); flash("old error", { key: "ledger-badges" }); });
  const id = useFlash.getState().messages[1]!.id;
  act(() => vi.advanceTimersByTime(4000));
  act(() => flash("new error", { key: "ledger-badges" }));
  expect(useFlash.getState().messages.map(m => m.text)).toEqual(["unrelated", "new error"]);
  expect(useFlash.getState().messages[1]!.id).toBe(id);
  act(() => vi.advanceTimersByTime(1000));
  expect(screen.getByRole("status")).toHaveTextContent("new error");
  act(() => vi.advanceTimersByTime(3999));
  expect(screen.getByRole("status")).toBeInTheDocument();
  act(() => vi.advanceTimersByTime(1));
  expect(screen.queryByRole("status")).toBeNull();
});

// S-RS-18
test("keyed_replacement_clears_old_timer_and_action", () => {
  vi.useFakeTimers();
  render(<Flash />);
  act(() => flash("retry", { key: "same", action: { label: "Retry", onClick: vi.fn() } }));
  act(() => vi.advanceTimersByTime(1000));
  act(() => flash("blocked", { key: "same", kind: "error", persistent: true }));
  act(() => vi.advanceTimersByTime(10_000));
  expect(useFlash.getState().messages).toHaveLength(1);
  expect(screen.getByRole("alert")).toHaveTextContent("blocked");
  expect(screen.queryByRole("button", { name: "Retry" })).toBeNull();
  act(() => flash("recovered", { key: "same" }));
  act(() => vi.advanceTimersByTime(5000));
  expect(screen.queryByRole("status")).toBeNull();
  expect(useFlash.getState().messages).toHaveLength(0);
});

test("shows the latest message politely and hides it after 5 seconds", () => {
  vi.useFakeTimers();
  render(<Flash />);
  expect(screen.queryByRole("status")).toBeNull();
  act(() => flash("Đã sao chép"));
  expect(screen.getByRole("status")).toHaveTextContent("Đã sao chép");
  expect(screen.getByRole("status")).toHaveAttribute("aria-live", "polite");
  act(() => void vi.advanceTimersByTime(4999));
  expect(screen.getByRole("status")).toBeInTheDocument();
  act(() => void vi.advanceTimersByTime(1));
  expect(screen.queryByRole("status")).toBeNull();
});

test("messages stack and each keeps its own five-second lifetime", () => {
  vi.useFakeTimers();
  render(<Flash />);
  act(() => flash("one"));
  act(() => void vi.advanceTimersByTime(2000));
  act(() => flash("two"));
  expect(screen.getAllByRole("status").map(el => el.textContent)).toEqual(["one", "two"]);
  act(() => void vi.advanceTimersByTime(2000));
  expect(screen.getAllByRole("status")).toHaveLength(2);
  act(() => void vi.advanceTimersByTime(1000));
  expect(screen.getByRole("status")).toHaveTextContent("two");
  act(() => void vi.advanceTimersByTime(2000));
  expect(screen.queryByRole("status")).toBeNull();
});

test("blocking errors announce an alert and remain until dismissed", () => {
  vi.useFakeTimers();
  render(<Flash />);
  act(() => flash("Cannot continue", { kind: "error", persistent: true }));
  act(() => void vi.advanceTimersByTime(60000));
  expect(screen.getByRole("alert")).toHaveTextContent("Cannot continue");
  act(() => screen.getByRole("button").click());
  expect(screen.queryByRole("alert")).toBeNull();
});

test("a toast with an action remains for eight seconds", () => {
  vi.useFakeTimers();
  const action = vi.fn();
  render(<Flash />);
  act(() => flash("Undo available", { action: { label: "Undo", onClick: action } }));
  act(() => void vi.advanceTimersByTime(7999));
  act(() => screen.getByRole("button", { name: "Undo" }).click());
  expect(action).toHaveBeenCalledOnce();
});
