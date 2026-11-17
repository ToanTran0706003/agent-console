import "./primitives.css";

/** A chip label sized to its longest option; changing the value keeps its neighbours in place. */
export function ChipLabel({ value, options }: { value: string; options: string[] }) {
  const longest = [value, ...options].reduce((a, b) => (b.length > a.length ? b : a), "");
  return <span className="cchip-label" data-longest={longest}><span className="cchip-text">{value}</span></span>;
}
