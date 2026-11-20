export function Sparkline({ values, max, width = 240, height = 48, "aria-label": label }: {
  values: number[]; max: number; width?: number; height?: number; "aria-label": string;
}) {
  const ceiling = Number.isFinite(max) && max > 0 ? max : 1;
  const points = values.map((value, index) => {
    const x = values.length > 1 ? 1 + index * (width - 2) / (values.length - 1) : width / 2;
    const y = height - 1 - Math.min(ceiling, Math.max(0, Number.isFinite(value) ? value : 0)) / ceiling * (height - 2);
    return `${x},${y}`;
  });
  const single = points.length === 1 ? points[0]!.split(",") : null;
  return <svg role="img" aria-label={label} width={width} height={height} viewBox={`0 0 ${width} ${height}`} preserveAspectRatio="none">
    {single ? <circle cx={single[0]} cy={single[1]} r={1} fill="currentColor" /> : values.length > 1 && <polyline points={points.join(" ")} fill="none" stroke="currentColor" strokeWidth={2} />}
  </svg>;
}
