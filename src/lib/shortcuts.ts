export interface ShortcutEventShape {
  key: string;
  altKey: boolean;
  ctrlKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

interface ParsedShortcut {
  key: string;
  alt: boolean;
  ctrl: boolean;
  shift: boolean;
  meta: boolean;
}

const ALIASES: Record<string, string> = {
  enter: "enter",
  return: "enter",
  esc: "escape",
  escape: "escape",
  space: " ",
  spacebar: " ",
  tab: "tab",
  backspace: "backspace",
  delete: "delete",
  insert: "insert",
  up: "arrowup",
  down: "arrowdown",
  left: "arrowleft",
  right: "arrowright",
  arrowup: "arrowup",
  arrowdown: "arrowdown",
  arrowleft: "arrowleft",
  arrowright: "arrowright",
  plus: "+",
};

function normalizeKey(value: string): string {
  const lower = value.trim().toLowerCase();
  return ALIASES[lower] ?? lower;
}

function parseShortcut(shortcut: string): ParsedShortcut | null {
  const parts = shortcut
    .split("+")
    .map((part) => part.trim())
    .filter(Boolean);
  if (parts.length === 0) return null;
  const parsed: ParsedShortcut = {
    key: "",
    alt: false,
    ctrl: false,
    shift: false,
    meta: false,
  };
  for (const part of parts) {
    const lower = part.toLowerCase();
    if (lower === "alt" || lower === "option") parsed.alt = true;
    else if (lower === "ctrl" || lower === "control") parsed.ctrl = true;
    else if (lower === "shift") parsed.shift = true;
    else if (lower === "meta" || lower === "cmd" || lower === "command" || lower === "super") {
      parsed.meta = true;
    } else {
      if (parsed.key) return null;
      parsed.key = normalizeKey(part);
    }
  }
  return parsed.key ? parsed : null;
}

export function matchesShortcut(
  event: ShortcutEventShape,
  shortcut: string,
): boolean {
  const parsed = parseShortcut(shortcut);
  if (!parsed) return false;
  const eventKey = normalizeKey(event.key);
  return (
    eventKey === parsed.key &&
    event.altKey === parsed.alt &&
    event.ctrlKey === parsed.ctrl &&
    event.shiftKey === parsed.shift &&
    event.metaKey === parsed.meta
  );
}
