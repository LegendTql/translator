# Translate copied text — design (short)

## Intent
The user often copies text in another app and wants to **read** the translation in the translator without pasting. With the feature on, text copied elsewhere goes into the input and is translated at once, in the background. It must never loop with auto-copy and must never overwrite what the user copied.

## Goals
- Setting **"Translate copied text"**, off by default (Settings › Clipboard).
- A footer marker shows on/off; clicking it toggles.
- **Global shortcut**: default `Ctrl+Alt+T`, editable in Settings; empty means no shortcut. Each press toggles and shows a Windows notification: `Clipboard translation: on` / `Clipboard translation: off`. If the shortcut can't be registered (taken by another app or invalid), Settings shows why and the user can pick another.
- The default shortcut is Ctrl+Alt+T; it changed from Ctrl+Alt+C because that is the in-app Copy formatted key.
- A copy from another app replaces the input (source/target back to automatic) and translates immediately, with no debounce. The window is **not** raised or focused. The result is **not** auto-copied. If a newer copy arrives, the newer copy wins (the existing seq logic).

## What is ignored
- Anything the app wrote itself: auto-copy, Copy, Copy formatted. Compared by text, with line endings normalised. This is what breaks the loop.
- Copies made while the translator window has focus.
- Clipboard contents without text (images, files).
- Copies marked "do not monitor". The copy is skipped if `ExcludeClipboardContentFromMonitorProcessing` or `Clipboard Viewer Ignore` is present, or if `CanIncludeInClipboardHistory` is present with a DWORD value of 0. These are what password managers set.
- Blank text; text with **no letters at all**, such as numbers, dates, phone numbers, amounts or symbols (the user asked for "ignore pure numbers", and this is the broader reading of it); text longer than `MAX_INPUT_CHARS` (20,000); text identical to the current input.

## Approaches
1. **Native listener in Rust (chosen).** The Rust side receives Windows' `WM_CLIPBOARDUPDATE` through `clipboard-win`'s `Monitor`, reads the text and checks the do-not-monitor formats, then emits an event to the UI. Global shortcut via the official `tauri-plugin-global-shortcut`, notification via `tauri-plugin-notification`.
2. Rejected: polling from the UI with the clipboard plugin. It keeps waking the CPU, and it can't see the do-not-monitor formats, so passwords could reach a translation service.
3. Rejected: the third-party `tauri-plugin-clipboard` monitor. Same mechanism, an extra dependency, and less control over the format checks.

## Decided by the user
Read rather than paste (no auto-copy for these translations, no window raise); a shortcut to toggle; ignore pure numbers; everything else as proposed.

## Builder's calls
- The "no letters" rule covers "pure numbers".
- The first two formats skip the copy on presence; `CanIncludeInClipboardHistory` only when its DWORD value is 0.
- Footer marker text and styling.
- The shortcut field is free text, parsed by the global-shortcut plugin, with at most 50 characters.
