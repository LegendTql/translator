// Picture view: a picture with its translation painted over the original text (index.html #picture).
// Recognised text and translations only ever reach the canvas, the clipboard and History, never the DOM as HTML.
import * as api from "./api";
import type { NewHistoryEntry, PicParagraph, PicRect, Settings } from "./api";
import {
  AI_MAX_EDGE, LINE_HEIGHT, MAX_PICTURE_BYTES, MIN_FONT_PX, OCR_MAX_EDGE,
  backgroundColor, boundsForAngle, fitText, fromAiBox, pictureFileName, readingText, scaleToEdge, textColor, toPictureSpace,
} from "./picture-layout";
import { t } from "./i18n";
import { noEngineText, type SourceChoice } from "./state";
import { showToast } from "./toast";

/** A line of the view's own text, kept as a function so a language switch can put it into words again. */
type Text = string | (() => string);
const words = (text: Text): string => (typeof text === "string" ? text : text());

const tooBig = () => t("picture.tooBig");
const notAPicture = () => t("picture.notAPicture");
const TYPES = ["image/png", "image/jpeg", "image/bmp", "image/gif", "image/webp"];
const EXTENSIONS = /\.(png|jpe?g|bmp|gif|webp)$/i;
const FONT = '"Segoe UI", "Microsoft YaHei UI", "Microsoft YaHei", sans-serif';
/** The patch reaches this far past the text box, over the edge pixels of the original glyphs. */
const PATCH_PAD = 2;

export interface PictureContext {
  /** The saved settings as they are now: they can change (Settings opens over the picture) while it is open. */
  settings(): Pick<Settings, "picture_reader" | "picture_ai_engine">;
  engineName(id: string): string;
  /** The engine, target and manual flag of the text view when the picture opens. */
  engine: string;
  target: string | null;
  targetManual: boolean;
  /** Saves through the window's history path (with its toast). */
  saveHistory(entry: NewHistoryEntry): void;
  /** The view opened or closed, or the picture's target changed. */
  changed?(): void;
}

/** An AI reply, with the AI engine (id and display name) that read it. */
interface AiRead { result: api.AiPicture; engine: string; name: string }

/** A translated paragraph laid out in picture pixels. */
interface Painted { rect: PicRect; px: number; lines: string[]; bg: [number, number, number] }

interface Picture {
  name: string | null;
  ctx: PictureContext;
  mode: "windows" | "ai";
  bitmap: ImageBitmap | null;
  w: number;
  h: number;
  engine: string;
  /** The target in use (resolved or picked); `targetManual` once the user picked one. */
  target: string | null;
  targetManual: boolean;
  /** The detected source code, or "auto". */
  source: string;
  phase: "loading" | "reading" | "translating" | "done" | "error";
  paragraphs: PicParagraph[];
  angle: number;
  /** Per paragraph; `null` is left unpainted. Set once the translation is complete. */
  translations: (string | null)[] | null;
  painted: Painted[];
  original: boolean;
  /** AI results for this picture, by requested target ("auto" or a tag) and by the target they came back with. */
  aiCache: Map<string, AiRead>;
  /** The reader and AI engine the cache was filled with; a change empties it. */
  aiCacheFor: string;
  /** The AI result on screen: its engine is the one named in the status line and saved to History. */
  aiShown: AiRead | null;
  /** The AI read failed and "Read with Windows instead" ran. */
  fellBack: boolean;
}

let pic: Picture | null = null;
/** Bumped by every new picture and request; a result for an older one is dropped. */
let seq = 0;

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const view = () => ({
  section: $<HTMLElement>("picture"),
  canvas: $<HTMLCanvasElement>("picture-canvas"),
  status: $<HTMLDivElement>("picture-status"),
  note: $<HTMLDivElement>("picture-note"),
  error: $<HTMLDivElement>("picture-error"),
  fallback: $<HTMLButtonElement>("picture-fallback"),
  original: $<HTMLButtonElement>("picture-original"),
  copyImage: $<HTMLButtonElement>("picture-copy-image"),
  save: $<HTMLButtonElement>("picture-save"),
  copyText: $<HTMLButtonElement>("picture-copy-text"),
});

export const isPictureOpen = (): boolean => pic !== null;
/** The target the open picture is translated into, for the header menu. */
export const pictureTarget = (): string | null => pic?.target ?? null;

function accepted(blob: Blob, name: string | null): boolean {
  if (TYPES.includes(blob.type)) return true;
  return blob.type === "" && name !== null && EXTENSIONS.test(name);
}

/** Opens `blob` in the view (replacing any open picture) and resolves when it is read and translated. */
export async function openPicture(blob: Blob, name: string | null, ctx: PictureContext): Promise<void> {
  const my = ++seq;
  pic?.bitmap?.close();
  const p: Picture = {
    name, ctx, mode: ctx.settings().picture_reader === "ai" ? "ai" : "windows", bitmap: null, w: 0, h: 0,
    engine: ctx.engine, target: ctx.targetManual ? ctx.target : null, targetManual: ctx.targetManual && ctx.target !== null,
    source: "auto", phase: "loading", paragraphs: [], angle: 0, translations: null, painted: [], original: false,
    aiCache: new Map(), aiCacheFor: "", aiShown: null, fellBack: false,
  };
  pic = p;
  wire();
  show(true);
  const v = view();
  v.canvas.width = 0;
  v.canvas.height = 0;
  setStatus("");
  v.note.hidden = true;
  setError("");
  ctx.changed?.();
  if (!accepted(blob, name)) return fail(my, notAPicture);
  if (blob.size > MAX_PICTURE_BYTES) return fail(my, tooBig);
  let bitmap: ImageBitmap;
  try {
    bitmap = await createImageBitmap(blob);
  } catch {
    return fail(my, notAPicture);
  }
  if (my !== seq) return bitmap.close();
  Object.assign(p, { bitmap, w: bitmap.width, h: bitmap.height });
  v.canvas.width = p.w;
  v.canvas.height = p.h;
  paintScreen();
  await (p.mode === "ai" ? readWithAi(my) : readWithWindows(my));
}

export function closePicture(): void {
  if (!pic) return;
  seq++;
  const ctx = pic.ctx;
  pic.bitmap?.close();
  pic = null;
  show(false);
  ctx.changed?.();
}

/**
 * The engine or the target changed (Ctrl+E, the header menus). `target` counts only when `targetManual`.
 * Windows mode translates again without re-reading; AI mode sends the picture again for a new target only.
 */
export function onSelectionChanged(engine: string, target: string | null, targetManual: boolean): void {
  const p = pic;
  if (!p) return;
  const engineChanged = engine !== p.engine;
  const targetChanged = targetManual && target !== null && (target !== p.target || !p.targetManual);
  p.engine = engine;
  if (targetChanged) {
    p.target = target;
    p.targetManual = true;
    p.ctx.changed?.();
  }
  if (!p.bitmap) return;
  if (p.mode === "ai") {
    if (targetChanged) void readWithAi(++seq);
  } else if ((engineChanged || targetChanged) && p.phase !== "reading" && p.paragraphs.length > 0) {
    void translateParagraphs(++seq);
  }
}

/** Ctrl+Enter: the picture's text and translation go to History, once the translation is complete. */
export function savePictureToHistory(): void {
  const p = pic;
  if (!p || p.phase !== "done" || !p.translations || p.paragraphs.length === 0 || p.target === null) return;
  const { source, output } = readingText(p.paragraphs, p.translations);
  const engine = p.mode === "ai" ? (p.aiShown?.engine ?? "") : p.engine;
  p.ctx.saveHistory({ source_text: source, output, source: p.source, target: p.target, engine, from_picture: true });
}

/** Hold Space or the button: the original picture while held. */
export function holdOriginal(on: boolean): void {
  if (!pic || pic.original === on) return;
  pic.original = on;
  view().original.setAttribute("aria-pressed", String(on));
  paintScreen();
}

// ---- Reading and translating ----

async function readWithWindows(my: number): Promise<void> {
  const p = pic!;
  p.phase = "reading";
  setError("");
  setStatus(() => t("picture.reading"));
  try {
    const scaled = scaleToEdge(p.w, p.h, OCR_MAX_EDGE);
    const read = await api.readPicture(await encode(p, scaled, "image/png"));
    if (my !== seq) return;
    p.paragraphs = read.paragraphs.map((q) => ({ text: q.text, rect: toPictureSpace(q.rect, scaled.scale), label: q.label }));
    p.angle = read.angle;
    view().note.hidden = !read.chinese_missing;
    if (p.paragraphs.length === 0) return finish(p, []);
    const detection = await api.detect(p.paragraphs.map((q) => q.text).join("\n\n"));
    if (my !== seq) return;
    p.source = detection.top ?? "auto";
  } catch (err) {
    return fail(my, String(err));
  }
  await translateParagraphs(my);
}

async function translateParagraphs(my: number): Promise<void> {
  const p = pic!;
  p.phase = "translating";
  p.translations = null;
  setError("");
  setStatus(() => t("picture.translating"));
  if (!p.engine) return fail(my, noEngineText);
  const source: SourceChoice = p.source === "auto" ? { kind: "auto" } : { kind: "lang", lang: p.source };
  try {
    const target = p.targetManual && p.target ? p.target : await api.resolve(source);
    if (my !== seq) return;
    if (target !== p.target) {
      p.target = target;
      p.ctx.changed?.();
    }
    const texts = p.paragraphs.map((q) => q.text);
    const translations = await api.translateParagraphs(p.engine, texts, source, target, p.paragraphs.map((q) => q.label ?? false));
    if (my !== seq) return;
    finish(p, translations);
  } catch (err) {
    fail(my, String(err));
  }
}

async function readWithAi(my: number): Promise<void> {
  const p = pic!;
  const key = p.targetManual && p.target ? p.target : "auto";
  // The backend reads the AI engine from the saved settings on every request, so the cache follows them.
  const settings = p.ctx.settings();
  const engine = settings.picture_ai_engine ?? "";
  const cacheFor = `${settings.picture_reader}|${engine}`;
  if (cacheFor !== p.aiCacheFor) {
    p.aiCache.clear();
    p.aiCacheFor = cacheFor;
  }
  let read = p.aiCache.get(key);
  if (!read) {
    p.phase = "reading";
    p.translations = null;
    setError("");
    setStatus(() => t("picture.reading"));
    try {
      const scaled = scaleToEdge(p.w, p.h, AI_MAX_EDGE);
      const result = await api.aiPicture(await encode(p, scaled, "image/jpeg", 0.9), key);
      read = { result, engine, name: p.ctx.engineName(engine) };
    } catch (err) {
      return fail(my, String(err), true);
    }
    // Kept even when a newer request superseded it: it is still this picture's result for that target and engine.
    if (pic === p && p.aiCacheFor === cacheFor) {
      p.aiCache.set(key, read);
      p.aiCache.set(read.result.target, read);
    }
    if (my !== seq) return;
  }
  p.aiShown = read;
  const result = read.result;
  p.paragraphs = result.paragraphs.map((q) => ({ text: q.text, rect: fromAiBox(q.rect, p.w, p.h) }));
  p.angle = 0;
  p.source = result.source ?? "auto";
  if (result.target !== p.target) {
    p.target = result.target;
    p.ctx.changed?.();
  }
  finish(p, result.paragraphs.map((q) => q.translation));
}

/** "Read with Windows instead": this picture is read by Windows from now on. */
function fallBack(): void {
  const p = pic;
  if (!p || p.mode !== "ai" || !p.bitmap) return;
  p.mode = "windows";
  p.fellBack = true;
  p.aiCache.clear();
  p.aiShown = null;
  void readWithWindows(++seq);
}

function finish(p: Picture, translations: (string | null)[]): void {
  // A blank translation is the same as none: the paragraph keeps its original text.
  p.translations = translations.map((t) => (t !== null && t.trim() !== "" ? t : null));
  p.phase = "done";
  p.painted = layout(p);
  const engine = p.aiShown?.name ?? "";
  setStatus(
    p.paragraphs.length === 0
      ? () => t("picture.noText")
      : p.mode === "ai" ? () => t("picture.readByAi", { engine }) : "",
  );
  setError("");
  paintScreen();
}

function fail(my: number, message: Text, offerWindows = false): void {
  if (my !== seq || !pic) return;
  pic.phase = "error";
  // The original picture, not an older translation, goes with the error.
  pic.painted = [];
  setStatus("");
  setError(message, offerWindows && !pic.fellBack);
  paintScreen();
}

// ---- Drawing ----

/** The picture at `w`×`h` over white: transparent areas would otherwise read as black. */
function overWhite(c: HTMLCanvasElement, bitmap: ImageBitmap, w: number, h: number): CanvasRenderingContext2D {
  c.width = w;
  c.height = h;
  const g = c.getContext("2d")!;
  g.fillStyle = "#fff";
  g.fillRect(0, 0, w, h);
  g.drawImage(bitmap, 0, 0, w, h);
  return g;
}

/** The picture at `size` (over white), encoded. */
async function encode(p: Picture, size: { w: number; h: number }, type: string, quality?: number): Promise<Uint8Array> {
  const c = document.createElement("canvas");
  overWhite(c, p.bitmap!, size.w, size.h);
  return new Uint8Array(await (await toBlob(c, type, quality)).arrayBuffer());
}

const toBlob = (c: HTMLCanvasElement, type: string, quality?: number) =>
  new Promise<Blob>((ok, fail) => c.toBlob((b) => (b ? ok(b) : fail(new Error(t("picture.encodeFailed")))), type, quality));

const fontAt = (px: number) => `${px}px ${FONT}`;

/** Background colours (sampled from the original) and fitted text for every paragraph with a translation. */
function layout(p: Picture): Painted[] {
  if (!p.translations || !p.bitmap) return [];
  const g = overWhite(document.createElement("canvas"), p.bitmap, p.w, p.h);
  const measure = (t: string, px: number) => {
    g.font = fontAt(px);
    return g.measureText(t).width;
  };
  return p.paragraphs.flatMap((q, i) => {
    const t = p.translations![i];
    if (t === null) return [];
    const fit = fitText(t, q.rect, measure, MIN_FONT_PX, q.text);
    return [{ rect: fit.rect, px: fit.px, lines: fit.lines, bg: sampleBackground(g, boundsForAngle(q.rect, p.angle, p.w, p.h), p.w, p.h) }];
  });
}

/** `backgroundColor` over the part of the picture around `r` (clipped to the picture). */
function sampleBackground(g: CanvasRenderingContext2D, r: PicRect, w: number, h: number): [number, number, number] {
  const x0 = Math.max(0, Math.floor(r.x) - 2), y0 = Math.max(0, Math.floor(r.y) - 2);
  const x1 = Math.min(w, Math.ceil(r.x + r.w) + 2), y1 = Math.min(h, Math.ceil(r.y + r.h) + 2);
  if (x1 <= x0 || y1 <= y0) return [255, 255, 255];
  const { data } = g.getImageData(x0, y0, x1 - x0, y1 - y0);
  return backgroundColor(data, x1 - x0, { x: r.x - x0, y: r.y - y0, w: r.w, h: r.h });
}

/**
 * The one painter, for the screen and for Copy image / Save: the picture, then each translated paragraph's
 * patch and text. With a skew angle the canvas is rotated by it about the picture's centre, and the
 * paragraph rects (in the de-skewed frame) are drawn as given.
 */
function paint(g: CanvasRenderingContext2D, bitmap: ImageBitmap, w: number, h: number, items: Painted[], angle: number): void {
  g.clearRect(0, 0, w, h);
  g.drawImage(bitmap, 0, 0, w, h);
  if (items.length === 0) return;
  g.save();
  if (angle !== 0) {
    g.translate(w / 2, h / 2);
    g.rotate((angle * Math.PI) / 180);
    g.translate(-w / 2, -h / 2);
  }
  g.textBaseline = "top";
  for (const it of items) {
    const { x, y, w: rw, h: rh } = it.rect;
    const patch = [x - PATCH_PAD, y - PATCH_PAD, rw + 2 * PATCH_PAD, rh + 2 * PATCH_PAD] as const;
    g.fillStyle = `rgb(${it.bg.join(",")})`;
    g.fillRect(...patch);
    // A token too long to wrap is cut at the patch's edge rather than painted over the picture.
    g.save();
    g.beginPath();
    g.rect(...patch);
    g.clip();
    g.fillStyle = textColor(it.bg);
    g.font = fontAt(it.px);
    const line = it.px * LINE_HEIGHT;
    // The block is centred vertically in the box; each line sits in the middle of its line box.
    const top = y + Math.max(0, (rh - it.lines.length * line) / 2) + (line - it.px) / 2;
    it.lines.forEach((text, i) => g.fillText(text, x, top + i * line));
    g.restore();
  }
  g.restore();
}

function paintScreen(): void {
  const p = pic;
  if (!p?.bitmap) return;
  const g = view().canvas.getContext("2d");
  if (g) paint(g, p.bitmap, p.w, p.h, p.original ? [] : p.painted, p.angle);
  syncButtons();
}

/** The translated picture at full resolution, as PNG. */
async function fullSizePng(p: Picture): Promise<Blob> {
  const c = document.createElement("canvas");
  c.width = p.w;
  c.height = p.h;
  paint(c.getContext("2d")!, p.bitmap!, p.w, p.h, p.painted, p.angle);
  return toBlob(c, "image/png");
}

// ---- Buttons ----

const ready = (p: Picture | null): p is Picture => p !== null && p.phase === "done" && p.paragraphs.length > 0;

function syncButtons(): void {
  const v = view();
  const off = !ready(pic);
  v.copyImage.disabled = off;
  v.save.disabled = off;
  v.copyText.disabled = off;
}

async function copyImage(): Promise<void> {
  const p = pic;
  if (!ready(p)) return;
  try {
    const png = await fullSizePng(p);
    await navigator.clipboard.write([new ClipboardItem({ "image/png": png })]);
    showToast(t("picture.imageCopied"));
  } catch (err) {
    showToast(t("picture.copyImageFailed", { error: String(err) }));
  }
}

async function savePicture(): Promise<void> {
  const p = pic;
  if (!ready(p)) return;
  let png: Uint8Array;
  try {
    png = new Uint8Array(await (await fullSizePng(p)).arrayBuffer());
  } catch (err) {
    return showToast(t("picture.saveFailed", { error: String(err) }));
  }
  try {
    if (await api.savePicture(png, pictureFileName(p.name))) showToast(t("picture.saved"));
  } catch (err) {
    // The backend's message is already a whole sentence ("Couldn't save the picture: …"), in the interface language.
    showToast(String(err));
  }
}

async function copyText(): Promise<void> {
  const p = pic;
  if (!ready(p) || !p.translations) return;
  try {
    await api.copyMarkdown(readingText(p.paragraphs, p.translations).output);
    showToast(t("picture.textCopied"));
  } catch (err) {
    showToast(t("picture.copyTextFailed", { error: String(err) }));
  }
}

let statusText: Text = "";
let errorText: Text = "";

/** Every phase change sets the status, so the buttons follow the phase here too. */
function setStatus(text: Text): void {
  statusText = text;
  view().status.textContent = words(text);
  syncButtons();
}

function setError(message: Text, offerWindows = false): void {
  errorText = message;
  const v = view();
  v.error.textContent = words(message);
  v.error.hidden = v.error.textContent === "";
  v.fallback.hidden = !offerWindows;
}

/** The interface language changed: the open picture's status and error lines are put into words again (the
 *  rest of the view is index.html's, see `applyStaticText`). An error from the backend stays as it came. */
export function refreshPictureText(): void {
  if (!pic) return;
  const v = view();
  v.status.textContent = words(statusText);
  v.error.textContent = words(errorText);
}

function show(open: boolean): void {
  const v = view();
  v.section.hidden = !open;
  $("stack").hidden = open;
  const foot = document.querySelector<HTMLElement>("footer.foot");
  if (foot) foot.hidden = open;
  holdOriginalOff();
  syncButtons();
  if (open) v.section.focus();
}

function holdOriginalOff(): void {
  if (pic) pic.original = false;
  view().original.setAttribute("aria-pressed", "false");
}

// The view's own controls, wired once per document (the tests replace the document's body).
let wiredSection: HTMLElement | null = null;
function wire(): void {
  const v = view();
  if (wiredSection === v.section) return;
  wiredSection = v.section;
  v.fallback.addEventListener("click", fallBack);
  v.copyImage.addEventListener("click", () => void copyImage());
  v.save.addEventListener("click", () => void savePicture());
  v.copyText.addEventListener("click", () => void copyText());
  const hold = v.original;
  hold.addEventListener("pointerdown", (e) => {
    if ((e as PointerEvent).button > 0) return;
    holdOriginal(true);
  });
  for (const type of ["pointerup", "pointerleave", "pointercancel"]) hold.addEventListener(type, () => holdOriginal(false));
}
