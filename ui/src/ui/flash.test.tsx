import { act, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { Flash, flash } from "./flash";

afterEach(() => vi.useRealTimers());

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
