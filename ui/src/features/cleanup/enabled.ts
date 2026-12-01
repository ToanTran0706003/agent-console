import type { CleanupSettings } from "../../bindings/CleanupSettings";

/** The core's `CleanupSettings::enabled()`: the stored switch when there is one, else (an old block) whether any rule is on. */
export const cleanupEnabled = (block: Pick<CleanupSettings, "merged" | "unchanged" | "inactive"> & { enabled?: boolean | null }): boolean =>
  block.enabled ?? (block.merged || block.unchanged || block.inactive);
