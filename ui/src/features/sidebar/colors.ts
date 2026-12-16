/**
 * Mirror of `PROJECT_COLORS` in `crates/ac-core/src/model.rs`: the legacy list. Projects used to take their colour from
 * it (and a stored one may still be one of these), and the database connections still do: `pgclient/connect.rs` accepts
 * no other. It must match the core. A project is drawn with `projectDisplayColor`, never with a stored value.
 */
export const PROJECT_COLORS = ["#b45309", "#2563eb", "#4d7c5f", "#7c3aed", "#be185d", "#475569"] as const;

/**
 * The six colours a project can be given now, in hue order: sage, slate, blue, indigo, orchid, mauve. They are muted and keep
 * at least 30° of hue from red, orange, amber, green and cyan, which only mean a state (S-VI-1); `colors.test.ts` measures
 * the hue distance and the contrast of each in both themes. "" is no colour, the default of a new project.
 */
export const PROJECT_SWATCHES = ["#818c69", "#676a79", "#7e86b4", "#6f56b3", "#ba6bbd", "#9c4f80"] as const;

/** What both pickers offer, in order: no colour, then the swatches. */
export const PROJECT_COLOR_CHOICES = ["", ...PROJECT_SWATCHES] as const;

/** Each legacy colour and the swatch nearest to it (OKLab), frozen so a later change of the palette cannot move a project silently. */
const LEGACY_SWATCH: Readonly<Record<string, string>> = {
  "#b45309": "#9c4f80", "#2563eb": "#6f56b3", "#4d7c5f": "#676a79",
  "#7c3aed": "#6f56b3", "#be185d": "#9c4f80", "#475569": "#676a79",
};

type Rgb = readonly [number, number, number];

/** A 3- or 6-digit hex with or without its `#`, as the core accepts it (`projects.rs`); null for anything else. */
function parseHex(stored: string): Rgb | null {
  const digits = stored.startsWith("#") ? stored.slice(1) : stored;
  if (!/^(?:[0-9a-f]{3}|[0-9a-f]{6})$/i.test(digits)) return null;
  const full = digits.length === 3 ? [...digits].flatMap(c => [c, c]).join("") : digits;
  const byte = (i: number) => parseInt(full.slice(i, i + 2), 16);
  return [byte(0), byte(2), byte(4)];
}
const toHex = (rgb: Rgb) => `#${rgb.map(v => v.toString(16).padStart(2, "0")).join("")}`;

/** `#rrggbb` in lower case for a 3- or 6-digit hex, as the core stores it (`projects.rs`); null when it is not one. */
export function normalizeHexColor(input: string): string | null {
  const rgb = parseHex(input);
  return rgb ? toHex(rgb) : null;
}

function oklab([r, g, b]: Rgb): Rgb {
  const lin = (v: number) => { const c = v / 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
  const [lr, lg, lb] = [lin(r), lin(g), lin(b)] as const;
  const l = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb);
  const m = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb);
  const s = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb);
  return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s];
}
const SWATCH_LAB = PROJECT_SWATCHES.map(swatch => ({ swatch, lab: oklab(parseHex(swatch)!) }));

function nearestSwatch(rgb: Rgb): string {
  const [l, a, b] = oklab(rgb);
  let best: string = PROJECT_SWATCHES[0], bestDistance = Infinity;
  for (const { swatch, lab } of SWATCH_LAB) {
    const distance = Math.hypot(l - lab[0], a - lab[1], b - lab[2]);
    if (distance < bestDistance) { best = swatch; bestDistance = distance; }
  }
  return best;
}

/**
 * The colour a stored project colour is drawn with (S-VI-12): "" is no colour (and so is anything that is not a hex); one of
 * the swatches draws as itself; a legacy colour draws as its frozen swatch; any other hex as the nearest swatch. Nothing
 * is written back: an old project keeps its stored value until the user picks a colour.
 */
export function projectDisplayColor(stored: string): string {
  const rgb = parseHex(stored);
  if (!rgb) return "";
  const hex = toHex(rgb);
  return (PROJECT_SWATCHES as readonly string[]).includes(hex) ? hex : LEGACY_SWATCH[hex] ?? nearestSwatch(rgb);
}

const PROJECT_SWATCH_NAMES = ["sage", "slate", "blue", "indigo", "orchid", "mauve"] as const;

export function projectSwatchName(swatch: string): typeof PROJECT_SWATCH_NAMES[number] | undefined {
  return PROJECT_SWATCH_NAMES[PROJECT_SWATCHES.findIndex(color => color === swatch)];
}

/** Theme ink for a display swatch; stored identities remain unchanged. */
export function projectInk(swatch: string): string {
  const name = projectSwatchName(swatch);
  return name ? `var(--project-${name})` : "";
}
