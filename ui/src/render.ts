// Markdown → sanitized HTML for the output pane and "Copy formatted" (spec §5.8).
// Pure DOM code, no Tauri imports, so it runs under vitest + jsdom.
import DOMPurify from "dompurify";
import { Marked, type Token } from "marked";

// GFM; a single newline is a line break so plain text keeps its lines.
// Task-list checkboxes become text: the sanitizer forbids <input>, which would drop the check state.
const marked = new Marked({
  gfm: true,
  breaks: true,
  async: false,
  renderer: { checkbox: ({ checked }) => (checked ? "☑ " : "☐ ") },
});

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

export function renderMarkdown(md: string): string {
  const raw = marked.parse(md) as string;
  const frag = purify().sanitize(raw, {
    RETURN_DOM_FRAGMENT: true,
    // Forms would navigate the app window to a remote page, bypassing the opener.
    FORBID_TAGS: ["form", "input", "button", "textarea", "select", "option"],
    FORBID_ATTR: ["action", "formaction"],
  });
  if (!frag) return "";
  replaceImages(frag);
  for (const a of frag.querySelectorAll("a")) a.setAttribute("data-external", "");
  const box = document.createElement("div");
  box.append(frag);
  return box.innerHTML;
}

/** Block tokens, lexed with the output's own marked setup, so quick jump reads the input's blocks as the output's are rendered. */
export function lexMarkdown(md: string): Token[] {
  return marked.lexer(md);
}

/** Clipboard payloads: the Markdown as returned, and the same sanitized HTML the pane shows. */
export function copyPayloads(md: string): { markdown: string; html: string } {
  return { markdown: md, html: renderMarkdown(md) };
}
