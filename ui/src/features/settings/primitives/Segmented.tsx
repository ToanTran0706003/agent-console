import { useRef } from "react";

export function Segmented<T extends string>({ label, value, options, onChange, disabled }: { label: string; value: T; options: readonly { value: T; label: string; disabled?: boolean }[]; onChange: (value: T) => void; disabled?: boolean }) {
  const root = useRef<HTMLDivElement>(null);
  const tabValue = options.find(option => option.value === value && !option.disabled)?.value ?? options.find(option => !option.disabled)?.value;
  return <div ref={root} className="settings-segmented segmented" role="radiogroup" aria-label={label} onKeyDown={e => {
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key) || disabled) return;
    const enabled = options.filter(o => !o.disabled);
    if (!enabled.length) return;
    e.preventDefault();
    const buttons = Array.from(root.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? []);
    const focused = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const at = focused >= 0 ? focused : enabled.findIndex(o => o.value === tabValue);
    const index = e.key === "Home" ? 0 : e.key === "End" ? enabled.length - 1 : (at + (e.key === "ArrowRight" ? 1 : -1) + enabled.length) % enabled.length;
    const next = enabled[index]!;
    onChange(next.value);
    root.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")[index]?.focus();
  }}>
    {options.map(option => <button className={`btn btn-ghost btn-sm${value === option.value ? " settings-segment-selected" : ""}`} key={option.value} type="button" role="radio" aria-checked={value === option.value} disabled={disabled || option.disabled} tabIndex={!disabled && tabValue === option.value ? 0 : -1} onClick={() => onChange(option.value)}>{option.label}</button>)}
  </div>;
}
