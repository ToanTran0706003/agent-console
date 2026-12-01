// S-SH-5 (M20-T28): back and forward between the visited sessions. RED stage: nothing moves yet.

/** One step back to the nearest visited session whose tab is still open; the id of the session shown, or null. */
export function goBack(): string | null {
  return null;
}

/** One step forward, as `goBack`. */
export function goForward(): string | null {
  return null;
}

/** The mouse's back and forward buttons do the same anywhere in the window except over a terminal. */
export function useMouseNavigation(_enabled: boolean): void {}

/** Back and forward are two rows of Settings › Phím tắt, unbound by default. */
export function useNavKeys(_ready: boolean, _inSettings: boolean): void {}
