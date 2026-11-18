import "./primitives.css";

/**
 * A chip label as wide as its widest option, so changing the value keeps its neighbours in place (C1).
 * Every option sits hidden in the value's grid cell, so the browser measures them in the chip's own font;
 * the text lives in `::after`, so it is not part of the label's text or accessible name.
 */
export function ChipLabel({ value, options }: { value: string; options: string[] }) {
  return <span className="cchip-label"><span className="cchip-text">{value}</span>{[...new Set(options)].map(option => <span key={option} className="cchip-sizer" data-option={option} aria-hidden="true" />)}</span>;
}
