import { fontStack, preloadBundledFonts } from "../../../../features/fonts/fontStack";
import { useEffect } from "react";
import { useSettings } from "../../../../state/settings";

/** Mounted by SettingsEffects for the whole window, independent of the active pane. */
export default function useAppearanceEffects() {
  useEffect(() => { void preloadBundledFonts(); }, []);
  const font = useSettings(s => s.settings?.appearance.app_font_family ?? "");
  useEffect(() => {
    const style = document.documentElement.style;
    const previous = style.getPropertyValue("--font-sans");
    const priority = style.getPropertyPriority("--font-sans");
    const family = font.trim();
    if (family) style.setProperty("--user-font-sans", fontStack(family, "ui"));
    if (family) style.setProperty("--font-sans", fontStack(family, "ui"));
    else style.removeProperty("--font-sans");
    return () => {
      style.removeProperty("--user-font-sans");
      if (previous) style.setProperty("--font-sans", previous, priority);
      else style.removeProperty("--font-sans");
    };
  }, [font]);
}
