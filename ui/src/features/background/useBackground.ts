import { useEffect, useState } from "react";
import { useApi } from "../../ipc/context";
import { useSettingsBlock } from "../settings/useSettingsBlock";
import { fit } from "./fit";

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
  const { file, dim, blur } = background;
  const { size, position, repeat } = fit(background.fit);
  const [decoded, setDecoded] = useState<Decoded | null>(null);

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
    if (file && decoded?.file === file && decoded.url !== null) {
      html.style.setProperty("--bg-image", cssUrl(decoded.url));
      html.style.setProperty("--bg-size", size);
      html.style.setProperty("--bg-position", position);
      html.style.setProperty("--bg-repeat", repeat);
      html.style.setProperty("--bg-dim", `${dim}%`);
      if (blur) html.setAttribute("data-bg-blur", "on");
      html.setAttribute("data-bg", "on");
    }
    return () => {
      html.removeAttribute("data-bg");
      html.removeAttribute("data-bg-blur");
      for (const name of ["image", "size", "position", "repeat", "dim"]) html.style.removeProperty(`--bg-${name}`);
    };
  }, [decoded, file, size, position, repeat, dim, blur]);

  return { error: decoded?.file === file ? decoded.error : null };
}
