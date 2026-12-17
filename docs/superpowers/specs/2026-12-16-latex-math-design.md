# LaTeX math in translations — design (issue #3)

Status: approved by the user on 2026-12-16 ("yes, go ahead and implement it").

## Intent
People translating papers paste text with LaTeX formulas. Today formulas are sent to the engine like prose, so
they come back translated or broken, and the output pane shows raw `$…$`. The issue asks for three things:
inline `$…$` and display `$$…$$` rendering, formulas left untranslated, and formulas displayed in the result.

## Goals
- **Recognised delimiters:** inline `$…$` and `\(…\)`; display `$$…$$` and `\[…\]`.
- **The price rule for `$…$`** (Pandoc's): the opening `$` is not followed by a space; the closing `$` is not
  preceded by a space and not followed by a digit. "$5 and $10" stays text. `\$` is a literal dollar sign.
- **Formulas are never sent for translation as prose,** with every engine:
  - **LLM engines** (Claude, DeepSeek, OpenAI-compatible): each formula becomes a placeholder before sending.
    It is restored byte-for-byte from the streamed output, the same way code blocks already are
    (`protect.rs`, `StreamRestorer`).
  - **MT engines** (Google, Google free, DeepL): formulas become `Keep` items in `segments.rs`, like inline
    code, so the engine never sees them and they come back verbatim.
- **The output pane renders formulas** with KaTeX, bundled locally (no network, no CDN; the CSP stays as is).
  - A formula KaTeX can't parse shows its source, styled as an error, instead of breaking the page.
- **Copying:**
  - Copy (Markdown) keeps the LaTeX source.
  - Copy formatted puts MathML on the clipboard, so Word and OneNote paste editable equations.
- **No math inside code:** formulas inside inline code or code blocks are not math.

## Non-goals
- Rendering formulas in the input box (it stays a plain textarea).
- Math in picture translation.
- The selection popup (issue #4, which will reuse this).
- LaTeX environments outside the four delimiters (`\begin{align}` alone), macros across formulas.

## Constraints
- Offline only.
- The sanitizer (DOMPurify) still runs on everything. KaTeX output must survive it (allow its MathML and
  span/class/style output), and nothing user-controlled may add script, event handlers or links.
- Existing code-block protection and inline-code checks keep working.
- `cargo test`, Clippy `-D warnings`, vitest and `tsc` pass. Windows CI is green.

## Approaches considered
1. **Protect in core and render with KaTeX (chosen).** Protection lives where code protection already lives,
   so both engine paths are covered. Rendering is a marked extension plus KaTeX in `render.ts`.
2. **Render only, without protection.** Rejected: the engines would still mangle formulas, which is the main
   complaint.
3. **MathJax.** Rejected: much larger, slower to start, and harder to bundle offline under this CSP. KaTeX
   covers the common paper subset.

## Left to the builder
- Placeholder format for math (it must not collide with `@@CODE_BLOCK_n@@`).
- KaTeX options (`throwOnError: false` and so on).
- Where the help text mentions formulas.
