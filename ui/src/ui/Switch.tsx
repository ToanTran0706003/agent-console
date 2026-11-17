import type { ComponentPropsWithoutRef } from "react";
import "./primitives.css";

type SwitchProps = Omit<ComponentPropsWithoutRef<"button">, "role" | "type" | "aria-checked" | "onChange" | "children"> & {
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
  compact?: boolean;
};

/** A controlled setting that applies immediately; native button activation includes Space. */
export function Switch({ checked, onCheckedChange, compact = false, className = "", onClick, ...props }: SwitchProps) {
  return (
    <button
      {...props}
      type="button"
      role="switch"
      aria-checked={checked}
      className={`switch${compact ? " switch-compact" : ""}${className ? ` ${className}` : ""}`}
      onClick={event => {
        onClick?.(event);
        if (!event.defaultPrevented) onCheckedChange(!checked);
      }}
    >
      <span className="switch-thumb" aria-hidden="true" />
    </button>
  );
}
