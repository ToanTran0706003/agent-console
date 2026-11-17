import { useId, type ReactNode } from "react";
import "./primitives.css";

/** Shared segmented tabs with one tab stop and automatic arrow-key activation. */
export function Tabs<T extends string>({ label, value, items, onChange, className = "", controls }: {
  label: string;
  value: T;
  items: { value: T; label: ReactNode }[];
  onChange(value: T): void;
  className?: string;
  controls?: string;
}) {
  const id = useId();
  return <div className={`tabs tabs-sm ${className}`} role="tablist" aria-label={label}>
    {items.map((item, index) => <button key={item.value} id={`${id}-${item.value}`} type="button" role="tab"
      aria-selected={item.value === value} aria-controls={controls} tabIndex={item.value === value ? 0 : -1}
      onClick={() => onChange(item.value)} onKeyDown={event => {
        const next = event.key === "ArrowRight" ? (index + 1) % items.length : event.key === "ArrowLeft" ? (index + items.length - 1) % items.length : event.key === "Home" ? 0 : event.key === "End" ? items.length - 1 : null;
        if (next === null) return;
        event.preventDefault();
        onChange(items[next]!.value);
        event.currentTarget.parentElement?.querySelectorAll<HTMLButtonElement>("[role=tab]")[next]?.focus();
      }}>{item.label}</button>)}
  </div>;
}
