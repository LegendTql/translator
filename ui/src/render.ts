// Markdown → sanitized HTML for the output pane and "Copy formatted" (spec §5.8).
// Pure DOM code, no Tauri imports, so it runs under vitest + jsdom.
import DOMPurify from "dompurify";
import katex from "katex";
import { Lexer, Marked, type MarkedExtension, type MarkedOptions, type Token, type Tokens } from "marked";
import { matchMath, mathSpans } from "./math";

// The pane shows KaTeX's HTML (with MathML for screen readers); "Copy formatted" carries MathML only,
// which Word and OneNote paste as editable equations.
type MathOutput = "htmlAndMathml" | "mathml";

// No \href, \url or \html… (trust: false); a macro that expands too often stops with an error; \rule and \kern
// are capped at 20em.
const KATEX_OPTIONS = { throwOnError: false, trust: false, strict: "ignore", maxExpand: 1000, maxSize: 20 } as const;

const escapeHtml = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/** KaTeX's markup for a formula; one it can't parse shows its source instead. */
function renderFormula(token: Tokens.Generic, output: MathOutput): string {
  let html = "";
  try {
    html = katex.renderToString(token.tex as string, { ...KATEX_OPTIONS, displayMode: token.display as boolean, output });
  } catch {
    // Shown as source below.
  }
  if (html === "" || html.startsWith('<span class="katex-error"')) return `<code class="math-error">${escapeHtml(token.raw)}</code>`;
  return html;
}

// The inline sources being lexed, innermost last. marked's emStrongMask hook gets only a masked copy, where \( and
// \) are already "++"; the copy has the same length, so formulas found in the source mask the same positions.
const inlineSources: string[] = [];

/** A lexer that records the source of each inline run while it is lexed. */
function trackingLexer(options?: MarkedOptions): Lexer {
  const lexer = new Lexer(options);
  const inlineTokens = lexer.inlineTokens.bind(lexer);
  lexer.inlineTokens = (src, tokens) => {
    inlineSources.push(src);
    try {
      return inlineTokens(src, tokens);
    } finally {
      inlineSources.pop();
    }
  };
  return lexer;
}

/** Formulas (math.ts rules) as inline tokens, and display formulas that fill their lines as block tokens. */
function mathExtension(output: MathOutput): MarkedExtension {
  return {
    extensions: [
      {
        name: "mathBlock",
        level: "block",
        // A display formula on its own line ends the paragraph before it, so Markdown inside it ("- 2ab") stays math.
        start: (src) => {
          const at = src.search(/\n(?:\$\$|\\\[)/);
          return at < 0 ? undefined : at + 1;
        },
        tokenizer: (src) => {
          const m = matchMath(src);
          const rest = m?.display ? /^[ \t]*(?:\n|$)/.exec(src.slice(m.raw.length)) : null;
          if (!m || !rest) return undefined;
          return { type: "mathBlock", raw: m.raw + rest[0], tex: m.tex, display: true };
        },
        renderer: (token) => renderFormula(token, output) + "\n",
      },
      {
        name: "math",
        level: "inline",
        start: (src) => {
          const at = src.search(/[$\\]/);
          return at < 0 ? undefined : at;
        },
        tokenizer: (src) => {
          const m = matchMath(src);
          return m ? { type: "math", raw: m.raw, tex: m.tex, display: m.display } : undefined;
        },
        renderer: (token) => renderFormula(token, output),
      },
    ],
    hooks: {
      provideLexer: (block) =>
        block ? (src, options) => trackingLexer(options).lex(src) : (src, options) => trackingLexer(options).inlineTokens(src),
      // Emphasis looks ahead for its closing * or _: one inside a formula must not count.
      emStrongMask: (masked) => {
        const src = inlineSources.at(-1);
        let out = masked;
        for (const [start, end] of mathSpans(src?.length === masked.length ? src : masked)) {
          out = out.slice(0, start + 1) + "a".repeat(end - start - 2) + out.slice(end - 1);
        }
        return out;
      },
    },
  };
}

// GFM; a single newline is a line break so plain text keeps its lines.
// Task-list checkboxes become text: the sanitizer forbids <input>, which would drop the check state.
function createMarked(output: MathOutput): Marked {
  return new Marked(
    {
      gfm: true,
      breaks: true,
      async: false,
      renderer: { checkbox: ({ checked }) => (checked ? "☑ " : "☐ ") },
    },
    mathExtension(output),
  );
}

const marked = createMarked("htmlAndMathml");
const copyMarked = createMarked("mathml");

// The sanitizer is widened only for KaTeX's MathML wrapper: <semantics> everywhere, and <annotation> (the
// LaTeX source) on the clipboard only. The pane drops the annotation with its text: the visible formula is
// KaTeX's HTML.
const PANE_MATH = { ADD_TAGS: ["semantics"], ADD_FORBID_CONTENTS: ["annotation"] };
const COPY_MATH = { ADD_TAGS: ["semantics", "annotation"], ADD_ATTR: ["encoding"] };

type Purifier = ReturnType<typeof DOMPurify>;
let purifier: Purifier | null = null;

// Created on first use so it binds to the window that exists at render time.
function purify(): Purifier {
  purifier ??= DOMPurify(window);
  return purifier;
}

// Only these schemes become links for images; anything else is shown as text.
const LINKABLE = /^(https?:|mailto:)/i;

// Remote images are never loaded: each <img> becomes a link (or text) showing its alt text or URL.
function replaceImages(root: DocumentFragment): void {
  for (const img of [...root.querySelectorAll("img")]) {
    const src = img.getAttribute("src") ?? "";
    const label = img.getAttribute("alt") || src;
    let node: Node;
    if (LINKABLE.test(src)) {
      const a = img.ownerDocument.createElement("a");
      a.setAttribute("href", src);
      a.textContent = label;
      node = a;
    } else {
      node = img.ownerDocument.createTextNode(label);
    }
    img.replaceWith(node);
  }
}

function render(md: string, m: Marked, math: typeof PANE_MATH | typeof COPY_MATH): string {
  const raw = m.parse(md) as string;
  const frag = purify().sanitize(raw, {
    RETURN_DOM_FRAGMENT: true,
    // Forms would navigate the app window to a remote page, bypassing the opener.
    FORBID_TAGS: ["form", "input", "button", "textarea", "select", "option"],
    FORBID_ATTR: ["action", "formaction"],
    ...math,
  });
  if (!frag) return "";
  replaceImages(frag);
  for (const a of frag.querySelectorAll("a")) a.setAttribute("data-external", "");
  const box = document.createElement("div");
  box.append(frag);
  return box.innerHTML;
}

export function renderMarkdown(md: string): string {
  return render(md, marked, PANE_MATH);
}

/** Block tokens, lexed with the output's own marked setup, so quick jump reads the input's blocks as the output's are rendered. */
export function lexMarkdown(md: string): Token[] {
  return trackingLexer(marked.defaults).lex(md);
}

/** Clipboard payloads: the Markdown as returned, and the sanitized HTML the pane shows, with formulas as MathML. */
export function copyPayloads(md: string): { markdown: string; html: string } {
  return { markdown: md, html: render(md, copyMarked, COPY_MATH) };
}
