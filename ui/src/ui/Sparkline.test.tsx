import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { Sparkline } from "./Sparkline";

test("empty values have an accessible image without an invented line", () => {
  render(<Sparkline values={[]} max={100} aria-label="CPU" />);
  expect(screen.getByRole("img", { name: "CPU" }).querySelector("polyline")).toBeNull();
});
test("flat values form a finite horizontal line", () => {
  render(<Sparkline values={[50, 50, 50]} max={100} width={102} height={42} aria-label="RAM" />);
  expect(screen.getByRole("img", { name: "RAM" }).querySelector("polyline")).toHaveAttribute("points", "1,21 51,21 101,21");
});
test("one sample draws a visible marker and scales across the available width", () => {
  render(<Sparkline values={[50]} max={100} width={102} height={42} aria-label="CPU" />);
  const chart = screen.getByRole("img", { name: "CPU" });
  expect(chart).toHaveAttribute("preserveAspectRatio", "none");
  expect(chart.querySelector("circle")).toHaveAttribute("cx", "51");
  expect(chart.querySelector("circle")).toHaveAttribute("cy", "21");
  expect(Number(chart.querySelector("circle")?.getAttribute("r"))).toBeGreaterThan(0);
});
