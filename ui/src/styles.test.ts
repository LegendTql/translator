// Checks on styles.css as text: button contrast in both themes and the frameless window's card.
/// <reference types="vite/client" />
import css from "./styles.css?raw";
import { describe, expect, it } from "vitest";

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
      for (const bg of ["--accent", "--accent-hover"]) {
        expect(contrast(v["--on-accent"], v[bg]), `${theme} ${bg} ${v[bg]}`).toBeGreaterThanOrEqual(4.5);
      }
    });

    it(`${theme}: the close button's hover glyph is at least 4.5:1`, () => {
      const v = { ...vars(":root {"), ...vars(marker) };
      expect(v["--on-close"]).toBe("#ffffff");
      expect(contrast(v["--on-close"], v["--close-hover"]), `${theme} ${v["--close-hover"]}`).toBeGreaterThanOrEqual(4.5);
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
});
