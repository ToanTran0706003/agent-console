import { act, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { Flash, flash } from "./flash";

afterEach(() => vi.useRealTimers());

test("shows the latest message politely and hides it after 2.6 seconds", () => {
  vi.useFakeTimers();
  render(<Flash />);
  expect(screen.queryByRole("status")).toBeNull();
  act(() => flash("Đã sao chép"));
  expect(screen.getByRole("status")).toHaveTextContent("Đã sao chép");
  expect(screen.getByRole("status")).toHaveAttribute("aria-live", "polite");
  act(() => void vi.advanceTimersByTime(2599));
  expect(screen.getByRole("status")).toBeInTheDocument();
  act(() => void vi.advanceTimersByTime(1));
  expect(screen.queryByRole("status")).toBeNull();
});

test("a second message replaces the first and restarts the timer", () => {
  vi.useFakeTimers();
  render(<Flash />);
  act(() => flash("one"));
  act(() => void vi.advanceTimersByTime(2000));
  act(() => flash("two"));
  expect(screen.getByRole("status")).toHaveTextContent("two");
  act(() => void vi.advanceTimersByTime(2000));
  expect(screen.getByRole("status")).toHaveTextContent("two");
  act(() => void vi.advanceTimersByTime(600));
  expect(screen.queryByRole("status")).toBeNull();
});
