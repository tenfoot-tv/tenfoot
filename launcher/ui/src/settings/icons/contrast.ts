// The live contrast check for tile colours (CONTRIBUTING.md rule 8: labels at
// least 4.5:1). Same formula as crates/core/src/skin.rs (HexColor::contrast).
// Colours are read from the theme tokens at run time, never written here.

/** The smallest label contrast on a tile. */
export const LABEL_CONTRAST = 4.5;

/** Tile colours the owner can pick: the `--tile-swatch-*` theme tokens. */
const SWATCH_TOKENS = Array.from({ length: 12 }, (_, i) => `--tile-swatch-${i + 1}`);
const LIGHT_LABEL_TOKENS = ["--tile-label-light", "--color-text"];
const DARK_LABEL_TOKENS = ["--tile-label-dark", "--sample-tile-3-text", "--color-on-accent"];

/** The first of the named tokens that holds an opaque #rrggbb colour. */
export function readToken(names: string[]): string | undefined {
  const style = getComputedStyle(document.documentElement);
  for (const name of names) {
    const value = style.getPropertyValue(name).trim().toLowerCase();
    if (parseHex(value)) return value.slice(0, 7);
  }
  return undefined;
}

/** `#rrggbb` or `#rrggbbaa` (alpha must be ff) to red, green, blue. */
export function parseHex(text: string): [number, number, number] | null {
  const m = /^#([0-9a-f]{6})([0-9a-f]{2})?$/i.exec(text.trim());
  if (!m || (m[2] && m[2].toLowerCase() !== "ff")) return null;
  const n = Number.parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function luminance([r, g, b]: [number, number, number]): number {
  const channel = (c: number) => {
    const v = c / 255;
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

/** WCAG 2 contrast ratio, 1 to 21; 1 when either colour cannot be read. */
export function contrast(a: string, b: string): number {
  const pa = parseHex(a);
  const pb = parseHex(b);
  if (!pa || !pb) return 1;
  const [hi, lo] = [luminance(pa), luminance(pb)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

export interface Swatch {
  token: string;
  background: string;
  /** The label colour with the better contrast, as the daemon picks it. */
  foreground: string;
  ratio: number;
  readable: boolean;
}

/** The label colour and the check for one background. */
export function checkColour(background: string, token = ""): Swatch {
  const light = readToken(LIGHT_LABEL_TOKENS) ?? background;
  const dark = readToken(DARK_LABEL_TOKENS) ?? background;
  const onLight = contrast(background, light);
  const onDark = contrast(background, dark);
  const foreground = onLight >= onDark ? light : dark;
  const ratio = Math.max(onLight, onDark);
  return { token, background, foreground, ratio, readable: ratio >= LABEL_CONTRAST };
}

/** Every swatch the colour picker offers, read from the current theme. */
export function swatches(): Swatch[] {
  const seen = new Set<string>();
  return SWATCH_TOKENS.flatMap((token) => {
    const value = readToken([token]);
    if (!value || seen.has(value)) return [];
    seen.add(value);
    return [checkColour(value, token)];
  });
}

/** "7.2 to 1", rounded down so a value never looks better than it is. */
export function ratioText(ratio: number): string {
  return `${(Math.floor(ratio * 10) / 10).toFixed(1)} to 1`;
}
