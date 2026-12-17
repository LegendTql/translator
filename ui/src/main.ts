// Wiring: holds the state, runs effects, renders, handles shortcuts. Logic lives in state.ts / render.ts.
// Fonts are bundled (CSP is default-src 'self'), never fetched.
import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/jetbrains-mono/400.css";
// Formula styles and fonts (render.ts), bundled the same way.
import "katex/dist/katex.min.css";
import { getCurrentWindow } from "@tauri-apps/api/window";
import * as api from "./api";
import { acceptClip } from "./clipboard";
import { attachJump, type Jump } from "./jump";
import { applyStaticText, asLanguage, currentLanguage, hasKey, languageName, setLanguage, t } from "./i18n";
import { copyPayloads, renderMarkdown } from "./render";
import { isHelpOpen, openHelp } from "./help-view";
import { isHistoryOpen, openHistory } from "./history-view";
import { closePicture, holdOriginal, isPictureOpen, onSelectionChanged, openPicture, pictureTarget, refreshPictureText, savePictureToHistory } from "./picture-view";
import { isSettingsOpen, openSettings, syncClipboardWatch } from "./settings-view";
import { initial, noEngineText, statusText, update, type Effect, type Event, type State } from "./state";
import { applyLayout, revealWithTheme } from "./theme";
import { showToast } from "./toast";

const STREAM_RENDER_MS = 100;

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const el = {
  status: $<HTMLSpanElement>("status"),
  hint: $<HTMLSpanElement>("status-hint"),
  busy: $<HTMLSpanElement>("busy"),
  target: $<HTMLSelectElement>("target"),
  engine: $<HTMLSelectElement>("engine"),
  openImage: $<HTMLButtonElement>("open-image"),
  imageFile: $<HTMLInputElement>("image-file"),
  picture: $<HTMLElement>("picture"),
  history: $<HTMLButtonElement>("history"),
  help: $<HTMLButtonElement>("help"),
  settings: $<HTMLButtonElement>("settings"),
  minimize: $<HTMLButtonElement>("minimize"),
  close: $<HTMLButtonElement>("close"),
  input: $<HTMLTextAreaElement>("input"),
  mirror: $<HTMLDivElement>("input-mirror"),
  output: $<HTMLDivElement>("output"),
  viewRendered: $<HTMLButtonElement>("view-rendered"),
  viewMarkdown: $<HTMLButtonElement>("view-markdown"),
  copy: $<HTMLButtonElement>("copy"),
  copyFormatted: $<HTMLButtonElement>("copy-formatted"),
  layout: $<HTMLButtonElement>("layout"),
  clipWatch: $<HTMLButtonElement>("clip-watch"),
  error: $<HTMLDivElement>("error"),
  truncated: $<HTMLDivElement>("truncated"),
  notices: $<HTMLUListElement>("notices"),
  stack: $<HTMLElement>("stack"),
  splitter: $<HTMLDivElement>("splitter"),
};

let state: State = initial([], "");
let langs: api.Languages = { sources: [], targets: [] };
let debounceMs = 700;
let debounceTimer: ReturnType<typeof setTimeout> | undefined;
let jump: Jump | null = null;
// What the picture view needs from the saved settings and the engine list.
let pictureSettings: Pick<api.Settings, "picture_reader" | "picture_ai_engine"> = { picture_reader: "windows", picture_ai_engine: null };
const engineNames = new Map<string, string>();

function dispatch(e: Event): void {
  const [next, effects] = update(state, e);
  state = next;
  effects.forEach(run);
  render();
}

function run(fx: Effect): void {
  const fail = (err: unknown) => console.error(`${fx.type} failed:`, err);
  switch (fx.type) {
    case "scheduleDebounce":
      clearTimeout(debounceTimer);
      debounceTimer = setTimeout(() => dispatch({ type: "debounceFired" }), debounceMs);
      return;
    case "cancelDebounce":
      clearTimeout(debounceTimer);
      return;
    case "detect":
      api.detect(fx.text).then((detection) => {
        if (state.text === fx.text) dispatch({ type: "detected", detection });
      }, fail);
      return;
    case "resolve":
      api.resolve(fx.source).then((target) => dispatch({ type: "resolved", target, source: fx.source, text: fx.text }), fail);
      return;
    case "translate": {
      const error = (message: string) => dispatch({ type: "translation", seq: fx.seq, update: { kind: "error", message } });
      if (!fx.engine) return error(noEngineText());
      api.translate(fx.seq, fx.engine, fx.text, fx.source, fx.target).catch((err) => error(String(err)));
      return;
    }
    case "cancel":
      api.cancel().catch(fail);
      return;
    case "saveLastEngine":
      api.setLastEngine(fx.engine).catch(fail);
      return;
    case "focusInput":
      clearInputText();
      return;
    case "copy":
      void copyOutput(el.copy, false, fx.markdown);
      return;
    case "saveHistory":
      api.saveHistory(fx.entry).then(
        () => showToast(t("main.savedToHistory")),
        (err) => showToast(t("main.saveHistoryFailed", { error: String(err) })),
      );
      return;
  }
}

// ---- Rendering ----

// Language names follow the interface language; the backend's English name is the fallback.
const langName = (code: string) => languageName(code, langs.sources.find((l) => l.code === code)?.name ?? code);
const targetName = (tag: string) => languageName(tag, langs.targets.find((l) => l.tag === tag)?.name ?? tag);

// Short badge labels by base language; others show their code.
const SHORT: Record<string, string> = { en: "EN", zh: "中文" };
const short = (base: string) => SHORT[base] ?? base.toUpperCase();

/** The pill text, e.g. "EN → 中文", "中文 → EN · manual" or "? → EN". Empty when statusText is. */
function badgeText(): string {
  if (state.target === null) return "";
  const target = short(langs.targets.find((t) => t.tag === state.target)?.base ?? state.target.split("-")[0]);
  const manual = state.sourceManual && state.source?.kind === "lang" ? state.source.lang : null;
  const from = manual ?? state.detection?.top;
  return `${from ? short(from) : "?"} → ${target}${manual ? t("main.manual") : ""}`;
}

/** The muted line next to the badge: how the source was found. Hidden when narrow. */
function hintText(status: string): string {
  if (status === "") return "";
  const parts: string[] = [];
  if (!state.sourceManual) parts.push(t(state.detection?.top ? "main.autoDetected" : "main.notRecognized"));
  return parts.join(" · ");
}

function render(): void {
  // The badge describes the text view, so it rests while a picture is open; the target menu shows the picture's.
  const picture = isPictureOpen();
  const status = picture ? "" : statusText(state, { lang: langName, target: targetName });
  el.status.hidden = status === "";
  el.status.textContent = status === "" ? "" : badgeText();
  el.status.title = status;
  el.status.setAttribute("aria-label", status);
  el.hint.textContent = hintText(status);
  el.hint.hidden = el.hint.textContent === "";
  // Its own element, so it stays visible when the hint is hidden at narrow widths.
  el.busy.hidden = !state.busy || picture;
  el.target.value = (picture ? pictureTarget() : state.target) ?? "";
  el.engine.value = state.engine;
  el.viewRendered.setAttribute("aria-pressed", String(state.view === "rendered"));
  el.viewMarkdown.setAttribute("aria-pressed", String(state.view === "markdown"));
  const noOutput = state.output === "" || !state.engine;
  el.copy.disabled = noOutput;
  el.copyFormatted.disabled = noOutput;
  el.error.hidden = state.error === null || !state.engine;
  el.error.textContent = state.error ?? "";
  el.truncated.hidden = !state.truncated;
  el.notices.replaceChildren(...state.notices.map((n) => Object.assign(document.createElement("li"), { textContent: n })));
  renderOutput();
}

// While streaming, the output is re-rendered at most every STREAM_RENDER_MS.
let paintedKey: string | null = null;
let lastPaint = 0;
let paintTimer: ReturnType<typeof setTimeout> | undefined;

function renderOutput(): void {
  const key = `${state.engine ? "" : "none"}|${state.view}|${state.output}`;
  if (key === paintedKey) return;
  const wait = state.busy ? lastPaint + STREAM_RENDER_MS - performance.now() : 0;
  if (wait > 0) {
    paintTimer ??= setTimeout(() => {
      paintTimer = undefined;
      renderOutput();
    }, wait);
    return;
  }
  clearTimeout(paintTimer);
  paintTimer = undefined;
  paintedKey = key;
  lastPaint = performance.now();
  el.output.classList.toggle("placeholder", !state.engine);
  if (!state.engine) {
    el.output.textContent = noEngineText();
  } else if (state.view === "markdown") {
    const pre = document.createElement("pre");
    pre.className = "raw";
    pre.textContent = state.output;
    el.output.replaceChildren(pre);
  } else {
    el.output.innerHTML = renderMarkdown(state.output);
  }
  // A new translation, a streamed chunk or a view switch: the old highlights and alignment are gone.
  jump?.outputChanged();
}

// ---- Splitter: the input's share of the stack, kept in localStorage per layout ----

const SPLIT_OLD_KEY = "translator.split";
const SPLIT_MIN = 20;
const SPLIT_MAX = 70;
const SPLIT_STEP = 5;

// Below 760 px `side` is drawn stacked (styles.css), so the splitter follows what is drawn.
const narrow = window.matchMedia?.("(max-width: 760px)");
const isSide = () => document.documentElement.getAttribute("data-layout") === "side" && !narrow?.matches;
const splitKey = () => (isSide() ? "translator.split.side" : "translator.split.stacked");
const splitDefault = () => (isSide() ? 50 : 35);

function setSplit(pct: number, persist: boolean): void {
  const v = Math.round(Math.min(SPLIT_MAX, Math.max(SPLIT_MIN, Number.isFinite(pct) ? pct : splitDefault())));
  el.stack.style.setProperty("--split", `${v}%`);
  el.splitter.setAttribute("aria-valuenow", String(v));
  if (!persist) return;
  try {
    localStorage.setItem(splitKey(), String(v));
  } catch (err) {
    console.error("saving the split failed:", err);
  }
}

/** The single pre-layout key becomes the stacked one. */
function migrateSplit(): void {
  try {
    const old = localStorage.getItem(SPLIT_OLD_KEY);
    if (old === null) return;
    if (localStorage.getItem("translator.split.stacked") === null) localStorage.setItem("translator.split.stacked", old);
    localStorage.removeItem(SPLIT_OLD_KEY);
  } catch {
    // Storage unavailable: nothing to migrate.
  }
}

/** Orientation and position for the layout that is drawn now. */
function syncSplitter(): void {
  el.splitter.setAttribute("aria-orientation", isSide() ? "vertical" : "horizontal");
  let stored: string | null = null;
  try {
    stored = localStorage.getItem(splitKey());
  } catch {
    // Storage unavailable: use the default.
  }
  setSplit(stored === null ? splitDefault() : Number(stored), false);
}

function wireSplitter(): void {
  const s = el.splitter;
  let dragging = false;
  const share = (e: PointerEvent) => {
    const r = el.stack.getBoundingClientRect();
    const [pos, start, size] = isSide() ? [e.clientX, r.left, r.width] : [e.clientY, r.top, r.height];
    return size > 0 ? ((pos - start) / size) * 100 : splitDefault();
  };
  s.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    dragging = true;
    s.setPointerCapture?.(e.pointerId);
    e.preventDefault();
  });
  s.addEventListener("pointermove", (e) => {
    if (dragging) setSplit(share(e), false);
  });
  const end = (e: PointerEvent) => {
    if (!dragging) return;
    dragging = false;
    setSplit(share(e), true);
  };
  s.addEventListener("pointerup", end);
  s.addEventListener("pointercancel", end);
  s.addEventListener("keydown", (e) => {
    const [less, more] = isSide() ? ["ArrowLeft", "ArrowRight"] : ["ArrowUp", "ArrowDown"];
    const d = e.key === less ? -SPLIT_STEP : e.key === more ? SPLIT_STEP : undefined;
    if (d === undefined) return;
    e.preventDefault();
    setSplit(Number(s.getAttribute("aria-valuenow")) + d, true);
  });
  // The layout changes from the footer button and from the Settings preview (data-layout), and the
  // window crosses 760 px.
  new MutationObserver(syncSplitter).observe(document.documentElement, { attributes: true, attributeFilter: ["data-layout"] });
  narrow?.addEventListener("change", syncSplitter);
}

// ---- Layout toggle: switches at once, then saves the settings with only `layout` changed ----

async function toggleLayout(): Promise<void> {
  const root = document.documentElement;
  const before = root.getAttribute("data-layout") === "side" ? "side" : "stacked";
  const next = before === "side" ? "stacked" : "side";
  applyLayout(next);
  try {
    const { keys_set: _keys, shortcut_error: _err, ui_language_resolved: _lang, ...saved } = await api.getSettings();
    await api.saveSettings({ ...saved, layout: next });
  } catch (err) {
    console.error("saving the layout failed:", err);
    applyLayout(before);
  }
}

// ---- Clipboard translation: the footer marker, and text copied in other apps ----

let clipOn = false;
let clipShortcut = "";

function setClipMarker(on: boolean, shortcut = clipShortcut): void {
  clipOn = on;
  clipShortcut = shortcut;
  el.clipWatch.setAttribute("aria-pressed", String(on));
  el.clipWatch.textContent = t(on ? "clip.on" : "clip.off");
  el.clipWatch.title = shortcut
    ? t(on ? "clip.titleOnShortcut" : "clip.titleOffShortcut", { shortcut })
    : t(on ? "clip.titleOn" : "clip.titleOff");
}

// A failed toggle shows briefly on the marker's title (the error never contains clipboard text).
let clipErrorTimer: ReturnType<typeof setTimeout> | undefined;
function flashClipError(err: unknown): void {
  console.error("clipboard toggle failed:", err);
  el.clipWatch.title = t("clip.toggleFailed", { error: String(err) });
  clearTimeout(clipErrorTimer);
  clipErrorTimer = setTimeout(() => setClipMarker(clipOn), 3000);
}

// The window is never raised or focused for these; the translation starts at once and is not auto-copied.
function onClipboardText(text: string): void {
  if (text.trim() === "" || !acceptClip(text, { focused: document.hasFocus(), input: el.input.value })) return;
  jump?.clear();
  el.input.value = text;
  dispatch({ type: "clipboardText", text });
}

// ---- Actions ----

/** Shows a history entry in the window as if it had just been translated; nothing is translated or saved. */
export function restoreEntry(entry: api.HistoryEntry): void {
  closePicture();
  el.input.value = entry.source_text;
  jump?.clear();
  dispatch({ type: "restore", entry });
}

/** Ctrl+L: empties the input as an edit, so Ctrl+Z brings the text back. The input event it fires clears
 *  the state as a blank input does (and the quick jump highlight). */
function clearInputText(): void {
  const t = el.input;
  t.focus();
  if (t.value === "") return;
  t.select();
  // Deprecated, but the only way to change a textarea through its undo stack.
  const edited = typeof document.execCommand === "function" && document.execCommand("insertText", false, "");
  if (!edited || t.value !== "") {
    t.value = "";
    t.dispatchEvent(new Event("input", { bubbles: true }));
  }
}

// The buttons and shortcuts. A copy made while streaming is the user's: that request's auto-copy is skipped.
async function copy(button: HTMLButtonElement, formatted: boolean): Promise<void> {
  if (state.output === "" || !state.engine) return;
  dispatch({ type: "manualCopy" });
  await copyOutput(button, formatted, state.output);
}

// Shared by the shortcuts, the buttons and auto-copy.
async function copyOutput(button: HTMLButtonElement, formatted: boolean, output: string): Promise<void> {
  const { markdown, html } = copyPayloads(output);
  try {
    await (formatted ? api.copyFormatted(html, markdown) : api.copyMarkdown(markdown));
    flashCopied(button);
  } catch (err) {
    console.error("copy failed:", err);
  }
}

// The label comes back from the button's data-i18n key, so a second copy within 1 s doesn't restore "Copied"
// and a language switch meanwhile restores the new language's label.
const copiedTimers = new Map<HTMLButtonElement, ReturnType<typeof setTimeout>>();
function flashCopied(button: HTMLButtonElement): void {
  clearTimeout(copiedTimers.get(button));
  button.textContent = t("main.copied");
  const label = button.dataset.i18n ?? "";
  copiedTimers.set(button, setTimeout(() => (button.textContent = hasKey(label) ? t(label) : ""), 1000));
}

// A closed page gives focus back to the picture when one is open, else to the input.
const refocus = () => (isPictureOpen() ? el.picture.focus() : el.input.focus());

const settings = () => {
  if (pageOpen()) return Promise.resolve();
  return openSettings({ onSaved: refreshEngines })
    .catch((err) => console.error("settings failed:", err))
    .finally(refocus);
};

const history = () => {
  if (pageOpen()) return Promise.resolve();
  return openHistory({ onOpen: restoreEntry })
    .catch((err) => console.error("history failed:", err))
    .finally(refocus);
};

const help = () => {
  if (pageOpen()) return Promise.resolve();
  return openHelp({ clipboardShortcut: clipShortcut })
    .catch((err) => console.error("help failed:", err))
    .finally(refocus);
};

// ---- Pictures: a mode over the text view (picture-view.ts), not a page; pages open over it ----

function showPicture(blob: Blob, name: string | null): void {
  void openPicture(blob, name, {
    // Read live: Settings can be saved while the picture is open.
    settings: () => pictureSettings,
    engineName: (id) => engineNames.get(id) ?? id,
    engine: state.engine,
    target: state.target,
    targetManual: state.targetManual,
    saveHistory: (entry) => run({ type: "saveHistory", entry }),
    changed: render,
  });
}

function hidePicture(): void {
  closePicture();
  el.input.focus();
}

const openImageDialog = () => {
  if (!pageOpen()) el.imageFile.click();
};

/** An image on the clipboard with no plain text (an HTML fragment alone doesn't count). */
function pastedPicture(data: DataTransfer): File | null {
  if (Array.from(data.types ?? []).includes("text/plain")) return null;
  return Array.from(data.files ?? []).find((f) => f.type.startsWith("image/")) ?? null;
}

// The engine changed (Ctrl+E, the menu, a Settings save): it is also the open picture's engine. True when a picture is open.
const engineToPicture = (): boolean => {
  if (!isPictureOpen()) return false;
  onSelectionChanged(state.engine, null, false);
  return true;
};

// Keys typed into a control are the control's.
const typing = (t: EventTarget | null) =>
  t instanceof HTMLElement && (t.matches("input, select, textarea") || t.isContentEditable);

/** Only one page (Settings, History, Help) is open at a time; the main window's shortcuts rest while it is. */
const pageOpen = (): boolean => isSettingsOpen() || isHistoryOpen() || isHelpOpen();

function onKey(e: KeyboardEvent): void {
  // F1 has no Ctrl, so it is handled before the Ctrl-only shortcuts.
  if (e.key === "F1" && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey && !e.isComposing) {
    e.preventDefault();
    if (!pageOpen()) void help();
    return;
  }
  // The picture's keys. An Esc a page already handled (defaultPrevented) closed only that page.
  if (isPictureOpen() && !pageOpen() && !e.ctrlKey && !e.altKey && !e.metaKey && !e.isComposing && !typing(e.target)) {
    if (e.key === "Escape" && !e.defaultPrevented) {
      e.preventDefault();
      hidePicture();
      return;
    }
    if (e.key === " ") {
      e.preventDefault();
      holdOriginal(true);
      return;
    }
  }
  if (!e.ctrlKey || e.isComposing || pageOpen()) return;
  const k = e.key.toLowerCase();
  const isC = k === "c" || e.code === "KeyC";
  const act = (f: () => void) => {
    e.preventDefault();
    f();
  };
  // Text-view shortcuts do nothing while a picture is open.
  const textOnly = (f: () => void) => act(() => isPictureOpen() || f());
  if (k === "enter") act(() => (isPictureOpen() ? savePictureToHistory() : dispatch({ type: "translateNow", save: true })));
  else if (e.shiftKey && !e.altKey && isC) textOnly(() => void copy(el.copy, false));
  else if (e.altKey && !e.shiftKey && isC) textOnly(() => void copy(el.copyFormatted, true));
  else if (e.shiftKey || e.altKey) return;
  else if (k === "h") act(() => void history());
  else if (k === "o") act(openImageDialog);
  else if (k === "l") textOnly(() => dispatch({ type: "clearInput" }));
  else if (k === "d") textOnly(() => dispatch({ type: "cycleSource" }));
  else if (k === "m") textOnly(() => dispatch({ type: "toggleView" }));
  else if (k === "e") act(() => (dispatch({ type: "cycleEngine" }), engineToPicture()));
  else if (k === ",") act(() => void settings());
}

// Releasing Space ends the hold, wherever the key went (a hold never sticks).
function onKeyUp(e: KeyboardEvent): void {
  if (e.key !== " " || !isPictureOpen()) return;
  holdOriginal(false);
  if (!pageOpen() && !typing(e.target)) e.preventDefault();
}

// ---- Frameless window: the header is the drag region (index.html); Tauri's drag script also
// toggles maximise on a double-click there, so there is no handler for that here. ----

function wireWindow(): void {
  const win = getCurrentWindow();
  const fail = (what: string) => (err: unknown) => console.error(`${what} failed:`, err);
  el.minimize.addEventListener("click", () => void win.minimize().catch(fail("minimize")));
  el.close.addEventListener("click", () => void win.close().catch(fail("close")));
  // Maximised: the card drops its margin and corners (styles.css).
  const syncMaximized = () =>
    win.isMaximized().then((max) => document.documentElement.toggleAttribute("data-maximized", max), fail("isMaximized"));
  void syncMaximized();
  win.onResized(syncMaximized).catch(fail("resize listener"));
  // Resizing: the strips on the card's edges and corners (index.html), hidden while maximised.
  for (const handle of document.querySelectorAll<HTMLElement>(".resize [data-dir]")) {
    handle.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      const dir = handle.dataset.dir as Parameters<typeof win.startResizeDragging>[0];
      void win.startResizeDragging(dir).catch(fail("resize"));
    });
  }
  win.onFocusChanged(({ payload }) => payload && focusInput()).catch(fail("focus listener"));
}

// The cursor goes to the input whenever the window is activated (the picture, while one is open); the selection is kept.
function focusInput(): void {
  if (!pageOpen()) refocus();
}

function wire(): void {
  migrateSplit();
  syncSplitter();
  wireSplitter();
  wireWindow();
  // Quick jump between input and output, in the Rendered view only; Esc is the sheet's while it is open.
  jump = attachJump({
    input: el.input,
    mirror: el.mirror,
    output: el.output,
    enabled: () => state.view === "rendered" && state.engine !== "" && state.output !== "",
    blocked: pageOpen,
  });
  // `replacedAll` must be read before the edit: does the selection cover the whole non-empty value?
  let replacedAll = false;
  el.input.addEventListener("beforeinput", () => {
    const t = el.input;
    replacedAll = t.value !== "" && t.selectionStart === 0 && t.selectionEnd === t.value.length;
  });
  el.input.addEventListener("input", () => {
    dispatch({ type: "input", text: el.input.value, replacedAll });
    replacedAll = false;
  });
  // With a picture open the target menu is the picture's; the engine is shared with the text view.
  // A pick hands focus back to the picture, so Space and Esc are its keys again, not the menu's.
  el.target.addEventListener("change", () => {
    if (!isPictureOpen()) return dispatch({ type: "pickTarget", target: el.target.value });
    onSelectionChanged(state.engine, el.target.value, true);
    refocus();
  });
  el.engine.addEventListener("change", () => {
    dispatch({ type: "pickEngine", engine: el.engine.value });
    if (engineToPicture()) refocus();
  });
  el.openImage.addEventListener("click", openImageDialog);
  el.imageFile.addEventListener("change", () => {
    const file = el.imageFile.files?.[0];
    // Cleared, so choosing the same file again still fires `change`.
    el.imageFile.value = "";
    if (file) showPicture(file, file.name);
  });
  window.addEventListener("paste", (e) => {
    if (pageOpen() || !e.clipboardData) return;
    const file = pastedPicture(e.clipboardData);
    if (!file) return;
    e.preventDefault();
    showPicture(file, null);
  });
  // Tauri's own file drop is off (tauri.conf.json dragDropEnabled), so the page gets the dropped file.
  window.addEventListener("dragover", (e) => {
    if (Array.from(e.dataTransfer?.types ?? []).includes("Files")) e.preventDefault();
  });
  window.addEventListener("drop", (e) => {
    const file = e.dataTransfer?.files?.[0];
    if (!file) return;
    e.preventDefault();
    if (!pageOpen()) showPicture(file, file.name);
  });
  el.history.addEventListener("click", () => void history());
  el.help.addEventListener("click", () => void help());
  el.settings.addEventListener("click", () => void settings());
  el.viewRendered.addEventListener("click", () => state.view !== "rendered" && dispatch({ type: "toggleView" }));
  el.viewMarkdown.addEventListener("click", () => state.view !== "markdown" && dispatch({ type: "toggleView" }));
  el.layout.addEventListener("click", () => void toggleLayout());
  el.clipWatch.addEventListener("click", () => api.setClipboardWatch(!clipOn).catch(flashClipError));
  el.copy.addEventListener("click", () => void copy(el.copy, false));
  el.copyFormatted.addEventListener("click", () => void copy(el.copyFormatted, true));
  // Middle-click (auxclick) too: otherwise the webview would open the link itself.
  const openLink = (e: MouseEvent) => {
    const a = (e.target as Element).closest("a[data-external]");
    if (!a) return;
    e.preventDefault();
    const href = a.getAttribute("href");
    if (href) api.openExternal(href).catch((err) => console.error("open link failed:", err));
  };
  el.output.addEventListener("click", openLink);
  el.output.addEventListener("auxclick", openLink);
  // Ctrl+C (or the context menu) on an output selection.
  el.output.addEventListener("copy", () => dispatch({ type: "manualCopy" }));
  window.addEventListener("keydown", onKey);
  window.addEventListener("keyup", onKeyUp);
  window.addEventListener("blur", () => holdOriginal(false));
  window.addEventListener("focus", focusInput);
}

const usable = (e: api.EngineInfo) => e.hasKey || !e.needsKey;

function initialEngine(s: api.Settings, engines: api.EngineInfo[]): string {
  const preferred = s.last_engine ?? s.default_engine;
  const ok = engines.filter(usable);
  return (ok.find((e) => e.id === preferred) ?? ok[0])?.id ?? "";
}

const option = (value: string, text: string, disabled = false) =>
  Object.assign(document.createElement("option"), { value, textContent: text, disabled });

/** The target menu (also the picture's): index.html's hidden placeholder, then every target by name. */
function fillTargets(): void {
  const placeholder = el.target.querySelector('option[value=""]');
  el.target.replaceChildren(...(placeholder ? [placeholder] : []), ...langs.targets.map((l) => option(l.tag, targetName(l.tag))));
}

function fillEngines(engines: api.EngineInfo[]): void {
  engineNames.clear();
  for (const e of engines) engineNames.set(e.id, e.name);
  // replaceChildren resets the selection; render() (via the dispatch that follows) restores state.engine.
  el.engine.replaceChildren(...engines.map((e) => option(e.id, usable(e) ? e.name : t("main.engineNoKey", { name: e.name }), !usable(e))));
}

// After settings or keys changed: reload engines and debounce, keep the current engine if still usable.
async function refreshEngines(): Promise<void> {
  const [settingsDto, engines] = await Promise.all([api.getSettings(), api.listEngines()]);
  // The engine names below come from the backend, which switched language with the save.
  if (asLanguage(settingsDto.ui_language_resolved) !== currentLanguage()) switchLanguage(settingsDto.ui_language_resolved);
  debounceMs = settingsDto.debounce_ms;
  pictureSettings = settingsDto;
  dispatch({ type: "settingsChanged", autoCopy: settingsDto.auto_copy });
  // Saving emits no clipboard-watch event, so the marker follows the saved value here.
  setClipMarker(settingsDto.clipboard_watch, settingsDto.clipboard_shortcut);
  fillEngines(engines);
  const ok = engines.filter(usable).map((e) => e.id);
  dispatch({ type: "enginesChanged", engines: ok, engine: ok.includes(state.engine) ? state.engine : (ok[0] ?? "") });
  // The open picture follows when its engine was dropped.
  engineToPicture();
}

/** The interface language from the saved settings, put into the page's own text. */
function applyLanguage(resolved: string | undefined): void {
  setLanguage(asLanguage(resolved));
  applyStaticText();
}

/** A save changed the interface language: everything drawn in the old one is drawn again, without a reload.
 *  (applyStaticText also put index.html's text back on the clipboard marker, which setClipMarker redraws.) */
function switchLanguage(resolved: string | undefined): void {
  applyLanguage(resolved);
  fillTargets();
  setClipMarker(clipOn);
  refreshPictureText();
  // The no-engine placeholder is painted once per output; paint it again.
  paintedKey = null;
  render();
}

async function start(): Promise<void> {
  // First: the card is hidden (data-loading) until the saved theme and language are applied, so it never
  // flashes the defaults.
  const saved = api.getSettings().then((dto) => (applyLanguage(dto.ui_language_resolved), dto));
  revealWithTheme(saved).catch((err) => console.error("applying the theme failed:", err));
  wire();
  await api.onTranslation((seq, u) => dispatch({ type: "translation", seq, update: u }));
  await api.onClipboardWatch(({ on }) => {
    setClipMarker(on);
    syncClipboardWatch(on);
    showToast(t(on ? "clip.toastOn" : "clip.toastOff"));
  });
  const [settingsDto, languages, engines] = await Promise.all([saved, api.listLanguages(), api.listEngines()]);
  langs = languages;
  debounceMs = settingsDto.debounce_ms;
  pictureSettings = settingsDto;
  setClipMarker(settingsDto.clipboard_watch, settingsDto.clipboard_shortcut);
  fillTargets();
  fillEngines(engines);
  state = initial(engines.filter(usable).map((e) => e.id), initialEngine(settingsDto, engines), settingsDto.auto_copy);
  // Text pasted while the calls above were in flight went into the state just replaced.
  if (el.input.value.trim() !== "") {
    dispatch({ type: "input", text: el.input.value, replacedAll: true });
    dispatch({ type: "translateNow" });
  }
  // Last: a clip delivered earlier would be re-dispatched above as typed text, and then auto-copied.
  await api.onClipboardText(onClipboardText);
  render();
  el.input.focus();
}

start().catch((err) => {
  console.error("startup failed:", err);
  el.output.textContent = t("main.startupFailed", { error: String(err) });
});
