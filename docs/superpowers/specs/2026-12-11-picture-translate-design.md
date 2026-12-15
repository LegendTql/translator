# Picture translate — design

## Intent

The user wants to give the app a picture, either a screenshot or a photo, and get the text in it
translated the way Google Translate's image mode does it: the same picture comes back with the
translation painted over the original text, in place. It must stay free by default, like the
rest of the app: no key, and the picture does not leave the PC unless the user chooses an AI
engine.

## Goals

### Getting a picture in
- **Ctrl+V** in the main window, when the clipboard holds an image and no plain text, opens
  the picture. An HTML fragment, which a browser adds when copying an image, doesn't count as
  text. A Win+Shift+S screenshot followed by Ctrl+V is the screenshot path.
- **Dragging an image file** onto the window opens it.
- **An "Open image" button** in the header, next to History, and **Ctrl+O**, open a file
  dialog.
- **Formats:** PNG, JPEG, BMP, GIF (first frame), WebP. A file over 20 MB, or a format that
  can't be decoded, shows an error in the image view; nothing else changes.

### The image view (the diagram the user approved)
```
┌ Translator · Image ───────────────────── [Esc] ┐
│  ┌──────────────────────────────────────────┐  │
│  │  设置                          ✕         │  │
│  │  ─────────────────────────────           │  │
│  │  自动检测语言并翻译成中文。              │  │
│  │  [ 保存 ]   [ 取消 ]                     │  │
│  └──────────────────────────────────────────┘  │
│  [Hold Space: original]  [Copy image] [Save]   │
│  [Copy text]                                   │
└────────────────────────────────────────────────┘
```
- The picture is scaled to fit the window, never enlarged past 100%.
- **Esc** goes back to the text view, with the input and output as they were.
- **Translated text** is painted over each paragraph of the original:
  - a patch in the surrounding background colour covers the original text;
  - the translation is written in a colour that contrasts with the patch;
  - the font shrinks until the translation fits the paragraph's box.
- **Hold Space** (or hold the button) shows the original picture; release it to go back.
- **Copy image** puts the translated picture on the clipboard as an image, at the picture's
  full resolution, not the scaled view.
- **Save** writes it as a PNG through a save dialog. The suggested name is
  `<original name>-translated.png`, or `translated.png` for a pasted picture.
- **Copy text** copies the translations as plain text, one paragraph per block, in reading
  order: top to bottom, then left to right.
- **Ctrl+Enter** saves the result to History, as for typed text, with the same "Saved to
  history" toast. It only works once the translation is complete.
  - The **source** is the recognised text: paragraphs in reading order, separated by blank
    lines.
  - The **output** is the translation, in the same order.
  - The entry also keeps the **engine and target** used. In AI mode, the engine is the AI
    engine.
  - The **picture itself is not saved.** Save is for that.
  - The entry is **marked as coming from a picture**, with a small picture icon in its History
    row. Opening it shows the text in the normal text view, like any other entry, without
    translating again.
  - Saving the same text and target twice updates the one entry, as today.
- **A status line** shows "Reading…", then "Translating…", then nothing on success. On an
  error it shows the error, with the original picture still visible.
- **Changing engine or target** (Ctrl+E, the engine and target menus):
  - **Windows mode:** translates the same picture again with the new choice, without
    re-reading it.
  - **AI mode:** a target change sends the picture to the AI again, with the new target.
    Results already received for this picture are reused when switching back to an earlier
    target. Ctrl+E and the engine menu still choose the engine for typed text, but don't
    change who reads and translates the picture. The status line names that AI engine
    ("Read and translated by Claude · Settings › Pictures").
- **A picture with no text found** shows "No text found in this picture".

### Two ways to read the picture (setting: Settings › Pictures › "Read text with")
- **Windows (free), the default.**
  - The Windows built-in reader (`Windows.Media.Ocr`) finds the text lines and their boxes,
    on the PC.
  - Lines are grouped into paragraphs. The language direction is chosen as for typed text:
    the existing detection and pair rules.
  - The paragraphs are translated with the current engine, which is Google Translate (free)
    by default.
  - Only the text read from the picture goes to the translation engine.
  - English and Chinese pictures must both be read without the user choosing a language. If
    Windows lacks the Chinese reading language, the image view says so and how to add it:
    Settings › Time & language › Language › add Chinese (Simplified). Pictures with English
    text still work.
- **AI.**
  - The picture goes to an AI engine that can read images: Claude, or an OpenAI-compatible
    profile whose model accepts images.
  - In one request, the engine returns each paragraph's box, its original text and its
    translation. Targets follow the pair rules, which are put into the prompt.
  - Boxes from an AI are approximate, so placement can be rougher than in Windows mode. Hold
    Space is the check.
  - Choosing AI mode needs an AI engine with a key. The setting picks which AI engine reads
    pictures, independently of the engine used for typed text.
  - Whether a model accepts images is learned from the provider's reply. There's no
    per-profile flag. If the engine rejects images, the error says so.
  - **If AI mode fails** (no key, the model rejects images, network error), the error is shown
    with a **"Read with Windows instead"** button. AI mode never falls back to Windows on its
    own, and Windows mode never falls back to AI.

### Privacy and storage
- **Pictures are never logged.**
- **Pictures are never written to disk** except by Save.
- **The picture itself is never stored in History.** Ctrl+Enter stores only its text and
  translation.
- **In Windows mode,** only the recognised text leaves the PC, sent to the chosen
  translation engine.
- **In AI mode,** the picture is sent to the chosen AI engine. Settings states this next to
  the option.

## Non-goals
- **A built-in screen-capture shortcut.** Win+Shift+S and Ctrl+V cover it; a dedicated
  capture is a possible later addition.
- **Translating images automatically when the clipboard watcher is on.** The watcher stays
  text-only.
- **PDFs, video, camera input, several pictures at once,** and editing the painted text.
- **The bundled open-source reader (PaddleOCR, approach B).** It may be added later as a
  third reading option. The reader must be one swappable part so that stays possible.
- **Handwriting,** and placing text precisely along curved or strongly rotated lines. For a
  picture with a single skew angle, Windows mode places text along that angle.

## Anti-goals (failure even if it works)
- **The default mode needs a key, or sends the picture anywhere.**
- **Painted text hides the original with no way to see it.**
- **Text translation gets slower or behaves differently** because of this feature.
- **Paragraphs come out in the wrong order or merged across columns,** so Copy text reads
  as nonsense.
- **A picture or its text ends up in logs, History or a file** without the user pressing
  Ctrl+Enter or Save.

## Constraints
- **Platform:** Windows 10/11, Tauri v2.
- **The Linux dev server can't compile `src-tauri`.** The Windows reader code is verified
  only by the Windows CI. All logic that can live outside it must, with unit tests:
  - paragraph grouping;
  - reading order;
  - fitting text into a box;
  - choosing colours;
  - building the AI prompt and parsing its reply;
  - batching paragraphs for translation.
- **Content Security Policy:** it allows `img-src 'self' data:` today. If the UI uses `blob:`
  URLs, the policy must add `blob:` for images and nothing broader.
- **Tauri v2 handles file drops itself** (drag-drop events with file paths) unless the
  window's `dragDropEnabled` is `false`. Nothing in the app uses Tauri's drop events, so the
  window turns them off: the page's own drop event then delivers the dropped file, and Rust
  never reads a path the page chose (builder's call).
- **Existing rules still hold:**
  - API keys and proxy passwords never appear in the UI, logs, errors or `settings.json`;
  - new settings get serde defaults, so old `settings.json` files load;
  - the Rust code isn't rustfmt-formatted, so don't run `cargo fmt`.

## Approaches
- **A. Windows built-in reader:** free, offline, no installer growth; good on screenshots,
  weaker on difficult photos.
- **B. Bundled PaddleOCR:** free and offline, better on photos and Chinese; installer grows
  from about 7 MB to 40–60 MB, and it's more work to build and maintain.
- **C. AI reads every picture:** best quality, simplest to build; needs a key and costs
  money per picture.

**Chosen by the user: A and C together.** A (Windows reader with the current engine, Google
Translate free by default) is the default. C (AI mode) is a setting the user can switch to and
keep on. B is left for later.

## Decided by the user
- **Google-style result,** with the image view, controls and Esc exactly as in the diagram.
- **Both screenshots and photos** must work.
- **Translation defaults to Google Translate (free);** API engines also work.
- **Ctrl+Enter keeps the result in History,** as for typed text.
- **Two reading modes, Windows (free, default) and AI,** both available at the same time
  through a setting.
- **In AI mode, the AI reads and translates in one step,** seeing the picture while it
  translates. This was chosen over "AI reads, the normal engine translates", accepting that a
  target change sends the picture again and costs another call.

## Builder's calls (made by Claude, not the user)
- **Input:**
  - Ctrl+V opens a picture only when the clipboard has an image and no text;
  - Ctrl+O and an Open image header button;
  - the 20 MB limit and the format list.
- **Language direction is chosen once per picture,** from all its text, with the existing
  detection and pair rules. Paragraphs already in the target language are left unpainted.
- **Painting happens in the window,** on an HTML canvas, for both the screen and Copy
  image/Save (full resolution). There's no bundled font, and Rust doesn't draw images.
  Grouping, layout fitting and colour choice are plain functions with unit tests (vitest with
  a stubbed text measurer, or core tests). The screen and the saved file use the same layout.
- **What the user sees:**
  - Ctrl+Enter saves the text and translation, not the picture. Entries get a "from a
    picture" marker, a new History field with a serde default, so old `history.json` files
    still load;
  - Ctrl+E and target changes re-translate without re-reading;
  - Copy image is at full resolution.
- **Left to the plan:**
  - paragraph grouping and reading-order heuristics;
  - patch and text colours, and the font;
  - the minimum font size, and what happens below it (for example, letting the patch grow
    downward);
  - how the Windows reader handles English and Chinese (it reads one language per pass).
    Acceptance must cover an English screenshot, a Chinese screenshot and a mixed one;
  - downscaling large pictures for the reader and for AI;
  - how paragraphs are batched for each kind of engine. Machine translation engines can take
    them as segments; LLM engines need one request with numbered markers, checked, with a
    per-paragraph fallback;
  - the AI reply format;
  - Help rows and README acceptance steps.
