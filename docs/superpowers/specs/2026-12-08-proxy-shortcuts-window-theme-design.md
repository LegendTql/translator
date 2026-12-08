# Proxy, focus/shortcuts, auto-copy, frameless window, themes — short design

Date: 2026-12-08. Status: approved by user 2026-12-08 ("I agree with all six of these points. You can fix it now").

## 1. Network: honour the Windows proxy (bug)
- **Symptom (user):** "Can't reach https://translate.googleapis.com — is the server running?" on the user's PC. The user reaches Google through a proxy; the browser and Zotero work.
- **Root cause:** reqwest is built with `default-features = false`, which drops `system-proxy` (`hyper-util/client-proxy-system`, Windows registry proxy). Without it the app ignores the proxy the OS is configured with and connects directly, so the connection is blocked. Every cloud engine is affected.
- **Fix:**
  - Enable reqwest's `system-proxy` feature.
  - Add an optional manual proxy, `Settings.proxy_url: Option<String>` (`http://`, `https://` or `socks5://`; serde default `None`). When set, it overrides the system proxy for all engines.
  - Enable reqwest's `socks` feature so SOCKS5 works.
  - Rebuild the shared HTTP client when settings change.
- **Errors:** `Unreachable` wording for cloud engines becomes `"Can't reach {url} — check your internet connection or proxy (Settings › Network)"`. The old "is the server running?" stays only for OpenAI-compatible profiles whose base URL is `localhost`/`127.0.0.1`.

## 2. Focus on window activation
Whenever the app window gains focus (window `focus` event, and on launch), the cursor goes to the input textarea, without changing its selection. The settings sheet keeps focus while it is open.

## 3. Shortcuts
- **Ctrl+L:** clears the input (state as for a blank input, so no translation is sent and the output clears) and focuses the input.
- **Ctrl+D:** switches source direction. This is the former Ctrl+L behaviour, including the manual mark.
- Hints, README and the settings help text are updated to match.

## 4. Auto-copy
When a translation finishes successfully (`done` for the latest seq), the Markdown result is copied to the clipboard, exactly as Ctrl+Shift+C does, and a short "Copied" note shows.
- The setting is `auto_copy: bool`, serde default `true`, with a toggle in Settings › Behaviour.
- Nothing is copied on error, on cancellation, or when the output is empty.

## 5. Frameless rounded window
The square grey frame was the app's own 12 px backdrop around the card. The window itself becomes the rounded card:
- Tauri window `decorations: false`, `transparent: true`, `shadow: false`.
- The page background is transparent. The card has an 18 px radius and its own soft CSS shadow inside a small transparent margin, so it looks like a floating card on the desktop.
- The header row is the drag region (`data-tauri-drag-region`; double-click maximises or restores). Minimise and close buttons sit at the header's right, styled to match. Resizing from the window edges must still work.
- Capabilities gain exactly the window permissions needed: start-dragging, minimize, close, toggle-maximize.
- **User accepts losing the native title bar** (snap-layout hover menu).

## 6. Appearance (themes)
New Settings › Appearance section, applied live:
- `theme_mode`: `system` | `light` | `dark` (default `system`).
- `accent`: hex colour (default `#0A64D6`), from 6 presets plus a custom colour picker. Hover and badge colours are derived from it. Text on the accent must stay ≥ 4.5:1: if the chosen colour fails, darken it automatically for button backgrounds.
- `ui_font` and `code_font`: font family names (default `""` = bundled Inter / JetBrains Mono). Chosen from installed system fonts listed by a new Tauri command `list_fonts() -> Vec<String>` (system font families, sorted, deduplicated). The bundled default is always the first option.
- `font_size`: 12–20 px (default 14), scaling both input and output text, with UI chrome scaled proportionally.
- `validate()` rejects an out-of-range size or an invalid hex colour with clear messages.
- All new settings fields use serde defaults, so old files still load (`version` stays 1).

## Non-goals
- Per-engine proxies.
- PAC scripts beyond what the system proxy reader supports.
- Theme import/export.
- Custom title-bar menus.

## Claude's calls
- Ctrl+D for direction.
- Manual proxy as a backup to the system proxy.
- Auto-copy toggle defaults to on.
- The window keeps a transparent margin for its shadow.
- 6 accent presets.
- Font size range 12–20.
