export const CURSOR_BLINKING_STYLES = ['blink', 'smooth', 'phase', 'expand', 'solid'] as const;
export type CursorBlinkingStyle = (typeof CURSOR_BLINKING_STYLES)[number];

export const CURSOR_STYLES = ['line', 'block', 'underline', 'line-thin', 'block-outline', 'underline-thin'] as const;
export type CursorStyle = (typeof CURSOR_STYLES)[number];

export const CURSOR_BLINKING_STORAGE_KEY = 'sciencebatch:editor-cursor-blinking';
export const CURSOR_STYLE_STORAGE_KEY = 'sciencebatch:editor-cursor-style';
export const CURSOR_PREFERENCES_CHANGED_EVENT = 'sciencebatch:cursor-preferences-changed';

export const DEFAULT_CURSOR_BLINKING: CursorBlinkingStyle = 'blink';
export const DEFAULT_CURSOR_STYLE: CursorStyle = 'line';

export const isCursorBlinkingStyle = (value: unknown): value is CursorBlinkingStyle =>
  typeof value === 'string' && (CURSOR_BLINKING_STYLES as readonly string[]).includes(value);

export const isCursorStyle = (value: unknown): value is CursorStyle =>
  typeof value === 'string' && (CURSOR_STYLES as readonly string[]).includes(value);

export const readStoredCursorBlinking = (): CursorBlinkingStyle => {
  try {
    const saved = localStorage.getItem(CURSOR_BLINKING_STORAGE_KEY);
    return isCursorBlinkingStyle(saved) ? saved : DEFAULT_CURSOR_BLINKING;
  } catch {
    return DEFAULT_CURSOR_BLINKING;
  }
};

export const readStoredCursorStyle = (): CursorStyle => {
  try {
    const saved = localStorage.getItem(CURSOR_STYLE_STORAGE_KEY);
    return isCursorStyle(saved) ? saved : DEFAULT_CURSOR_STYLE;
  } catch {
    return DEFAULT_CURSOR_STYLE;
  }
};
