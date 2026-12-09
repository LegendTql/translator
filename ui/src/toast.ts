// A short message pill at the bottom of the card (#toast in index.html).
let timer: ReturnType<typeof setTimeout> | undefined;

export function showToast(text: string, ms = 2000): void {
  const el = document.getElementById("toast");
  if (!el) return;
  el.textContent = text;
  el.hidden = false;
  clearTimeout(timer);
  timer = setTimeout(() => (el.hidden = true), ms);
}
