export interface KeyLike { code: string; ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean }

/** "Ctrl+Alt+Shift+Key" for a key press the global shortcut can use, otherwise null. */
export function shortcutFromKey(e: KeyLike): string | null {
  if (e.metaKey || !(e.ctrlKey || e.altKey)) return null;
  let key: string | null = null;
  const m = /^(?:Key([A-Z])|Digit([0-9])|(F(?:[1-9]|1[0-2])))$/.exec(e.code);
  if (m) key = m[1] ?? m[2] ?? m[3];
  if (!key) return null;
  return [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", key].filter(Boolean).join("+");
}
