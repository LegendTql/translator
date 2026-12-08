// Checks on styles.css as text: contrast of the accent button in both themes.
/// <reference types="vite/client" />
import css from "./styles.css?raw";
import { describe, expect, it } from "vitest";

/** The custom properties declared in the first block after `marker`. */
function vars(marker: string): Record<string, string> {
  const start = css.indexOf("{", css.indexOf(marker));
  const block = css.slice(start, css.indexOf("}", start));
  return Object.fromEntries([...block.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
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
  }
});
