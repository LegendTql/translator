# Translator

A Windows desktop translator for English ⇄ Chinese that keeps Markdown intact.
Tauri v2: the Rust library `crates/core` (`translator-core`) holds all the logic,
`src-tauri` wires it to the window and the OS credential store, and `ui/` is the
web front end (Vite + TypeScript).

## Install

Download `Translator_<version>_x64-setup.exe` from the
[latest release](https://github.com/LegendTql/translator/releases/latest) and run it
(Windows 10/11, 64-bit). The installer is not code-signed, so Windows SmartScreen may
warn on first run: choose **More info → Run anyway**.

The default engine, Google Translate (free), needs no key. For Claude, DeepSeek,
OpenAI-compatible or DeepL, add your own API key in Settings; keys stay in Windows
Credential Manager on your PC (see [Engines](#engines) and
[Where settings and keys live](#where-settings-and-keys-live)).

## Layout

| Path | What |
|---|---|
| `crates/core` | Languages, settings, detection, code protection, Markdown pipeline, engines, orchestration. Fully unit-tested, no window needed. |
| `src-tauri` | Tauri app: commands (`src/commands.rs`), keyring (`src/keyring_store.rs`), config (`tauri.conf.json`, `capabilities/`). |
| `ui` | Front end. `npm run tauri …` runs the Tauri CLI from the repo root. |
| `.github/workflows/windows.yml` | Windows CI: tests, clippy, UI tests, NSIS installer artifact. |

## Development setup

1. Rust stable via [rustup](https://rustup.rs).
2. Node 22. With [nvm](https://github.com/nvm-sh/nvm): `nvm install 22`, or put an
   installed Node 22 first on `PATH` (e.g. `export PATH=~/.nvm/versions/node/v22.*/bin:$PATH`).
3. Install the UI dependencies: `cd ui && npm ci`.
4. Platform prerequisites for Tauri: on Windows, the MSVC build tools and WebView2
   (preinstalled on Windows 10/11); on Linux, the webkit2gtk dev packages
   (see <https://tauri.app/start/prerequisites/>).

Run the app with hot reload:

```sh
cd ui
npm run tauri dev
```

Tests:

```sh
cargo test -p translator-core      # core logic, works anywhere
cargo test --workspace             # also the app crate (needs the Tauri prerequisites and ui/dist: run `npm run build` in ui/ first)
cd ui && npx vitest run            # UI tests
```

Without the webkit2gtk packages (e.g. a headless Linux server) only
`translator-core` builds; the app crate is checked by the Windows workflow.

## Building on Windows

```powershell
cd ui
npm ci
npm run tauri -- build --bundles nsis
```

The installer is written to `target\release\bundle\nsis\Translator_<version>_x64-setup.exe`.
Every push and pull request also builds it on GitHub Actions; download it from the
run's `translator-windows-installer` artifact.

## Engines

| Engine | Key | Notes |
|---|---|---|
| Google Translate (free) | none | Default for new installs. Uses Google's free web endpoint, as Zotero does: unofficial, may be rate-limited or blocked on some networks (it is blocked from most data-centre IPs), and may stop working at any time. When blocked it reports "unavailable" — switch engine with Ctrl+E. Formatting is sent as numbered `⟦n⟧` placeholders; code blocks never leave the app. |
| Claude, DeepSeek | API key | LLM engines, streamed. DeepSeek's model is set in Settings (default `deepseek-chat`). |
| OpenAI-compatible profiles | optional | Any base URL and model, e.g. a local server. |
| Google Cloud | API key | Official Cloud Translation API (v2, HTML mode). |
| DeepL | API key | Free (`…:fx`) and Pro keys. |

## Formulas

LaTeX formulas are never translated, with any engine: inline `$…$` and `\(…\)`, display
`$$…$$` and `\[…\]`. AI engines get each formula as a `@@MATH_n@@` placeholder and Google
and DeepL as text marked not to translate; either way it comes back exactly as written. The
output shows formulas typeset (KaTeX, bundled with the app, nothing is downloaded); one that
can't be typeset shows its source in red.
- Prices and shell variables stay text: a `$` followed by a space, or a closing `$` after a
  space or before a digit, doesn't start or end a formula ("$5 and $10", "echo $HOME and
  $PATH"). Write `\$` for a dollar sign that should never pair up. `\[1\]` and `\[2, 4–6\]`
  (citations) are text too.
- Text in inline code and code blocks is never a formula.
- In a table, write `\vert` or `\|` instead of `|` inside a formula: a bare `|` ends the cell.
- Copy as Markdown keeps the LaTeX. Copy formatted pastes formulas into Word and OneNote as
  editable equations.

## Network and proxies

- By default every engine uses the **Windows proxy settings** (Settings › Network & internet ›
  Proxy, the same ones browsers use) and the `HTTP_PROXY` / `HTTPS_PROXY` / `NO_PROXY`
  environment variables. They are read again for every translation, so turning a proxy
  tool's system proxy (Clash, v2rayN…) on or off while the app is open applies to the next
  translation. A proxy set only through an automatic configuration (PAC) script
  is not picked up: enter it under Settings › Network instead.
- Local servers (`localhost`, any `127.x.x.x` address, `::1`, e.g. Ollama) are always reached
  directly, never through the Windows proxy or the manual one.
- **Settings › Network › Proxy (optional)** overrides the Windows proxy for all engines. Accepted:
  `http://`, `https://` and `socks5://` URLs, e.g. `http://127.0.0.1:7890` or
  `socks5://user:password@10.0.0.1:1080`. Leave it empty to go back to the Windows settings. A proxy URL the app cannot use is refused when saving;
  percent-encode `/ ? # @` in a password (e.g. `%2F`).
- The proxy is stored in `settings.json` in plain text, password included. Error messages
  never show the password.
- When an engine cannot connect, the message names its URL and says "check your internet
  connection or proxy (Settings › Network)". For a local server (`localhost`, `127.x.x.x`,
  `[::1]`) it asks whether the server is running instead.

## Window and appearance

- **Frameless window.** The window is the rounded card itself, floating in a small
  transparent margin. Drag it by the header (the empty parts, the badge and hints);
  double-click the header to maximise or restore. Minimise and close are at the header's
  right. Resize from any edge or corner of the card. Win+Arrow snaps it like any window.
  With Settings open, the dimmed header still drags the window, and minimise and close
  still work. The native title bar's snap-layout hover menu is not available.
- **Appearance** (Settings › Appearance) applies live while you choose; Cancel or Esc
  restores what was saved. Colour mode (System, Light, Dark); layout; accent colour (six
  presets or a custom colour; button text stays readable, the colour is darkened if
  needed); interface and code fonts, from the fonts installed on Windows (the first entry
  is the bundled default); text size 12–20 px for the input and output text (the rest of
  the window scales with it).
- **Interface language** (Settings › Appearance › Interface language): Follow Windows (the
  default: Chinese when the Windows display language is Chinese, English otherwise), English
  or 简体中文. It applies on Save, without a restart, to the whole window and to the app's
  messages; product, engine and key names stay as they are.
- **Layout.** Input above output (stacked) or input left, output right (side by side).
  Switch with the footer button next to Rendered/Markdown, or in Settings › Appearance ›
  Layout. Drag the divider to resize; the position is kept separately for each layout.
  Below 760 px of window width, side by side is drawn stacked (the setting is kept).
- **Quick jump** (Rendered view). Click a sentence in the output: the matching input
  text is highlighted and the cursor moves there. Click or select text in the input: the
  matching output sentence is highlighted and scrolled into view. Esc, a click on text
  that has no match, or editing the input clears the highlight. When the output's
  structure differs from the input (e.g. a different number of paragraphs) there is no
  jump.

## Translating copied text

Turn it on with the footer's **Clipboard** button (it reads "Clipboard off" or "● Clipboard on"), with Ctrl+Alt+T from any app (a
notification confirms On or Off), or in Settings › Clipboard › Translate copied text. While
it is on, text you copy in another app is put in the input and translated at once, without
bringing the window to the front. It is off by default and the setting is saved.

- Only text is used. Text with no letters (such as `12345`), text over the engine's length
  limit, images, and copies a password manager marks as private (the Windows do-not-monitor
  and clipboard-history formats) are ignored. Copies made while this window is focused are
  ignored.
- **Remote connections.** Remote Desktop marks text it brings over from another computer as
  "not for clipboard history", the same mark some password managers use, so by default it is
  ignored. Turn on Settings › Clipboard › Include remote connections to translate it: the mark is
  then not counted when Remote Desktop put the text on the clipboard (`rdpclip.exe`, `mstsc.exe`,
  or `msrdc.exe`, which WSL also uses for Linux apps). On some PCs `rdpclip.exe` also takes over
  what a remote-control app (such as UU Remote) copies and adds the mark; this covers those
  copies too. Text a password manager hides from clipboard
  apps (the do-not-monitor formats) is still ignored, but while this is on a password copied on
  the remote computer is translated if its password manager only uses the history mark.
- When the clipboard is busy or its text cannot be read yet (a remote connection hands the text
  over on request), the copy is tried again for about half a second.
- The translation is never copied back automatically, so pasting still gives what you
  copied. The text this app copies itself (Copy buttons, auto-copy) is not translated again.
- The shortcut is changed in Settings › Clipboard: click the field and press the combination
  (Ctrl or Alt plus a letter, digit or F1–F12); Backspace clears it. If another app already
  uses it, Settings shows the error and the shortcut stays unregistered.
- Ctrl+Alt+T is registered system-wide, so on keyboard layouts where AltGr+T types a character
  it is unavailable in every app while registered; change or clear it in Settings › Clipboard.
- Copied text is never written to the log.

## Translating pictures

Give the app a picture and it comes back with the translation painted over the original text,
in place.

- **Getting a picture in:** Ctrl+V when the clipboard holds an image and no text (a
  Win+Shift+S screenshot, or an image copied in a browser); drag an image file onto the
  window; or the header's picture button / Ctrl+O. PNG, JPEG, BMP, GIF (first frame) and WebP
  up to 20 MB.
- **The image view** replaces the input and output; Esc goes back to them as they were. The
  picture is scaled to fit and never enlarged. Hold Space (or the **Hold Space: original**
  button) to see the original. **Copy image** copies the translated picture at full
  resolution, **Save** writes it as a PNG (`<name>-translated.png`, or `translated.png` for a
  pasted picture), and **Copy text** copies the translations, one paragraph per block, top to
  bottom. Ctrl+Enter saves the text and its translation to History (not the picture); those
  entries have a small picture icon.
- **The engine and target menus** work on the picture too: a new choice translates it again.
- **Settings › Pictures › Read text with:**
  - **Windows (free, on this PC)**, the default. Windows' built-in reader finds the text on the
    PC; only that text goes to the current engine (Google Translate (free) by default). English
    pictures always work; Chinese needs the Chinese (Simplified) language in Windows Settings ›
    Time & language › Language, and the view says so when it is missing.
  - **AI.** The picture goes to the AI engine chosen under **AI engine** (Claude, or an
    OpenAI-compatible profile whose model accepts images), which reads and translates it in one
    step. Its boxes are approximate. If it fails, **Read with Windows instead** reads that
    picture with Windows; AI mode never falls back on its own.
- Pictures are never logged, stored in History or written to disk except by Save.

## Help

The header's **?** button or F1 opens a page listing the keyboard shortcuts, including the
clipboard shortcut. Esc closes it.

## History

Ctrl+Enter translates now and saves the result to history (a toast says "Saved to history");
text translated by typing and waiting, or from the clipboard, is not saved. Open the page with
the header's clock button or Ctrl+H. Entries are grouped by day (Today, Yesterday, then the
date), newest first. Search matches the source text and the translation (in either language);
**★ only** shows starred entries. ↑/↓ move through the list, Enter or a click opens an entry
in the window without translating again, Ctrl+S stars it, Delete removes it, Esc closes the page.

History keeps the latest 1,000 entries plus every starred one, in
`%APPDATA%\app.translator.desktop\history.json`. Entry text is never written to the log.

## Where settings and keys live

- **Settings:** `settings.json` in the app config dir —
  `%APPDATA%\app.translator.desktop\settings.json` on Windows
  (`~/.config/app.translator.desktop/settings.json` on Linux). A corrupt, invalid or
  newer-version file is set aside as `settings.json.bad` and defaults are used.
- **API keys:** never in `settings.json`. On Windows they are in Credential Manager
  (Windows Credentials → Generic Credentials), service `translator-app`, one entry
  per engine id, shown as `<engine id>.translator-app` (e.g. `claude.translator-app`,
  `openai:<profile id>.translator-app`).
  Non-Windows dev builds keep keys in `dev-keys.ron` in the app config dir, in plain
  text — not secure; the app prints a warning at startup.
- **Window size and position:** saved by the window-state plugin in the app config dir.

## Windows acceptance checklist

Run by hand on the installer from the CI run. The window itself cannot be checked on
the Linux dev server (no display), so this list is the only UI acceptance test.

1. Fresh install: the input is focused and "Google Translate (free)" is selected; no key
   is needed.
2. Paste an English code-agent Markdown answer. It becomes Chinese, rendered with
   headings, lists and tables; code blocks are identical; zero clicks. Repeat with a keyed
   engine after adding its key in Settings.
3. Chinese text translates to English; Ctrl+D flips the direction; Ctrl+L clears the input,
   and Ctrl+Z brings the text back.
4. Ctrl+Shift+C: pasting into a code agent gives Markdown. Ctrl+Alt+C: pasting into
   Word or email keeps the formatting.
5. Ctrl+M shows the raw Markdown; links open in the default browser.
6. The key is in Windows Credential Manager under `translator-app`;
   `%APPDATA%\app.translator.desktop\settings.json` contains no key.
7. Restart keeps the window size/position and the last engine.
8. Behind a proxy set in Windows settings, Google Translate (free) works with Settings ›
   Network › Proxy left empty. Entering the proxy there (e.g. `http://127.0.0.1:7890`)
   also works; a wrong port gives "check your internet connection or proxy".
   Toggle your proxy tool's system proxy while the app is open; the next translation
   follows it (with the proxy off and Google blocked, it fails; on again, it works).
9. Switching back to the app (Alt+Tab or a click on the title bar) puts the cursor in the
   input without moving the selection. Ctrl+L empties it.
10. A finished translation is on the clipboard and the Copy button shows "Copied"; turn
    this off in Settings › Behavior › Copy result automatically. Copying part of the output
    (or pressing Copy) while a long translation is still streaming keeps that copy: the
    finished translation does not overwrite it.
11. Window: the card has rounded corners and no grey frame. Drag it by the header;
    double-click the header to maximise (square corners, no margin) and again to restore.
    Resize from each of the four edges and four corners (the cursor changes over them).
    Win+Left / Win+Right snap it to half the screen, Win+Up maximises. Minimise and close
    work, also while Settings is open, and the window can be dragged by the dimmed header
    then.
12. Appearance: open Settings › Appearance. Light and Dark switch at once; System follows
    Windows. Pick each accent preset and a custom colour: buttons and links change, button
    text stays readable. The interface and code font lists show the installed fonts;
    choosing one changes the text at once. Text size 12–20 changes the input and output
    text. Cancel (or Esc) puts everything back; Save keeps it after a restart.
13. Layout: the footer layout button switches between stacked and side by side, and the
    choice survives a restart. Drag the divider in each layout; each keeps its own position.
    Make the window narrower than 760 px in side by side: it is drawn stacked; widen it
    and it is side by side again.
14. Quick jump: translate a few paragraphs. Click a sentence in the output: the matching
    input sentence turns yellow and the cursor is there. Click or select in the input: the
    matching output sentence is highlighted and scrolled into view. Esc clears both. In
    the Markdown view there is no jump. Ctrl+Alt+C after a jump pastes without the
    highlight; so does selecting output text and pressing Ctrl+C.
15. Clipboard translation: turn on the footer's Clipboard button (it reads ● Clipboard on). Copy
    English text in Notepad: the app translates it without coming to the front, and
    pasting still gives the English.
16. Ctrl+Alt+T from any app toggles it and shows a "Clipboard translation: on/off"
    notification; the footer marker follows, also while Settings is open.
17. Copying `12345` or an image does nothing.
18. A password copied from a password manager that marks copies private (e.g. KeePass) is ignored.
19. With Settings › Behavior › Copy result automatically on, a translation you typed is
    copied and does not trigger a second translation.
20. In Settings › Clipboard, click the Shortcut field and press a combination such as
    Ctrl+Alt+G: the field shows it and Save keeps it. Pressing a combination another app
    already uses makes Settings show the error.
21. Remote connections: with Clipboard translation on, turn on Settings › Clipboard › Include
    remote connections and Save. Copy text on another computer in a Remote Desktop window (and in
    any remote-control app you use): it is translated without the app coming to the front. A
    password copied there from KeePass is still ignored.
22. History: translate `Hello` with Ctrl+Enter; a toast says "Saved to history". Press
    Ctrl+Enter again without editing: History still has one entry for it.
23. Type text and wait for it to translate, and copy text with Clipboard translation on:
    neither appears in History.
24. Ctrl+H (or the clock button) opens History. Entries sit under day headings (Today, and
    older days such as `Mon, Dec 7`) with a 24-hour time.
25. Search `你好` and `hello`: the list narrows live; text with no match shows "No matches".
26. Star an entry (☆ button or Ctrl+S) and turn on **★ only**: only starred entries remain.
27. Press ↓ to focus an entry and Delete: it is removed. Delete in the search box only edits text.
28. Enter on an entry (or a click) closes History and shows its text and translation without
    translating again; Ctrl+Enter then saves it as it is.
29. Close and restart the app: History is still there, stars included.
30. Pictures: press Win+Shift+S, capture an English dialog or web page, and press Ctrl+V in the
    app. The image view shows the screenshot with Chinese painted over each paragraph, the
    patches matching the background; the status line reads "Reading…", then "Translating…",
    then nothing. Ctrl+O, the header's picture button, and dragging a PNG onto the window open
    pictures the same way.
31. A screenshot of Chinese text becomes English, with no language chosen by hand.
32. A picture with both English and Chinese paragraphs: one direction is chosen for the whole
    picture; paragraphs already in the target language are left as they are.
33. A phone photo of a printed page or a sign, in Windows mode: the text is read and painted in
    place. A slightly rotated photo (text tilted by a few degrees): the patches and the painted
    text are tilted the same way as the original lines, not the opposite way.
34. Settings › Pictures › Read text with › AI, AI engine › Claude (with a Claude key): the
    status line reads "Read and translated by Claude · Settings › Pictures". Switching the
    target menu sends the picture again; switching back reuses the first result at once.
35. AI with an OpenAI-compatible profile whose model doesn't accept images (or AI engine left
    at None): the error is shown with **Read with Windows instead**, which reads the picture
    with Windows.
36. Hold Space (or press and hold **Hold Space: original**): the original picture shows;
    release it and the translation is back.
37. **Copy image**, then paste into Paint: the full-size translated picture. **Save** offers
    `<name>-translated.png` and writes it. **Copy text**, then paste into Notepad: the
    translations, one paragraph per block, top to bottom. Each shows its toast.
38. Ctrl+Enter in the image view: "Saved to history". History shows the entry with a small
    picture icon; opening it shows the text and translation in the text view.
39. Type text in the input, paste a picture, then press Esc: the typed text and its
    translation are still there.
40. On a Windows without the Chinese (Simplified) language, open a picture: the note under the
    status line says to add Chinese (Simplified) in Windows Settings › Time & language ›
    Language, and English text in the picture is still translated.
41. Formulas: translate `Let $x^2 + y_1$ be \(n\), at $5 and $10:` followed by a line
    `$$\frac{a}{b}$$`, with Google Translate (free) and with an AI engine. The formulas are
    typeset and unchanged, "$5 and $10" is plain text, and `$\frac{$` shows its source in red.
    Ctrl+Shift+C gives the LaTeX; Ctrl+Alt+C into Word gives editable equations.
42. Interface language: in Settings › Appearance › Interface language choose 简体中文 and Save.
    At once, without a restart, the header tooltips, footer buttons, status line, language menus
    (英语, 简体中文) and Settings, History, Help and the picture view are in Chinese, and an error
    such as a wrong API key reads in Chinese. Choose Follow Windows: on a Chinese Windows it
    stays Chinese, on an English Windows it switches back to English.

Note: Ctrl+Alt+C is the same as AltGr+C on some keyboard layouts and may clash with
typing there; Ctrl+Shift+C and the Copy formatted button still work.

## Adding a language

Languages are defined in one place, `crates/core/src/lang.rs`:

1. Add the source language to `SOURCES` (code, English name, Lingua language, DeepL
   and Google codes) and to `SOURCE_LANGS`.
2. Add its target variants to `TARGETS` (tag, base source code, display name, name used
   in the LLM prompt, DeepL and Google codes) and to `TARGET_LANGS`.
3. Enable the matching Lingua feature in `crates/core/Cargo.toml`
   (`lingua = { …, features = ["english", "chinese", "<language>"] }`).
4. Optionally add a default rule in `Settings::default()` (`crates/core/src/settings.rs`).
5. Update the tests in `lang.rs` and run `cargo test -p translator-core`.

The UI gets the lists from the `list_languages` command, so it needs no change; to name the
language in Chinese menus too, add `lang.<code>` and `lang.<tag>` entries to the UI's string
tables (`ui/src/i18n/en.ts` and `ui/src/i18n/zh-Hans.ts`). Without them the menus show the
English name.

## License

[MIT](LICENSE)
