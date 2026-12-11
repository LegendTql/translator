# Translate copied pictures — short design

Builds on picture translate (`2026-12-11-picture-translate-design.md`) and on "Translate copied
text" (the Clipboard button).

## Intent
The user wants copied pictures (a Win+Shift+S screenshot, "Copy image" in a browser, a copy in
Paint) to be translated automatically, like copied text, but only if each user chooses to turn
it on.

## Goals
- **The setting.** Settings › Clipboard gets a checkbox **"Also translate copied pictures"**,
  off by default and saved in `settings.json` (`clipboard_pictures: bool`, serde default
  `false`).
- **When it applies.** It only takes effect while Clipboard is on. The Clipboard button and
  Ctrl+Alt+T still switch all automatic translation on and off at once.
- **What happens.** With both on, a copied picture opens in the image view and is translated
  straight away, without raising or focusing the window, just as copied text is handled today.
  It replaces any picture already open.
- **Copied pictures always use free mode.** Windows reads on the PC and the current engine
  translates. A copied picture is never sent to an AI service, even when Settings › Pictures is
  set to AI. Pictures the user pastes, drags or opens still follow the AI setting.
  - The status line says so in AI mode: `Copied picture: read on this PC (AI is used only for
    pictures you open yourself)`.
- **Text still wins.** A copy that carries text uses the existing text path unchanged. Only a
  copy with a picture and no text counts as a picture.
- **Skipped,** silently:
  - copies made while the Translator window is focused, which includes its own Copy image;
  - copies a password manager marks as private (the same formats as for text);
  - pictures over 40 megapixels. The clipboard holds pictures uncompressed, so the 20 MB file
    limit doesn't fit; that limit stays for files and pastes.
- **Settings wording:**
  - Label: `Also translate copied pictures`.
  - Note: `Screenshots and copied images open in the picture view. They are always read on this
    PC, never sent to an AI service.`
- **Documentation:** a Help row isn't needed, as it's a setting, not a key. The README gets a
  "Translating pictures" paragraph and an acceptance step.

## Non-goals
- Automatic translation of copied pictures in AI mode, which the user decided against.
- A separate on/off shortcut for pictures.
- Saving copied pictures to History automatically. Ctrl+Enter still does that.

## Anti-goals
- A copied picture leaving the PC (except its recognised text, sent to the translation engine).
- Copied text behaving differently from today.
- The window jumping to the front or stealing focus on a copy.
- A picture the app copied itself being translated again.

## Constraints
- **Same rules as the picture feature:**
  - `src-tauri` is verified only by the Windows CI;
  - never `cargo fmt`;
  - no picture bytes or text in logs or errors;
  - new settings have serde defaults.
- **The clipboard watcher thread** (`src-tauri/src/clipboard.rs`) already wakes on every
  clipboard change and checks the private-copy formats.

## Approaches
- **Chosen: extend the existing Rust clipboard watcher.**
  1. When a copy has no text but has a picture (the `PNG` format, else `CF_DIB`), and both
     settings are on, it reads the picture and keeps it in app state.
  2. It emits a `clipboard-picture` event.
  3. The window fetches the bytes with a raw-response command and opens them in free mode.
- **Ruled out:**
  - Reading the clipboard from the page (`navigator.clipboard.read`) needs focus and permission,
    and the window must stay unfocused.
  - The clipboard plugin's `readImage` from the page would need a new permission and sends raw
    RGBA over the bridge.

## Decided by the user
- Copied pictures are translated automatically only when the user turns the setting on.
- In AI mode, automatic pictures still use free mode: option (a).

## Builder's calls (Claude)
- The setting lives under Clipboard and depends on the Clipboard button; off by default.
- Text wins over pictures. The 40 MP limit, and silent skips.
- The exact status-line and Settings strings above.
- It replaces an open picture, and opens under any open Settings, History or Help page.
