import { useEffect } from "react";
import { registerPaletteSource } from "../../../palette/search";
import { quickCommandSource } from "../../../quick/palette";

/** Registered for the app lifetime, including before the Settings pane is first opened. */
export default function useQuickCommandPalette() {
  useEffect(() => registerPaletteSource(quickCommandSource), []);
}
