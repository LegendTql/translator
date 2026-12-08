// Checks on styles.css as text: button contrast in both themes and the frameless window's card.
/// <reference types="vite/client" />
import css from "./styles.css?raw";
import { describe, expect, it } from "vitest";
import { CODE_FALLBACK, DEFAULT_ACCENT, UI_FALLBACK, accentPalette } from "./theme";

/** The custom properties declared in the first block after `marker`. */
function vars(marker: string): Record<string, string> {
  const start = css.indexOf("{", css.indexOf(marker));
  const block = css.slice(start, css.indexOf("}", start));
  return Object.fromEntries([...block.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
}

/** The declarations of the top-level rule whose selector is exactly `selector`. */
function rule(selector: string): string {
  const plain = css.replace(/\/\*[\s\S]*?\*\//g, "");
  const m = [...plain.matchAll(/(?<=^|\})\s*([^{}@]+?)\s*\{([^}]*)\}/g)].find((r) => r[1].trim() === selector);
  expect(m, `rule ${selector}`).toBeDefined();
  return m![2];
}

/** All declarations of the top-level or nested rule whose selector is exactly `selector` (custom properties). */
function block(selector: string): Record<string, string> {
  const plain = css.replace(/\/\*[\s\S]*?\*\//g, "");
  const m = [...plain.matchAll(/([^{}@]+?)\s*\{([^{}]*)\}/g)].find((r) => r[1].trim() === selector);
  expect(m, `rule ${selector}`).toBeDefined();
  return Object.fromEntries([...m![2].matchAll(/([\w-]+):\s*([^;]+);/g)].map((d) => [d[1], d[2].trim()]));
}

/** Follows `var(--x)` references through `v` until a literal value. */
function resolve(v: Record<string, string>, name: string): string {
  let value = v[name];
  for (let i = 0; i < 10 && value?.startsWith("var("); i++) value = v[value.slice(4, -1).trim()];
  expect(value, name).toBeDefined();
  return value;
}

const luminance = (hex: string) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrast = (a: string, b: string) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

describe("styles.css", () => {
  for (const [theme, marker] of [["light", ":root {"], ["dark", "(prefers-color-scheme: dark)"]]) {
    it(`${theme}: primary button text is at least 4.5:1, also on hover`, () => {
      const v = { ...vars(":root {"), ...vars(marker) };
      for (const bg of ["--accent-strong", "--accent-hover"]) {
        expect(contrast(v["--on-accent"], v[bg]), `${theme} ${bg} ${v[bg]}`).toBeGreaterThanOrEqual(4.5);
      }
      expect(rule("button.primary")).toMatch(/background:\s*var\(--accent-strong\);/);
      expect(rule("button.primary:hover:not(:disabled)")).toMatch(/background:\s*var\(--accent-hover\);/);
    });

    it(`${theme}: links are 4.5:1 and focus rings 3:1 on the card, output, sheet and groups; badge text 4.5:1`, () => {
      const v = { ...vars(":root {"), ...vars(marker) };
      for (const surface of ["--card", "--output-bg", "--sheet-bg", "--group-bg", "--control-bg", "--foot-bg"]) {
        expect(contrast(resolve(v, "--link"), v[surface]), `${theme} link on ${surface}`).toBeGreaterThanOrEqual(4.5);
        expect(contrast(resolve(v, "--focus"), v[surface]), `${theme} focus on ${surface}`).toBeGreaterThanOrEqual(3);
      }
      expect(contrast(resolve(v, "--badge-fg"), resolve(v, "--badge-bg")), `${theme} badge`).toBeGreaterThanOrEqual(4.5);
    });

    it(`${theme}: links, focus, badge and input tint follow the accent`, () => {
      const v = vars(marker);
      const suffix = theme === "dark" ? "-dark" : "";
      expect(v["--link"]).toBe(theme === "dark" ? "var(--accent-on-dark)" : "var(--accent)");
      expect(v["--focus"]).toBe(v["--link"]);
      expect(v["--badge-bg"]).toBe(`var(--accent-badge-bg${suffix})`);
      expect(v["--badge-fg"]).toBe(`var(--accent-badge-fg${suffix})`);
      expect(v["--input-focus-bg"]).toBe(`var(--accent-tint${suffix})`);
    });

    it(`${theme}: the close button's hover glyph is at least 4.5:1`, () => {
      const v = { ...vars(":root {"), ...vars(marker) };
      expect(v["--on-close"]).toBe("#ffffff");
      expect(contrast(v["--on-close"], v["--close-hover"]), `${theme} ${v["--close-hover"]}`).toBeGreaterThanOrEqual(4.5);
    });

    it(`${theme}: quick jump highlight: text on it is at least 4.5:1, its edge 3:1 on the input and output`, () => {
      const v = { ...vars(":root {"), ...vars(marker) };
      const bg = resolve(v, "--jump-bg");
      // The input text (the textarea, over the mirror's mark) and the output text inside the span.
      expect(contrast(resolve(v, "--fg"), bg), `${theme} input text on ${bg}`).toBeGreaterThanOrEqual(4.5);
      expect(contrast(resolve(v, "--jump-fg"), bg), `${theme} output text on ${bg}`).toBeGreaterThanOrEqual(4.5);
      for (const surface of ["--card", "--output-bg", "--code-bg"]) {
        expect(contrast(resolve(v, "--jump-edge"), v[surface]), `${theme} edge on ${surface}`).toBeGreaterThanOrEqual(3);
      }
      // Soft yellow in light (about #FFF3B0); a muted amber under light text in dark.
      const [r, g, b] = [1, 3, 5].map((i) => parseInt(bg.slice(i, i + 2), 16));
      expect(r >= g && g > b, `${theme} ${bg} is yellow/amber`).toBe(true);
      if (theme === "light") expect(luminance(bg)).toBeGreaterThan(0.8);
      else expect(luminance(bg)).toBeLessThan(0.1);
    });

    it(`${theme}: the card is opaque, so the desktop doesn't show through it`, () => {
      const v = { ...vars(":root {"), ...vars(marker) };
      expect(v["--card"]).toMatch(/^#[0-9a-f]{6}$/i);
    });
  }

  it("the page is transparent: no backdrop colour, the card floats in a 10 px margin", () => {
    expect(css).not.toMatch(/--backdrop/);
    expect(rule("html, body")).toMatch(/background:\s*transparent;/);
    expect(vars(":root {")["--frame"]).toBe("10px");
    expect(rule("body")).toMatch(/padding:\s*var\(--frame\);/);
    expect(rule("body")).not.toMatch(/background/);
  });

  it("the card has an 18 px radius and its own soft shadow, stronger in dark", () => {
    expect(vars(":root {")["--card-radius"]).toBe("18px");
    expect(rule(".card")).toMatch(/border-radius:\s*var\(--card-radius\);/);
    expect(rule(".card")).toMatch(/box-shadow:\s*var\(--card-shadow\);/);
    const alpha = (shadow: string) => Math.max(...[...shadow.matchAll(/rgba\([^)]*,\s*([\d.]+)\)/g)].map((m) => Number(m[1])));
    const light = vars(":root {")["--card-shadow"];
    const dark = vars("(prefers-color-scheme: dark)")["--card-shadow"];
    expect(alpha(light)).toBeCloseTo(0.18);
    expect(alpha(dark)).toBeGreaterThan(alpha(light));
  });

  // A shadow cut off at the window edge draws a faint square frame: every layer must fade out inside the margin.
  for (const [theme, marker] of [["light", ":root {"], ["dark", "(prefers-color-scheme: dark)"]]) {
    it(`${theme}: the card shadow fits inside the transparent margin`, () => {
      const frame = parseFloat(vars(":root {")["--frame"]);
      const layers = vars(marker)["--card-shadow"].split(/,(?![^(]*\))/);
      for (const layer of layers) {
        const [x, y, blur = 0, spread = 0] = (layer.match(/-?[\d.]+px|\b0\b(?![.,)])/g) ?? []).map((v) => Math.abs(parseFloat(v)));
        expect(Math.max(x, y) + blur + spread, `${theme} ${layer.trim()}`).toBeLessThanOrEqual(frame);
      }
    });
  }

  it("maximised: no margin, radius or shadow", () => {
    const v = vars("html[data-maximized] {");
    expect(v["--frame"]).toBe("0px");
    expect(v["--card-radius"]).toBe("0px");
    expect(rule("html[data-maximized] .card")).toMatch(/box-shadow:\s*none;/);
  });

  it("the settings scrim covers the card only, not the transparent margin", () => {
    expect(rule(".overlay")).toMatch(/inset:\s*var\(--frame\);/);
    expect(rule(".overlay")).toMatch(/border-radius:\s*var\(--card-radius\);/);
    // The sheet's own shadow stays inside the card too.
    expect(rule(".overlay")).toMatch(/overflow:\s*hidden;/);
  });

  it("window buttons are 28 px and round", () => {
    expect(rule(".bar .win")).toMatch(/width:\s*28px;/);
    expect(rule(".bar .win")).toMatch(/height:\s*28px;/);
    expect(rule(".bar .win")).toMatch(/border-radius:\s*50%;/);
    expect(rule(".bar .win.close:hover:not(:disabled)")).toMatch(/background:\s*var\(--close-hover\);/);
    expect(rule(".bar .win.close:hover:not(:disabled)")).toMatch(/color:\s*var\(--on-close\);/);
  });

  it("the accent defaults are the default accent's derived palette, so applying the theme changes nothing", () => {
    const v = vars(":root {");
    for (const [k, value] of Object.entries(accentPalette(DEFAULT_ACCENT))) expect(v[k], k).toBe(value);
    // Dark mode does not redefine the accent inputs; it only maps them.
    for (const k of Object.keys(accentPalette(DEFAULT_ACCENT))) expect(vars("(prefers-color-scheme: dark)")[k], k).toBeUndefined();
  });

  it("an explicit theme overrides prefers-color-scheme", () => {
    const media = css.slice(css.indexOf("@media (prefers-color-scheme: dark)"));
    expect(media).toMatch(/^@media \(prefers-color-scheme: dark\) \{\s*:root:not\(\[data-theme="light"\]\) \{/);
    const systemDark = block(':root:not([data-theme="light"])');
    const forcedDark = block(':root[data-theme="dark"]');
    // The same dark palette in both places.
    expect(forcedDark).toEqual(systemDark);
    expect(forcedDark["color-scheme"]).toBe("dark");
    expect(block(':root[data-theme="light"]')["color-scheme"]).toBe("light");
    expect(vars(":root {")["--fg"]).toBe("#1d1d1f");
  });

  it("fonts come from --font-ui / --font-code with the bundled stacks as defaults", () => {
    const v = vars(":root {");
    expect(v["--font-ui"]).toBe(UI_FALLBACK);
    expect(v["--font-code"]).toBe(CODE_FALLBACK);
    expect(css).not.toMatch(/--sans|--mono/);
    expect(rule("body")).toMatch(/font:\s*calc\(14 \* var\(--px\)\)\/1\.5 var\(--font-ui\);/);
    expect(rule(".input")).toMatch(/font:\s*var\(--font-size\)\/1\.6 var\(--font-code\);/);
    expect(rule(".output code, .output pre")).toMatch(/font-family:\s*var\(--font-code\);/);
  });

  it("the text size is the input and output size exactly; chrome scales with it; the default 15 keeps today's sizes", () => {
    const v = vars(":root {");
    expect(v["--font-size"]).toBe("15px");
    expect(v["--px"]).toBe("calc(var(--font-size) / 15)");
    const plain = css.replace(/\/\*[\s\S]*?\*\//g, "");
    const sizes = [...plain.matchAll(/(?<![\w-])font(?:-size)?:\s*([^;]+);/g)].map((m) => m[1]);
    expect(sizes.length).toBeGreaterThan(15);
    for (const s of sizes) {
      if (/^(inherit|[\d.]+em)$/.test(s) || /^var\(--font-size\)/.test(s)) continue;
      expect(s, s).toMatch(/^calc\(\d+ \* var\(--px\)\)/);
    }
    expect(rule(".output")).toMatch(/font-size:\s*var\(--font-size\);/);
    expect(rule(".output pre.raw")).toMatch(/font-size:\s*var\(--font-size\);/);
    expect(rule("button, select")).toMatch(/font-size:\s*calc\(12 \* var\(--px\)\);/);
  });

  it("quick jump: the mirror behind the textarea lays text out exactly like it", () => {
    const input = block(".input");
    const mirror = block(".mirror");
    for (const k of ["font", "padding", "margin", "border", "letter-spacing", "tab-size"]) {
      expect(mirror[k], `.mirror ${k}`).toBeDefined();
      expect(mirror[k], `.mirror ${k}`).toBe(input[k]);
    }
    // A textarea wraps like this; the mirror must too.
    expect(mirror["white-space"]).toBe("pre-wrap");
    expect(mirror["overflow-wrap"]).toBe("break-word");
    expect(mirror["box-sizing"] ?? "border-box").toBe("border-box");
    // Behind the textarea, never in the way, its own text invisible; the textarea is see-through above it.
    expect(mirror.position).toBe("absolute");
    expect(mirror["pointer-events"]).toBe("none");
    expect(mirror.color).toBe("transparent");
    expect(mirror.overflow).toBe("hidden");
    expect(input.position).toBe("relative");
    expect(input.background).toBe("transparent");
    expect(block(".input-wrap").position).toBe("relative");
  });

  it("quick jump: both highlights use the theme colours and don't change the layout", () => {
    const mark = block(".mirror mark.jump");
    expect(mark.background).toBe("var(--jump-bg)");
    expect(mark.color).toBe("transparent");
    const span = block(".output .jump");
    expect(span.background).toBe("var(--jump-bg)");
    expect(span.color).toBe("var(--jump-fg)");
    for (const d of [mark, span]) {
      expect(d["box-shadow"]).toMatch(/var\(--jump-edge\)/);
      for (const k of ["padding", "margin", "border", "font", "font-size", "font-weight", "line-height"]) expect(d[k], k).toBeUndefined();
    }
  });

  it("quick jump: Windows High Contrast draws both highlights in the system Mark colours", () => {
    const at = css.indexOf("@media (forced-colors: active)");
    expect(at, "forced-colors rule").toBeGreaterThan(-1);
    const media = css.slice(css.indexOf("{", at) + 1, css.indexOf("\n}", at));
    const rules = Object.fromEntries([...media.matchAll(/([^{}]+)\{([^}]*)\}/g)].map((m) => [m[1].trim(), m[2]]));
    expect(rules[".mirror mark.jump"]).toMatch(/background:\s*Mark;/);
    expect(rules[".output .jump"]).toMatch(/background:\s*Mark;/);
    expect(rules[".output .jump"]).toMatch(/color:\s*MarkText;/);
    // Not forced back to Canvas / CanvasText; the mirror's own text stays invisible.
    expect(rules[".mirror, .output .jump"]).toMatch(/forced-color-adjust:\s*none;/);
  });

  it("without any script the card still appears: a CSS fallback reveals it after 1.5 s, even with reduced motion", () => {
    const loading = rule("html[data-loading] .card");
    expect(loading).toMatch(/visibility:\s*hidden;/);
    expect(loading).toMatch(/animation:\s*reveal 0s 1\.5s forwards;/);
    expect(css).toMatch(/@keyframes reveal \{\s*to \{ visibility: visible; \}\s*\}/);
    // The reduced-motion reset must not cancel the fallback on the card.
    const at = css.indexOf("@media (prefers-reduced-motion: reduce)");
    const body = css.slice(css.indexOf("{", at) + 1);
    const selector = body.slice(0, body.indexOf("{")).trim();
    expect(selector.split(",").map((s) => s.trim())).toEqual(["*:not(.card)", "*::before", "*::after"]);
  });
});
