// Help page: an in-window overlay like History (see history-view.ts); all text via textContent.
export const HELP_ROWS: { title: string; rows: [string, string][] }[] = [
  {
    title: "Translating",
    rows: [
      ["Ctrl+Enter", "Translate now and save to history"],
      ["Ctrl+L", "Clear the input (Ctrl+Z brings it back)"],
      ["Ctrl+D", "Switch the source language"],
      ["Ctrl+E", "Next engine"],
    ],
  },
  {
    title: "Output",
    rows: [
      ["Ctrl+M", "Rendered or Markdown view"],
      ["Ctrl+Shift+C", "Copy as Markdown"],
      ["Ctrl+Alt+C", "Copy formatted"],
      ["$…$  $$…$$", "Formulas: kept as written, shown typeset"],
      ["Click a sentence", "Highlight the matching sentence"],
      ["Esc", "Clear the highlight"],
    ],
  },
  {
    title: "Pictures",
    rows: [
      ["Ctrl+O", "Open a picture"],
      ["Ctrl+V", "Paste a picture (when the clipboard has no text)"],
      ["Space (hold)", "Show the original picture"],
      ["Esc", "Close the picture"],
    ],
  },
  {
    title: "Pages",
    rows: [
      ["Ctrl+H", "History"],
      ["F1", "Help"],
      ["Ctrl+,", "Settings"],
      ["Esc", "Close the page"],
    ],
  },
  {
    title: "History page",
    rows: [
      ["↑ / ↓", "Select an entry"],
      ["Enter", "Open it"],
      ["Ctrl+S", "Star or unstar"],
      ["Delete", "Remove it"],
    ],
  },
];

export interface HelpOptions {
  /** The global clipboard shortcut as saved; empty means none. */
  clipboardShortcut: string;
}

let open = false;
export const isHelpOpen = (): boolean => open;

function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Partial<HTMLElementTagNameMap[K]> = {},
  ...kids: (Node | string)[]
): HTMLElementTagNameMap[K] {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...kids);
  return node;
}

const table = (rows: [string, string][]) =>
  h(
    "table",
    {},
    h(
      "tbody",
      {},
      ...rows.map(([keys, action]) => h("tr", {}, h("td", { className: "keys", textContent: keys }), h("td", { textContent: action }))),
    ),
  );

/** Opens the page and resolves when it closes. */
export function openHelp(opts: HelpOptions): Promise<void> {
  if (open) return Promise.resolve();
  open = true;
  return new Promise((resolve) => {
    const groups = [
      ...HELP_ROWS,
      {
        title: "Global",
        rows: [[opts.clipboardShortcut || "none", "Turn clipboard translation on or off (works in any app)"] as [string, string]],
      },
    ];
    const panel = h(
      "div",
      { className: "help-panel sheet", role: "dialog", ariaModal: "true", ariaLabel: "Help", tabIndex: -1 },
      h("h2", { textContent: "Help" }),
      ...groups.flatMap((g) => [h("h3", { textContent: g.title }), table(g.rows)]),
    );
    const overlay = h("div", { className: "overlay" }, panel);
    // The window can be dragged by the scrim; the panel starts below the header (see settings-view.ts).
    overlay.setAttribute("data-tauri-drag-region", "");
    const bar = document.querySelector<HTMLElement>("header.bar");
    const fitBelowBar = () => bar && overlay.style.setProperty("--bar-h", `${bar.offsetHeight}px`);
    fitBelowBar();
    const barSize = bar && typeof ResizeObserver === "function" ? new ResizeObserver(fitBelowBar) : null;
    if (bar) barSize?.observe(bar);

    function close(): void {
      barSize?.disconnect();
      document.removeEventListener("keydown", onEsc, true);
      overlay.remove();
      open = false;
      resolve();
    }
    function onEsc(e: KeyboardEvent): void {
      if (e.key !== "Escape") return;
      e.preventDefault();
      close();
    }
    document.addEventListener("keydown", onEsc, true);
    document.body.append(overlay);
    panel.focus();
  });
}
