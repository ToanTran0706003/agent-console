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

test("720 samples at 120 pixels use at most 120 bucket averages and a fixed stroke", () => {
  render(<Sparkline values={Array.from({ length: 720 }, (_, i) => i % 2 ? 100 : 0)} max={100} width={120} height={42} aria-label="RAM" />);
  const line = screen.getByRole("img").querySelector("polyline")!;
  const points = line.getAttribute("points")!.split(" ");
  expect(points.length).toBeLessThanOrEqual(120);
  expect(points.every(point => point.split(",")[1] === "21")).toBe(true);
  expect(line).toHaveAttribute("vector-effect", "non-scaling-stroke");
});

test("max buckets preserve a single 100 percent spike at 120 pixels", () => {
  const values = Array<number>(720).fill(0);
  values[359] = 100;
  render(<Sparkline values={values} max={100} bucket="max" width={120} height={42} aria-label="CPU" />);
  const points = screen.getByRole("img").querySelector("polyline")!.getAttribute("points")!.split(" ");
  expect(points).toHaveLength(120);
  expect(Math.min(...points.map(point => Number(point.split(",")[1])))).toBe(1);
});
