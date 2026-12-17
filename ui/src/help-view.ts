// Help page: an in-window overlay like History (see history-view.ts); all text via textContent.
import { t, type MessageKey } from "./i18n";

/** Key names stay as they are in every language; the rest is a message key. */
const ROWS: { title: MessageKey; rows: [string | MessageKey, MessageKey][] }[] = [
  {
    title: "help.translating",
    rows: [
      ["Ctrl+Enter", "help.translateNow"],
      ["Ctrl+L", "help.clearInput"],
      ["Ctrl+D", "help.switchSource"],
      ["Ctrl+E", "help.nextEngine"],
    ],
  },
  {
    title: "help.output",
    rows: [
      ["Ctrl+M", "help.toggleView"],
      ["Ctrl+Shift+C", "help.copyMarkdown"],
      ["Ctrl+Alt+C", "help.copyFormatted"],
      ["$…$  $$…$$", "help.formulas"],
      ["help.clickSentence", "help.highlight"],
      ["Esc", "help.clearHighlight"],
    ],
  },
  {
    title: "help.pictures",
    rows: [
      ["Ctrl+O", "help.openPicture"],
      ["Ctrl+V", "help.pastePicture"],
      ["help.holdSpace", "help.showOriginal"],
      ["Esc", "help.closePicture"],
    ],
  },
  {
    title: "help.pages",
    rows: [
      ["Ctrl+H", "help.history"],
      ["F1", "help.help"],
      ["Ctrl+,", "help.settings"],
      ["Esc", "help.closePage"],
    ],
  },
  {
    title: "help.historyPage",
    rows: [
      ["↑ / ↓", "help.selectEntry"],
      ["Enter", "help.openEntry"],
      ["Ctrl+S", "help.star"],
      ["Delete", "help.remove"],
    ],
  },
];

const keysText = (k: string): string => (k.startsWith("help.") ? t(k as MessageKey) : k);

/** The fixed groups of shortcuts, in the interface language. */
export const helpRows = (): { title: string; rows: [string, string][] }[] =>
  ROWS.map((g) => ({ title: t(g.title), rows: g.rows.map(([keys, action]): [string, string] => [keysText(keys), t(action)]) }));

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
      ...helpRows(),
      {
        title: t("help.global"),
        rows: [[opts.clipboardShortcut || t("help.none"), t("help.clipboardToggle")] as [string, string]],
      },
    ];
    const panel = h(
      "div",
      { className: "help-panel sheet", role: "dialog", ariaModal: "true", ariaLabel: t("help.title"), tabIndex: -1 },
      h("h2", { textContent: t("help.title") }),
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
