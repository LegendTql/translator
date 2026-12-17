// @vitest-environment jsdom
// The picture view against index.html, with the Tauri API, createImageBitmap and the canvas stubbed.
/// <reference types="vite/client" />
import html from "../index.html?raw";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { AiPicture, ReadResult } from "./api";

vi.mock("./api", () => ({
  readPicture: vi.fn(),
  translateParagraphs: vi.fn(),
  aiPicture: vi.fn(),
  savePicture: vi.fn(async () => true),
  detect: vi.fn(async () => ({ top: "en", ranked: ["en"] })),
  resolve: vi.fn(async () => "zh-Hans"),
  copyMarkdown: vi.fn(async () => undefined),
}));

import * as api from "./api";
import { closePicture, isPictureOpen, onSelectionChanged, openPicture, pictureTarget, refreshPictureText, savePictureToHistory, type PictureContext } from "./picture-view";
import { setLanguage } from "./i18n";

const flush = async () => {
  for (let i = 0; i < 20; i++) await new Promise((r) => setTimeout(r, 0));
};

// ---- Canvas stub: one recording 2D context per canvas; `screen()` is what the on-screen canvas got ----
interface Call { canvas: HTMLCanvasElement; op: string; args: unknown[] }
let calls: Call[] = [];
const screen = () => calls.filter((c) => c.canvas === document.getElementById("picture-canvas"));
const painted = () => screen().filter((c) => c.op === "fillText").map((c) => c.args[0] as string);
const patches = () => screen().filter((c) => c.op === "fillRect").map((c) => c.args as number[]);
function fakeContext(canvas: HTMLCanvasElement): CanvasRenderingContext2D {
  const rec = (op: string) => (...args: unknown[]) => void calls.push({ canvas, op, args });
  return {
    font: "10px sans-serif",
    fillStyle: "#000",
    textBaseline: "alphabetic",
    drawImage: rec("drawImage"),
    fillRect: rec("fillRect"),
    clearRect: rec("clearRect"),
    fillText: rec("fillText"),
    save: rec("save"),
    restore: rec("restore"),
    translate: rec("translate"),
    rotate: rec("rotate"),
    beginPath: rec("beginPath"),
    rect: rec("rect"),
    clip: rec("clip"),
    measureText(this: { font: string }, t: string) {
      return { width: t.length * parseFloat(this.font) * 0.5 };
    },
    getImageData: (_x: number, _y: number, w: number, h: number) => ({ data: new Uint8ClampedArray(w * h * 4).fill(255) }),
  } as unknown as CanvasRenderingContext2D;
}

const pic = (w = 800, h = 600) => ({ width: w, height: h, close: vi.fn() });
const png = (name = "a.png") => new File([new Uint8Array([1, 2, 3])], name, { type: "image/png" });
const read = (texts: string[], extra: Partial<ReadResult> = {}): ReadResult => ({
  paragraphs: texts.map((text, i) => ({ text, rect: { x: 10, y: 10 + i * 60, w: 600, h: 40 } })),
  angle: 0,
  chinese_missing: false,
  ...extra,
});
const ai = (target: string, translation = "你好"): AiPicture => ({
  source: "en",
  target,
  paragraphs: [{ rect: [100, 100, 900, 200], text: "Hello", translation }],
});

let saved: api.NewHistoryEntry[] = [];
let changes = 0;
const ctx = (over: Partial<PictureContext> = {}): PictureContext => ({
  settings: () => ({ picture_reader: "windows", picture_ai_engine: null }),
  engineName: (id) => ({ claude: "Claude", "google-free": "Google Translate (free)", "openai:p1": "Vision" })[id] ?? id,
  engine: "google-free",
  target: null,
  targetManual: false,
  saveHistory: (e) => void saved.push(e),
  changed: () => void changes++,
  ...over,
});
const aiCtx = () => ctx({ settings: () => ({ picture_reader: "ai", picture_ai_engine: "claude" }) });

const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const statusText = () => byId("picture-status").textContent;

beforeAll(() => {
  HTMLCanvasElement.prototype.getContext = function (this: HTMLCanvasElement & { _ctx?: CanvasRenderingContext2D }) {
    return (this._ctx ??= fakeContext(this));
  } as unknown as typeof HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.toBlob = function (cb: BlobCallback, type?: string) {
    cb(new Blob([type ?? "image/png"], { type: type ?? "image/png" }));
  };
  globalThis.createImageBitmap = vi.fn(async () => pic()) as unknown as typeof createImageBitmap;
});

beforeEach(() => {
  document.body.innerHTML = html.slice(html.indexOf("<body>") + 6, html.indexOf("<script"));
  calls = [];
  saved = [];
  changes = 0;
  vi.clearAllMocks();
  vi.mocked(createImageBitmap).mockImplementation((async () => pic()) as unknown as typeof createImageBitmap);
  vi.mocked(api.readPicture).mockResolvedValue(read(["Hello world"]));
  vi.mocked(api.translateParagraphs).mockImplementation(async (_e, ps) => ps.map((p) => `T:${p}`));
  vi.mocked(api.aiPicture).mockImplementation(async (_jpeg, target) => ai(target === "auto" ? "zh-Hans" : target));
  vi.mocked(api.savePicture).mockResolvedValue(true);
});

afterEach(() => {
  closePicture();
});

describe("picture view", () => {
  it("opens over the text view and Esc-style close restores it", async () => {
    await openPicture(png(), "a.png", ctx());
    expect(isPictureOpen()).toBe(true);
    expect(byId("picture").hidden).toBe(false);
    expect(byId("stack").hidden).toBe(true);
    expect(document.querySelector<HTMLElement>("footer.foot")!.hidden).toBe(true);
    closePicture();
    expect(isPictureOpen()).toBe(false);
    expect(byId("picture").hidden).toBe(true);
    expect(byId("stack").hidden).toBe(false);
    expect(document.querySelector<HTMLElement>("footer.foot")!.hidden).toBe(false);
  });

  it("windows mode: reads a scaled PNG, maps the rects back, detects, translates and paints", async () => {
    vi.mocked(createImageBitmap).mockImplementation((async () => pic(8192, 2048)) as unknown as typeof createImageBitmap);
    vi.mocked(api.readPicture).mockResolvedValue({
      paragraphs: [{ text: "Hello world", rect: { x: 100, y: 100, w: 1000, h: 50 } }, { text: "Already", rect: { x: 100, y: 300, w: 1000, h: 50 }, label: true }],
      angle: 0,
      chinese_missing: false,
    });
    vi.mocked(api.translateParagraphs).mockResolvedValue(["你好世界", null]);
    await openPicture(png(), "a.png", ctx());
    // The canvas used for the read is the picture scaled to OCR_MAX_EDGE.
    expect(api.readPicture).toHaveBeenCalledTimes(1);
    expect(api.readPicture).toHaveBeenCalledWith(expect.any(Uint8Array));
    expect(api.detect).toHaveBeenCalledWith("Hello world\n\nAlready");
    expect(api.resolve).toHaveBeenCalledWith({ kind: "lang", lang: "en" });
    // The reading's label flags go along, so the backend leaves labels untranslated.
    expect(api.translateParagraphs).toHaveBeenCalledWith("google-free", ["Hello world", "Already"], { kind: "lang", lang: "en" }, "zh-Hans", [false, true]);
    expect(statusText()).toBe("");
    expect(pictureTarget()).toBe("zh-Hans");
    expect(painted().join(" ")).toContain("你好世界");
    // Only the translated paragraph gets a patch; its rect is in the full picture (scale 2).
    expect(patches()).toEqual([[198, 198, 2004, 104]]);
    expect(byId<HTMLCanvasElement>("picture-canvas").width).toBe(8192);
  });

  it("transparent areas are white for reading and for sampling the background", async () => {
    await openPicture(png(), "a.png", ctx());
    const off = [...new Set(calls.map((c) => c.canvas))].filter((c) => c !== byId("picture-canvas"));
    // The picture read by Windows, and the copy the patch colours are sampled from.
    expect(off).toHaveLength(2);
    for (const canvas of off) {
      const ops = calls.filter((c) => c.canvas === canvas);
      expect(ops.slice(0, 2).map((c) => c.op)).toEqual(["fillRect", "drawImage"]);
      expect(ops[0].args).toEqual([0, 0, 800, 600]);
      expect(canvas.getContext("2d")!.fillStyle).toBe("#fff");
    }
  });

  it("shows Reading… and then Translating…", async () => {
    let finishRead: (r: ReadResult) => void = () => {};
    let finishTranslate: (t: (string | null)[]) => void = () => {};
    vi.mocked(api.readPicture).mockReturnValue(new Promise((r) => (finishRead = r)));
    vi.mocked(api.translateParagraphs).mockReturnValue(new Promise((r) => (finishTranslate = r)));
    const done = openPicture(png(), "a.png", ctx());
    await flush();
    expect(statusText()).toBe("Reading…");
    finishRead(read(["Hello"]));
    await flush();
    expect(statusText()).toBe("Translating…");
    finishTranslate(["你好"]);
    await done;
    expect(statusText()).toBe("");
  });

  it("stale results are ignored", async () => {
    const reads: ((r: ReadResult) => void)[] = [];
    vi.mocked(api.readPicture).mockImplementation(() => new Promise((r) => reads.push(r)));
    void openPicture(png("a.png"), "a.png", ctx());
    await flush();
    void openPicture(png("b.png"), "b.png", ctx());
    await flush();
    expect(reads).toHaveLength(2);
    reads[1](read(["Picture B"]));
    await flush();
    reads[0](read(["Picture A"]));
    await flush();
    expect(painted().join(" ")).toContain("Picture B");
    expect(painted().join(" ")).not.toContain("Picture A");
    expect(api.translateParagraphs).toHaveBeenCalledTimes(1);
    expect(vi.mocked(api.translateParagraphs).mock.calls[0][1]).toEqual(["Picture B"]);
  });

  it("a translation that finishes after a newer target change is ignored", async () => {
    const translations: ((t: (string | null)[]) => void)[] = [];
    vi.mocked(api.translateParagraphs).mockImplementation(() => new Promise((r) => translations.push(r)));
    void openPicture(png(), "a.png", ctx());
    await flush();
    onSelectionChanged("google-free", "en-US", true);
    await flush();
    expect(translations).toHaveLength(2);
    translations[1](["new"]);
    await flush();
    translations[0](["old"]);
    await flush();
    expect(painted()).toContain("new");
    expect(painted()).not.toContain("old");
  });

  it("target change re-translates without re-reading", async () => {
    await openPicture(png(), "a.png", ctx());
    expect(api.readPicture).toHaveBeenCalledTimes(1);
    onSelectionChanged("google-free", "en-US", true);
    await flush();
    expect(api.readPicture).toHaveBeenCalledTimes(1);
    expect(api.translateParagraphs).toHaveBeenCalledTimes(2);
    expect(vi.mocked(api.translateParagraphs).mock.calls[1]).toEqual(["google-free", ["Hello world"], { kind: "lang", lang: "en" }, "en-US", [false]]);
    expect(pictureTarget()).toBe("en-US");
    // An engine change translates again with the new engine, keeping the picked target.
    onSelectionChanged("claude", null, false);
    await flush();
    expect(api.readPicture).toHaveBeenCalledTimes(1);
    expect(vi.mocked(api.translateParagraphs).mock.calls[2]).toEqual(["claude", ["Hello world"], { kind: "lang", lang: "en" }, "en-US", [false]]);
  });

  it("a failed re-translation shows the error over the original picture, with the buttons off meanwhile", async () => {
    const buttons = () => ["picture-copy-image", "picture-save", "picture-copy-text"].map((id) => byId<HTMLButtonElement>(id).disabled);
    await openPicture(png(), "a.png", ctx());
    expect(painted()).toEqual(["T:Hello world"]);
    expect(buttons()).toEqual([false, false, false]);
    let reject: (e: unknown) => void = () => {};
    vi.mocked(api.translateParagraphs).mockReturnValue(new Promise((_, r) => (reject = r)));
    onSelectionChanged("google-free", "en-US", true);
    await flush();
    expect(statusText()).toBe("Translating…");
    expect(buttons()).toEqual([true, true, true]);
    calls = [];
    reject("Google Translate (free) is unavailable right now — try again later or switch engine (Ctrl+E)");
    await flush();
    expect(byId("picture-error").textContent).toBe("Google Translate (free) is unavailable right now — try again later or switch engine (Ctrl+E)");
    expect(screen().some((c) => c.op === "drawImage")).toBe(true);
    expect(painted()).toEqual([]);
    expect(patches()).toEqual([]);
    expect(buttons()).toEqual([true, true, true]);
    // Hold Space and release: still only the original.
    calls = [];
    byId("picture-original").dispatchEvent(new Event("pointerdown"));
    byId("picture-original").dispatchEvent(new Event("pointerup"));
    expect(painted()).toEqual([]);
  });

  it("a manual target from the text view is used without resolving", async () => {
    await openPicture(png(), "a.png", ctx({ target: "en-US", targetManual: true }));
    expect(api.resolve).not.toHaveBeenCalled();
    expect(vi.mocked(api.translateParagraphs).mock.calls[0][3]).toBe("en-US");
  });

  it("ai mode caches per target", async () => {
    await openPicture(png(), "a.png", aiCtx());
    expect(api.readPicture).not.toHaveBeenCalled();
    expect(api.aiPicture).toHaveBeenCalledTimes(1);
    expect(vi.mocked(api.aiPicture).mock.calls[0][1]).toBe("auto");
    expect(statusText()).toBe("Read and translated by Claude · Settings › Pictures");
    expect(painted().join(" ")).toContain("你好");
    expect(pictureTarget()).toBe("zh-Hans");
    // A box on the 0-1000 grid lands on the 800×600 picture.
    expect(patches()).toEqual([[78, 58, 644, 64]]);
    onSelectionChanged("google-free", "en-US", true);
    await flush();
    expect(api.aiPicture).toHaveBeenCalledTimes(2);
    expect(vi.mocked(api.aiPicture).mock.calls[1][1]).toBe("en-US");
    // Back to the first target: the result received for it is reused.
    onSelectionChanged("google-free", "zh-Hans", true);
    await flush();
    expect(api.aiPicture).toHaveBeenCalledTimes(2);
    // Engine changes don't re-send.
    onSelectionChanged("claude", null, false);
    await flush();
    expect(api.aiPicture).toHaveBeenCalledTimes(2);
    expect(api.translateParagraphs).not.toHaveBeenCalled();
  });

  it("ai error shows Read with Windows instead and it reads once", async () => {
    vi.mocked(api.aiPicture).mockRejectedValue("Claude can't read pictures with this model. Choose a model that accepts images.");
    await openPicture(png(), "a.png", aiCtx());
    const error = byId("picture-error");
    expect(error.hidden).toBe(false);
    expect(error.textContent).toBe("Claude can't read pictures with this model. Choose a model that accepts images.");
    const fallback = byId<HTMLButtonElement>("picture-fallback");
    expect(fallback.hidden).toBe(false);
    expect(fallback.textContent).toBe("Read with Windows instead");
    expect(api.readPicture).not.toHaveBeenCalled();
    fallback.click();
    await flush();
    expect(api.readPicture).toHaveBeenCalledTimes(1);
    expect(api.translateParagraphs).toHaveBeenCalledTimes(1);
    expect(fallback.hidden).toBe(true);
    expect(error.hidden).toBe(true);
    expect(statusText()).toBe("");
    fallback.click();
    await flush();
    expect(api.readPicture).toHaveBeenCalledTimes(1);
  });

  it("a translation error is shown exactly as sent", async () => {
    const split = "Couldn't keep the picture's paragraphs apart in the translation. Try again or use another engine.";
    vi.mocked(api.translateParagraphs).mockRejectedValue(split);
    await openPicture(png(), "a.png", ctx());
    expect(byId("picture-error").textContent).toBe(split);
  });

  it("no text found", async () => {
    vi.mocked(api.readPicture).mockResolvedValue(read([], { chinese_missing: true }));
    await openPicture(png(), "a.png", ctx());
    expect(statusText()).toBe("No text found in this picture");
    expect(api.translateParagraphs).not.toHaveBeenCalled();
    const note = byId("picture-note");
    expect(note.hidden).toBe(false);
    expect(note.textContent).toBe(
      "Windows can't read Chinese in pictures yet: add Chinese (Simplified) in Windows Settings › Time & language › Language.",
    );
  });

  it("the Chinese note is hidden when Windows can read Chinese", async () => {
    await openPicture(png(), "a.png", ctx());
    expect(byId("picture-note").hidden).toBe(true);
  });

  it("oversized blob shows the 20 MB error", async () => {
    const big = new File([new Uint8Array(20 * 1024 * 1024 + 1)], "big.png", { type: "image/png" });
    await openPicture(big, "big.png", ctx());
    expect(isPictureOpen()).toBe(true);
    expect(byId("picture-error").textContent).toBe("This picture is over 20 MB.");
    expect(createImageBitmap).not.toHaveBeenCalled();
    expect(api.readPicture).not.toHaveBeenCalled();
  });

  it("the 20 MB limit is the file's: the app's own larger PNGs are still read and saved", async () => {
    // A 3 MB photo whose PNG re-encodings (for reading and for Save) are 22 MB each.
    const big = 22 * 1024 * 1024;
    const toBlob = HTMLCanvasElement.prototype.toBlob;
    HTMLCanvasElement.prototype.toBlob = function (cb: BlobCallback, type?: string) {
      cb(new Blob([new Uint8Array(big)], { type: type ?? "image/png" }));
    };
    try {
      await openPicture(new File([new Uint8Array(3 * 1024 * 1024)], "photo.jpg", { type: "image/jpeg" }), "photo.jpg", ctx());
      expect(vi.mocked(api.readPicture).mock.calls[0][0].length).toBe(big);
      byId("picture-save").click();
      await flush();
      expect(vi.mocked(api.savePicture).mock.calls[0][0].length).toBe(big);
      expect(byId("picture-error").hidden).toBe(true);
      expect(byId("toast").textContent).toBe("Picture saved");
    } finally {
      HTMLCanvasElement.prototype.toBlob = toBlob;
    }
  });

  it("a file that isn't a picture, or one that can't be decoded, shows the load error", async () => {
    await openPicture(new File(["hi"], "notes.txt", { type: "text/plain" }), "notes.txt", ctx());
    expect(byId("picture-error").textContent).toBe("This file isn't a picture the app can open.");
    expect(createImageBitmap).not.toHaveBeenCalled();
    vi.mocked(createImageBitmap).mockRejectedValueOnce(new Error("bad"));
    await openPicture(png("broken.png"), "broken.png", ctx());
    expect(byId("picture-error").textContent).toBe("This file isn't a picture the app can open.");
    expect(api.readPicture).not.toHaveBeenCalled();
    // A dropped file with no type is judged by its extension.
    await openPicture(new File([new Uint8Array([1])], "photo.JPG"), "photo.JPG", ctx());
    expect(api.readPicture).toHaveBeenCalledTimes(1);
  });

  it("a read error shows in the view and the original picture stays", async () => {
    vi.mocked(api.readPicture).mockRejectedValue("Windows can't read text in pictures on this PC.");
    await openPicture(png(), "a.png", ctx());
    expect(byId("picture-error").textContent).toBe("Windows can't read text in pictures on this PC.");
    expect(byId("picture-fallback").hidden).toBe(true);
    expect(statusText()).toBe("");
    expect(screen().some((c) => c.op === "drawImage")).toBe(true);
  });

  it("blank translations are not painted", async () => {
    vi.mocked(api.readPicture).mockResolvedValue(read(["One", "Two", "Three"]));
    vi.mocked(api.translateParagraphs).mockResolvedValue(["一", "  ", null]);
    await openPicture(png(), "a.png", ctx());
    expect(painted()).toEqual(["一"]);
    expect(patches()).toHaveLength(1);
  });

  it("each paragraph's text is clipped to its patch", async () => {
    // One token far wider than the box, which wrapping can't break.
    vi.mocked(api.translateParagraphs).mockResolvedValue(["x".repeat(500)]);
    await openPicture(png(), "a.png", ctx());
    const ops = screen().filter((c) => c.op !== "drawImage" && c.op !== "clearRect");
    const at = ops.findIndex((c) => c.op === "fillText");
    expect(ops.slice(at - 5, at + 2).map((c) => c.op)).toEqual(["fillRect", "save", "beginPath", "rect", "clip", "fillText", "restore"]);
    const patch = ops[at - 5].args;
    expect(ops[at - 2].args).toEqual(patch);
  });

  it("a skewed picture is painted rotated about its centre", async () => {
    vi.mocked(api.readPicture).mockResolvedValue(read(["Hello"], { angle: 5 }));
    await openPicture(png(), "a.png", ctx());
    const ops = screen().filter((c) => ["translate", "rotate"].includes(c.op));
    expect(ops.map((c) => [c.op, ...c.args])).toEqual([
      ["translate", 400, 300],
      ["rotate", (5 * Math.PI) / 180],
      ["translate", -400, -300],
    ]);
  });

  it("hold Space (or the button) paints the original", async () => {
    await openPicture(png(), "a.png", ctx());
    const button = byId<HTMLButtonElement>("picture-original");
    expect(button.textContent).toBe("Hold Space: original");
    calls = [];
    button.dispatchEvent(new Event("pointerdown"));
    expect(painted()).toEqual([]);
    expect(screen().some((c) => c.op === "drawImage")).toBe(true);
    expect(button.getAttribute("aria-pressed")).toBe("true");
    calls = [];
    button.dispatchEvent(new Event("pointerup"));
    expect(painted().join(" ")).toContain("T:Hello world");
    expect(button.getAttribute("aria-pressed")).toBe("false");
  });

  it("ctrl+enter saves picture text only once translation is complete", async () => {
    let finish: (t: (string | null)[]) => void = () => {};
    vi.mocked(api.readPicture).mockResolvedValue(read(["First", "Second"]));
    vi.mocked(api.translateParagraphs).mockReturnValue(new Promise((r) => (finish = r)));
    const done = openPicture(png(), "a.png", ctx());
    await flush();
    savePictureToHistory();
    expect(saved).toEqual([]);
    finish(["第一", null]);
    await done;
    savePictureToHistory();
    expect(saved).toEqual([
      { source_text: "First\n\nSecond", output: "第一\n\nSecond", source: "en", target: "zh-Hans", engine: "google-free", from_picture: true },
    ]);
  });

  it("settings saved while the picture is open: the new AI engine is named, saved, and the old one's results aren't reused", async () => {
    // As main.ts gives it: a getter over the settings that a Settings save replaces.
    let current: { picture_reader: string; picture_ai_engine: string | null } = { picture_reader: "ai", picture_ai_engine: null };
    const NO_AI = "Choose an AI engine for pictures in Settings › Pictures.";
    vi.mocked(api.aiPicture).mockImplementation(async (_jpeg, target) => {
      if (current.picture_ai_engine === null) throw NO_AI;
      return ai(target === "auto" ? "zh-Hans" : target, `${current.picture_ai_engine}:${target}`);
    });
    await openPicture(png(), "a.png", ctx({ settings: () => current }));
    expect(byId("picture-error").textContent).toBe(NO_AI);
    // Settings › Pictures › AI engine › Claude, saved over the picture; then a target change sends it again.
    current = { picture_reader: "ai", picture_ai_engine: "claude" };
    onSelectionChanged("google-free", "en-US", true);
    await flush();
    expect(api.aiPicture).toHaveBeenCalledTimes(2);
    expect(statusText()).toBe("Read and translated by Claude · Settings › Pictures");
    savePictureToHistory();
    expect(saved.at(-1)).toMatchObject({ engine: "claude", target: "en-US", from_picture: true });
    // Another AI engine: Claude's results for this picture are not reused, even for a target it already read.
    current = { picture_reader: "ai", picture_ai_engine: "openai:p1" };
    onSelectionChanged("google-free", "zh-Hans", true);
    await flush();
    onSelectionChanged("google-free", "en-US", true);
    await flush();
    expect(api.aiPicture).toHaveBeenCalledTimes(4);
    expect(painted().join(" ")).toContain("openai:p1:en-US");
    expect(statusText()).toBe("Read and translated by Vision · Settings › Pictures");
    savePictureToHistory();
    expect(saved.at(-1)).toMatchObject({ engine: "openai:p1", target: "en-US", from_picture: true });
    // The same engine again: its own results are reused.
    onSelectionChanged("google-free", "zh-Hans", true);
    await flush();
    expect(api.aiPicture).toHaveBeenCalledTimes(4);
  });

  it("in ai mode the history entry names the AI engine", async () => {
    await openPicture(png(), "a.png", aiCtx());
    savePictureToHistory();
    expect(saved).toEqual([{ source_text: "Hello", output: "你好", source: "en", target: "zh-Hans", engine: "claude", from_picture: true }]);
  });

  it("copy image, save and copy text", async () => {
    const write = vi.fn(async () => undefined);
    Object.defineProperty(navigator, "clipboard", { value: { write }, configurable: true });
    const items: unknown[] = [];
    globalThis.ClipboardItem = class {
      constructor(public data: Record<string, Blob>) {
        items.push(data);
      }
    } as unknown as typeof ClipboardItem;
    const buttons = () => ["picture-copy-image", "picture-save", "picture-copy-text"].map((id) => byId<HTMLButtonElement>(id));
    let finish: (t: (string | null)[]) => void = () => {};
    vi.mocked(api.translateParagraphs).mockReturnValue(new Promise((r) => (finish = r)));
    const done = openPicture(png(), "photo.jpg", ctx());
    await flush();
    expect(buttons().map((b) => b.disabled)).toEqual([true, true, true]);
    finish(["你好世界"]);
    await done;
    expect(buttons().map((b) => [b.textContent, b.disabled])).toEqual([["Copy image", false], ["Save", false], ["Copy text", false]]);

    byId("picture-copy-image").click();
    await flush();
    expect(write).toHaveBeenCalledTimes(1);
    expect(Object.keys(items[0] as object)).toEqual(["image/png"]);
    expect(byId("toast").textContent).toBe("Image copied");

    byId("picture-save").click();
    await flush();
    expect(api.savePicture).toHaveBeenCalledWith(expect.any(Uint8Array), "photo-translated.png");
    expect(byId("toast").textContent).toBe("Picture saved");

    byId("picture-copy-text").click();
    await flush();
    expect(api.copyMarkdown).toHaveBeenCalledWith("你好世界");
    expect(byId("toast").textContent).toBe("Text copied");
  });

  it("a failed save shows the backend's message once", async () => {
    await openPicture(png(), "a.png", ctx());
    vi.mocked(api.savePicture).mockRejectedValueOnce("Couldn't save the picture: Access is denied. (os error 5)");
    byId("picture-save").click();
    await flush();
    expect(byId("toast").textContent).toBe("Couldn't save the picture: Access is denied. (os error 5)");
    setLanguage("zh-Hans");
    try {
      vi.mocked(api.savePicture).mockRejectedValueOnce("无法保存图片：拒绝访问。 (os error 5)");
      byId("picture-save").click();
      await flush();
      expect(byId("toast").textContent).toBe("无法保存图片：拒绝访问。 (os error 5)");
    } finally {
      setLanguage("en");
    }
  });

  it("a cancelled save shows no toast; a pasted picture is saved as translated.png", async () => {
    vi.mocked(api.savePicture).mockResolvedValue(false);
    await openPicture(png(), null, ctx());
    byId("picture-save").click();
    await flush();
    expect(api.savePicture).toHaveBeenCalledWith(expect.any(Uint8Array), "translated.png");
    expect(byId("toast").hidden).toBe(true);
  });

  it("text and translations are never put in as HTML", async () => {
    vi.mocked(api.readPicture).mockResolvedValue(read(["<img src=x onerror=alert(1)>"]));
    vi.mocked(api.translateParagraphs).mockResolvedValue(["<b>bold</b>"]);
    await openPicture(png(), "a.png", ctx());
    expect(byId("picture").querySelector("img, b")).toBeNull();
  });
});

describe("picture view in Chinese", () => {
  beforeEach(() => setLanguage("zh-Hans"));
  afterEach(() => setLanguage("en"));

  it("shows 正在识别… and 正在翻译…, and Chinese toasts and errors", async () => {
    let finishRead: (r: ReadResult) => void = () => {};
    vi.mocked(api.readPicture).mockReturnValue(new Promise((r) => (finishRead = r)));
    const done = openPicture(png(), "a.png", ctx());
    await flush();
    expect(statusText()).toBe("正在识别…");
    finishRead(read(["Hello"]));
    await done;
    byId("picture-copy-text").click();
    await flush();
    expect(byId("toast").textContent).toBe("文字已复制");
  });

  it("no text, not a picture and the AI status line are Chinese", async () => {
    vi.mocked(api.readPicture).mockResolvedValue(read([]));
    await openPicture(png(), "a.png", ctx());
    expect(statusText()).toBe("图片中没有找到文字");
    await openPicture(new Blob(["x"], { type: "text/plain" }), "a.txt", ctx());
    expect(byId("picture-error").textContent).toBe("这个文件不是本应用能打开的图片。");
    await openPicture(png(), "a.png", aiCtx());
    expect(statusText()).toBe("由 Claude 识别并翻译 · 设置 › 图片");
  });

  it("an open picture's status follows a language switch", async () => {
    let finishRead: (r: ReadResult) => void = () => {};
    vi.mocked(api.readPicture).mockReturnValue(new Promise((r) => (finishRead = r)));
    const done = openPicture(png(), "a.png", ctx());
    await flush();
    expect(statusText()).toBe("正在识别…");
    setLanguage("en");
    refreshPictureText();
    expect(statusText()).toBe("Reading…");
    finishRead(read([]));
    await done;
    expect(statusText()).toBe("No text found in this picture");
  });
});
