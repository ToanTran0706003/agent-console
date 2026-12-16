import { useEffect, useState } from "react";
import { useApi } from "../../ipc/context";
import { useSettingsBlock } from "../../next/settings/useSettingsBlock";
import { fit } from "./fit";
import { dropFirstFrame, firstFrame } from "./firstFrame";
import { shouldPlay } from "./playback";
import { useBackgroundPreview } from "./preview";

type ImageLoader = (url: string) => Promise<void>;
type Decoded = { file: string; url: string | null; error: unknown };

const decodeImage: ImageLoader = async url => {
  const image = new Image();
  image.src = url;
  await image.decode();
};

function cssUrl(url: string): string {
  const escaped = url.replace(/["\\\x00-\x1f\x7f]/g, char => {
    if (char === '"' || char === "\\") return `\\${char}`;
    return `\\${(char.charCodeAt(0) || 0xfffd).toString(16)} `;
  });
  return `url("${escaped}")`;
}

/** S-BG-4: a still decodes once per file and then needs only the existing settings store. */
export function useBackground(loader: ImageLoader = decodeImage): { error: unknown } {
  const api = useApi();
  const [background] = useSettingsBlock("background");
  const preview = useBackgroundPreview();
  const { file, dim, blur, animated, paused, pause_inactive, panel_transparency } = background;
  const { size, position, repeat } = fit(background.fit);
  const [decoded, setDecoded] = useState<Decoded | null>(null);
  const [still, setStill] = useState<{ file: string; url: string | null } | null>(null);
  const [signals, setSignals] = useState<{ file: string; reducedMotion: boolean; documentHidden: boolean; windowVisible: boolean; windowActive: boolean } | null>(null);

  useEffect(() => {
    setStill(null);
    setSignals(null);
    if (!file || !animated) { dropFirstFrame(); return; }
    let live = true;
    const media = window.matchMedia("(prefers-reduced-motion: reduce)");
    let windowVisible = true;
    let windowActive = document.hasFocus();
    const update = () => {
      if (live) setSignals({ file, reducedMotion: media.matches, documentHidden: document.hidden, windowVisible, windowActive });
    };
    const focus = () => { windowActive = true; update(); };
    const blur = () => { windowActive = false; update(); };
    media.addEventListener("change", update);
    document.addEventListener("visibilitychange", update);
    window.addEventListener("focus", focus);
    window.addEventListener("blur", blur);
    const off = api.on("window-visible", visible => { windowVisible = visible; update(); });
    update();
    void firstFrame(file, api.backgroundUrl(file)).then(url => { if (live) setStill({ file, url }); });
    return () => {
      live = false;
      off();
      media.removeEventListener("change", update);
      document.removeEventListener("visibilitychange", update);
      window.removeEventListener("focus", focus);
      window.removeEventListener("blur", blur);
      dropFirstFrame();
    };
  }, [api, file, animated]);

  const playing = animated && signals?.file === file && shouldPlay({ ...signals, animated, paused, pauseInactive: pause_inactive });
  const imageUrl = animated && !playing ? (still?.file === file ? still.url : null) : decoded?.url;
  useEffect(() => {
    let live = true;
    setDecoded(null);
    if (!file) return;
    void (async () => {
      try {
        const url = api.backgroundUrl(file);
        await loader(url);
        if (live) setDecoded({ file, url, error: null });
      } catch (error) {
        if (live) setDecoded({ file, url: null, error });
      }
    })();
    return () => { live = false; };
  }, [api, file, loader]);

  useEffect(() => {
    const html = document.documentElement;
    if (file && decoded?.file === file && decoded.url !== null && imageUrl) {
      html.style.setProperty("--bg-image", cssUrl(imageUrl));
      html.style.setProperty("--bg-size", size);
      html.style.setProperty("--bg-position", position);
      html.style.setProperty("--bg-repeat", repeat);
      html.style.setProperty("--bg-dim", `${preview.dim ?? dim}%`);
      html.style.setProperty("--bg-panel-less", `${preview.panel ?? panel_transparency}%`);
      if (blur && !animated) html.setAttribute("data-bg-blur", "on");
      if (playing) html.setAttribute("data-bg-animated", "on");
      html.setAttribute("data-bg", "on");
    }
    return () => {
      html.removeAttribute("data-bg");
      html.removeAttribute("data-bg-blur");
      html.removeAttribute("data-bg-animated");
      for (const name of ["image", "size", "position", "repeat", "dim", "panel-less"]) html.style.removeProperty(`--bg-${name}`);
    };
  }, [decoded, file, size, position, repeat, dim, blur, panel_transparency, animated, playing, imageUrl, preview]);

  return { error: decoded?.file === file ? decoded.error : null };
}
