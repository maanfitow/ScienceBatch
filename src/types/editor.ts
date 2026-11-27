export const CURSOR_BLINKING_STYLES = ['blink', 'smooth', 'phase', 'expand', 'solid'] as const;
export type CursorBlinkingStyle = (typeof CURSOR_BLINKING_STYLES)[number];

export const CURSOR_STYLES = ['line', 'block', 'underline', 'line-thin', 'block-outline', 'underline-thin'] as const;
export type CursorStyle = (typeof CURSOR_STYLES)[number];

export const CURSOR_BLINKING_STORAGE_KEY = 'sciencebatch:editor-cursor-blinking';
export const CURSOR_STYLE_STORAGE_KEY = 'sciencebatch:editor-cursor-style';
export const CURSOR_PREFERENCES_CHANGED_EVENT = 'sciencebatch:cursor-preferences-changed';

export const DEFAULT_CURSOR_BLINKING: CursorBlinkingStyle = 'blink';
export const DEFAULT_CURSOR_STYLE: CursorStyle = 'line';

export interface SystemFontInfo {
  family: string;
  monospaced: boolean;
}

export const FONT_SIZE_STORAGE_KEY = 'sciencebatch:editor-font-size';
export const DEFAULT_FONT_SIZE = 14;
export const MIN_FONT_SIZE = 10;
export const MAX_FONT_SIZE = 28;

export const FONT_FAMILY_STORAGE_KEY = 'sciencebatch:editor-font-family';
export const DEFAULT_FONT_FAMILY = '';
export const DEFAULT_EDITOR_FONT_STACK = "'JetBrains Mono', 'Fira Code', 'Cascadia Code', Consolas, monospace";

export const LINE_HEIGHT_STORAGE_KEY = 'sciencebatch:editor-line-height';
export const DEFAULT_LINE_HEIGHT = 0;
export const MIN_LINE_HEIGHT = 1.1;
export const MAX_LINE_HEIGHT = 2.4;

export const LETTER_SPACING_STORAGE_KEY = 'sciencebatch:editor-letter-spacing';
export const DEFAULT_LETTER_SPACING = 0;
export const MIN_LETTER_SPACING = -1;
export const MAX_LETTER_SPACING = 4;

export const FONT_LIGATURES_STORAGE_KEY = 'sciencebatch:editor-font-ligatures';
export const DEFAULT_FONT_LIGATURES = true;

export const EDITOR_FONT_WEIGHTS = ['normal', '500', '600', '700'] as const;
export type EditorFontWeight = (typeof EDITOR_FONT_WEIGHTS)[number];
export const FONT_WEIGHT_STORAGE_KEY = 'sciencebatch:editor-font-weight';
export const DEFAULT_FONT_WEIGHT: EditorFontWeight = 'normal';

export const EDITOR_TAB_SIZES = [2, 4] as const;
export type EditorTabSize = (typeof EDITOR_TAB_SIZES)[number];
export const TAB_SIZE_STORAGE_KEY = 'sciencebatch:editor-tab-size';
export const DEFAULT_TAB_SIZE: EditorTabSize = 2;

export const EDITOR_PREFERENCES_CHANGED_EVENT = 'sciencebatch:editor-preferences-changed';

export interface EditorPreferences {
  cursorBlinking: CursorBlinkingStyle;
  cursorStyle: CursorStyle;
  fontFamily: string;
  fontSize: number;
  lineHeight: number;
  letterSpacing: number;
  fontLigatures: boolean;
  fontWeight: EditorFontWeight;
  tabSize: EditorTabSize;
}

export const DEFAULT_EDITOR_PREFERENCES: EditorPreferences = {
  cursorBlinking: DEFAULT_CURSOR_BLINKING,
  cursorStyle: DEFAULT_CURSOR_STYLE,
  fontFamily: DEFAULT_FONT_FAMILY,
  fontSize: DEFAULT_FONT_SIZE,
  lineHeight: DEFAULT_LINE_HEIGHT,
  letterSpacing: DEFAULT_LETTER_SPACING,
  fontLigatures: DEFAULT_FONT_LIGATURES,
  fontWeight: DEFAULT_FONT_WEIGHT,
  tabSize: DEFAULT_TAB_SIZE,
};

export const isCursorBlinkingStyle = (value: unknown): value is CursorBlinkingStyle =>
  typeof value === 'string' && (CURSOR_BLINKING_STYLES as readonly string[]).includes(value);

export const isCursorStyle = (value: unknown): value is CursorStyle =>
  typeof value === 'string' && (CURSOR_STYLES as readonly string[]).includes(value);

export const isEditorFontWeight = (value: unknown): value is EditorFontWeight =>
  typeof value === 'string' && (EDITOR_FONT_WEIGHTS as readonly string[]).includes(value);

export const isEditorTabSize = (value: unknown): value is EditorTabSize =>
  typeof value === 'number' && (EDITOR_TAB_SIZES as readonly number[]).includes(value);

export const clampEditorFontSize = (value: unknown): number => {
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    return DEFAULT_FONT_SIZE;
  }
  return Math.min(MAX_FONT_SIZE, Math.max(MIN_FONT_SIZE, Math.round(value)));
};

export const clampEditorLineHeight = (value: unknown): number => {
  if (typeof value !== 'number' || !Number.isFinite(value) || value < 0) {
    return DEFAULT_LINE_HEIGHT;
  }
  if (value === 0) {
    return 0;
  }
  return Math.min(MAX_LINE_HEIGHT, Math.max(MIN_LINE_HEIGHT, Math.round(value * 100) / 100));
};

export const clampEditorLetterSpacing = (value: unknown): number => {
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    return DEFAULT_LETTER_SPACING;
  }
  return Math.min(MAX_LETTER_SPACING, Math.max(MIN_LETTER_SPACING, Math.round(value * 100) / 100));
};

export const sanitizeEditorFontFamily = (fontFamily: string): string =>
  fontFamily.replace(/[;{}\r\n"'\\]/g, '').trim();

export const resolveEditorFontFamily = (fontFamily: string): string => {
  if (!fontFamily.trim()) {
    return DEFAULT_EDITOR_FONT_STACK;
  }
  const sanitized = sanitizeEditorFontFamily(fontFamily);
  if (!sanitized) {
    return DEFAULT_EDITOR_FONT_STACK;
  }
  return `'${sanitized}', 'JetBrains Mono', monospace`;
};

const safeReadStorage = (key: string): string | null => {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
};

const safeWriteStorage = (key: string, value: string): void => {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Ignore storage errors in restricted environments.
  }
};

export const readStoredCursorBlinking = (): CursorBlinkingStyle => {
  const saved = safeReadStorage(CURSOR_BLINKING_STORAGE_KEY);
  return isCursorBlinkingStyle(saved) ? saved : DEFAULT_CURSOR_BLINKING;
};

export const readStoredCursorStyle = (): CursorStyle => {
  const saved = safeReadStorage(CURSOR_STYLE_STORAGE_KEY);
  return isCursorStyle(saved) ? saved : DEFAULT_CURSOR_STYLE;
};

export const readStoredFontSize = (): number => {
  const saved = safeReadStorage(FONT_SIZE_STORAGE_KEY);
  if (saved === null) return DEFAULT_FONT_SIZE;
  const parsed = Number.parseInt(saved, 10);
  return Number.isFinite(parsed) ? clampEditorFontSize(parsed) : DEFAULT_FONT_SIZE;
};

export const readStoredFontFamily = (): string => {
  const saved = safeReadStorage(FONT_FAMILY_STORAGE_KEY);
  return typeof saved === 'string' ? sanitizeEditorFontFamily(saved) : DEFAULT_FONT_FAMILY;
};

export const readStoredLineHeight = (): number => {
  const saved = safeReadStorage(LINE_HEIGHT_STORAGE_KEY);
  if (saved === null) return DEFAULT_LINE_HEIGHT;
  const parsed = Number(saved);
  return Number.isFinite(parsed) ? clampEditorLineHeight(parsed) : DEFAULT_LINE_HEIGHT;
};

export const readStoredLetterSpacing = (): number => {
  const saved = safeReadStorage(LETTER_SPACING_STORAGE_KEY);
  if (saved === null) return DEFAULT_LETTER_SPACING;
  const parsed = Number(saved);
  return Number.isFinite(parsed) ? clampEditorLetterSpacing(parsed) : DEFAULT_LETTER_SPACING;
};

export const readStoredFontLigatures = (): boolean => {
  const saved = safeReadStorage(FONT_LIGATURES_STORAGE_KEY);
  if (saved === null) return DEFAULT_FONT_LIGATURES;
  return saved === 'true';
};

export const readStoredFontWeight = (): EditorFontWeight => {
  const saved = safeReadStorage(FONT_WEIGHT_STORAGE_KEY);
  return isEditorFontWeight(saved) ? saved : DEFAULT_FONT_WEIGHT;
};

export const readStoredTabSize = (): EditorTabSize => {
  const saved = safeReadStorage(TAB_SIZE_STORAGE_KEY);
  if (saved === null) return DEFAULT_TAB_SIZE;
  const parsed = Number.parseInt(saved, 10);
  return isEditorTabSize(parsed) ? parsed : DEFAULT_TAB_SIZE;
};

export const readStoredEditorPreferences = (): EditorPreferences => ({
  cursorBlinking: readStoredCursorBlinking(),
  cursorStyle: readStoredCursorStyle(),
  fontFamily: readStoredFontFamily(),
  fontSize: readStoredFontSize(),
  lineHeight: readStoredLineHeight(),
  letterSpacing: readStoredLetterSpacing(),
  fontLigatures: readStoredFontLigatures(),
  fontWeight: readStoredFontWeight(),
  tabSize: readStoredTabSize(),
});

export const persistEditorPreferences = (partial: Partial<EditorPreferences>): void => {
  if (isCursorBlinkingStyle(partial.cursorBlinking)) {
    safeWriteStorage(CURSOR_BLINKING_STORAGE_KEY, partial.cursorBlinking);
  }
  if (isCursorStyle(partial.cursorStyle)) {
    safeWriteStorage(CURSOR_STYLE_STORAGE_KEY, partial.cursorStyle);
  }
  if (typeof partial.fontFamily === 'string') {
    safeWriteStorage(FONT_FAMILY_STORAGE_KEY, sanitizeEditorFontFamily(partial.fontFamily));
  }
  if (typeof partial.fontSize === 'number') {
    safeWriteStorage(FONT_SIZE_STORAGE_KEY, String(clampEditorFontSize(partial.fontSize)));
  }
  if (typeof partial.lineHeight === 'number') {
    safeWriteStorage(LINE_HEIGHT_STORAGE_KEY, String(clampEditorLineHeight(partial.lineHeight)));
  }
  if (typeof partial.letterSpacing === 'number') {
    safeWriteStorage(LETTER_SPACING_STORAGE_KEY, String(clampEditorLetterSpacing(partial.letterSpacing)));
  }
  if (typeof partial.fontLigatures === 'boolean') {
    safeWriteStorage(FONT_LIGATURES_STORAGE_KEY, String(partial.fontLigatures));
  }
  if (isEditorFontWeight(partial.fontWeight)) {
    safeWriteStorage(FONT_WEIGHT_STORAGE_KEY, partial.fontWeight);
  }
  if (isEditorTabSize(partial.tabSize)) {
    safeWriteStorage(TAB_SIZE_STORAGE_KEY, String(partial.tabSize));
  }
};
