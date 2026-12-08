# Mac-style UI (option C, floating card) — short design

Date: 2026-12-08. Status: approved by user 2026-12-08 ("C" picked from the canvas https://claude.ai/artifact/EK43idxbqTx2i9cqYXxCrF).
Extends `2026-12-08-translator-design.md` §5.1. Behaviour, state logic and shortcuts are unchanged. This is a restyle and re-layout only.

## Intent
The user finds the current UI unattractive and wants a Mac-style aesthetic. From three mockups they picked **C**: a single rounded card with the content stacked vertically.

## Layout (from the mockup, top to bottom)
1. **Header row:** translate icon; pill badge showing the active direction (e.g. `EN → 中文`; manual: `中文 → EN · manual`; not recognized: `? → EN`); muted hint text (`auto-detected · Ctrl+L to switch`); spacer; target select (small, muted); `Engine` label + select; settings gear button.
2. **Input:** borderless monospace textarea, about 35% of the card height and resizable by a drag handle between input and output, with the minimum and maximum share kept in localStorage.
3. **Output:** rendered Markdown (or raw view), on a slightly tinted background. Notices, errors and "(translation cut off)" show as a small line at its bottom.
4. **Footer:** shortcut hints (`Ctrl+Enter translate · Ctrl+M raw Markdown · Ctrl+, settings`); spacer; `Rendered | Markdown` segmented toggle; `Copy formatted` (secondary); `Copy` (primary, blue).

## Look
- Fonts: Inter (UI and prose) and JetBrains Mono (input and code), **bundled locally** (no network; CSP `default-src 'self'`).
- Light palette as in the mockup: backdrop `#DCDDE3`, card `rgba(255,255,255,0.92)`, borders `#C9CAD1`/`#E4E4EA`, text `#1D1D1F`, muted `#6E6E73`, accent `#0A64D6`, badge `#E8F0FE`/`#0A4FB0`, card radius 18px, soft shadow.
- The card fills the window with a 12px margin, so the backdrop shows as a thin frame.
- **Dark mode (Claude's call):** follows the Windows setting via `prefers-color-scheme`, using an equivalent dark palette (card `#1E1E20`, text `#F5F5F7`, accent `#0A84FF`, borders `#3A3A3D`).
- Code blocks: rounded 8px, tinted background, horizontal scroll. Tables: hairline borders.
- Text contrast is at least 4.5:1 in both themes. Focus rings are visible.

## Settings panel
Restyled as a Mac-style sheet: a centred rounded card over a dimmed backdrop, with grouped sections (Rules, Fallbacks, Engines, Behaviour) using inset grouped-list styling, and Cancel and Save buttons bottom right. Fields and behaviour are unchanged.

## Non-goals
Fake Mac window buttons (the native Windows title bar stays; Claude's call). Animations beyond 150ms fades. Theme switcher UI.

## Approaches
| Approach | Trade-off |
|---|---|
| **Restyle in place**: rewrite `index.html` and `styles.css`, adjust `main.ts` rendering only where the markup changes. *Chosen.* | Keeps the tested state machine and wiring. Smallest risk. |
| Adopt a UI framework (React/Svelte) | Big rewrite for no functional gain. |

## Left to the builder
Exact spacing, icon drawing, the dark palette's remaining shades, drag-handle visuals.
