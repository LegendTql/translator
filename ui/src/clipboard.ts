// Decides whether a copied text from the backend watcher should fill the input.

const norm = (t: string) => t.replace(/\r\n/g, "\n");
let lastWritten: string | null = null;

/** Records text this app put on the clipboard, so the watcher's echo of it is not translated. */
export function noteWritten(text: string): void {
  lastWritten = norm(text);
}

/** False when the window is focused (the user is typing here), for our own copy, or for the current input. */
export function acceptClip(text: string, ctx: { focused: boolean; input: string }): boolean {
  if (ctx.focused) return false;
  const t = norm(text);
  return t !== lastWritten && t !== norm(ctx.input);
}
