import { describe, expect, it } from "vitest";
import {
  MIN_FONT_PX, backgroundColor, boundsForAngle, fitText, fromAiBox, pictureFileName, readingText, scaleToEdge, textColor, toPictureSpace,
} from "./picture-layout";

const cjk = (c: string) => /[\u2e80-\u9fff]/.test(c);
const measure = (t: string, px: number) => [...t].reduce((s, c) => s + (cjk(c) ? 1 : 0.5) * px, 0);

describe("scaleToEdge", () => {
  it("shrinks the long edge", () => {
    const r = scaleToEdge(7680, 2160, 4096);
    expect(r.w).toBe(4096);
    expect(r.h).toBe(1152);
    expect(r.scale).toBeCloseTo(0.5333, 3);
  });
  it("never enlarges", () => expect(scaleToEdge(800, 600, 4096)).toEqual({ w: 800, h: 600, scale: 1 }));
});

describe("toPictureSpace", () => {
  it("round trips", () => {
    expect(toPictureSpace({ x: 50, y: 25, w: 100, h: 10 }, 0.5)).toEqual({ x: 100, y: 50, w: 200, h: 20 });
  });
});

describe("fromAiBox", () => {
  it("maps the 0-1000 grid", () => {
    expect(fromAiBox([100, 200, 300, 400], 2000, 1000)).toEqual({ x: 200, y: 200, w: 400, h: 200 });
  });
});

describe("boundsForAngle", () => {
  const rect = { x: 0, y: 0, w: 20, h: 10 };
  it("is the identity at 0", () => expect(boundsForAngle(rect, 0, 100, 100)).toBe(rect));
  it("rotates 90 degrees about the centre", () => {
    const b = boundsForAngle(rect, 90, 100, 100);
    expect(b.x).toBeCloseTo(90); expect(b.y).toBeCloseTo(0); expect(b.w).toBeCloseTo(10); expect(b.h).toBeCloseTo(20);
  });
  it("grows for a small angle", () => {
    const b = boundsForAngle({ x: 40, y: 45, w: 20, h: 10 }, 5, 100, 100);
    expect(b.w).toBeGreaterThan(20); expect(b.h).toBeGreaterThan(10);
  });
});

describe("fitText", () => {
  it("keeps the start size when it fits", () => {
    const r = fitText("hi", { x: 0, y: 0, w: 200, h: 20 }, measure);
    expect(r.px).toBe(16);
    expect(r.lines).toEqual(["hi"]);
  });
  it("shrinks until it fits", () => {
    const rect = { x: 0, y: 0, w: 100, h: 30 };
    const r = fitText("hello world again", rect, measure);
    expect(r.px).toBeLessThan(24);
    expect(r.px).toBeGreaterThanOrEqual(MIN_FONT_PX);
    expect(r.lines.length * r.px * 1.25).toBeLessThanOrEqual(30);
    expect(r.lines.join(" ")).toBe("hello world again");
    expect(r.rect).toEqual(rect);
  });
  it("grows the rect downward at the minimum size", () => {
    const rect = { x: 0, y: 0, w: 40, h: 12 };
    const r = fitText("one two three four five six seven", rect, measure);
    expect(r.px).toBe(MIN_FONT_PX);
    expect(r.rect.h).toBeGreaterThan(12);
    expect(r.rect.y).toBe(0);
    expect(r.rect.h).toBeCloseTo(r.lines.length * MIN_FONT_PX * 1.25);
  });
  it("caps the size at what the original text fits at", () => {
    const rect = { x: 0, y: 0, w: 100, h: 60 };
    const src = "hello world hello world hello world";
    expect(fitText("hi", rect, measure).px).toBe(48);
    const r = fitText("hi", rect, measure, MIN_FONT_PX, src);
    expect(r.px).toBeLessThanOrEqual(16);
    expect(r.px).toBeGreaterThanOrEqual(15);
  });
  it("searches the sizes rather than trying each one", () => {
    const sizes = new Set<number>();
    const counting = (t: string, px: number) => (sizes.add(px), measure(t, px));
    const words = Array.from({ length: 400 }, (_, i) => `word${i}`).join(" ");
    const r = fitText(words, { x: 0, y: 0, w: 400, h: 2000 }, counting, MIN_FONT_PX, words);
    expect(r.lines.length * r.px * 1.25).toBeLessThanOrEqual(2000);
    // Two searches over 9..1600 px: about 2 × 11 sizes, where trying each would be hundreds.
    expect(sizes.size).toBeLessThanOrEqual(30);
  });
  it("finds the largest size that fits", () => {
    for (let n = 1; n <= 60; n += 7) {
      for (const [w, h] of [[80, 40], [300, 90], [120, 400], [500, 25]]) {
        const text = Array.from({ length: n }, (_, i) => (i % 3 ? `w${i}` : "你好")).join(" ");
        const rect = { x: 0, y: 0, w, h };
        const r = fitText(text, rect, measure);
        if (r.rect.h > h || r.px >= Math.floor(0.8 * h)) continue;
        expect(r.lines.length * r.px * 1.25).toBeLessThanOrEqual(h);
        // One size up does not fit: forced to it, the rect has to grow.
        expect(fitText(text, rect, measure, r.px + 1).rect.h).toBeGreaterThan(h);
      }
    }
  });
  it("wraps CJK at any character", () => {
    const r = fitText("你好世界你好世界", { x: 0, y: 0, w: 40, h: 60 }, measure);
    expect(r.lines.length).toBeGreaterThan(1);
    expect(r.lines.join("")).toBe("你好世界你好世界");
    for (const l of r.lines) expect(measure(l, r.px)).toBeLessThanOrEqual(40);
  });
});

describe("backgroundColor", () => {
  const W = 20, H = 20;
  const make = (fill: [number, number, number]) => {
    const px = new Uint8ClampedArray(W * H * 4);
    for (let i = 0; i < W * H; i++) px.set([...fill, 255], i * 4);
    return px;
  };
  it("is white around white", () => expect(backgroundColor(make([255, 255, 255]), W, { x: 5, y: 5, w: 5, h: 5 })).toEqual([255, 255, 255]));
  it("ignores pixels inside the rect", () => {
    const px = make([255, 255, 255]);
    for (let y = 5; y < 10; y++) for (let x = 5; x < 10; x++) px.set([0, 0, 0, 255], (y * W + x) * 4);
    expect(backgroundColor(px, W, { x: 5, y: 5, w: 5, h: 5 })).toEqual([255, 255, 255]);
  });
  it("clips the ring to the picture", () => {
    expect(backgroundColor(make([10, 20, 30]), W, { x: 0, y: 0, w: 5, h: 5 })).toEqual([10, 20, 30]);
  });
});

describe("textColor", () => {
  it("picks by luminance", () => {
    expect(textColor([0, 0, 0])).toBe("#fff");
    expect(textColor([255, 255, 255])).toBe("#000");
    expect(textColor([170, 170, 170])).toBe("#000");
    expect(textColor([100, 100, 100])).toBe("#fff");
  });
});

describe("readingText", () => {
  it("joins paragraphs and keeps originals for null", () => {
    expect(readingText([{ text: "a" }, { text: "b" }], ["A", null])).toEqual({ source: "a\n\nb", output: "A\n\nb" });
  });
});

describe("pictureFileName", () => {
  it("replaces the extension", () => expect(pictureFileName("shot.final.png")).toBe("shot.final-translated.png"));
  it("defaults for pasted pictures", () => expect(pictureFileName(null)).toBe("translated.png"));
});
