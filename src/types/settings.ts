import type { SupportedLanguage } from '../i18n';
import type { AppTheme } from '../themes/ThemeContext';
import {
  DEFAULT_KEYMAPS,
  normalizeKeymapBinding,
  type KeymapActionId,
  KEYMAP_DEFINITIONS,
} from '../settings/keymaps';
import {
  DEFAULT_CURSOR_BLINKING,
  DEFAULT_CURSOR_STYLE,
  DEFAULT_FONT_FAMILY,
  DEFAULT_FONT_LIGATURES,
  DEFAULT_FONT_SIZE,
  DEFAULT_FONT_WEIGHT,
  DEFAULT_LETTER_SPACING,
  DEFAULT_LINE_HEIGHT,
  DEFAULT_TAB_SIZE,
  clampEditorFontSize,
  clampEditorLetterSpacing,
  clampEditorLineHeight,
  isCursorBlinkingStyle,
  isCursorStyle,
  isEditorFontWeight,
  isEditorTabSize,
  persistEditorPreferences,
  readStoredEditorPreferences,
  sanitizeEditorFontFamily,
  type EditorPreferences,
} from './editor';

export const APP_SETTINGS_SCHEMA_VERSION = 1;
export const APP_SETTINGS_STORAGE_KEY = 'sciencebatch:app-settings-v1';

const LEGACY_THEME_STORAGE_KEY = 'sciencebatch-app-theme';
const LEGACY_LANGUAGE_STORAGE_KEY = 'sciencebatch:language';
const LEGACY_WORD_WRAP_STORAGE_KEY = 'sciencebatch:editor-word-wrap';

const VALID_APP_THEMES: readonly AppTheme[] = [
  'obsidian-pastel',
  'coral-depths',
  'light',
  'dark',
  'monokai',
];

export const EDITOR_LINE_NUMBER_MODES = ['on', 'relative', 'off'] as const;
export type EditorLineNumbersMode = (typeof EDITOR_LINE_NUMBER_MODES)[number];

export const EDITOR_RENDER_WHITESPACE_MODES = [
  'none',
  'selection',
  'boundary',
  'trailing',
  'all',
] as const;
export type EditorRenderWhitespaceMode = (typeof EDITOR_RENDER_WHITESPACE_MODES)[number];

export const EDITOR_AUTO_CLOSING_MODES = [
  'always',
  'languageDefined',
  'beforeWhitespace',
  'never',
] as const;
export type EditorAutoClosingMode = (typeof EDITOR_AUTO_CLOSING_MODES)[number];

export const EDITOR_SMOOTH_CARET_MODES = ['off', 'explicit', 'on'] as const;
export type EditorSmoothCaretMode = (typeof EDITOR_SMOOTH_CARET_MODES)[number];

export const MIN_UI_ZOOM_PERCENT = 75;
export const MAX_UI_ZOOM_PERCENT = 175;
export const DEFAULT_UI_ZOOM_PERCENT = 100;
export const UI_ZOOM_STEP = 10;
export const UI_ZOOM_SLIDER_STEP = 5;

export const MIN_PREVIEW_ZOOM_PERCENT = 50;
export const MAX_PREVIEW_ZOOM_PERCENT = 250;
export const DEFAULT_PREVIEW_ZOOM_PERCENT = 100;
export const PREVIEW_ZOOM_STEP = 15;

export interface GeneralSettings {
  theme: AppTheme;
  language: SupportedLanguage;
  uiZoomPercent: number;
  reviewAuthorName: string;
}

export interface EditorSettings extends EditorPreferences {
  wordWrap: boolean;
  lineNumbers: EditorLineNumbersMode;
  minimap: boolean;
  renderWhitespace: EditorRenderWhitespaceMode;
  autoClosingBrackets: EditorAutoClosingMode;
  cursorSmoothCaretAnimation: EditorSmoothCaretMode;
  bracketPairColorization: boolean;
  smoothScrolling: boolean;
  compileOnSave: boolean;
}

export interface PreviewSettings {
  defaultZoomPercent: number;
}

export type KeymapSettings = Record<KeymapActionId, string>;
export type SettingsSection = 'general' | 'editor' | 'preview' | 'keymaps';

export interface AppSettings {
  schemaVersion: number;
  general: GeneralSettings;
  editor: EditorSettings;
  preview: PreviewSettings;
  keymaps: KeymapSettings;
}

export interface SettingsPatch {
  general?: Partial<GeneralSettings>;
  editor?: Partial<EditorSettings>;
  preview?: Partial<PreviewSettings>;
  keymaps?: Partial<Record<KeymapActionId, string>>;
}

export type ParseAppSettingsResult =
  | { ok: true; settings: AppSettings }
  | { ok: false; error: string };

export const DEFAULT_APP_SETTINGS: AppSettings = {
  schemaVersion: APP_SETTINGS_SCHEMA_VERSION,
  general: {
    theme: 'obsidian-pastel',
    language: 'en',
    uiZoomPercent: DEFAULT_UI_ZOOM_PERCENT,
    reviewAuthorName: '',
  },
  editor: {
    cursorBlinking: DEFAULT_CURSOR_BLINKING,
    cursorStyle: DEFAULT_CURSOR_STYLE,
    fontFamily: DEFAULT_FONT_FAMILY,
    fontSize: DEFAULT_FONT_SIZE,
    lineHeight: DEFAULT_LINE_HEIGHT,
    letterSpacing: DEFAULT_LETTER_SPACING,
    fontLigatures: DEFAULT_FONT_LIGATURES,
    fontWeight: DEFAULT_FONT_WEIGHT,
    tabSize: DEFAULT_TAB_SIZE,
    wordWrap: true,
    lineNumbers: 'on',
    minimap: true,
    renderWhitespace: 'selection',
    autoClosingBrackets: 'languageDefined',
    cursorSmoothCaretAnimation: 'off',
    bracketPairColorization: true,
    smoothScrolling: true,
    compileOnSave: false,
  },
  preview: {
    defaultZoomPercent: DEFAULT_PREVIEW_ZOOM_PERCENT,
  },
  keymaps: { ...DEFAULT_KEYMAPS },
};

export function clampUiZoomPercent(value: unknown): number {
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    return DEFAULT_UI_ZOOM_PERCENT;
  }
  return Math.min(MAX_UI_ZOOM_PERCENT, Math.max(MIN_UI_ZOOM_PERCENT, Math.round(value)));
}

export function clampPreviewZoomPercent(value: unknown): number {
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    return DEFAULT_PREVIEW_ZOOM_PERCENT;
  }
  return Math.min(MAX_PREVIEW_ZOOM_PERCENT, Math.max(MIN_PREVIEW_ZOOM_PERCENT, Math.round(value)));
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function isAppThemeValue(value: unknown): value is AppTheme {
  return typeof value === 'string' && (VALID_APP_THEMES as readonly string[]).includes(value);
}

function normalizeLanguageValue(value: unknown, fallback: SupportedLanguage): SupportedLanguage {
  if (typeof value !== 'string') return fallback;
  const trimmed = value.trim().toLowerCase();
  if (trimmed === 'en' || trimmed.startsWith('en-')) return 'en';
  if (trimmed === 'es' || trimmed.startsWith('es-')) return 'es';
  return fallback;
}

export function isEditorLineNumbersMode(value: unknown): value is EditorLineNumbersMode {
  return typeof value === 'string' && (EDITOR_LINE_NUMBER_MODES as readonly string[]).includes(value);
}

export function isEditorRenderWhitespaceMode(value: unknown): value is EditorRenderWhitespaceMode {
  return (
    typeof value === 'string' &&
    (EDITOR_RENDER_WHITESPACE_MODES as readonly string[]).includes(value)
  );
}

export function isEditorAutoClosingMode(value: unknown): value is EditorAutoClosingMode {
  return (
    typeof value === 'string' &&
    (EDITOR_AUTO_CLOSING_MODES as readonly string[]).includes(value)
  );
}

export function isEditorSmoothCaretMode(value: unknown): value is EditorSmoothCaretMode {
  return (
    typeof value === 'string' &&
    (EDITOR_SMOOTH_CARET_MODES as readonly string[]).includes(value)
  );
}

function normalizeReviewAuthorName(value: unknown): string {
  if (typeof value !== 'string') {
    return DEFAULT_APP_SETTINGS.general.reviewAuthorName;
  }
  return value.trim().slice(0, 80);
}

export function cloneAppSettings(settings: AppSettings): AppSettings {
  return {
    schemaVersion: settings.schemaVersion,
    general: { ...settings.general },
    editor: { ...settings.editor },
    preview: { ...settings.preview },
    keymaps: { ...settings.keymaps },
  };
}

/**
 * Validates and normalizes an untrusted settings object into a complete `AppSettings` payload.
 */
export function normalizeAppSettings(raw: unknown): AppSettings {
  if (!isPlainObject(raw)) {
    return cloneAppSettings(DEFAULT_APP_SETTINGS);
  }

  const rawGeneral = isPlainObject(raw.general) ? raw.general : {};
  const rawEditor = isPlainObject(raw.editor) ? raw.editor : {};
  const rawPreview = isPlainObject(raw.preview) ? raw.preview : {};
  const rawKeymaps = isPlainObject(raw.keymaps) ? raw.keymaps : {};

  const normalizedKeymaps: KeymapSettings = { ...DEFAULT_KEYMAPS };
  for (const definition of KEYMAP_DEFINITIONS) {
    const candidate = rawKeymaps[definition.id];
    if (typeof candidate === 'string') {
      const normalizedBinding = normalizeKeymapBinding(candidate);
      if (normalizedBinding) {
        normalizedKeymaps[definition.id] = normalizedBinding;
      }
    }
  }
  if (typeof rawKeymaps['file.save'] !== 'string' && typeof rawKeymaps['file.saveAndCompile'] === 'string') {
    const migratedSave = normalizeKeymapBinding(rawKeymaps['file.saveAndCompile']);
    if (migratedSave && migratedSave !== normalizedKeymaps['file.compile']) {
      normalizedKeymaps['file.save'] = migratedSave;
    }
  }

  return {
    schemaVersion: APP_SETTINGS_SCHEMA_VERSION,
    general: {
      theme: isAppThemeValue(rawGeneral.theme)
        ? rawGeneral.theme
        : DEFAULT_APP_SETTINGS.general.theme,
      language: normalizeLanguageValue(rawGeneral.language, DEFAULT_APP_SETTINGS.general.language),
      uiZoomPercent: clampUiZoomPercent(rawGeneral.uiZoomPercent),
      reviewAuthorName: normalizeReviewAuthorName(rawGeneral.reviewAuthorName),
    },
    editor: {
      cursorBlinking: isCursorBlinkingStyle(rawEditor.cursorBlinking)
        ? rawEditor.cursorBlinking
        : DEFAULT_APP_SETTINGS.editor.cursorBlinking,
      cursorStyle: isCursorStyle(rawEditor.cursorStyle)
        ? rawEditor.cursorStyle
        : DEFAULT_APP_SETTINGS.editor.cursorStyle,
      fontFamily:
        typeof rawEditor.fontFamily === 'string'
          ? sanitizeEditorFontFamily(rawEditor.fontFamily)
          : DEFAULT_APP_SETTINGS.editor.fontFamily,
      fontSize:
        typeof rawEditor.fontSize === 'number'
          ? clampEditorFontSize(rawEditor.fontSize)
          : DEFAULT_APP_SETTINGS.editor.fontSize,
      lineHeight:
        typeof rawEditor.lineHeight === 'number'
          ? clampEditorLineHeight(rawEditor.lineHeight)
          : DEFAULT_APP_SETTINGS.editor.lineHeight,
      letterSpacing:
        typeof rawEditor.letterSpacing === 'number'
          ? clampEditorLetterSpacing(rawEditor.letterSpacing)
          : DEFAULT_APP_SETTINGS.editor.letterSpacing,
      fontLigatures:
        typeof rawEditor.fontLigatures === 'boolean'
          ? rawEditor.fontLigatures
          : DEFAULT_APP_SETTINGS.editor.fontLigatures,
      fontWeight: isEditorFontWeight(rawEditor.fontWeight)
        ? rawEditor.fontWeight
        : DEFAULT_APP_SETTINGS.editor.fontWeight,
      tabSize: isEditorTabSize(rawEditor.tabSize)
        ? rawEditor.tabSize
        : DEFAULT_APP_SETTINGS.editor.tabSize,
      wordWrap:
        typeof rawEditor.wordWrap === 'boolean'
          ? rawEditor.wordWrap
          : DEFAULT_APP_SETTINGS.editor.wordWrap,
      lineNumbers: isEditorLineNumbersMode(rawEditor.lineNumbers)
        ? rawEditor.lineNumbers
        : DEFAULT_APP_SETTINGS.editor.lineNumbers,
      minimap:
        typeof rawEditor.minimap === 'boolean'
          ? rawEditor.minimap
          : DEFAULT_APP_SETTINGS.editor.minimap,
      renderWhitespace: isEditorRenderWhitespaceMode(rawEditor.renderWhitespace)
        ? rawEditor.renderWhitespace
        : DEFAULT_APP_SETTINGS.editor.renderWhitespace,
      autoClosingBrackets: isEditorAutoClosingMode(rawEditor.autoClosingBrackets)
        ? rawEditor.autoClosingBrackets
        : DEFAULT_APP_SETTINGS.editor.autoClosingBrackets,
      cursorSmoothCaretAnimation: isEditorSmoothCaretMode(rawEditor.cursorSmoothCaretAnimation)
        ? rawEditor.cursorSmoothCaretAnimation
        : DEFAULT_APP_SETTINGS.editor.cursorSmoothCaretAnimation,
      bracketPairColorization:
        typeof rawEditor.bracketPairColorization === 'boolean'
          ? rawEditor.bracketPairColorization
          : DEFAULT_APP_SETTINGS.editor.bracketPairColorization,
      smoothScrolling:
        typeof rawEditor.smoothScrolling === 'boolean'
          ? rawEditor.smoothScrolling
          : DEFAULT_APP_SETTINGS.editor.smoothScrolling,
      compileOnSave:
        typeof rawEditor.compileOnSave === 'boolean'
          ? rawEditor.compileOnSave
          : DEFAULT_APP_SETTINGS.editor.compileOnSave,
    },
    preview: {
      defaultZoomPercent:
        typeof rawPreview.defaultZoomPercent === 'number'
          ? clampPreviewZoomPercent(rawPreview.defaultZoomPercent)
          : DEFAULT_APP_SETTINGS.preview.defaultZoomPercent,
    },
    keymaps: normalizedKeymaps,
  };
}

/**
 * Parses and normalizes a raw JSON string into `AppSettings`, rejecting non-object payloads.
 */
export function parseAppSettingsJson(rawJson: string): ParseAppSettingsResult {
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawJson);
  } catch (err) {
    return {
      ok: false,
      error: err instanceof Error ? err.message : 'Invalid JSON syntax.',
    };
  }

  if (!isPlainObject(parsed)) {
    return {
      ok: false,
      error: 'Settings payload must be a JSON object.',
    };
  }

  return {
    ok: true,
    settings: normalizeAppSettings(parsed),
  };
}

/**
 * Serializes `AppSettings` to deterministic pretty-printed JSON suitable for `settings.json`.
 */
export function serializeAppSettings(settings: AppSettings): string {
  return `${JSON.stringify(normalizeAppSettings(settings), null, 2)}\n`;
}

function safeReadStorage(key: string): string | null {
  try {
    if (typeof window !== 'undefined' && window.localStorage) {
      return window.localStorage.getItem(key);
    }
    if (typeof localStorage !== 'undefined') {
      return localStorage.getItem(key);
    }
  } catch {
    // Ignore storage access errors in restricted environments.
  }
  return null;
}

function safeWriteStorage(key: string, value: string): void {
  try {
    if (typeof window !== 'undefined' && window.localStorage) {
      window.localStorage.setItem(key, value);
      return;
    }
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(key, value);
    }
  } catch {
    // Ignore storage access errors in restricted environments.
  }
}

function detectFallbackLanguage(): SupportedLanguage {
  const stored = safeReadStorage(LEGACY_LANGUAGE_STORAGE_KEY);
  if (stored === 'en' || stored === 'es') {
    return stored;
  }
  if (typeof navigator !== 'undefined') {
    const candidate = navigator.language || navigator.languages?.[0];
    return normalizeLanguageValue(candidate, DEFAULT_APP_SETTINGS.general.language);
  }
  return DEFAULT_APP_SETTINGS.general.language;
}

/**
 * Builds a unified `AppSettings` object from legacy scattered `localStorage` preferences.
 */
export function migrateLegacyLocalStorageSettings(): AppSettings {
  const legacyTheme = safeReadStorage(LEGACY_THEME_STORAGE_KEY);
  const legacyLanguage = detectFallbackLanguage();
  const legacyEditor = readStoredEditorPreferences();
  const legacyWordWrap = safeReadStorage(LEGACY_WORD_WRAP_STORAGE_KEY);

  return normalizeAppSettings({
    schemaVersion: APP_SETTINGS_SCHEMA_VERSION,
    general: {
      theme: isAppThemeValue(legacyTheme) ? legacyTheme : DEFAULT_APP_SETTINGS.general.theme,
      language: legacyLanguage,
      uiZoomPercent: DEFAULT_UI_ZOOM_PERCENT,
      reviewAuthorName: DEFAULT_APP_SETTINGS.general.reviewAuthorName,
    },
    editor: {
      ...legacyEditor,
      wordWrap: legacyWordWrap === null ? DEFAULT_APP_SETTINGS.editor.wordWrap : legacyWordWrap === 'true',
      lineNumbers: DEFAULT_APP_SETTINGS.editor.lineNumbers,
      minimap: DEFAULT_APP_SETTINGS.editor.minimap,
      renderWhitespace: DEFAULT_APP_SETTINGS.editor.renderWhitespace,
      autoClosingBrackets: DEFAULT_APP_SETTINGS.editor.autoClosingBrackets,
      cursorSmoothCaretAnimation: DEFAULT_APP_SETTINGS.editor.cursorSmoothCaretAnimation,
      bracketPairColorization: DEFAULT_APP_SETTINGS.editor.bracketPairColorization,
      smoothScrolling: DEFAULT_APP_SETTINGS.editor.smoothScrolling,
      compileOnSave: DEFAULT_APP_SETTINGS.editor.compileOnSave,
    },
    preview: {
      defaultZoomPercent: DEFAULT_PREVIEW_ZOOM_PERCENT,
    },
    keymaps: { ...DEFAULT_KEYMAPS },
  });
}

/**
 * Synchronously reads cached unified settings from `localStorage`, falling back to legacy migration.
 */
export function readCachedAppSettings(): AppSettings {
  const cached = safeReadStorage(APP_SETTINGS_STORAGE_KEY);
  if (cached !== null) {
    const parsed = parseAppSettingsJson(cached);
    if (parsed.ok) {
      return parsed.settings;
    }
  }
  return migrateLegacyLocalStorageSettings();
}

/**
 * Persists unified settings into the synchronous `localStorage` cache.
 */
export function writeCachedAppSettings(settings: AppSettings): void {
  safeWriteStorage(APP_SETTINGS_STORAGE_KEY, serializeAppSettings(settings));
}

/**
 * Mirrors unified settings back to legacy `localStorage` keys for backward compatibility.
 */
export function mirrorLegacyLocalStorageSettings(settings: AppSettings): void {
  const normalized = normalizeAppSettings(settings);
  safeWriteStorage(LEGACY_THEME_STORAGE_KEY, normalized.general.theme);
  safeWriteStorage(LEGACY_LANGUAGE_STORAGE_KEY, normalized.general.language);
  safeWriteStorage(LEGACY_WORD_WRAP_STORAGE_KEY, String(normalized.editor.wordWrap));
  persistEditorPreferences(normalized.editor);
}
