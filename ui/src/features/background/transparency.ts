export const PANEL_CANVAS_DEFAULT_PERCENT = { light: 97, dark: 80 } as const;
export const PANEL_SHELL_DEFAULT_PERCENT = { light: 97, dark: 92 } as const;
export const PANEL_CARD_DEFAULT_PERCENT = { light: 97, dark: 84 } as const;

/** Opacity in percentage points, suitable for CSS color-mix percentages. */
export function plateAlpha(defaultPercent: number, panelTransparency: number): number {
  const points = Number.isNaN(panelTransparency) ? 0 : panelTransparency;
  return defaultPercent - Math.min(30, Math.max(0, Math.round(points)));
}

export function needsReadabilityHint(points: number): boolean {
  return points > 0;
}
