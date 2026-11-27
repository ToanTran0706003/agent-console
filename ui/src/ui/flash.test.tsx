import { act, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { resetters } from "../state/registry";
import { Flash, flash, useFlash } from "./flash";

afterEach(() => vi.useRealTimers());
beforeEach(() => { for (const reset of resetters) reset(); });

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
