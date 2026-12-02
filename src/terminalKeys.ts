import { computed } from 'vue';
import { store } from './store';

/** Terminal actions with a configurable shortcut (same list as settings.rs). */
export const TERMINAL_ACTIONS = ['copy', 'paste', 'newTab', 'closeTab', 'nextTab', 'prevTab', 'clear'] as const;
export type TerminalAction = (typeof TERMINAL_ACTIONS)[number];

/** Shortcuts are `[Ctrl+][Alt+][Shift+][Meta+]<KeyboardEvent.code>`; empty means none. */
export const DEFAULT_KEYS: Record<TerminalAction, string> = {
  copy: 'Ctrl+Shift+KeyC',
  paste: 'Ctrl+Shift+KeyV',
  newTab: 'Ctrl+Shift+KeyT',
  closeTab: 'Ctrl+Shift+KeyW',
  nextTab: 'Ctrl+PageDown',
  prevTab: 'Ctrl+PageUp',
  clear: 'Ctrl+Shift+KeyK',
};

/** Effective shortcut per action: the user's choice, else the default. */
export const terminalKeys = computed(() => {
  const custom = store.settings?.terminal_keys ?? {};
  return Object.fromEntries(TERMINAL_ACTIONS.map((a) => [a, custom[a] ?? DEFAULT_KEYS[a]])) as Record<TerminalAction, string>;
});

const MODIFIER_CODES = /^(Control|Shift|Alt|Meta|OS)(Left|Right)?$/;

/** The shortcut a key press spells, or null for a lone modifier key. */
export function comboFromEvent(e: KeyboardEvent): string | null {
  if (!e.code || MODIFIER_CODES.test(e.code)) return null;
  const mods = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Meta'].filter(Boolean);
  return [...mods, e.code].join('+');
}

/** Shell-safe: plain typing (with or without Shift) never triggers a shortcut. */
export function hasCommandModifier(combo: string) {
  return /(^|\+)(Ctrl|Alt|Meta)\+/.test(combo);
}

/** The action bound to this key press, if any. */
export function matchShortcut(e: KeyboardEvent): TerminalAction | null {
  const combo = comboFromEvent(e);
  if (!combo) return null;
  return TERMINAL_ACTIONS.find((a) => terminalKeys.value[a] === combo) ?? null;
}

const CODE_LABELS: Record<string, string> = {
  PageUp: 'PgUp',
  PageDown: 'PgDn',
  ArrowUp: '↑',
  ArrowDown: '↓',
  ArrowLeft: '←',
  ArrowRight: '→',
  Escape: 'Esc',
  Backquote: '`',
  Minus: '-',
  Equal: '=',
  BracketLeft: '[',
  BracketRight: ']',
  Backslash: '\\',
  Semicolon: ';',
  Quote: "'",
  Comma: ',',
  Period: '.',
  Slash: '/',
};

const isMac = computed(() => store.info?.platform.startsWith('macos') ?? false);

/** `Ctrl+Shift+KeyC` → `Ctrl+Shift+C`; Meta reads Cmd on macOS, Super elsewhere. */
export function formatCombo(combo: string): string {
  const mac = isMac.value;
  const parts = combo.split('+');
  const code = parts.pop() ?? '';
  const key = CODE_LABELS[code] ?? code.replace(/^(Key|Digit|Numpad)/, '');
  const mod = (m: string) => (m === 'Meta' ? (mac ? 'Cmd' : 'Super') : m === 'Alt' && mac ? 'Option' : m);
  return [...parts.map(mod), key].join('+');
}
