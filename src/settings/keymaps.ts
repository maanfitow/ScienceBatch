import type * as monacoType from 'monaco-editor';

export type KeymapActionId =
  | 'file.newProject'
  | 'file.openFolder'
  | 'file.importZip'
  | 'file.save'
  | 'file.compile'
  | 'file.closeTab'
  | 'file.closeAllUnpinned'
  | 'view.toggleSidebar'
  | 'view.toggleTerminal'
  | 'view.searchInFiles'
  | 'view.focusFiles'
  | 'view.focusOutline'
  | 'view.openSettings'
  | 'review.addComment'
  | 'view.uiZoomIn'
  | 'view.uiZoomOut'
  | 'view.uiZoomReset'
  | 'pdf.zoomIn'
  | 'pdf.zoomOut'
  | 'pdf.zoomReset';

export type KeymapCategory = 'file' | 'view' | 'preview';
export type KeymapScope = 'global' | 'preview';

export interface KeymapDefinition {
  id: KeymapActionId;
  category: KeymapCategory;
  scope: KeymapScope;
  defaultBinding: string;
  labelKey: string;
}

export const KEYMAP_DEFINITIONS: readonly KeymapDefinition[] = [
  {
    id: 'file.newProject',
    category: 'file',
    scope: 'global',
    defaultBinding: 'Ctrl+N',
    labelKey: 'menu:file.newProject',
  },
  {
    id: 'file.openFolder',
    category: 'file',
    scope: 'global',
    defaultBinding: 'Ctrl+O',
    labelKey: 'menu:file.openFolder',
  },
  {
    id: 'file.importZip',
    category: 'file',
    scope: 'global',
    defaultBinding: 'Ctrl+I',
    labelKey: 'menu:file.importZip',
  },
  {
    id: 'file.save',
    category: 'file',
    scope: 'global',
    defaultBinding: 'Ctrl+S',
    labelKey: 'menu:file.save',
  },
  {
    id: 'file.compile',
    category: 'file',
    scope: 'global',
    defaultBinding: 'Ctrl+Enter',
    labelKey: 'menu:tools.compileDocument',
  },
  {
    id: 'file.closeTab',
    category: 'file',
    scope: 'global',
    defaultBinding: 'Ctrl+W',
    labelKey: 'menu:file.closeTab',
  },
  {
    id: 'file.closeAllUnpinned',
    category: 'file',
    scope: 'global',
    defaultBinding: 'Ctrl+Shift+W',
    labelKey: 'menu:file.closeAllUnpinned',
  },
  {
    id: 'view.toggleSidebar',
    category: 'view',
    scope: 'global',
    defaultBinding: 'Ctrl+B',
    labelKey: 'menu:view.toggleSidebar',
  },
  {
    id: 'view.toggleTerminal',
    category: 'view',
    scope: 'global',
    defaultBinding: 'Ctrl+`',
    labelKey: 'menu:view.toggleTerminal',
  },
  {
    id: 'view.searchInFiles',
    category: 'view',
    scope: 'global',
    defaultBinding: 'Ctrl+Shift+F',
    labelKey: 'menu:view.searchInFiles',
  },
  {
    id: 'view.focusFiles',
    category: 'view',
    scope: 'global',
    defaultBinding: 'Alt+1',
    labelKey: 'menu:settings.keymaps.actions.focusFiles',
  },
  {
    id: 'view.focusOutline',
    category: 'view',
    scope: 'global',
    defaultBinding: 'Alt+7',
    labelKey: 'menu:view.outline',
  },
  {
    id: 'view.openSettings',
    category: 'view',
    scope: 'global',
    defaultBinding: 'Ctrl+,',
    labelKey: 'menu:settings.keymaps.actions.openSettings',
  },
  {
    id: 'review.addComment',
    category: 'view',
    scope: 'global',
    defaultBinding: 'Ctrl+Alt+M',
    labelKey: 'menu:view.addComment',
  },
  {
    id: 'view.uiZoomIn',
    category: 'view',
    scope: 'global',
    defaultBinding: 'Ctrl+=',
    labelKey: 'menu:settings.keymaps.actions.uiZoomIn',
  },
  {
    id: 'view.uiZoomOut',
    category: 'view',
    scope: 'global',
    defaultBinding: 'Ctrl+-',
    labelKey: 'menu:settings.keymaps.actions.uiZoomOut',
  },
  {
    id: 'view.uiZoomReset',
    category: 'view',
    scope: 'global',
    defaultBinding: 'Ctrl+0',
    labelKey: 'menu:settings.keymaps.actions.uiZoomReset',
  },
  {
    id: 'pdf.zoomIn',
    category: 'preview',
    scope: 'preview',
    defaultBinding: 'Alt+=',
    labelKey: 'menu:view.pdfZoomIn',
  },
  {
    id: 'pdf.zoomOut',
    category: 'preview',
    scope: 'preview',
    defaultBinding: 'Alt+-',
    labelKey: 'menu:view.pdfZoomOut',
  },
  {
    id: 'pdf.zoomReset',
    category: 'preview',
    scope: 'preview',
    defaultBinding: 'Alt+0',
    labelKey: 'menu:view.resetPdfZoom',
  },
] as const;

export const DEFAULT_KEYMAPS: Record<KeymapActionId, string> = KEYMAP_DEFINITIONS.reduce(
  (acc, definition) => {
    acc[definition.id] = definition.defaultBinding;
    return acc;
  },
  {} as Record<KeymapActionId, string>,
);

const KEYMAP_DEFINITION_BY_ID: Record<KeymapActionId, KeymapDefinition> = KEYMAP_DEFINITIONS.reduce(
  (acc, definition) => {
    acc[definition.id] = definition;
    return acc;
  },
  {} as Record<KeymapActionId, KeymapDefinition>,
);

type CanonicalModifier = 'Ctrl' | 'Alt' | 'Shift';

const MODIFIER_ALIASES: Record<string, CanonicalModifier> = {
  ctrl: 'Ctrl',
  control: 'Ctrl',
  meta: 'Ctrl',
  cmd: 'Ctrl',
  command: 'Ctrl',
  ctrlcmd: 'Ctrl',
  super: 'Ctrl',
  mod: 'Ctrl',
  alt: 'Alt',
  option: 'Alt',
  shift: 'Shift',
};

const KEY_ALIASES: Record<string, string> = {
  '=': '=',
  equal: '=',
  '+': '=',
  plus: '=',
  add: '=',
  numpadadd: '=',
  '-': '-',
  minus: '-',
  subtract: '-',
  numpadsubtract: '-',
  ',': ',',
  comma: ',',
  '.': '.',
  period: '.',
  '/': '/',
  slash: '/',
  ';': ';',
  semicolon: ';',
  "'": "'",
  quote: "'",
  '[': '[',
  bracketleft: '[',
  ']': ']',
  bracketright: ']',
  '\\': '\\',
  backslash: '\\',
  '`': '`',
  backquote: '`',
  space: 'Space',
  spacebar: 'Space',
  enter: 'Enter',
  return: 'Enter',
  tab: 'Tab',
  backspace: 'Backspace',
  delete: 'Delete',
  del: 'Delete',
  home: 'Home',
  end: 'End',
  pageup: 'PageUp',
  pagedown: 'PageDown',
  arrowup: 'ArrowUp',
  up: 'ArrowUp',
  arrowdown: 'ArrowDown',
  down: 'ArrowDown',
  arrowleft: 'ArrowLeft',
  left: 'ArrowLeft',
  arrowright: 'ArrowRight',
  right: 'ArrowRight',
};

const PURE_MODIFIER_KEYS = new Set([
  'Control',
  'Shift',
  'Alt',
  'Meta',
  'OS',
  'AltGraph',
  'ControlLeft',
  'ControlRight',
  'ShiftLeft',
  'ShiftRight',
  'AltLeft',
  'AltRight',
  'MetaLeft',
  'MetaRight',
  'OSLeft',
  'OSRight',
]);

const CODE_TO_KEY_TOKEN: Record<string, string> = {
  Equal: '=',
  NumpadAdd: '=',
  Minus: '-',
  NumpadSubtract: '-',
  Comma: ',',
  Period: '.',
  NumpadDecimal: '.',
  Slash: '/',
  NumpadDivide: '/',
  Semicolon: ';',
  Quote: "'",
  BracketLeft: '[',
  BracketRight: ']',
  Backslash: '\\',
  Backquote: '`',
  Space: 'Space',
  Enter: 'Enter',
  NumpadEnter: 'Enter',
  Tab: 'Tab',
  Backspace: 'Backspace',
  Delete: 'Delete',
  Home: 'Home',
  End: 'End',
  PageUp: 'PageUp',
  PageDown: 'PageDown',
  ArrowUp: 'ArrowUp',
  ArrowDown: 'ArrowDown',
  ArrowLeft: 'ArrowLeft',
  ArrowRight: 'ArrowRight',
};

function tokenizeBinding(raw: string): string[] | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;

  const tokens: string[] = [];
  let index = 0;

  while (index < trimmed.length) {
    while (index < trimmed.length && /\s/.test(trimmed[index])) {
      index += 1;
    }
    if (index >= trimmed.length) {
      return null;
    }

    if (trimmed[index] === '+') {
      // A '+' token is only valid as the final key (e.g. 'Ctrl++').
      const remainder = trimmed.slice(index + 1).trim();
      if (remainder.length > 0) {
        return null;
      }
      tokens.push('+');
      break;
    }

    const nextPlus = trimmed.indexOf('+', index);
    if (nextPlus === -1) {
      const token = trimmed.slice(index).trim();
      if (!token) return null;
      tokens.push(token);
      break;
    }

    const token = trimmed.slice(index, nextPlus).trim();
    if (!token) return null;
    tokens.push(token);
    index = nextPlus + 1;

    if (index >= trimmed.length) {
      // Trailing separator without a key token (e.g. 'Ctrl+').
      return null;
    }
  }

  return tokens.length > 0 ? tokens : null;
}

function normalizeMainKeyToken(token: string): string | null {
  if (token === ' ') {
    return 'Space';
  }

  const trimmed = token.trim();
  if (!trimmed) return null;

  if (/^[a-zA-Z]$/.test(trimmed)) {
    return trimmed.toUpperCase();
  }
  if (/^Key([a-zA-Z])$/i.test(trimmed)) {
    return trimmed.slice(3).toUpperCase();
  }
  if (/^[0-9]$/.test(trimmed)) {
    return trimmed;
  }
  if (/^Digit([0-9])$/i.test(trimmed)) {
    return trimmed.slice(5);
  }
  if (/^Numpad([0-9])$/i.test(trimmed)) {
    return trimmed.slice(6);
  }
  if (/^F([1-9]|1[0-2])$/i.test(trimmed)) {
    return `F${trimmed.slice(1)}`;
  }

  const lower = trimmed.toLowerCase();
  return KEY_ALIASES[lower] ?? null;
}

interface ParsedBinding {
  hasCtrl: boolean;
  hasAlt: boolean;
  hasShift: boolean;
  key: string;
}

function parseNormalizedBinding(binding: string): ParsedBinding | null {
  const normalized = normalizeKeymapBinding(binding);
  if (!normalized) return null;

  const tokens = tokenizeBinding(normalized);
  if (!tokens || tokens.length === 0) return null;

  const key = tokens[tokens.length - 1];
  const modifiers = new Set(tokens.slice(0, -1));
  return {
    hasCtrl: modifiers.has('Ctrl'),
    hasAlt: modifiers.has('Alt'),
    hasShift: modifiers.has('Shift'),
    key,
  };
}

/**
 * Normalizes a keyboard shortcut string to canonical `Ctrl+Alt+Shift+Key` form,
 * or returns `null` if the binding is malformed or lacks required modifiers.
 */
export function normalizeKeymapBinding(raw: string): string | null {
  if (typeof raw !== 'string') return null;

  const tokens = tokenizeBinding(raw);
  if (!tokens) return null;

  const modifiers = new Set<CanonicalModifier>();
  let mainKey: string | null = null;

  for (const token of tokens) {
    const modifier = MODIFIER_ALIASES[token.toLowerCase()];
    if (modifier) {
      modifiers.add(modifier);
      continue;
    }

    if (mainKey !== null) {
      return null;
    }

    const normalizedKey = normalizeMainKeyToken(token);
    if (!normalizedKey) {
      return null;
    }
    mainKey = normalizedKey;
  }

  if (!mainKey) {
    return null;
  }

  const isFunctionKey = /^F([1-9]|1[0-2])$/.test(mainKey);
  if (modifiers.size === 0 && !isFunctionKey) {
    return null;
  }

  const parts: string[] = [];
  if (modifiers.has('Ctrl')) parts.push('Ctrl');
  if (modifiers.has('Alt')) parts.push('Alt');
  if (modifiers.has('Shift')) parts.push('Shift');
  parts.push(mainKey);

  return parts.join('+');
}

function resolveKeyTokenFromEvent(event: KeyboardEvent): string | null {
  const key = event.key ?? '';
  const code = event.code ?? '';

  if (PURE_MODIFIER_KEYS.has(key) || PURE_MODIFIER_KEYS.has(code)) {
    return null;
  }

  // Resolve + / = and - / NumpadAdd / NumpadSubtract before digit codes so
  // international layouts (e.g. ES/LATAM where '=' is Shift+Digit0) map accurately.
  if (key === '+' || key === '=' || code === 'NumpadAdd') {
    return '=';
  }
  if (key === '-' || code === 'NumpadSubtract') {
    return '-';
  }

  if (/^F([1-9]|1[0-2])$/i.test(key)) {
    return `F${key.slice(1)}`;
  }
  if (/^F([1-9]|1[0-2])$/i.test(code)) {
    return `F${code.slice(1)}`;
  }

  if (/^Digit[0-9]$/.test(code)) {
    return code.slice(5);
  }
  if (/^Numpad[0-9]$/.test(code)) {
    return code.slice(6);
  }
  if (/^[0-9]$/.test(key)) {
    return key;
  }

  if (/^[a-zA-Z]$/.test(key)) {
    return key.toUpperCase();
  }
  if (/^Key[a-zA-Z]$/.test(code)) {
    return code.slice(3).toUpperCase();
  }

  if (key === ' ') {
    return 'Space';
  }
  if (key.length === 1 && KEY_ALIASES[key]) {
    return KEY_ALIASES[key];
  }

  if (CODE_TO_KEY_TOKEN[code]) {
    return CODE_TO_KEY_TOKEN[code];
  }

  return normalizeMainKeyToken(key);
}

/**
 * Converts a DOM `KeyboardEvent` into a normalized canonical binding string,
 * ignoring pure modifier presses and IME composition events.
 */
export function keyboardEventToBinding(event: KeyboardEvent): string | null {
  if (event.isComposing) return null;

  const keyToken = resolveKeyTokenFromEvent(event);
  if (!keyToken) return null;

  const parts: string[] = [];
  if (event.ctrlKey || event.metaKey) parts.push('Ctrl');
  if (event.altKey) parts.push('Alt');
  if (event.shiftKey) parts.push('Shift');
  parts.push(keyToken);

  return normalizeKeymapBinding(parts.join('+'));
}

/**
 * Matches a DOM `KeyboardEvent` against a canonical or alias binding string,
 * handling international layouts (US, ES/LATAM) and numpad zoom keys.
 */
export function matchesKeymapEvent(event: KeyboardEvent, binding: string): boolean {
  if (event.isComposing) return false;

  const parsed = parseNormalizedBinding(binding);
  if (!parsed) return false;

  const hasCtrl = Boolean(event.ctrlKey || event.metaKey);
  const hasAlt = Boolean(event.altKey);
  const hasShift = Boolean(event.shiftKey);

  if (hasCtrl !== parsed.hasCtrl || hasAlt !== parsed.hasAlt) {
    return false;
  }

  const key = event.key ?? '';
  const code = event.code ?? '';

  if (parsed.key === '=') {
    const isPlusOrEqualKey =
      key === '+' || key === '=' || code === 'Equal' || code === 'NumpadAdd';
    if (!isPlusOrEqualKey) return false;
    return parsed.hasShift ? hasShift : true;
  }

  if (parsed.key === '-') {
    const isMinusKey = key === '-' || code === 'Minus' || code === 'NumpadSubtract';
    if (!isMinusKey) return false;
    return parsed.hasShift ? hasShift : !hasShift || key === '-';
  }

  if (parsed.key === '0') {
    return (
      (key === '0' || code === 'Digit0' || code === 'Numpad0') &&
      key !== '=' &&
      hasShift === parsed.hasShift
    );
  }

  return hasShift === parsed.hasShift && resolveKeyTokenFromEvent(event) === parsed.key;
}

/**
 * Returns `true` when running on an Apple platform (`Mac`, `iPhone`, `iPad`, `iPod`).
 */
export function isMacPlatform(): boolean {
  if (typeof navigator === 'undefined') return false;
  return /Mac|iPhone|iPad|iPod/i.test(navigator.platform || navigator.userAgent);
}

/**
 * Formats a canonical keymap binding for user-facing display (`Ctrl` -> `Cmd` on macOS).
 */
export function formatBindingForDisplay(binding: string, isMac = isMacPlatform()): string {
  const parsed = parseNormalizedBinding(binding);
  if (!parsed) return binding.trim();

  const parts: string[] = [];
  if (parsed.hasCtrl) parts.push(isMac ? 'Cmd' : 'Ctrl');
  if (parsed.hasAlt) parts.push('Alt');
  if (parsed.hasShift) parts.push('Shift');
  parts.push(parsed.key === '=' ? '+' : parsed.key);

  return parts.join('+');
}

function getHotkeyKeyTokens(key: string): string[] {
  if (/^[A-Z]$/.test(key) || /^[0-9]$/.test(key) || /^F([1-9]|1[0-2])$/.test(key)) {
    return [key.toLowerCase()];
  }

  // Note: react-hotkeys-hook v4 maps '-' -> 'slash' and '+' -> 'bracketright',
  // and splits comma-separated lists on ',', so punctuation uses explicit key names.
  switch (key) {
    case '=':
      return ['equal', '='];
    case '-':
      return ['minus'];
    case ',':
      return ['comma'];
    case '.':
      return ['period'];
    case '/':
      return ['slash', '/'];
    case ';':
      return ['semicolon', ';'];
    case "'":
      return ['quote', "'"];
    case '[':
      return ['bracketleft', '['];
    case ']':
      return ['bracketright', ']'];
    case '\\':
      return ['backslash', '\\'];
    case '`':
      return ['backquote'];
    case 'Space':
      return ['space'];
    case 'Enter':
      return ['enter'];
    case 'Tab':
      return ['tab'];
    case 'Backspace':
      return ['backspace'];
    case 'Delete':
      return ['delete'];
    case 'Home':
      return ['home'];
    case 'End':
      return ['end'];
    case 'PageUp':
      return ['pageup'];
    case 'PageDown':
      return ['pagedown'];
    case 'ArrowUp':
      return ['up'];
    case 'ArrowDown':
      return ['down'];
    case 'ArrowLeft':
      return ['left'];
    case 'ArrowRight':
      return ['right'];
    default:
      return [key.toLowerCase()];
  }
}

/**
 * Converts a canonical binding into `react-hotkeys-hook` hotkey specs, expanding
 * `Ctrl` into both `ctrl+...` and `meta+...` for cross-platform parity.
 */
export function toHotkeySpec(binding: string): string | string[] {
  const parsed = parseNormalizedBinding(binding);
  if (!parsed) return [];

  const modifierPrefixes = parsed.hasCtrl ? ['ctrl', 'meta'] : [''];
  const keyTokens = getHotkeyKeyTokens(parsed.key);
  const specs: string[] = [];

  for (const primaryMod of modifierPrefixes) {
    const mods: string[] = [];
    if (primaryMod) mods.push(primaryMod);
    if (parsed.hasAlt) mods.push('alt');
    if (parsed.hasShift) mods.push('shift');

    for (const keyToken of keyTokens) {
      specs.push([...mods, keyToken].join('+'));
    }
  }

  return specs.length === 1 ? specs[0] : specs;
}

function getMonacoKeyCode(monaco: typeof monacoType, key: string): monacoType.KeyCode | null {
  if (/^[A-Z]$/.test(key)) {
    const codeKey = `Key${key}` as keyof typeof monaco.KeyCode;
    return monaco.KeyCode[codeKey] ?? null;
  }
  if (/^[0-9]$/.test(key)) {
    const codeKey = `Digit${key}` as keyof typeof monaco.KeyCode;
    return monaco.KeyCode[codeKey] ?? null;
  }
  if (/^F([1-9]|1[0-2])$/.test(key)) {
    const codeKey = key as keyof typeof monaco.KeyCode;
    return monaco.KeyCode[codeKey] ?? null;
  }

  switch (key) {
    case '=':
      return monaco.KeyCode.Equal;
    case '-':
      return monaco.KeyCode.Minus;
    case ',':
      return monaco.KeyCode.Comma;
    case '.':
      return monaco.KeyCode.Period;
    case '/':
      return monaco.KeyCode.Slash;
    case ';':
      return monaco.KeyCode.Semicolon;
    case "'":
      return monaco.KeyCode.Quote;
    case '[':
      return monaco.KeyCode.BracketLeft;
    case ']':
      return monaco.KeyCode.BracketRight;
    case '\\':
      return monaco.KeyCode.Backslash;
    case '`':
      return monaco.KeyCode.Backquote;
    case 'Space':
      return monaco.KeyCode.Space;
    case 'Enter':
      return monaco.KeyCode.Enter;
    case 'Tab':
      return monaco.KeyCode.Tab;
    case 'Backspace':
      return monaco.KeyCode.Backspace;
    case 'Delete':
      return monaco.KeyCode.Delete;
    case 'Home':
      return monaco.KeyCode.Home;
    case 'End':
      return monaco.KeyCode.End;
    case 'PageUp':
      return monaco.KeyCode.PageUp;
    case 'PageDown':
      return monaco.KeyCode.PageDown;
    case 'ArrowUp':
      return monaco.KeyCode.UpArrow;
    case 'ArrowDown':
      return monaco.KeyCode.DownArrow;
    case 'ArrowLeft':
      return monaco.KeyCode.LeftArrow;
    case 'ArrowRight':
      return monaco.KeyCode.RightArrow;
    default:
      return null;
  }
}

/**
 * Converts a canonical binding into a Monaco keybinding bitmask (`monaco.KeyMod | monaco.KeyCode`).
 */
export function toMonacoKeybinding(monaco: typeof monacoType, binding: string): number | null {
  const parsed = parseNormalizedBinding(binding);
  if (!parsed) return null;

  const keyCode = getMonacoKeyCode(monaco, parsed.key);
  if (keyCode === null) return null;

  let combined: number = keyCode;
  if (parsed.hasCtrl) combined |= monaco.KeyMod.CtrlCmd;
  if (parsed.hasAlt) combined |= monaco.KeyMod.Alt;
  if (parsed.hasShift) combined |= monaco.KeyMod.Shift;

  return combined;
}

/**
 * Detects conflicting keymap assignments across actions whose scopes overlap
 * (identical scope or either action uses `'global'`).
 */
export function findKeymapConflicts(
  keymaps: Record<KeymapActionId, string>,
): Record<KeymapActionId, KeymapActionId[]> {
  const conflicts = KEYMAP_DEFINITIONS.reduce(
    (acc, definition) => {
      acc[definition.id] = [];
      return acc;
    },
    {} as Record<KeymapActionId, KeymapActionId[]>,
  );

  const normalizedByAction = new Map<KeymapActionId, string>();
  for (const definition of KEYMAP_DEFINITIONS) {
    const normalized = normalizeKeymapBinding(keymaps[definition.id] ?? definition.defaultBinding);
    if (normalized) {
      normalizedByAction.set(definition.id, normalized);
    }
  }

  for (let i = 0; i < KEYMAP_DEFINITIONS.length; i += 1) {
    const actionA = KEYMAP_DEFINITIONS[i];
    const bindingA = normalizedByAction.get(actionA.id);
    if (!bindingA) continue;

    for (let j = i + 1; j < KEYMAP_DEFINITIONS.length; j += 1) {
      const actionB = KEYMAP_DEFINITIONS[j];
      const bindingB = normalizedByAction.get(actionB.id);
      if (!bindingB || bindingA !== bindingB) continue;

      const scopesOverlap =
        actionA.scope === actionB.scope ||
        actionA.scope === 'global' ||
        actionB.scope === 'global';

      if (scopesOverlap) {
        conflicts[actionA.id].push(actionB.id);
        conflicts[actionB.id].push(actionA.id);
      }
    }
  }

  return conflicts;
}

export function getKeymapDefinition(actionId: KeymapActionId): KeymapDefinition {
  return KEYMAP_DEFINITION_BY_ID[actionId];
}
