import { useEffect, useRef, useState } from "react";

export function Sparkline({ values, max, bucket = "avg", width = 240, height = 48, "aria-label": label }: {
  values: number[]; max: number; bucket?: "avg" | "max"; width?: number; height?: number; "aria-label": string;
}) {
  const chart = useRef<SVGSVGElement>(null);
  const [renderedWidth, setRenderedWidth] = useState<number | null>(null);
  useEffect(() => {
    if (!chart.current || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(entries => {
      const measured = entries[0]?.contentRect.width;
      if (measured && Number.isFinite(measured)) setRenderedWidth(measured);
    });
    observer.observe(chart.current);
    return () => observer.disconnect();
  }, []);
  const ceiling = Number.isFinite(max) && max > 0 ? max : 1;
  const limit = Math.max(1, Math.floor(renderedWidth ?? width));
  const count = Math.min(values.length, limit);
  const samples = Array.from({ length: count }, (_, index) => {
    const start = Math.floor(index * values.length / count);
    const end = Math.floor((index + 1) * values.length / count);
    let sum = 0;
    let peak = 0;
    for (let i = start; i < end; i++) {
      const value = Math.min(ceiling, Math.max(0, Number.isFinite(values[i]) ? values[i]! : 0));
      sum += value;
      peak = Math.max(peak, value);
    }
    return bucket === "max" ? peak : sum / (end - start);
  });
  const points = samples.map((value, index) => {
    const x = samples.length > 1 ? 1 + index * (width - 2) / (samples.length - 1) : width / 2;
    const y = height - 1 - Math.min(ceiling, Math.max(0, Number.isFinite(value) ? value : 0)) / ceiling * (height - 2);
    return `${x},${y}`;
  });
  const single = points.length === 1 ? points[0]!.split(",") : null;
  return <svg ref={chart} role="img" aria-label={label} width={width} height={height} viewBox={`0 0 ${width} ${height}`} preserveAspectRatio="none">
    {single ? <circle cx={single[0]} cy={single[1]} r={1} fill="currentColor" /> : points.length > 1 && <polyline points={points.join(" ")} fill="none" stroke="currentColor" strokeWidth={2} vectorEffect="non-scaling-stroke" />}
  </svg>;
}
