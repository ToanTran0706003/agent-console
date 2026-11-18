import tokens from "../styles/tokens.css?raw";

/** The custom properties of one theme of tokens.css: light is `[data-theme="light"]`, dark is light with `[data-theme="dark"]` over it. */
export function themeTokens(theme: "light" | "dark"): Record<string, string> {
  const css = tokens.replace(/\/\*[\s\S]*?\*\//g, "");
  const block = (selector: string) =>
    Object.fromEntries([...(css.split(selector)[1]?.split("}")[0] ?? "").matchAll(/--([\w-]+):\s*([^;]+);/g)].map(m => [m[1]!, m[2]!.trim()]));
  const light = block('[data-theme="light"]');
  return theme === "light" ? light : { ...light, ...block('[data-theme="dark"]') };
}
export type Rgba = [number, number, number, number];
/** A colour of tokens.css in sRGB 0-255 plus alpha: hex, `rgb()`, `transparent`, `var()`, and `color-mix(in srgb, …)` mixed premultiplied, as browsers do. */
export function colour(value: string, vars: Record<string, string>): Rgba {
  const v = value.trim();
  let m: RegExpExecArray | null;
  if ((m = /^var\(--([\w-]+)\)$/.exec(v))) return colour(vars[m[1]!] ?? `(no --${m[1]})`, vars);
  if (v === "transparent") return [0, 0, 0, 0];
  if ((m = /^#([0-9a-f]{6})$/i.exec(v))) {
    const n = parseInt(m[1]!, 16);
    return [n >> 16, (n >> 8) & 255, n & 255, 1];
  }
  if ((m = /^rgb\((\d+) (\d+) (\d+)(?: \/ ([\d.]+))?\)$/.exec(v))) return [+m[1]!, +m[2]!, +m[3]!, m[4] === undefined ? 1 : +m[4]];
  if ((m = /^color-mix\(in srgb, (.+?) (\d+)%, (.+)\)$/.exec(v))) {
    const [a, b, p] = [colour(m[1]!, vars), colour(m[3]!, vars), +m[2]! / 100];
    const alpha = a[3] * p + b[3] * (1 - p);
    const mix = (i: number) => (alpha === 0 ? 0 : (a[i]! * a[3] * p + b[i]! * b[3] * (1 - p)) / alpha);
    return [mix(0), mix(1), mix(2), alpha];
  }
  throw new Error(`tokens.css: cannot read the colour "${v}"`);
}
export const over = (top: Rgba, under: Rgba): Rgba => [0, 1, 2].map(i => top[i]! * top[3] + under[i]! * (1 - top[3])).concat(1) as Rgba;
export const luminance = (c: Rgba) =>
  c.slice(0, 3).reduce((sum, x, i) => sum + [0.2126, 0.7152, 0.0722][i]! * (x / 255 <= 0.03928 ? x / 255 / 12.92 : ((x / 255 + 0.055) / 1.055) ** 2.4), 0);
/** The WCAG contrast of `fg` drawn on `bg` (a token like `--ring`, or a colour value); a see-through surface lies on the card. */
export function contrast(fg: string, bg: string, vars: Record<string, string>): number {
  const read = (x: string) => colour(x.startsWith("--") ? `var(${x})` : x, vars);
  const surface = over(read(bg), colour("var(--card)", vars));
  const [hi, lo] = [luminance(over(read(fg), surface)), luminance(surface)].sort((a, b) => b - a);
  return (hi! + 0.05) / (lo! + 0.05);
}

