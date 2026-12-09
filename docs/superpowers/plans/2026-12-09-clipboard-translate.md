# Translate copied text — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** With "Translate copied text" on, text copied in another app is put in the input and translated in the background. There is no loop with auto-copy and no change to the user's clipboard. The feature has a global toggle shortcut and a footer marker.

**Architecture:**
- **Core:** the settings fields and the pure filter `clip_candidate`.
- **Tauri shell:** listens for `WM_CLIPBOARDUPDATE` (`clipboard-win` `Monitor`), skips do-not-monitor copies, and emits `clipboard-text`. It owns the global shortcut and the notification.
- **UI:** drops copies the app wrote itself, copies made while focused, and duplicates. It fills the input, translates with no auto-copy, and shows the marker and the Settings group.

**Tech Stack:** existing, plus:
- `tauri-plugin-global-shortcut = "2.4"`
- `tauri-plugin-notification = "2.8"`
- `clipboard-win = { version = "5.5", features = ["monitor"] }`, Windows only. It is already in Cargo.lock through arboard.

**Spec:** `docs/superpowers/specs/2026-12-09-clipboard-translate-design.md`

## Global Constraints

**Settings additions.** Both have serde defaults, and `version` stays 1:
- `clipboard_watch: bool`, default `false`.
- `clipboard_shortcut: String`, default `"Ctrl+Alt+T"` (changed from Ctrl+Alt+C because that is the in-app Copy formatted key). Empty means no shortcut. At most 50 characters, with no control characters.
  - Otherwise the error is `SettingsError::InvalidShortcut`, with the exact text `"Shortcut must be at most 50 characters with no control characters"`.

**Exact strings:**

| Purpose | Text |
|---|---|
| Notification title | `"Translator"` |
| Notification body | `"Clipboard translation: on"` / `"Clipboard translation: off"` |
| Shortcut errors | `"\"{s}\" isn't a valid shortcut"` (parse) and `"Can't use {s}: another app may already use it"` (registration) |
| Settings group | `"Clipboard"` |
| Checkbox | `"Translate copied text"` |
| Field | `"Shortcut"`, placeholder `"e.g. Ctrl+Alt+T"` |
| Help line | `"Works from any app. Leave empty for no shortcut."` |

**Events (Rust → UI):**
- `"clipboard-text"`, payload `{ text: string }`.
- `"clipboard-watch"`, payload `{ on: boolean }`.

**Command:** `set_clipboard_watch(on: bool) -> Result<(), String>`.

**Translations triggered by the clipboard:**
- Never auto-copied.
- Never raise or focus the window.
- Start immediately, with no debounce.

**Do-not-monitor formats.** `ExcludeClipboardContentFromMonitorProcessing` or `Clipboard Viewer Ignore` being present skips the copy; `CanIncludeInClipboardHistory` skips it only when its DWORD value is 0 (changed during implementation: Windows can set it on ordinary copies).

**Unchanged and required:**
- Security properties: CSP, keys never in the UI.
- Clipboard text never appears in logs.
- Windows CI green after every task.

## Review Focus
1. **Auto-copy of a typed translation finishing while the window is in the background.** The watcher sees the app's own write, which must be ignored and not re-translated. Test in Task 3 (`acceptClip` against the last written text, CRLF vs LF).
2. **One copy delivered as two `WM_CLIPBOARDUPDATE`s** (apps that set formats in steps). It must give one translation. Test in Task 3 (the second identical text equals the input, so it is ignored).
3. **The shortcut toggles the setting while Settings is open, then the user presses Save.** The save must not revert the toggle. Test in Task 3.
4. **The shortcut is already taken at startup.** The app still starts, and Settings shows the registration error. Test in Task 2 (`shortcut_error` stored, startup not failed).
5. **Another app holds the clipboard open.** The read retries (`Clipboard::new_attempts(10)`), then skips silently, and the watcher thread keeps running. Required in Task 2's code. The reviewer checks that no `?`, `unwrap` or `break` leaves the loop on a read error.

---

### Task 1: Core: settings fields and the copy filter
**Files:**
- `crates/core/src/settings.rs`: the fields, defaults, validation, and the hand-written Debug, which must list both fields.
- New `crates/core/src/clip.rs`, exported from `lib.rs`.
- Tests in the same files.

**Produces:**
- `pub fn clip_candidate(text: &str) -> Option<String>` returns `Some(normalised)` when the text should be translated, and `None` otherwise.
  - Normalising turns `\r\n` into `\n`.
  - `None` if the text is blank after trimming, has no `char::is_alphabetic` character, or is longer than `MAX_INPUT_CHARS` (20,000) chars.
- The two `Settings` fields.

- [ ] Failing tests:
  - `clip_candidate("Hello\r\nworld") == Some("Hello\nworld")`
  - `None` for each of: `"   \n"`, `"12345"`, `"3.14"`, `"2026-12-09"`, `"+86 138 0000 0000"`, `"$1,299.00"`, `"50%"`, `"→ ✓ 🙂"`
  - `Some` for each of: `"第3章"`, `"v2"`, `"a".repeat(20_000)`
  - `None` for `"a".repeat(20_001)`
  - Defaults: `clipboard_watch == false` and `clipboard_shortcut == "Ctrl+Alt+T"`.
  - The old-settings test gains both fields: a file without them loads with the defaults and no `.bad`.
  - Validation:
    - a 51-char shortcut is rejected with the exact message;
    - a shortcut containing `"\n"` is rejected;
    - `""` is accepted.
- [ ] RED, then implement, then GREEN. Run `cargo test -p translator-core` and `cargo clippy -p translator-core -- -D warnings`. Commit.

### Task 2: Shell: clipboard listener, global shortcut, notification
**Files:**
- `src-tauri/Cargo.toml`: the dependencies above. `clipboard-win` goes under `[target.'cfg(windows)'.dependencies]`.
- New `src-tauri/src/clipboard.rs`.
- `src-tauri/src/commands.rs` and `src-tauri/src/main.rs`.

**Consumes:** `clip_candidate` and the Settings fields from Task 1.

**Produces:**
- `AppState` gains:
  - `watch: Arc<AtomicBool>`, initialised from `settings.clipboard_watch`;
  - `shortcut_error: Mutex<Option<String>>`.
- `SettingsDto` gains `shortcut_error: Option<String>`. It is not flattened from settings, so it never reaches `settings.json`.
- `clipboard.rs`:
  - `pub fn parse_shortcut(s: &str) -> Result<Option<Shortcut>, String>`. It trims; empty gives `Ok(None)`; a parse failure gives the exact parse message.
  - `pub fn spawn_watcher(app: AppHandle, watch: Arc<AtomicBool>)`. It is a no-op off Windows. On Windows a thread runs:
    1. `Monitor::new()`, then loop on `recv()`;
    2. skip the event if `!watch`;
    3. open the clipboard with `Clipboard::new_attempts(10)`;
    4. skip if a do-not-monitor format is available (`register_format` + `is_format_avail`);
    5. read `formats::Unicode`, skipping the event if there's no text;
    6. apply `clip_candidate`;
    7. emit `"clipboard-text"`.
    - The clipboard is closed before emitting.
    - A read error skips that event; only a `Monitor` failure ends the thread, logged without content.
  - `fn set_watch(state: &AppState, on: bool) -> Result<(), String>`. It saves the settings with `clipboard_watch = on` through the existing save path, then stores the atomic. On a save failure the atomic is unchanged.
  - Shortcut swap. When `save_settings` sees `clipboard_shortcut` change:
    1. parse the new shortcut;
    2. unregister the old one and register the new one;
    3. on registration failure, re-register the old one and return the registration message without saving;
    4. on success, clear `shortcut_error`.
- `save_settings` also stores `watch` from the saved `clipboard_watch`.
- Command `set_clipboard_watch(app, state, on)` calls `set_watch` and emits `"clipboard-watch" {on}`.
- `main.rs`:
  - registers both plugins;
  - the global-shortcut handler, on `ShortcutState::Pressed`, toggles through `set_watch`, emits `"clipboard-watch"` and shows the notification (a failure is logged, never fatal);
  - in `setup`, registers `settings.clipboard_shortcut`. A failure only sets `shortcut_error`.
  - spawns the watcher.
- Capabilities don't change: both plugins are used only from Rust.

- [ ] Failing tests (Windows CI, `src-tauri` tests module):
  - `parse_shortcut("Ctrl+Alt+C")` is `Ok(Some(_))`.
  - `parse_shortcut("  ")` is `Ok(None)`.
  - `parse_shortcut("Ctrl+Nope")` is `Err("\"Ctrl+Nope\" isn't a valid shortcut")`.
  - `set_watch_persists`: after `set_watch(&state, true)` the atomic is true and reloading the settings file gives `clipboard_watch == true`.
  - `set_watch_failure_keeps_flag`: make the settings path unwritable (point it at a directory) and the atomic stays false.
  - `get_settings` serialises `shortcut_error` and does not write it to disk.
- [ ] Implement. Run `cargo fmt` and `cargo test -p translator-core` locally. Push and confirm that the Windows CI workflow (tests, clippy `-D warnings`, NSIS build) is green. Commit.

### Task 3: UI: fill and translate, marker, Settings group, README
**Files:**
- `ui/src/api.ts`
- New `ui/src/clipboard.ts` and `ui/src/clipboard.test.ts`
- `ui/src/state.ts`, `ui/src/main.ts`, `ui/src/settings-view.ts`, `ui/index.html`, `ui/src/styles.css`
- Tests next to each file
- `README.md`

**Consumes:** the events and command from Task 2.

**Produces:**
- `api.ts`:
  - `Settings` gains `clipboard_watch` and `clipboard_shortcut`; `SettingsDto` gains `shortcut_error: string | null`.
  - `setClipboardWatch(on)`, `onClipboardText(cb)` and `onClipboardWatch(cb)`.
  - `copyMarkdown` and `copyFormatted` call `noteWritten(md)` before writing.
- `clipboard.ts`:
  - `noteWritten(text: string): void`;
  - `acceptClip(text: string, ctx: { focused: boolean; input: string }): boolean`. It returns false when focused, when the text equals the last written text, or when it equals the input. Both comparisons are made after `\r\n` becomes `\n`.
- `state.ts`:
  - new field `fromClipboard: boolean`, initial `false`;
  - event `{ type: "clipboardText"; text: string }`. It sets `text`, resets `sourceManual`/`targetManual`, sets `fromClipboard: true`, and returns `cancelDebounce` plus the `startPipeline` effects;
  - `input` and `clearInput` set `fromClipboard: false`;
  - `done` adds the copy effect only when `!s.fromClipboard`.
- `main.ts`, on `clipboard-text`: if `acceptClip(text, { focused: document.hasFocus(), input: el.input.value })`, set `el.input.value` and dispatch `clipboardText`. Never focus the window.
- Footer: a `#clip-watch` button with `aria-pressed`, the label `Clipboard`, and a title of the form ``Translate copied text: on (Ctrl+Alt+T)``, using the current shortcut. If the shortcut is empty, the parenthesis is omitted. A click calls `setClipboardWatch(!on)`. A `clipboard-watch` event updates the button, and an open Settings sheet through an exported `syncClipboardWatch(on)` in `settings-view.ts`.
- Settings: a "Clipboard" group after Network with:
  - the checkbox;
  - the shortcut field;
  - the help line;
  - `shortcut_error`, when present, as a line with class `help error`.

- [ ] Failing tests:
  - `acceptClip`:
    - false when focused;
    - false after `noteWritten("a\nb")` for `"a\r\nb"`;
    - false when equal to the input;
    - true otherwise.
  - Reducer:
    - `clipboardText` returns a `detect` effect at once, with no `scheduleDebounce`;
    - a done translation with `fromClipboard` has no `copy` effect;
    - after a later `input` event, the next done translation copies again;
    - a blank `clipboardText` changes nothing.
  - main:
    - a `clipboard-text` event while `document.hasFocus()` is true leaves the input unchanged;
    - while unfocused it fills the input and triggers translate;
    - two identical events give one translate call;
    - clicking the marker invokes `set_clipboard_watch` with the negated value;
    - a `clipboard-watch` event updates `aria-pressed`.
  - settings-view:
    - the group renders and saves both fields;
    - `shortcut_error` is shown;
    - `syncClipboardWatch(true)` while open flips the checkbox, so a following save sends `clipboard_watch: true`.
- [ ] RED, then implement, then GREEN. Run vitest in `ui/` and `tsc`.
- [ ] README: add the feature description and these acceptance steps:
  1. Copy English in Notepad: the app translates without coming to the front, and pasting still gives the English.
  2. Ctrl+Alt+T toggles, shows the notification, and the footer marker follows.
  3. `12345` and an image are ignored.
  4. A password copied from a password manager is ignored.
  5. A typed translation's auto-copy causes no re-translation.
  6. A shortcut taken by another app shows the error in Settings.
- [ ] Commit, push, and confirm Windows CI is green.
