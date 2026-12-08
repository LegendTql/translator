// Appearance: colour mode, accent, fonts and text size, applied as CSS custom properties on <html>.
// Pure apart from writing to the given root element; styles.css consumes the variables.
import type { Settings } from "./api";

export type Theme = Pick<Settings, "theme_mode" | "accent" | "ui_font" | "code_font" | "font_size" | "layout">;

export const DEFAULT_ACCENT = "#0A64D6";
export const ACCENT_PRESETS: { name: string; hex: string }[] = [
  { name: "Blue", hex: "#0A64D6" },
  { name: "Violet", hex: "#6E56CF" },
  { name: "Green", hex: "#1F8A5B" },
  { name: "Orange", hex: "#C2410C" },
  { name: "Pink", hex: "#BE185D" },
  { name: "Slate", hex: "#475569" },
];

export const FONT_SIZE_MIN = 12;
export const FONT_SIZE_MAX = 20;
export const FONT_SIZE_DEFAULT = 15;

/** The bundled font stacks; styles.css declares the same values as the defaults of --font-ui / --font-code. */
export const UI_FALLBACK = 'Inter, "Segoe UI", system-ui, "Microsoft YaHei UI", "PingFang SC", sans-serif';
export const CODE_FALLBACK = '"JetBrains Mono", "Cascadia Mono", Consolas, "Microsoft YaHei UI", ui-monospace, monospace';

// ---- Colour maths (sRGB, WCAG 2 contrast) ----

type Rgb = [number, number, number];

const HEX = /^#[0-9a-f]{6}$/i;
const toRgb = (hex: string): Rgb => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)) as Rgb;
const toHex = (rgb: Rgb) => `#${rgb.map((c) => Math.round(Math.min(255, Math.max(0, c))).toString(16).padStart(2, "0")).join("")}`;

function luminance(hex: string): number {
  const [r, g, b] = toRgb(hex).map((c) => c / 255).map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG contrast ratio of two #rrggbb colours (1–21). */
export function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

function toHsl([r, g, b]: Rgb): Rgb {
  const [rr, gg, bb] = [r / 255, g / 255, b / 255];
  const max = Math.max(rr, gg, bb);
  const min = Math.min(rr, gg, bb);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l * 100];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  const h = max === rr ? (gg - bb) / d + (gg < bb ? 6 : 0) : max === gg ? (bb - rr) / d + 2 : (rr - gg) / d + 4;
  return [h * 60, s * 100, l * 100];
}

function fromHsl([h, s, l]: Rgb): Rgb {
  const [ss, ll] = [s / 100, l / 100];
  const k = (n: number) => (n + h / 30) % 12;
  const a = ss * Math.min(ll, 1 - ll);
  const f = (n: number) => ll - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1));
  return [f(0) * 255, f(8) * 255, f(4) * 255];
}

/** Moves the HSL lightness by `step` percentage points at a time until `ok` holds; ends at black or white. */
function shiftLightness(hex: string, step: number, ok: (c: string) => boolean): string {
  const [h, s, l0] = toHsl(toRgb(hex));
  let c = hex.toLowerCase();
  for (let l = l0; !ok(c); ) {
    l = Math.min(100, Math.max(0, l + step));
    c = toHex(fromHsl([h, s, l]));
    if (l === 0 || l === 100) break;
  }
  return c;
}

/** Darkens until `hex` reaches `ratio` against every colour in `against`. */
const darkenUntil = (hex: string, against: string[], ratio: number) => shiftLightness(hex, -1, (c) => against.every((b) => contrast(c, b) >= ratio));
/** Lightens until `hex` reaches `ratio` against every colour in `against`. */
const lightenUntil = (hex: string, against: string[], ratio: number) => shiftLightness(hex, 1, (c) => against.every((b) => contrast(c, b) >= ratio));

/** `weight` of `a` mixed into `b`. */
const mix = (a: string, b: string, weight: number) => {
  const [x, y] = [toRgb(a), toRgb(b)];
  return toHex(x.map((c, i) => c * weight + y[i] * (1 - weight)) as Rgb);
};
const rgba = (hex: string, alpha: number) => `rgba(${toRgb(hex).join(", ")}, ${alpha})`;

const WHITE = "#ffffff";
// Where accent text and focus rings appear (styles.css): card, output, sheet, footer, groups and controls.
const LIGHT_SURFACES = ["#ffffff", "#fafafc", "#f2f2f5", "#f4f4f7"];
const DARK_SURFACES = ["#1e1e20", "#19191b", "#232326", "#2c2c2f", "#252528"];
const DARK_CARD = "#1e1e20";

/**
 * The accent-derived custom properties for both colour modes. An invalid colour gives the default's.
 * - `--accent`: links and focus in light mode, ≥ 4.5:1 on the light surfaces.
 * - `--accent-strong` / `--accent-hover`: primary-button backgrounds, white text ≥ 4.5:1 (both modes).
 * - `--accent-on-dark`: links and focus in dark mode, ≥ 4.5:1 on the dark surfaces.
 * - badge background and text per mode (text ≥ 4.5:1), and the focused input's faint tint.
 */
export function accentPalette(accent: string): Record<string, string> {
  const a = (HEX.test(accent) ? accent : DEFAULT_ACCENT).toLowerCase();
  const strong = darkenUntil(a, [WHITE], 4.5);
  const [h, s, l] = toHsl(toRgb(strong));
  const hover = toHex(fromHsl([h, s, Math.max(0, l - 8)]));
  const link = darkenUntil(a, LIGHT_SURFACES, 4.5);
  const onDark = lightenUntil(a, DARK_SURFACES, 4.5);
  const badgeBg = mix(link, WHITE, 0.1);
  const badgeBgDark = mix(a, DARK_CARD, 0.3);
  return {
    "--accent": link,
    "--accent-strong": strong,
    "--accent-hover": hover,
    "--accent-tint": rgba(link, 0.035),
    "--accent-badge-bg": badgeBg,
    "--accent-badge-fg": darkenUntil(mix(link, "#000000", 0.85), [badgeBg], 4.5),
    "--accent-on-dark": onDark,
    "--accent-tint-dark": rgba(onDark, 0.05),
    "--accent-badge-bg-dark": badgeBgDark,
    "--accent-badge-fg-dark": lightenUntil(mix(onDark, WHITE, 0.6), [badgeBgDark], 4.5),
  };
}

// ---- Fonts ----

/** The rule core's `validate()` applies: ≤ 100 characters, no control characters, none of ; { } <. */
export function isSafeFontName(name: string): boolean {
  return [...name].length <= 100 && !/[\p{Cc};{}<]/u.test(name);
}

/** `name` as a CSS string: double-quoted, with `\` and `"` escaped. */
export const cssString = (name: string) => `"${name.replace(/[\\"]/g, (c) => `\\${c}`)}"`;

/** The family followed by the bundled fallbacks, or `null` for the default (empty or unsafe name). */
export function fontStack(name: string, fallback: string): string | null {
  const n = name.trim();
  return n !== "" && isSafeFontName(n) ? `${cssString(n)}, ${fallback}` : null;
}

export function clampFontSize(v: number): number {
  return Number.isFinite(v) ? Math.min(FONT_SIZE_MAX, Math.max(FONT_SIZE_MIN, Math.round(v))) : FONT_SIZE_DEFAULT;
}

/** Sets `data-layout` on `root`; styles.css lays the card out from it. Anything but "side" is stacked. */
export function applyLayout(layout: string, root: HTMLElement = document.documentElement): void {
  root.setAttribute("data-layout", layout === "side" ? "side" : "stacked");
}

/**
 * Applies the theme to `root` (normally <html>). `data-theme` is set only for light or dark; without
 * it, `prefers-color-scheme` decides. Values go in through `style.setProperty`, never a style string.
 */
export function applyTheme(t: Theme, root: HTMLElement = document.documentElement): void {
  if (t.theme_mode === "light" || t.theme_mode === "dark") root.setAttribute("data-theme", t.theme_mode);
  else root.removeAttribute("data-theme");
  for (const [k, v] of Object.entries(accentPalette(t.accent))) root.style.setProperty(k, v);
  for (const [k, name, fallback] of [["--font-ui", t.ui_font, UI_FALLBACK], ["--font-code", t.code_font, CODE_FALLBACK]] as const) {
    const stack = fontStack(name, fallback);
    if (stack === null) root.style.removeProperty(k);
    else root.style.setProperty(k, stack);
  }
  root.style.setProperty("--font-size", `${clampFontSize(t.font_size)}px`);
  applyLayout(t.layout, root);
}

/** The longest the card stays hidden waiting for the saved theme (index.html starts with data-loading). */
const REVEAL_TIMEOUT_MS = 1000;

/**
 * Applies the saved theme as soon as `settings` arrives, then removes `data-loading` from `root` so the card
 * appears in its own colours rather than flashing the defaults first. A failure, or a wait of more than a
 * second, shows the card anyway.
 */
export function revealWithTheme(settings: Promise<Theme>, root: HTMLElement = document.documentElement): Promise<void> {
  const reveal = () => root.removeAttribute("data-loading");
  const timer = setTimeout(reveal, REVEAL_TIMEOUT_MS);
  return settings
    .then(
      (s) => applyTheme(s, root),
      (err) => console.error("reading the theme failed:", err),
    )
    .finally(() => {
      clearTimeout(timer);
      reveal();
    });
}
