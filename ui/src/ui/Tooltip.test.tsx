import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { Tooltip } from "./Tooltip";

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());
const advance = (ms: number) => act(() => vi.advanceTimersByTime(ms));

test.each([null, ""])("empty content (%s) hides an open tooltip and preserves focus and descriptions", content => {
  const { rerender } = render(<Tooltip content="Copy path"><button aria-describedby="help">Copy</button></Tooltip>);
  const trigger = screen.getByRole("button");
  act(() => trigger.focus());
  expect(screen.getByRole("tooltip")).toBeInTheDocument();
  rerender(<Tooltip content={content}><button aria-describedby="help">Copy</button></Tooltip>);
  expect(trigger).toHaveFocus();
  expect(trigger).toHaveAttribute("aria-describedby", "help");
  expect(screen.queryByRole("tooltip")).toBeNull();
  fireEvent.pointerEnter(trigger);
  advance(500);
  expect(screen.queryByRole("tooltip")).toBeNull();
  act(() => trigger.blur());
  act(() => trigger.focus());
  expect(screen.queryByRole("tooltip")).toBeNull();
  rerender(<Tooltip content="Copy path"><button aria-describedby="help">Copy</button></Tooltip>);
  fireEvent.pointerEnter(trigger);
  advance(500);
  expect(screen.getByRole("tooltip")).toHaveTextContent("Copy path");
});

test("hover waits 500ms, links the trigger to a portal tooltip, and leave closes it", () => {
  const { container } = render(<Tooltip content="Copy path"><button aria-label="Copy path">Copy</button></Tooltip>);
  const trigger = screen.getByRole("button");
  fireEvent.pointerEnter(trigger);
  advance(499);
  expect(screen.queryByRole("tooltip")).toBeNull();
  advance(1);
  const tip = screen.getByRole("tooltip");
  expect(tip).toHaveTextContent("Copy path");
  expect(trigger).toHaveAttribute("aria-describedby", tip.id);
  expect(container).not.toContainElement(tip);
  fireEvent.pointerLeave(trigger);
  expect(screen.queryByRole("tooltip")).toBeNull();
  expect(trigger).not.toHaveAttribute("aria-describedby");
});

test("keyboard focus opens immediately; Escape and blur close without stealing focus", () => {
  render(<Tooltip content="Copy path"><button aria-label="Copy path">Copy</button></Tooltip>);
  const trigger = screen.getByRole("button");
  act(() => trigger.focus());
  expect(screen.getByRole("tooltip")).toBeInTheDocument();
  fireEvent.keyDown(trigger, { key: "Escape" });
  expect(screen.queryByRole("tooltip")).toBeNull();
  expect(trigger).toHaveFocus();
  act(() => trigger.blur());
  act(() => trigger.focus());
  expect(screen.getByRole("tooltip")).toBeInTheDocument();
  act(() => trigger.blur());
  expect(screen.queryByRole("tooltip")).toBeNull();
});

test("leaving before the delay and unmounting cancel pending opens", () => {
  const { unmount } = render(<Tooltip content="Copy path"><button>Copy</button></Tooltip>);
  const trigger = screen.getByRole("button");
  fireEvent.pointerEnter(trigger);
  fireEvent.pointerLeave(trigger);
  advance(500);
  expect(screen.queryByRole("tooltip")).toBeNull();
  fireEvent.pointerEnter(trigger);
  unmount();
  advance(500);
  expect(screen.queryByRole("tooltip")).toBeNull();
});

test("existing trigger handlers and descriptions survive; nearby tooltips use a 100ms warm delay", () => {
  const focus = vi.fn(), enter = vi.fn();
  render(<><Tooltip content="Copy path"><button aria-describedby="help" onFocus={focus} onPointerEnter={enter}>Copy</button></Tooltip><Tooltip content="Open editor"><button>Open</button></Tooltip></>);
  const [copy, open] = screen.getAllByRole("button");
  fireEvent.pointerEnter(copy!);
  advance(500);
  expect(enter).toHaveBeenCalledOnce();
  expect(copy).toHaveAttribute("aria-describedby", `help ${screen.getByRole("tooltip").id}`);
  fireEvent.pointerLeave(copy!);
  expect(copy).toHaveAttribute("aria-describedby", "help");
  fireEvent.pointerEnter(open!);
  advance(99);
  expect(screen.queryByRole("tooltip")).toBeNull();
  advance(1);
  expect(screen.getByRole("tooltip")).toHaveTextContent("Open editor");
  fireEvent.pointerLeave(open!);
  act(() => copy!.focus());
  expect(focus).toHaveBeenCalledOnce();
});
