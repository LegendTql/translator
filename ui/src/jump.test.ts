// @vitest-environment jsdom
// Quick jump in the DOM (spec §8): output click → input mirror highlight + caret; input caret → output span.
/// <reference types="vite/client" />
import jumpSource from "./jump.ts?raw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { JUMP_DEBOUNCE_MS, attachJump, type Jump } from "./jump";
import { outputBlocks } from "./jump";
import { renderMarkdown } from "./render";

// Counts alignments built, to check they are computed once per render / input text.
const built = vi.hoisted(() => ({ n: 0 }));
vi.mock("./align", async (importOriginal) => {
  const m = await importOriginal<typeof import("./align")>();
  class Counted extends m.Alignment {
    constructor(...args: ConstructorParameters<typeof m.Alignment>) {
      super(...args);
      built.n++;
    }
  }
  return { ...m, Alignment: Counted };
});

const IN = "First sentence here. Second sentence here.\n\n- item one\n- item two\n\n```\nlet x = 1;\n```";
const OUT = "Erster Satz. Zweiter Satz.\n\n- Punkt eins\n- Punkt zwei\n\n```\nlet x = 1;\n```";

let input: HTMLTextAreaElement;
let mirror: HTMLDivElement;
let output: HTMLDivElement;
let enabled = true;
let blocked = false;
let jump: Jump;
let innerHTMLSet: ReturnType<typeof vi.spyOn>;
const scrolled = vi.fn();

/** Puts rendered Markdown in the output without the innerHTML setter (the spy watches it). */
function setOutput(md: string): void {
  const doc = new DOMParser().parseFromString(`<body>${renderMarkdown(md)}</body>`, "text/html");
  output.replaceChildren(...[...doc.body.childNodes].map((n) => document.importNode(n, true)));
}

/** The first text node in the output that contains `needle`. */
function textNode(needle: string): Text {
  const walker = document.createTreeWalker(output, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) if ((n as Text).data.includes(needle)) return n as Text;
  throw new Error(`no text node with ${needle}`);
}

/** Clicks the output where the caret API says `needle` + `delta` is. */
function clickOutput(needle: string, delta = 0): void {
  const node = textNode(needle);
  const offset = node.data.indexOf(needle) + delta;
  (document as unknown as { caretPositionFromPoint: unknown }).caretPositionFromPoint = vi.fn(() => ({ offsetNode: node, offset }));
  node.parentElement!.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, clientX: 5, clientY: 5 }));
}

const mark = () => mirror.querySelector("mark.jump")?.textContent ?? null;
const highlighted = () => [...output.querySelectorAll("span.jump")].map((s) => s.textContent).join("");

/** Moves the caret / selection in the input and lets the debounce run. */
function selectInput(start: number, end = start, via: "click" | "selectionchange" = "click"): void {
  input.focus();
  input.setSelectionRange(start, end);
  if (via === "click") input.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  else document.dispatchEvent(new Event("selectionchange"));
  vi.advanceTimersByTime(JUMP_DEBOUNCE_MS);
}

beforeEach(() => {
  vi.useFakeTimers();
  document.body.replaceChildren();
  input = document.createElement("textarea");
  mirror = document.createElement("div");
  output = document.createElement("div");
  document.body.append(mirror, input, output);
  input.value = IN;
  setOutput(OUT);
  enabled = true;
  blocked = false;
  Element.prototype.scrollIntoView = scrolled;
  scrolled.mockClear();
  jump = attachJump({ input, mirror, output, enabled: () => enabled, blocked: () => blocked });
  innerHTMLSet = vi.spyOn(Element.prototype, "innerHTML", "set");
});

afterEach(() => {
  jump.detach();
  innerHTMLSet.mockRestore();
  vi.useRealTimers();
  delete (document as unknown as { caretPositionFromPoint?: unknown }).caretPositionFromPoint;
  delete (document as unknown as { caretRangeFromPoint?: unknown }).caretRangeFromPoint;
});

describe("output → input", () => {
  it("a click in an output sentence highlights the matching input sentence in the mirror and moves the caret there", () => {
    clickOutput("Zweiter", 3);
    expect(mark()).toBe("Second sentence here.");
    // The mirror holds the same text as the textarea, so the mark sits where the text is.
    expect(mirror.textContent!.replace(/\u200b$/, "")).toBe(IN);
    const at = IN.indexOf("Second");
    expect([input.selectionStart, input.selectionEnd]).toEqual([at, at]);
    expect(document.activeElement).toBe(input);
  });

  it("list items, the first sentence and code blocks", () => {
    clickOutput("Punkt zwei", 2);
    expect(mark()).toBe("item two");
    clickOutput("Erster");
    expect(mark()).toBe("First sentence here.");
    clickOutput("let x", 1);
    expect(mark()).toBe("```\nlet x = 1;\n```");
    expect(mirror.querySelectorAll("mark")).toHaveLength(1);
  });

  it("uses caretRangeFromPoint when caretPositionFromPoint is missing, and the whole block without either", () => {
    const node = textNode("Zweiter");
    const doc = document as unknown as { caretRangeFromPoint?: unknown };
    doc.caretRangeFromPoint = vi.fn(() => ({ startContainer: node, startOffset: node.data.indexOf("Zweiter") }));
    node.parentElement!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(mark()).toBe("Second sentence here.");
    delete doc.caretRangeFromPoint;
    node.parentElement!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(mark()).toBe("First sentence here. Second sentence here.");
  });

  it("sentence counts differ: the whole block (block-level fallback)", () => {
    setOutput(OUT.replace("Zweiter Satz.", "Zweiter Satz. Dritter Satz."));
    jump.outputChanged();
    clickOutput("Dritter");
    expect(mark()).toBe("First sentence here. Second sentence here.");
  });

  it("block counts differ: that kind has no jump, code blocks still do", () => {
    setOutput(`${OUT}\n\nExtra.`);
    jump.outputChanged();
    clickOutput("Zweiter");
    expect(mark()).toBeNull();
    clickOutput("let x");
    expect(mark()).toBe("```\nlet x = 1;\n```");
  });

  it("a click on a link opens the link, it is not a jump", () => {
    setOutput("See [the docs](https://example.com/) now.\n\n- Punkt eins\n- Punkt zwei");
    output.querySelector("a")!.setAttribute("data-external", "");
    input.value = "See the docs now.\n\n- item one\n- item two";
    clickOutput("the docs");
    expect(mark()).toBeNull();
  });

  it("a click on an unmatched area clears the highlight", () => {
    clickOutput("Zweiter");
    expect(mark()).not.toBeNull();
    (document as unknown as { caretPositionFromPoint: unknown }).caretPositionFromPoint = vi.fn(() => null);
    output.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(mark()).toBeNull();
  });

  it("a click while an output highlight is on (its text nodes split) still finds the sentence", () => {
    selectInput(IN.indexOf("Second"));
    expect(highlighted()).toBe("Zweiter Satz.");
    // Inside the highlight span, and in the split-off text before it.
    clickOutput("Zweiter", 2);
    expect(mark()).toBe("Second sentence here.");
    expect(highlighted()).toBe("");
    selectInput(IN.indexOf("Second"));
    clickOutput("Erster", 1);
    expect(mark()).toBe("First sentence here.");
  });

  it("the mirror follows the textarea's scroll", () => {
    clickOutput("Zweiter");
    // jsdom doesn't scroll: a scrolled textarea and a mirror that records its scrollTop.
    Object.defineProperty(input, "scrollTop", { configurable: true, get: () => 40 });
    Object.defineProperty(mirror, "scrollTop", { configurable: true, writable: true, value: 0 });
    input.dispatchEvent(new Event("scroll"));
    expect(mirror.scrollTop).toBe(40);
  });
});

describe("input → output", () => {
  it("a click in the input highlights the matching output sentence in spans and scrolls it into view", () => {
    const at = IN.indexOf("Second") + 4;
    input.focus();
    input.setSelectionRange(at, at);
    input.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    vi.advanceTimersByTime(JUMP_DEBOUNCE_MS - 10);
    expect(highlighted()).toBe("");
    vi.advanceTimersByTime(10);
    expect(highlighted()).toBe("Zweiter Satz.");
    expect(scrolled).toHaveBeenCalledWith({ block: "nearest" });
    expect(output.querySelector("span.jump")!.parentElement!.tagName).toBe("P");
  });

  it("selecting text highlights its start's sentence; a collapsed caret move without a click does not", () => {
    selectInput(IN.indexOf("item two"), IN.indexOf("item two") + 4, "selectionchange");
    expect(highlighted()).toBe("Punkt zwei");
    jump.clear();
    selectInput(IN.indexOf("item one"), undefined, "selectionchange");
    expect(highlighted()).toBe("");
  });

  it("code blocks map to the whole code block; a caret between blocks clears", () => {
    selectInput(IN.indexOf("let x"));
    expect(highlighted()).toBe("let x = 1;");
    selectInput(IN.indexOf("\n\n") + 1);
    expect(highlighted()).toBe("");
  });

  it("sentence counts differ: the whole output block", () => {
    setOutput(OUT.replace("Zweiter Satz.", "Zweiter Satz. Dritter Satz."));
    jump.outputChanged();
    selectInput(IN.indexOf("Second"));
    expect(highlighted()).toBe("Erster Satz. Zweiter Satz. Dritter Satz.");
  });

  it("a highlight spanning inline elements wraps each text piece, and clearing restores the DOM", () => {
    input.value = "Fixed **the** bug. Next.";
    setOutput("Behoben **den** Fehler. Weiter.");
    jump.outputChanged();
    const before = output.innerHTML;
    selectInput(2);
    expect(highlighted()).toBe("Behoben den Fehler.");
    expect(output.querySelectorAll("span.jump").length).toBe(3);
    expect(output.querySelector("strong > span.jump")).not.toBeNull();
    jump.clear();
    expect(output.querySelector("span.jump")).toBeNull();
    expect(output.innerHTML).toBe(before);
    // And again on the restored DOM.
    selectInput("Fixed **the** bug. N".length);
    expect(highlighted()).toBe("Weiter.");
  });

  it("pressing in the output clears its highlight before a selection starts, so a copy never carries it", () => {
    selectInput(1);
    expect(highlighted()).toBe("Erster Satz.");
    const before = output.innerHTML;
    textNode("Zweiter").parentElement!.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
    expect(output.querySelector("span.jump")).toBeNull();
    // The text nodes are merged again: the DOM is as rendered.
    expect(output.innerHTML).not.toBe(before);
    expect(textNode("Erster").data).toBe("Erster Satz. Zweiter Satz.");
    // The following click still jumps.
    clickOutput("Zweiter");
    expect(mark()).toBe("Second sentence here.");
  });

  it("a selectionchange that leaves the input selection as it was (window activation) is not a jump", () => {
    selectInput(0, 5, "selectionchange");
    expect(highlighted()).toBe("Erster Satz.");
    jump.clear();
    // Focus comes back to the input with the same selection: the engine fires selectionchange again.
    input.blur();
    input.focus();
    document.dispatchEvent(new Event("selectionchange"));
    vi.advanceTimersByTime(JUMP_DEBOUNCE_MS);
    expect(highlighted()).toBe("");
    // A changed selection jumps.
    selectInput(21, 30, "selectionchange");
    expect(highlighted()).toBe("Zweiter Satz.");
  });

  it("selecting all (a replace-all paste) is not a jump", () => {
    selectInput(0, IN.length, "selectionchange");
    expect(highlighted()).toBe("");
  });
});

describe("soft line breaks", () => {
  // render.ts uses breaks: true, so a single newline in a paragraph is a <br>: it counts as "\n".
  beforeEach(() => {
    input.value = "A one.\nB two.";
    setOutput("Eins.\nZwei.");
    jump.outputChanged();
  });

  it("a <br> is a newline in the output block text", () => {
    expect(output.querySelector("p br")).not.toBeNull();
    expect(outputBlocks(output).map((b) => b.text)).toEqual(["Eins.\nZwei."]);
  });

  it("output → input pairs the sentences on either side of the <br>", () => {
    clickOutput("Zwei", 1);
    expect(mark()).toBe("B two.");
    clickOutput("Eins", 1);
    expect(mark()).toBe("A one.");
  });

  it("input → output pairs them too, and the <br> is left as it is", () => {
    selectInput("A one.\nB".length);
    expect(highlighted()).toBe("Zwei.");
    selectInput(1);
    expect(highlighted()).toBe("Eins.");
    jump.clear();
    expect(output.querySelector("p")!.childNodes).toHaveLength(3);
  });
});

describe("caching", () => {
  it("the alignment is built on the first jump, then reused until the next render or input change", () => {
    built.n = 0;
    jump.outputChanged();
    expect(built.n).toBe(0);
    clickOutput("Zweiter");
    selectInput(IN.indexOf("item two"));
    clickOutput("let x");
    expect(built.n).toBe(1);
    jump.outputChanged();
    clickOutput("Zweiter");
    expect(built.n).toBe(2);
    input.value = `${IN}\n\nMore.`;
    input.dispatchEvent(new Event("input"));
    clickOutput("Zweiter");
    selectInput(IN.indexOf("item one"));
    expect(built.n).toBe(3);
  });
});

describe("clearing and safety", () => {
  // Jumps both ways, several times (each jump clears the previous highlight first).
  const exercise = () => {
    clickOutput("Zweiter");
    selectInput(IN.indexOf("item one"), IN.indexOf("item one") + 2, "selectionchange");
    clickOutput("let x");
    selectInput(IN.indexOf("Second"));
    clickOutput("Punkt eins");
  };

  it("Esc clears both highlights, unless something else (the settings sheet) is open", () => {
    clickOutput("Zweiter");
    blocked = true;
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(mark()).not.toBeNull();
    blocked = false;
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(mark()).toBeNull();
    selectInput(IN.indexOf("item two"));
    expect(highlighted()).toBe("Punkt zwei");
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(highlighted()).toBe("");
  });

  it("editing the input clears both highlights and cancels a pending jump", () => {
    selectInput(IN.indexOf("item two"));
    clickOutput("Zweiter");
    expect(mark()).not.toBeNull();
    input.value = `${IN} more`;
    input.dispatchEvent(new Event("input"));
    expect(mark()).toBeNull();
    expect(highlighted()).toBe("");
    input.setSelectionRange(3, 3);
    input.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    input.dispatchEvent(new Event("input"));
    vi.advanceTimersByTime(JUMP_DEBOUNCE_MS * 2);
    expect(highlighted()).toBe("");
  });

  it("a new render (outputChanged) clears both highlights", () => {
    clickOutput("Zweiter");
    jump.outputChanged();
    expect(mark()).toBeNull();
  });

  it("raw Markdown view (disabled): no jump either way", () => {
    enabled = false;
    input.setSelectionRange(0, 0);
    clickOutput("Zweiter");
    expect(mark()).toBeNull();
    expect(input.selectionStart).toBe(0);
    selectInput(IN.indexOf("item two"));
    expect(highlighted()).toBe("");
  });

  it("no innerHTML anywhere: highlights are built with DOM APIs and textContent", () => {
    exercise();
    jump.clear();
    exercise();
    expect(innerHTMLSet).not.toHaveBeenCalled();
    expect(jumpSource).not.toMatch(/innerHTML|outerHTML|insertAdjacentHTML|DOMParser|createContextualFragment/);
  });

  it("the input text goes into the mirror as text, never as markup", () => {
    input.value = "<img src=x onerror=alert(1)> One. Two.";
    setOutput("Eins. Zwei.");
    jump.outputChanged();
    clickOutput("Zwei");
    expect(mirror.querySelector("img")).toBeNull();
    expect(mark()).toBe("Two.");
  });
});
