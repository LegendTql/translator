# Translation history, Help page and small UI fixes — design

## Intent
The user often wants to re-read translations they made earlier. Today nothing is kept. They want a history that holds **only what they deliberately save**, grouped by day, with **stars** for important entries. The same batch fixes four small UI annoyances they raised: clipboard on/off is hard to see, the shortcut field needs typing instead of a key press, the footer shortcut line is clutter, and the header's "Ctrl+D to switch" hint is clutter.

Screenshot translate was also chosen, but as a **separate project** after this one.

## Goals
### History
- **Saving:** only **Ctrl+Enter** saves. It keeps its "translate now" meaning and also saves the original and the translation as one entry once that translation finishes.
  - If the current text's result is already on screen (the last successful request), it is saved at once without translating again.
  - If the translation fails, nothing is saved.
  - Typing and waiting, a clipboard translation, and the startup re-translation of text pasted during load never save.
  - Text copied from another app is saved only if the user opens the window and presses Ctrl+Enter.
- **No duplicates:** saving an entry with the same original text and target as an existing entry replaces that entry's translation, engine and time, moves it to the top, and keeps its star.
- **Opening the page:** a History page opens with **Ctrl+H** or a clock button in the header. It's an in-window overlay like Settings, and **Esc** closes it.
- **Day groups:** newest first, under the headings "Today", "Yesterday", then e.g. "Mon, Dec 7" (with the year if it isn't the current year: "Mon, Dec 7, 2025"). Each entry shows its time (24-hour, e.g. 14:02), its star, and the start of the original and of the translation (two lines each at most).
- **Search** (focused when the page opens): case-insensitive and matching either side. "★ only" shows starred entries. Both keep the day headings; empty days are hidden.
- **Keys on the page:** ↑/↓ also move focus from the search box to the entries, so Delete works after them.
  - ↑/↓ moves the selection.
  - **Enter** or a click opens the entry.
  - **Ctrl+S** or the ☆ button toggles the star.
  - **Delete** or the × button removes the entry, without asking. Delete only acts when focus is not in the search box.
- **Opening an entry** closes the page. The original goes into the input and the translation into the output, **without translating again**. Whatever was in flight is cancelled. The badge shows the saved languages. Editing the text afterwards translates as usual; pressing Ctrl+Enter without editing re-saves it without translating, which moves it to the top.
- **Keeping:** starred entries are kept forever. Unstarred entries are kept up to the newest 1,000; older unstarred ones are dropped when a new entry is saved. Unstarring an old entry may drop it at the next save.
- **Empty states:**
  - No entries: "No saved translations yet. Press Ctrl+Enter to translate and save."
  - No match: "No matches".

### Help
- The footer shortcut line ("Ctrl+Enter translate · …") is removed.
- A **?** button in the header, between History and Settings, and **F1** open a Help page in the same overlay style. It lists every shortcut, grouped (translating, output, pages, history page, global), including the current global clipboard shortcut (or "none").
- The header hint drops "Ctrl+D to switch". "auto-detected" / "not recognized" stays.
- The input placeholder becomes "Type or paste text (Ctrl+Enter translates and saves)".

### Clipboard state
- The footer button reads **"Clipboard off"**: grey and outlined.
- When on, it reads **"● Clipboard on"**: solid accent background with the accent's readable text colour.
- Every `clipboard-watch` event (shortcut, footer, Settings) shows a short in-window message, "Clipboard translation: on" / "Clipboard translation: off", for about 2 s.

### Shortcut field records keys
- Settings › Clipboard › Shortcut becomes a read-only field.
- While focused it shows "Press a shortcut…" and records the next combination from the physical key: **Ctrl+G** gives `Ctrl+G`.
- A combination needs **Ctrl or Alt**. Shift may be added. The order is `Ctrl+Alt+Shift+Key`.
- Keys: A–Z, 0–9 and F1–F12. A modifier on its own, or any other key, is ignored and recording waits.
- **Backspace/Delete** clears the field (no shortcut). **Esc** cancels recording, restores the previous value and does **not** close Settings; Tab moves focus as usual.
- The help line becomes "Click and press a combination. Backspace removes it. Works from any app."

## Non-goals
- Screenshot translate (next project).
- Starring from the main page.
- Sync or export.
- Editing entries.
- A history size setting.
- Undo for delete.

## Anti-goals
- Anything saved without Ctrl+Enter.
- A history write that loses earlier entries. A corrupt file must be set aside, never overwritten silently.
- History text in logs or error messages.
- The history page or Help stealing keys while closed, or main shortcuts firing while any page is open.

## Constraints
- History lives in `history.json` next to `settings.json` (the app config folder). It's written atomically (temp file + rename), as settings are.
- If the file can't be read, it's copied to `history.json.bad` and history starts empty, as settings already do.
- API keys are never part of an entry.
- Same stack and test setup as before. src-tauri tests run only on Windows CI. No rustfmt.

## Approaches
1. **Rust core owns the file (chosen).** A `history` module in `translator-core` (load, add with de-duplication and pruning, star, delete), with Tauri commands over it. Search, filters and day grouping happen in the UI, since at most ~1,000 unstarred entries are small. This is the same pattern as settings, and it can be tested on Linux.
2. Rejected: WebView `localStorage`. A WebView2 data reset wipes it, it's capped at about 5 MB, and the Rust side can't test it.
3. Rejected: SQLite. Full-text search isn't needed at this size, and it adds a native dependency to the Windows build.

## Decided by the user
- Ctrl+Enter is the only way to save.
- Stars.
- Day grouping.
- Clipboard state must be obvious.
- The shortcut field records key presses.
- A Help page replaces the footer shortcut line.
- "Ctrl+D to switch" is removed.
- Everything else as proposed in the conversation: Ctrl+H, the clock and ? buttons, keep 1,000 plus starred, clicking restores without translating, search on either side, and star on the History page only.

## Builder's calls
- **F1** for Help.
- Entry fields: `id`, `created_at` in ms since the epoch, `source_text`, `output`, `source` (detected or manual language code, or `"auto"`), `target`, `engine`, `starred`.
- After a save, the short in-window message says "Saved to history". If the save fails, it says "Couldn't save to history: <error>".
- Delete without confirmation.
- The toast on every clipboard-watch event.
- The recorder's key set: A–Z, 0–9 and F1–F12.
- One overlay at a time: while any page (Settings, History, Help) is open, the main shortcuts are off.
- A known gap: pressing the *currently registered* global shortcut in the recorder toggles clipboard translation instead of being recorded, because Windows takes it first. To re-record the same key, clear the field and save first.
