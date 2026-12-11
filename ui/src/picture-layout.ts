// Pure geometry and text-fitting helpers for picture translate (no DOM).
import type { PicParagraph, PicRect } from "./api";

export const MIN_FONT_PX = 9;
/** Line height as a multiple of the font size, for fitting and for painting. */
export const LINE_HEIGHT = 1.25;
/** A file or pasted picture over this is refused. */
export const MAX_PICTURE_BYTES = 20 * 1024 * 1024;
/** The long edge of the picture sent to Windows OCR. */
export const OCR_MAX_EDGE = 4096;
/** The long edge of the picture sent to an AI engine (as JPEG, quality 0.9). */
export const AI_MAX_EDGE = 1568;

export function scaleToEdge(w: number, h: number, maxEdge: number): { w: number; h: number; scale: number } {
  const long = Math.max(w, h);
  if (long <= maxEdge) return { w, h, scale: 1 };
  const scale = maxEdge / long;
  return { w: Math.round(w * scale), h: Math.round(h * scale), scale };
}

/** Maps a rect from the scaled picture back to the original picture's pixels. */
export const toPictureSpace = (r: PicRect, scale: number): PicRect =>
  ({ x: r.x / scale, y: r.y / scale, w: r.w / scale, h: r.h / scale });

export const fromAiBox = ([x0, y0, x1, y1]: [number, number, number, number], picW: number, picH: number): PicRect => ({
  x: (x0 / 1000) * picW, y: (y0 / 1000) * picH, w: ((x1 - x0) / 1000) * picW, h: ((y1 - y0) / 1000) * picH,
});

/** Axis-aligned bounds of `r` rotated by +angleDeg about the picture centre. */
export function boundsForAngle(r: PicRect, angleDeg: number, picW: number, picH: number): PicRect {
  if (angleDeg === 0) return r;
  const a = (angleDeg * Math.PI) / 180, cos = Math.cos(a), sin = Math.sin(a);
  const cx = picW / 2, cy = picH / 2;
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const [px, py] of [[r.x, r.y], [r.x + r.w, r.y], [r.x, r.y + r.h], [r.x + r.w, r.y + r.h]]) {
    const dx = px - cx, dy = py - cy;
    const x = cx + dx * cos - dy * sin, y = cy + dx * sin + dy * cos;
    x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x); y1 = Math.max(y1, y);
  }
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}

const TOKEN = /[\u2e80-\u9fff\uf900-\ufaff\uff00-\uffef\u3000-\u303f]|[^\s\u2e80-\u9fff\uf900-\ufaff\uff00-\uffef\u3000-\u303f]+|\s+/g;

function wrap(text: string, width: number, px: number, measure: (t: string, px: number) => number): string[] {
  const out: string[] = [];
  for (const para of text.split("\n")) {
    let line = "";
    for (const tok of para.match(TOKEN) ?? []) {
      if (line && measure(line + tok, px) > width) {
        out.push(line.trimEnd());
        line = tok.trimStart();
      } else line += tok;
    }
    out.push(line.trimEnd());
  }
  return out;
}

/** Largest size (and its lines) at which `text` fits `rect`, starting at most from `startPx`; null below `minPx`. */
function fitFrom(
  text: string, rect: PicRect, measure: (text: string, px: number) => number, minPx: number, startPx: number,
): { px: number; lines: string[] } | null {
  // A smaller size never needs more height, so the sizes that fit are the ones up to some largest one.
  let best: { px: number; lines: string[] } | null = null;
  let lo = Math.ceil(minPx), hi = Math.floor(startPx);
  while (lo <= hi) {
    const px = Math.floor((lo + hi) / 2);
    const lines = wrap(text, rect.w, px, measure);
    if (lines.length * px * LINE_HEIGHT <= rect.h) {
      best = { px, lines };
      lo = px + 1;
    } else hi = px - 1;
  }
  return best;
}

/**
 * With `sourceText` (the original paragraph), the size is capped at what the original itself fits at in `rect`,
 * so a short translation of a multi-line paragraph is not painted far larger than the original.
 */
export function fitText(
  text: string, rect: PicRect, measure: (text: string, px: number) => number, minPx = MIN_FONT_PX, sourceText?: string,
): { px: number; lines: string[]; rect: PicRect } {
  const start = (t: string) => (0.8 * rect.h) / Math.max(1, t.split("\n").length);
  let cap = start(text);
  if (sourceText !== undefined) cap = Math.min(cap, fitFrom(sourceText, rect, measure, minPx, start(sourceText))?.px ?? minPx);
  const fit = fitFrom(text, rect, measure, minPx, cap);
  if (fit) return { ...fit, rect };
  const lines = wrap(text, rect.w, minPx, measure);
  return { px: minPx, lines, rect: { ...rect, h: Math.max(rect.h, lines.length * minPx * LINE_HEIGHT) } };
}

const median = (v: number[]): number => {
  v.sort((a, b) => a - b);
  return v[v.length >> 1];
};

/** Median colour of the 2 px ring just outside `rect`, clipped to the picture. */
export function backgroundColor(pixels: Uint8ClampedArray, imgW: number, rect: PicRect): [number, number, number] {
  const imgH = Math.floor(pixels.length / 4 / imgW);
  const x0 = Math.floor(rect.x), y0 = Math.floor(rect.y), x1 = Math.ceil(rect.x + rect.w), y1 = Math.ceil(rect.y + rect.h);
  const r: number[] = [], g: number[] = [], b: number[] = [];
  for (let y = Math.max(0, y0 - 2); y < Math.min(imgH, y1 + 2); y++) {
    for (let x = Math.max(0, x0 - 2); x < Math.min(imgW, x1 + 2); x++) {
      if (x >= x0 && x < x1 && y >= y0 && y < y1) continue;
      const i = (y * imgW + x) * 4;
      r.push(pixels[i]); g.push(pixels[i + 1]); b.push(pixels[i + 2]);
    }
  }
  if (!r.length) return [255, 255, 255];
  return [median(r), median(g), median(b)];
}

export function textColor(bg: [number, number, number]): "#000" | "#fff" {
  const lin = (c: number) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  const lum = 0.2126 * lin(bg[0]) + 0.7152 * lin(bg[1]) + 0.0722 * lin(bg[2]);
  return lum > 0.179 ? "#000" : "#fff";
}

/** History and Copy strings: an unpainted paragraph (null) contributes its original text. */
export function readingText(paragraphs: Pick<PicParagraph, "text">[], translations: (string | null)[]): { source: string; output: string } {
  return {
    source: paragraphs.map((p) => p.text).join("\n\n"),
    output: paragraphs.map((p, i) => translations[i] ?? p.text).join("\n\n"),
  };
}

export function pictureFileName(name: string | null): string {
  if (!name) return "translated.png";
  const dot = name.lastIndexOf(".");
  return `${dot > 0 ? name.slice(0, dot) : name}-translated.png`;
}
