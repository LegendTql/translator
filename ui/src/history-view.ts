// History page: an in-window overlay like Settings, built with DOM APIs (entry text only via textContent).
import * as api from "./api";
import type { HistoryEntry } from "./api";
import { filterEntries, groupByDay, searchKey, timeLabel } from "./history";
import { t } from "./i18n";

/** Rows show only the start of an entry: CSS clamps the rest anyway, and entries can be 40k characters. */
const PREVIEW_CHARS = 300;

export interface HistoryOptions {
  /** Called with the entry the user chose; the page closes right after. */
  onOpen(entry: HistoryEntry): void;
}

let open = false;
export const isHistoryOpen = (): boolean => open;

function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Partial<HTMLElementTagNameMap[K]> = {},
  ...kids: (Node | string)[]
): HTMLElementTagNameMap[K] {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...kids);
  return node;
}

const SVG = "http://www.w3.org/2000/svg";
/** The small picture mark on entries saved from a picture. */
function pictureIcon(): SVGSVGElement {
  const svg = document.createElementNS(SVG, "svg");
  for (const [k, v] of Object.entries({
    class: "from-picture", width: "12", height: "12", viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", "stroke-width": "2",
    "stroke-linecap": "round", "stroke-linejoin": "round", role: "img", "aria-label": t("history.fromPicture"),
  })) svg.setAttribute(k, v);
  const rect = document.createElementNS(SVG, "rect");
  for (const [k, v] of Object.entries({ x: "3", y: "4", width: "18", height: "16", rx: "2" })) rect.setAttribute(k, v);
  const path = document.createElementNS(SVG, "path");
  path.setAttribute("d", "M21 16l-5-5-9 9");
  svg.append(rect, path);
  return svg;
}

/** Opens the page and resolves when it closes. */
export async function openHistory(opts: HistoryOptions): Promise<void> {
  if (open) return;
  open = true;
  try {
    const entries = await api.listHistory().catch((err) => {
      console.error("loading history failed:", err);
      return [] as HistoryEntry[];
    });
    await show(entries, opts);
  } finally {
    open = false;
  }
}

function show(all: HistoryEntry[], opts: HistoryOptions): Promise<void> {
  return new Promise((resolve) => {
    let query = "";
    let starredOnly = false;
    let selected: string | null = null;
    let visible: HistoryEntry[] = [];
    // Lowercased search text per entry, computed once while the page is open.
    const keys = new Map<string, string>();
    const keyOf = (e: HistoryEntry): string => {
      let k = keys.get(e.id);
      if (k === undefined) keys.set(e.id, (k = searchKey(e)));
      return k;
    };
    // Ids with a star or delete request in flight: a second press for the same id is ignored.
    const pending = new Set<string>();

    const searchBox = h("input", { type: "search", className: "search", placeholder: t("history.search"), autocomplete: "off", spellcheck: false });
    searchBox.setAttribute("aria-label", t("history.searchLabel"));
    const starFilter = h("button", { type: "button", className: "star-filter", textContent: t("history.starredOnly") });
    starFilter.setAttribute("aria-pressed", "false");
    const error = h("div", { className: "error", role: "alert", hidden: true });
    const list = h("div", { className: "history-list", role: "listbox", ariaLabel: t("history.title") });
    const panel = h(
      "div",
      { className: "history-panel sheet", role: "dialog", ariaModal: "true", ariaLabel: t("history.title") },
      h("h2", { textContent: t("history.title") }),
      h("div", { className: "history-tools" }, searchBox, starFilter),
      list,
      error,
    );
    const overlay = h("div", { className: "overlay" }, panel);
    // The window can be dragged by the scrim; the panel starts below the header (see settings-view.ts).
    overlay.setAttribute("data-tauri-drag-region", "");
    const bar = document.querySelector<HTMLElement>("header.bar");
    const fitBelowBar = () => bar && overlay.style.setProperty("--bar-h", `${bar.offsetHeight}px`);
    fitBelowBar();
    const barSize = bar && typeof ResizeObserver === "function" ? new ResizeObserver(fitBelowBar) : null;
    if (bar) barSize?.observe(bar);

    const rowEl = (id: string) => [...list.querySelectorAll<HTMLElement>('[role="option"]')].find((r) => r.dataset.id === id);
    const showError = (msg: string) => {
      error.textContent = msg;
      error.hidden = msg === "";
    };

    function close(): void {
      barSize?.disconnect();
      document.removeEventListener("keydown", onEsc, true);
      overlay.remove();
      resolve();
    }
    function choose(entry: HistoryEntry): void {
      close();
      opts.onOpen(entry);
    }
    function onEsc(e: KeyboardEvent): void {
      if (e.key !== "Escape") return;
      e.preventDefault();
      close();
    }

    function select(id: string | null, focus = false): void {
      selected = id;
      for (const r of list.querySelectorAll<HTMLElement>('[role="option"]')) {
        const on = r.dataset.id === id;
        r.setAttribute("aria-selected", String(on));
        r.tabIndex = on ? 0 : -1;
      }
      if (focus && id) {
        const r = rowEl(id);
        r?.focus();
        r?.scrollIntoView?.({ block: "nearest" });
      }
    }

    function render(): void {
      visible = filterEntries(all, query, starredOnly, keyOf);
      if (!visible.some((e) => e.id === selected)) selected = visible[0]?.id ?? null;
      list.replaceChildren();
      if (visible.length === 0) {
        list.append(h("p", { className: "empty", textContent: all.length === 0 ? t("history.empty") : t("history.noMatches") }));
        return;
      }
      for (const g of groupByDay(visible, Date.now())) {
        list.append(h("h3", { textContent: g.label }));
        for (const e of g.entries) list.append(row(e));
      }
      select(selected);
    }

    function row(e: HistoryEntry): HTMLElement {
      const star = h("button", { type: "button", className: "star icon", textContent: e.starred ? "★" : "☆" });
      star.setAttribute("aria-label", t(e.starred ? "history.unstar" : "history.star"));
      star.addEventListener("click", (ev) => {
        ev.stopPropagation();
        void toggleStar(e);
      });
      const del = h("button", { type: "button", className: "del icon", textContent: "×" });
      del.setAttribute("aria-label", t("history.delete"));
      del.addEventListener("click", (ev) => {
        ev.stopPropagation();
        void remove(e);
      });
      const r = h(
        "div",
        { className: "entry", role: "option" },
        h("span", { className: "time" }, ...(e.from_picture ? [pictureIcon()] : []), timeLabel(e.created_at)),
        star,
        h("div", { className: "text" }, h("div", { className: "src", textContent: e.source_text.slice(0, PREVIEW_CHARS) }), h("div", { className: "out", textContent: e.output.slice(0, PREVIEW_CHARS) })),
        del,
      );
      r.dataset.id = e.id;
      r.addEventListener("click", () => choose(e));
      return r;
    }

    const failed = (err: unknown) => showError(t("history.updateFailed", { error: String(err) }));
    const keepFocus = () => (list.contains(document.activeElement) ? selected : null);

    async function toggleStar(e: HistoryEntry): Promise<void> {
      if (pending.has(e.id)) return;
      pending.add(e.id);
      const focusId = keepFocus();
      const want = !e.starred;
      try {
        await api.starHistory(e.id, want);
      } catch (err) {
        failed(err);
        return;
      } finally {
        pending.delete(e.id);
      }
      showError("");
      e.starred = want;
      render();
      if (focusId) select(selected, true);
    }

    async function remove(e: HistoryEntry): Promise<void> {
      if (pending.has(e.id)) return;
      pending.add(e.id);
      const at = visible.findIndex((v) => v.id === e.id);
      const next = visible[at + 1] ?? visible[at - 1];
      const hadFocus = list.contains(document.activeElement);
      try {
        await api.deleteHistory(e.id);
      } catch (err) {
        failed(err);
        return;
      } finally {
        pending.delete(e.id);
      }
      showError("");
      const at2 = all.indexOf(e);
      if (at2 >= 0) all.splice(at2, 1);
      if (selected === e.id) selected = next?.id ?? null;
      render();
      if (hadFocus && selected) select(selected, true);
      else if (hadFocus) searchBox.focus();
    }

    const selectedEntry = () => visible.find((e) => e.id === selected);
    const move = (delta: number) => {
      const i = visible.findIndex((e) => e.id === selected);
      const next = visible[Math.min(visible.length - 1, Math.max(0, i + delta))];
      if (next) select(next.id, true);
    };

    searchBox.addEventListener("input", () => {
      query = searchBox.value;
      render();
    });
    starFilter.addEventListener("click", () => {
      starredOnly = !starredOnly;
      starFilter.setAttribute("aria-pressed", String(starredOnly));
      render();
    });
    panel.addEventListener("keydown", (e) => {
      if (e.isComposing) return;
      const onRow = (e.target as HTMLElement).getAttribute?.("role") === "option";
      const inSearch = e.target === searchBox;
      if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "s") {
        e.preventDefault();
        const cur = selectedEntry();
        if (cur) void toggleStar(cur);
      } else if (e.ctrlKey || e.altKey || e.metaKey) return;
      else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        if (inSearch) {
          if (selected) select(selected, true);
        } else if (onRow) move(e.key === "ArrowDown" ? 1 : -1);
      } else if (e.key === "Enter" && (inSearch || onRow)) {
        const cur = selectedEntry();
        if (cur) {
          e.preventDefault();
          choose(cur);
        }
      } else if (e.key === "Delete" && onRow) {
        e.preventDefault();
        const cur = selectedEntry();
        if (cur) void remove(cur);
      }
    });
    // Focus on a row (click or Tab) selects it.
    list.addEventListener("focusin", (e) => {
      const id = (e.target as HTMLElement).dataset?.id;
      if (id && (e.target as HTMLElement).getAttribute("role") === "option") select(id);
    });

    render();
    document.addEventListener("keydown", onEsc, true);
    document.body.append(overlay);
    searchBox.focus();
  });
}
