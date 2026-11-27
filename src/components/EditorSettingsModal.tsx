import React, { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Check, Eye, RefreshCw, RotateCcw, Search, SlidersHorizontal, TextCursor, Type, X } from 'lucide-react';
import { loadSystemFonts } from '../editor/systemFonts';
import {
  CURSOR_BLINKING_STYLES,
  CURSOR_STYLES,
  EDITOR_FONT_WEIGHTS,
  EDITOR_TAB_SIZES,
  MAX_FONT_SIZE,
  MAX_LETTER_SPACING,
  MIN_FONT_SIZE,
  MIN_LETTER_SPACING,
  resolveEditorFontFamily,
  type EditorFontWeight,
  type EditorPreferences,
  type EditorTabSize,
  type SystemFontInfo,
} from '../types/editor';

interface EditorSettingsModalProps {
  isOpen: boolean;
  preferences: EditorPreferences;
  wordWrap: boolean;
  onUpdatePreferences: (partial: Partial<EditorPreferences>) => void;
  onResetPreferences: () => void;
  onToggleWordWrap: () => void;
  onClose: () => void;
}

const LINE_HEIGHT_PRESETS = [0, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 1.9, 2.0, 2.1, 2.2];

const PREVIEW_SNIPPET = [
  '% LaTeX & Typst typography preview',
  '\\newcommand{\\map}[2]{#1 -> #2} % != >= <=',
  '#set text(font: "JetBrains Mono", size: 11pt)',
  '$ f(x) := x^2 => f\'(x) != 0 $',
].join('\n');

export const EditorSettingsModal: React.FC<EditorSettingsModalProps> = ({
  isOpen,
  preferences,
  wordWrap,
  onUpdatePreferences,
  onResetPreferences,
  onToggleWordWrap,
  onClose,
}) => {
  const { t } = useTranslation(['menu', 'common']);
  const [systemFonts, setSystemFonts] = useState<SystemFontInfo[]>([]);
  const [isLoadingFonts, setIsLoadingFonts] = useState(false);
  const [fontSearch, setFontSearch] = useState('');
  const [monospaceOnly, setMonospaceOnly] = useState(false);

  useEffect(() => {
    if (!isOpen) return;
    let cancelled = false;
    setIsLoadingFonts(true);
    void loadSystemFonts(false)
      .then((fonts) => {
        if (!cancelled) {
          setSystemFonts(fonts);
        }
      })
      .finally(() => {
        if (!cancelled) {
          setIsLoadingFonts(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [isOpen]);

  useEffect(() => {
    if (!isOpen) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [isOpen, onClose]);

  const filteredFonts = useMemo(() => {
    const query = fontSearch.trim().toLowerCase();
    return systemFonts.filter((font) => {
      if (monospaceOnly && !font.monospaced) return false;
      if (query && !font.family.toLowerCase().includes(query)) return false;
      return true;
    });
  }, [systemFonts, fontSearch, monospaceOnly]);

  const lineHeightOptions = useMemo(() => {
    if (LINE_HEIGHT_PRESETS.includes(preferences.lineHeight)) {
      return LINE_HEIGHT_PRESETS;
    }
    return [...LINE_HEIGHT_PRESETS, preferences.lineHeight].sort((a, b) => a - b);
  }, [preferences.lineHeight]);

  if (!isOpen) return null;

  const handleRefreshFonts = async () => {
    setIsLoadingFonts(true);
    try {
      const fonts = await loadSystemFonts(true);
      setSystemFonts(fonts);
    } finally {
      setIsLoadingFonts(false);
    }
  };

  const resolvedPreviewFont = resolveEditorFontFamily(preferences.fontFamily);
  const isBundledDefaultSelected = preferences.fontFamily.trim() === '';

  return (
    <div className="modal-overlay" onClick={onClose}>
      <div
        className="modal-card editor-settings-modal-card"
        role="dialog"
        aria-modal="true"
        aria-labelledby="editor-settings-modal-title"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="modal-header">
          <div className="modal-title-group">
            <SlidersHorizontal size={18} className="modal-title-icon" />
            <h3 id="editor-settings-modal-title">{t('menu:editorSettingsModal.title')}</h3>
          </div>
          <button
            type="button"
            className="btn-modal-close"
            aria-label={t('menu:editorSettingsModal.closeAria')}
            onClick={onClose}
          >
            <X size={17} />
          </button>
        </div>

        <div className="modal-body editor-settings-modal-body">
          {/* Section 1: Font & Typography */}
          <section className="editor-settings-section">
            <div className="editor-settings-section-title">
              <Type size={14} aria-hidden="true" />
              <span>{t('menu:editorSettingsModal.sections.fontAndTypography')}</span>
            </div>

            <div className="modal-field">
              <div className="editor-settings-font-header">
                <label className="modal-label" htmlFor="editor-font-search-input">
                  {t('menu:editorSettingsModal.fontFamilyLabel')}
                </label>
                <div className="editor-settings-font-actions">
                  <button
                    type="button"
                    className={`editor-settings-pill-btn${isBundledDefaultSelected ? ' is-active' : ''}`}
                    onClick={() => onUpdatePreferences({ fontFamily: '' })}
                  >
                    {isBundledDefaultSelected && <Check size={12} aria-hidden="true" />}
                    <span>{t('menu:editorSettingsModal.bundledDefaultButton')}</span>
                  </button>
                  <button
                    type="button"
                    className="editor-settings-pill-btn"
                    aria-label={t('menu:editorSettingsModal.refreshFontsAria')}
                    disabled={isLoadingFonts}
                    onClick={() => { void handleRefreshFonts(); }}
                  >
                    <RefreshCw size={12} className={isLoadingFonts ? 'spin' : undefined} aria-hidden="true" />
                    <span>{t('menu:editorSettingsModal.refreshFonts')}</span>
                  </button>
                </div>
              </div>

              <div className="editor-settings-font-toolbar">
                <div className="editor-settings-search-wrap">
                  <Search size={13} className="editor-settings-search-icon" aria-hidden="true" />
                  <input
                    id="editor-font-search-input"
                    type="text"
                    className="modal-input editor-settings-search-input"
                    value={fontSearch}
                    onChange={(event) => setFontSearch(event.target.value)}
                    placeholder={t('menu:editorSettingsModal.searchFontsPlaceholder')}
                    aria-label={t('menu:editorSettingsModal.searchFontsAria')}
                  />
                </div>
                <label className="editor-settings-checkbox-inline">
                  <input
                    type="checkbox"
                    checked={monospaceOnly}
                    onChange={(event) => setMonospaceOnly(event.target.checked)}
                  />
                  <span>{t('menu:editorSettingsModal.monospaceOnly')}</span>
                </label>
              </div>

              <div className="editor-settings-font-list" role="listbox" aria-label={t('menu:editorSettingsModal.fontFamilyLabel')}>
                {isLoadingFonts && systemFonts.length === 0 ? (
                  <div className="editor-settings-font-empty">{t('menu:editorSettingsModal.loadingFonts')}</div>
                ) : systemFonts.length === 0 ? (
                  <div className="editor-settings-font-empty">{t('menu:editorSettingsModal.noSystemFontsHint')}</div>
                ) : filteredFonts.length === 0 ? (
                  <div className="editor-settings-font-empty">{t('menu:editorSettingsModal.noMatchingFonts')}</div>
                ) : (
                  filteredFonts.map((font) => {
                    const isSelected = preferences.fontFamily === font.family;
                    return (
                      <button
                        type="button"
                        key={font.family}
                        role="option"
                        aria-selected={isSelected}
                        className={`editor-settings-font-option${isSelected ? ' is-selected' : ''}`}
                        onClick={() => onUpdatePreferences({ fontFamily: font.family })}
                      >
                        <span
                          className="editor-settings-font-name"
                          style={{ fontFamily: resolveEditorFontFamily(font.family) }}
                        >
                          {font.family}
                        </span>
                        <span className="editor-settings-font-meta">
                          {font.monospaced && (
                            <span className="editor-settings-mono-badge">
                              {t('menu:editorSettingsModal.monoBadge')}
                            </span>
                          )}
                          {isSelected && <Check size={13} className="editor-settings-check-icon" aria-hidden="true" />}
                        </span>
                      </button>
                    );
                  })
                )}
              </div>
            </div>

            <div className="editor-settings-grid">
              <div className="modal-field">
                <div className="editor-settings-field-head">
                  <label className="modal-label" htmlFor="editor-font-size-range">
                    {t('menu:editorSettingsModal.fontSizeLabel')}
                  </label>
                  <span className="editor-settings-value-badge">
                    {t('menu:editorSettingsModal.fontSizeValue', { size: preferences.fontSize })}
                  </span>
                </div>
                <input
                  id="editor-font-size-range"
                  type="range"
                  className="editor-settings-range"
                  min={MIN_FONT_SIZE}
                  max={MAX_FONT_SIZE}
                  step={1}
                  value={preferences.fontSize}
                  onChange={(event) => onUpdatePreferences({ fontSize: Number(event.target.value) })}
                />
              </div>

              <div className="modal-field">
                <label className="modal-label" htmlFor="editor-line-height-select">
                  {t('menu:editorSettingsModal.lineHeightLabel')}
                </label>
                <select
                  id="editor-line-height-select"
                  className="modal-input editor-settings-select"
                  value={preferences.lineHeight}
                  onChange={(event) => onUpdatePreferences({ lineHeight: Number(event.target.value) })}
                >
                  {lineHeightOptions.map((lh) => (
                    <option key={lh} value={lh}>
                      {lh === 0 ? t('menu:editorSettingsModal.lineHeightAuto') : lh.toFixed(1)}
                    </option>
                  ))}
                </select>
              </div>

              <div className="modal-field">
                <div className="editor-settings-field-head">
                  <label className="modal-label" htmlFor="editor-letter-spacing-range">
                    {t('menu:editorSettingsModal.letterSpacingLabel')}
                  </label>
                  <span className="editor-settings-value-badge">
                    {t('menu:editorSettingsModal.letterSpacingValue', { value: preferences.letterSpacing })}
                  </span>
                </div>
                <input
                  id="editor-letter-spacing-range"
                  type="range"
                  className="editor-settings-range"
                  min={MIN_LETTER_SPACING}
                  max={MAX_LETTER_SPACING}
                  step={0.5}
                  value={preferences.letterSpacing}
                  onChange={(event) => onUpdatePreferences({ letterSpacing: Number(event.target.value) })}
                />
              </div>

              <div className="modal-field">
                <label className="modal-label" htmlFor="editor-font-weight-select">
                  {t('menu:editorSettingsModal.fontWeightLabel')}
                </label>
                <select
                  id="editor-font-weight-select"
                  className="modal-input editor-settings-select"
                  value={preferences.fontWeight}
                  onChange={(event) => onUpdatePreferences({ fontWeight: event.target.value as EditorFontWeight })}
                >
                  {EDITOR_FONT_WEIGHTS.map((weight) => (
                    <option key={weight} value={weight}>
                      {t(`menu:editorSettingsModal.fontWeightOptions.${weight}`)}
                    </option>
                  ))}
                </select>
              </div>

              <div className="modal-field">
                <label className="modal-label" htmlFor="editor-tab-size-select">
                  {t('menu:editorSettingsModal.tabSizeLabel')}
                </label>
                <select
                  id="editor-tab-size-select"
                  className="modal-input editor-settings-select"
                  value={preferences.tabSize}
                  onChange={(event) => onUpdatePreferences({ tabSize: Number(event.target.value) as EditorTabSize })}
                >
                  {EDITOR_TAB_SIZES.map((size) => (
                    <option key={size} value={size}>
                      {t('menu:editorSettingsModal.tabSizeSpaces', { count: size })}
                    </option>
                  ))}
                </select>
              </div>

              <div className="editor-settings-toggles">
                <label className="editor-settings-checkbox-card">
                  <input
                    type="checkbox"
                    checked={preferences.fontLigatures}
                    onChange={(event) => onUpdatePreferences({ fontLigatures: event.target.checked })}
                  />
                  <span>{t('menu:editorSettingsModal.fontLigaturesLabel')}</span>
                </label>
                <label className="editor-settings-checkbox-card">
                  <input
                    type="checkbox"
                    checked={wordWrap}
                    onChange={onToggleWordWrap}
                  />
                  <span>{t('menu:editorSettingsModal.wordWrapLabel')}</span>
                </label>
              </div>
            </div>
          </section>

          {/* Section 2: Live Preview */}
          <section className="editor-settings-section">
            <div className="editor-settings-section-title">
              <Eye size={14} aria-hidden="true" />
              <span>{t('menu:editorSettingsModal.sections.livePreview')}</span>
            </div>
            <pre
              className="editor-settings-preview"
              aria-label={t('menu:editorSettingsModal.previewAriaLabel')}
              style={{
                fontFamily: resolvedPreviewFont,
                fontSize: `${preferences.fontSize}px`,
                lineHeight: preferences.lineHeight === 0 ? 1.5 : preferences.lineHeight,
                letterSpacing: `${preferences.letterSpacing}px`,
                fontWeight: preferences.fontWeight,
                fontVariantLigatures: preferences.fontLigatures ? 'normal' : 'none',
                fontFeatureSettings: preferences.fontLigatures ? '"liga" 1, "calt" 1' : '"liga" 0, "calt" 0',
              }}
            >
              <code>{PREVIEW_SNIPPET}</code>
            </pre>
          </section>

          {/* Section 3: Cursor */}
          <section className="editor-settings-section">
            <div className="editor-settings-section-title">
              <TextCursor size={14} aria-hidden="true" />
              <span>{t('menu:editorSettingsModal.sections.cursor')}</span>
            </div>

            <div className="editor-settings-grid">
              <div className="modal-field">
                <label className="modal-label" htmlFor="editor-cursor-blinking-select">
                  {t('menu:editorSettingsModal.cursorBlinkingLabel')}
                </label>
                <select
                  id="editor-cursor-blinking-select"
                  className="modal-input editor-settings-select"
                  value={preferences.cursorBlinking}
                  onChange={(event) =>
                    onUpdatePreferences({ cursorBlinking: event.target.value as EditorPreferences['cursorBlinking'] })
                  }
                >
                  {CURSOR_BLINKING_STYLES.map((style) => (
                    <option key={style} value={style}>
                      {t(`menu:view.cursorBlinkingOptions.${style}`)}
                    </option>
                  ))}
                </select>
              </div>

              <div className="modal-field">
                <label className="modal-label" htmlFor="editor-cursor-style-select">
                  {t('menu:editorSettingsModal.cursorStyleLabel')}
                </label>
                <select
                  id="editor-cursor-style-select"
                  className="modal-input editor-settings-select"
                  value={preferences.cursorStyle}
                  onChange={(event) =>
                    onUpdatePreferences({ cursorStyle: event.target.value as EditorPreferences['cursorStyle'] })
                  }
                >
                  {CURSOR_STYLES.map((style) => (
                    <option key={style} value={style}>
                      {t(`menu:view.cursorStyleOptions.${style}`)}
                    </option>
                  ))}
                </select>
              </div>
            </div>
          </section>
        </div>

        <div className="modal-footer editor-settings-modal-footer">
          <button type="button" className="btn-secondary" onClick={onResetPreferences}>
            <RotateCcw size={14} aria-hidden="true" />
            <span>{t('menu:editorSettingsModal.resetToDefaults')}</span>
          </button>
          <button type="button" className="btn-primary" onClick={onClose}>
            <span>{t('common:actions.done')}</span>
          </button>
        </div>
      </div>
    </div>
  );
};
