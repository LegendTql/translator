// Quick jump (spec §8): click in the output to highlight the matching input text and move the caret there;
// click or select in the input to highlight the matching output text. Highlights are built with DOM APIs
// only (the output is already sanitized and is never re-parsed): the output side wraps text nodes in
// <span class="jump">, the input side draws a <mark> in a mirror of the textarea behind it.
import { Alignment, type Kind, type OutText, type Span } from "./align";

export const JUMP_DEBOUNCE_MS = 100;

export interface JumpDeps {
  input: HTMLTextAreaElement;
  /** The element behind the textarea that mirrors its text and layout (styles.css `.mirror`). */
  mirror: HTMLElement;
  output: HTMLElement;
  /** False in the raw Markdown view or without an output: no jump. */
  enabled(): boolean;
  /** True while something else owns Esc (the settings sheet). */
  blocked?(): boolean;
}

export interface Jump {
  /** Removes both highlights. */
  clear(): void;
  /** The output was re-rendered: clear, and align again on the next jump. */
  outputChanged(): void;
  detach(): void;
}

/** A piece of a block's text: a text node, or a <br>, which is a "\n" (render.ts renders soft breaks as <br>). */
type Piece = Text | HTMLBRElement;
const pieceText = (n: Piece) => (n.nodeType === Node.TEXT_NODE ? (n as Text).data : "\n");

/** A rendered block: its element and the pieces that make up its text, in order. */
interface OutBlock extends OutText {
  el: Element;
  nodes: Piece[];
}

const BLOCK_SELECTOR = "p, h1, h2, h3, h4, h5, h6, li, th, td, pre";
const BLOCK_TAGS = new Set([
  "ADDRESS", "ARTICLE", "ASIDE", "BLOCKQUOTE", "DETAILS", "DIV", "DL", "FIELDSET", "FIGURE", "FOOTER", "H1", "H2",
  "H3", "H4", "H5", "H6", "HEADER", "HR", "LI", "MAIN", "NAV", "OL", "P", "PRE", "SECTION", "TABLE", "UL",
]);

/** Text nodes and <br>s under `nodes`, skipping nested blocks (they are blocks of their own). */
function inlineText(nodes: Iterable<Node>, into: Piece[]): void {
  for (const n of nodes) {
    if (n.nodeType === Node.TEXT_NODE || (n as Element).tagName === "BR") into.push(n as Piece);
    else if (n.nodeType === Node.ELEMENT_NODE && !BLOCK_TAGS.has((n as Element).tagName)) inlineText(n.childNodes, into);
  }
}

/** A list item's own text: its children before the first block child (a nested list, a paragraph…). */
function ownChildren(li: Element): Node[] {
  const own: Node[] = [];
  for (const n of li.childNodes) {
    if (n.nodeType === Node.ELEMENT_NODE && BLOCK_TAGS.has((n as Element).tagName)) break;
    own.push(n);
  }
  return own;
}

/** The pieces that make up a block's text, in order: all of a code block's text nodes, else its inline text. */
function blockNodes(el: Element): Piece[] {
  const nodes: Piece[] = [];
  if (el.tagName === "PRE") {
    const walker = el.ownerDocument.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    for (let n = walker.nextNode(); n; n = walker.nextNode()) nodes.push(n as Text);
  } else {
    inlineText(el.tagName === "LI" ? ownChildren(el) : el.childNodes, nodes);
  }
  return nodes;
}

/**
 * The output's blocks in document order, matching align.ts sourceBlocks: p, h1–h6, li (own text), th/td as
 * "text" (blank ones skipped, as on the source side), pre as "code".
 */
export function outputBlocks(root: Element): OutBlock[] {
  const blocks: OutBlock[] = [];
  for (const el of root.querySelectorAll(BLOCK_SELECTOR)) {
    const code = el.tagName === "PRE";
    if (!code && el.closest("pre")) continue;
    const nodes = blockNodes(el);
    const text = nodes.map(pieceText).join("");
    if (!code && text.trim() === "") continue;
    // Text inside <code> is inline code: never split into sentences.
    const protect: Span[] = [];
    let pos = 0;
    for (const n of nodes) {
      const len = pieceText(n).length;
      if (!code && n.parentElement?.closest("code")) protect.push({ start: pos, end: pos + len });
      pos += len;
    }
    blocks.push({ kind: (code ? "code" : "text") as Kind, el, nodes, text, protect });
  }
  return blocks;
}

/** Where the caret would go for a click at (x, y), from whichever API the engine has. */
function caretFromPoint(doc: Document, x: number, y: number): { node: Node; offset: number } | null {
  const d = doc as Document & {
    caretPositionFromPoint?: (x: number, y: number) => { offsetNode: Node; offset: number } | null;
    caretRangeFromPoint?: (x: number, y: number) => Range | null;
  };
  if (typeof d.caretPositionFromPoint === "function") {
    const p = d.caretPositionFromPoint(x, y);
    return p ? { node: p.offsetNode, offset: p.offset } : null;
  }
  if (typeof d.caretRangeFromPoint === "function") {
    const r = d.caretRangeFromPoint(x, y);
    return r ? { node: r.startContainer, offset: r.startOffset } : null;
  }
  return null;
}

export function attachJump(deps: JumpDeps): Jump {
  const { input, mirror, output } = deps;
  const doc = input.ownerDocument;
  const win = doc.defaultView ?? window;

  // ---- The alignment: built on the first jump after a render or an input change, then reused ----

  interface Model {
    md: string;
    align: Alignment;
    blocks: OutBlock[];
  }
  let model: Model | null = null;
  // Clearing the output highlight merges split text nodes again, so the node lists are read again (the text,
  // and so the alignment, is unchanged).
  let nodesStale = false;

  function current(): Model {
    if (!model || model.md !== input.value) {
      const blocks = outputBlocks(output);
      model = { md: input.value, align: new Alignment(input.value, blocks), blocks };
      nodesStale = false;
    } else if (nodesStale) {
      model.blocks = outputBlocks(output);
      nodesStale = false;
    }
    return model;
  }

  // ---- Highlights ----

  let spans: HTMLElement[] = [];
  let mirrorOn = false;

  function clearOutput(): void {
    if (spans.length === 0) return;
    const parents = new Set<Node>();
    for (const s of spans) {
      if (s.parentNode) parents.add(s.parentNode);
      s.replaceWith(...s.childNodes);
    }
    for (const p of parents) p.normalize();
    spans = [];
    nodesStale = true;
  }

  function clearInput(): void {
    if (!mirrorOn) return;
    mirror.replaceChildren();
    mirrorOn = false;
  }

  function clear(): void {
    clearOutput();
    clearInput();
  }

  /** Wraps `span` (offsets into the block's text) in <span class="jump">, one per text node it touches; <br>s stay. */
  function wrap(block: OutBlock, span: Span): HTMLElement[] {
    const made: HTMLElement[] = [];
    let pos = 0;
    for (const node of block.nodes) {
      const from = pos;
      pos += pieceText(node).length;
      const a = Math.max(span.start, from);
      const b = Math.min(span.end, pos);
      if (a >= b || node.nodeType !== Node.TEXT_NODE) continue;
      let piece = node as Text;
      if (a > from) piece = piece.splitText(a - from);
      if (b - a < piece.data.length) piece.splitText(b - a);
      const el = doc.createElement("span");
      el.className = "jump";
      piece.parentNode!.insertBefore(el, piece);
      el.append(piece);
      made.push(el);
    }
    return made;
  }

  function syncMirror(): void {
    if (!mirrorOn) return;
    mirror.style.width = `${input.clientWidth}px`;
    mirror.style.height = `${input.clientHeight}px`;
    mirror.scrollTop = input.scrollTop;
    mirror.scrollLeft = input.scrollLeft;
  }

  /** Highlights `range` of the input in the mirror, puts the caret at its start and scrolls it into view. */
  function showInInput(range: Span): void {
    const v = input.value;
    const mark = doc.createElement("mark");
    mark.className = "jump";
    mark.textContent = v.slice(range.start, range.end);
    // The zero-width space keeps a trailing newline's empty line, as the textarea shows it.
    mirror.replaceChildren(doc.createTextNode(v.slice(0, range.start)), mark, doc.createTextNode(`${v.slice(range.end)}\u200b`));
    mirrorOn = true;
    input.focus({ preventScroll: true });
    input.setSelectionRange(range.start, range.start);
    syncMirror();
    // The mirror is laid out like the textarea, so the mark's offsets are the range's position in it.
    const top = mark.offsetTop;
    const height = mark.offsetHeight;
    const view = input.clientHeight;
    if (top < input.scrollTop || top + height > input.scrollTop + view) {
      input.scrollTop = Math.max(0, height >= view ? top - 8 : top - (view - height) / 2);
    }
    syncMirror();
  }

  // ---- Output → input ----

  function onOutputClick(e: MouseEvent): void {
    if (!deps.enabled()) return;
    const target = e.target instanceof Element ? e.target : (e.target as Node | null)?.parentElement;
    // Links keep opening links (main.ts).
    if (target?.closest("a[data-external]")) return;
    // The end of a drag-selection (to copy text) is not a jump.
    const sel = doc.getSelection();
    if (sel && !sel.isCollapsed && sel.anchorNode && output.contains(sel.anchorNode)) return;
    // Read from the live DOM before clearing: an output highlight splits text nodes, and clearing merges them.
    const caret = caretFromPoint(doc, e.clientX, e.clientY);
    const caretText = caret && caret.node.nodeType === Node.TEXT_NODE && output.contains(caret.node) ? (caret.node as Text) : null;
    // Without a caret (no API, or beside the text): the whole block under the pointer.
    const el = (caretText?.parentElement ?? target)?.closest(BLOCK_SELECTOR);
    let offset: number | null = null;
    if (el && caretText) {
      const nodes = blockNodes(el);
      const k = nodes.indexOf(caretText);
      if (k >= 0) offset = nodes.slice(0, k).reduce((n, t) => n + pieceText(t).length, caret!.offset);
    }
    clear();
    const m = current();
    const i = el && output.contains(el) ? m.blocks.findIndex((b) => b.el === el) : -1;
    const hit: [block: number, offset: number | null] | null = i >= 0 ? [i, offset] : null;
    const range = hit && m.align.toInput(hit[0], hit[1]);
    if (range) showInInput(range);
  }

  // ---- Input → output ----

  function fromInput(): void {
    if (!deps.enabled()) return;
    const { selectionStart: start, selectionEnd: end, value } = input;
    // Select-all (before a replacing paste) is not a jump.
    if (start !== end && start === 0 && end === value.length) return;
    clear();
    const m = current();
    const hit = m.align.toOutput(start);
    if (!hit) return;
    spans = wrap(m.blocks[hit.block], hit.span);
    spans[0]?.scrollIntoView({ block: "nearest" });
  }

  let timer: ReturnType<typeof setTimeout> | undefined;
  const schedule = () => {
    clearTimeout(timer);
    timer = setTimeout(fromInput, JUMP_DEBOUNCE_MS);
  };
  const onInputClick = () => schedule();
  // Selecting (mouse drag, Shift+arrows); a collapsed caret moving while typing is not a jump. Only a selection
  // that changed: the engine also fires selectionchange when focus returns to the input (window activation).
  let seen = [input.selectionStart, input.selectionEnd];
  const onSelection = () => {
    const { selectionStart: start, selectionEnd: end } = input;
    const changed = start !== seen[0] || end !== seen[1];
    seen = [start, end];
    if (changed && doc.activeElement === input && start !== end) schedule();
  };
  // A press in the output may start a selection: drop the output highlight first, so the selected (and
  // copied) markup never carries it. The click that may follow reads the caret from the merged text.
  const onOutputPress = () => clearOutput();
  const onEdit = () => {
    clearTimeout(timer);
    clear();
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key !== "Escape" || e.isComposing || e.defaultPrevented || deps.blocked?.()) return;
    clearTimeout(timer);
    clear();
  };
  const resize = typeof ResizeObserver === "function" ? new ResizeObserver(syncMirror) : null;

  output.addEventListener("click", onOutputClick);
  output.addEventListener("pointerdown", onOutputPress);
  input.addEventListener("click", onInputClick);
  input.addEventListener("input", onEdit);
  input.addEventListener("scroll", syncMirror);
  doc.addEventListener("selectionchange", onSelection);
  win.addEventListener("keydown", onKey);
  resize?.observe(input);

  return {
    clear,
    outputChanged() {
      clearTimeout(timer);
      clear();
      model = null;
    },
    detach() {
      clearTimeout(timer);
      output.removeEventListener("click", onOutputClick);
      output.removeEventListener("pointerdown", onOutputPress);
      input.removeEventListener("click", onInputClick);
      input.removeEventListener("input", onEdit);
      input.removeEventListener("scroll", syncMirror);
      doc.removeEventListener("selectionchange", onSelection);
      win.removeEventListener("keydown", onKey);
      resize?.disconnect();
    },
  };
}
