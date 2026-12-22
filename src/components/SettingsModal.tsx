import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { invoke } from '@tauri-apps/api/core';
import {
  AlertCircle,
  AlertTriangle,
  Braces,
  Check,
  CheckCircle2,
  Eye,
  FolderOpen,
  Keyboard,
  Loader2,
  Minus,
  Package,
  Plus,
  RefreshCw,
  RotateCcw,
  Search,
  SlidersHorizontal,
  Sparkles,
  TextCursor,
  Type,
  X,
} from 'lucide-react';
import { SUPPORTED_LANGUAGES, type SupportedLanguage } from '../i18n';
import { THEME_OPTIONS } from '../themes/ThemeContext';
import { useSettings } from '../settings/SettingsContext';
import {
  DEFAULT_KEYMAPS,
  KEYMAP_DEFINITIONS,
  findKeymapConflicts,
  formatBindingForDisplay,
  getKeymapDefinition,
  keyboardEventToBinding,
  type KeymapActionId,
  type KeymapCategory,
} from '../settings/keymaps';
import { getCachedSystemFonts, loadSystemFonts } from '../editor/systemFonts';
import {
  CURSOR_BLINKING_STYLES,
  CURSOR_STYLES,
  DEFAULT_CURSOR_BLINKING,
  DEFAULT_CURSOR_STYLE,
  EDITOR_FONT_WEIGHTS,
  EDITOR_TAB_SIZES,
  MAX_FONT_SIZE,
  MAX_LETTER_SPACING,
  MIN_FONT_SIZE,
  MIN_LETTER_SPACING,
  resolveEditorFontFamily,
  type EditorFontWeight,
  type EditorTabSize,
  type SystemFontInfo,
} from '../types/editor';
import {
  DEFAULT_APP_SETTINGS,
  DEFAULT_PREVIEW_ZOOM_PERCENT,
  DEFAULT_UI_ZOOM_PERCENT,
  EDITOR_AUTO_CLOSING_MODES,
  EDITOR_LINE_NUMBER_MODES,
  EDITOR_RENDER_WHITESPACE_MODES,
  EDITOR_SMOOTH_CARET_MODES,
  MAX_PREVIEW_ZOOM_PERCENT,
  MAX_UI_ZOOM_PERCENT,
  MIN_PREVIEW_ZOOM_PERCENT,
  MIN_UI_ZOOM_PERCENT,
  UI_ZOOM_SLIDER_STEP,
  UI_ZOOM_STEP,
  cloneAppSettings,
  parseAppSettingsJson,
  serializeAppSettings,
  type EditorAutoClosingMode,
  type EditorLineNumbersMode,
  type EditorRenderWhitespaceMode,
  type EditorSmoothCaretMode,
} from '../types/settings';
import { ProjectResourcesContent } from './ProjectResourcesDialog';
import { PandocExportToolSection } from './PandocToolSection';
import type { ResourcesModel } from './resourceUtils';
import type { PandocModel } from '../hooks/usePandoc';
import type { UpdateCheckResult } from '../hooks/useUpdateNotifier';

export type SettingsModalTab = 'general' | 'editor' | 'cursor' | 'resources' | 'keymaps' | 'json';

export interface SettingsUpdateNotifierSummary {
  isChecking: boolean;
  updateResult: UpdateCheckResult | null;
  checkError: string | null;
  onCheckForUpdates: () => void;
  onOpenUpdateModal: () => void;
}

export interface SettingsModalProps {
  isOpen: boolean;
  initialTab?: SettingsModalTab;
  onClose: () => void;
  resources?: ResourcesModel;
  pandoc?: PandocModel;
  projectName?: string;
  engine?: 'latex' | 'typst';
  onRecompile?: () => void;
  onSelectLine?: (line: number, file?: string | null) => void;
  updateNotifier?: SettingsUpdateNotifierSummary;
}

const KEYMAP_CATEGORY_ORDER: readonly KeymapCategory[] = ['file', 'view', 'preview'];
const LINE_HEIGHT_PRESETS: readonly number[] = [0, 1.2, 1.4, 1.6, 1.8];
const PREVIEW_ZOOM_SLIDER_STEP = 10;

const PURE_MODIFIER_KEY_NAMES = new Set([
  'Control',
  'Shift',
  'Alt',
  'Meta',
  'OS',
  'AltGraph',
]);

const PREVIEW_SNIPPET = [
  '% LaTeX & Typst typography preview',
  '\\newcommand{\\map}[2]{#1 -> #2} % != >= <=',
  '#set text(font: "JetBrains Mono", size: 11pt)',
  '$ f(x) := x^2 => f\'(x) != 0 $',
].join('\n');

type JsonFeedback =
  | { kind: 'applied' }
  | { kind: 'revealError'; message: string }
  | { kind: 'applyError'; message: string }
  | null;

function formatErrorMessage(err: unknown): string {
  if (err instanceof Error) return err.message;
  if (typeof err === 'string') return err;
  return 'Unknown error';
}

interface ZoomControlRowProps {
  id: string;
  value: number;
  min: number;
  max: number;
  sliderStep: number;
  buttonStep: number;
  defaultValue: number;
  decreaseAriaLabel: string;
  increaseAriaLabel: string;
  resetLabel: string;
  onChange: (nextPercent: number) => void;
}

/**
 * Shared zoom slider with decrement/increment stepper and reset controls.
 */
const ZoomControlRow: React.FC<ZoomControlRowProps> = ({
  id,
  value,
  min,
  max,
  sliderStep,
  buttonStep,
  defaultValue,
  decreaseAriaLabel,
  increaseAriaLabel,
  resetLabel,
  onChange,
}) => (
  <div className="settings-zoom-row">
    <input
      id={id}
      type="range"
      className="settings-range"
      min={min}
      max={max}
      step={sliderStep}
      value={value}
      onChange={(event) => onChange(Number(event.target.value))}
    />
    <div className="settings-stepper-group">
      <button
        type="button"
        className="settings-pill-btn settings-stepper-btn"
        aria-label={decreaseAriaLabel}
        disabled={value <= min}
        onClick={() => onChange(Math.max(min, value - buttonStep))}
      >
        <Minus size={13} aria-hidden="true" />
      </button>
      <button
        type="button"
        className="settings-pill-btn settings-stepper-btn"
        aria-label={increaseAriaLabel}
        disabled={value >= max}
        onClick={() => onChange(Math.min(max, value + buttonStep))}
      >
        <Plus size={13} aria-hidden="true" />
      </button>
      <button
        type="button"
        className="settings-pill-btn"
        disabled={value === defaultValue}
        onClick={() => onChange(defaultValue)}
      >
        {resetLabel}
      </button>
    </div>
  </div>
);

export const SettingsModal: React.FC<SettingsModalProps> = ({
  isOpen,
  initialTab = 'general',
  onClose,
  resources,
  pandoc,
  projectName,
  engine,
  onRecompile,
  onSelectLine,
  updateNotifier,
}) => {
  const { t } = useTranslation(['menu', 'common']);
  const translateDynamicKey = useCallback(
    (key: string): string =>
      t(key as never, { defaultValue: key } as never) as unknown as string,
    [t],
  );
  const {
    settings,
    settingsPath,
    updateSettings,
    updateGeneral,
    updateEditor,
    updatePreview,
    updateKeymap,
    resetKeymap,
    resetAllKeymaps,
    resetSection,
    resetAllSettings,
    applyRawJson,
  } = useSettings();

  const [activeTab, setActiveTab] = useState<SettingsModalTab>(initialTab);

  // Editor font picker state
  const [systemFonts, setSystemFonts] = useState<SystemFontInfo[]>(() => getCachedSystemFonts());
  const [isLoadingFonts, setIsLoadingFonts] = useState(false);
  const [fontSearch, setFontSearch] = useState('');
  const [monospaceOnly, setMonospaceOnly] = useState(false);

  // Keymaps state
  const [keymapSearch, setKeymapSearch] = useState('');
  const [recordingActionId, setRecordingActionId] = useState<KeymapActionId | null>(null);
  const [showModifierHint, setShowModifierHint] = useState(false);
  const [reviewAuthorInput, setReviewAuthorInput] = useState<string>(
    () => settings.general.reviewAuthorName,
  );

  // JSON tab state
  const [rawJson, setRawJson] = useState<string>(() => serializeAppSettings(settings));
  const [isJsonDirty, setIsJsonDirty] = useState(false);
  const [jsonFeedback, setJsonFeedback] = useState<JsonFeedback>(null);

  const isMountedRef = useRef(true);
  const dialogRef = useRef<HTMLDivElement>(null);
  const closeButtonRef = useRef<HTMLButtonElement>(null);
  const feedbackTimerRef = useRef<number | null>(null);
  const resourcesSetIsOpenRef = useRef(resources?.setIsOpen);
  const resourcesFocusReturnRef = useRef(resources?.focusReturnRef);
  resourcesSetIsOpenRef.current = resources?.setIsOpen;
  resourcesFocusReturnRef.current = resources?.focusReturnRef;
  const resourcesIsOpenRef = useRef(Boolean(resources?.isOpen));
  resourcesIsOpenRef.current = Boolean(resources?.isOpen);
  const openedResourcesForModalRef = useRef(false);

  const clearFeedbackTimer = useCallback(() => {
    if (feedbackTimerRef.current !== null) {
      window.clearTimeout(feedbackTimerRef.current);
      feedbackTimerRef.current = null;
    }
  }, []);

  useEffect(() => {
    isMountedRef.current = true;
    return () => {
      isMountedRef.current = false;
      clearFeedbackTimer();
      delete document.body.dataset.recordingKeymap;
      if (openedResourcesForModalRef.current) {
        openedResourcesForModalRef.current = false;
        resourcesSetIsOpenRef.current?.(false);
      }
    };
  }, [clearFeedbackTimer]);

  // Sync initialTab when opening or when initialTab changes while open.
  useEffect(() => {
    if (isOpen) {
      setActiveTab(initialTab ?? 'general');
      setJsonFeedback(null);
      setIsJsonDirty(false);
      setRawJson(serializeAppSettings(settings));
    } else {
      setRecordingActionId(null);
      setShowModifierHint(false);
      clearFeedbackTimer();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOpen, initialTab]);

  // Sync projectResources open state strictly with the embedded Resources tab (never triggers compilation).
  useEffect(() => {
    const setResourcesOpen = resourcesSetIsOpenRef.current;
    if (isOpen && activeTab === 'resources') {
      if (setResourcesOpen) {
        if (!resourcesIsOpenRef.current) {
          setResourcesOpen(true);
        }
        openedResourcesForModalRef.current = true;
      }
    } else if (openedResourcesForModalRef.current) {
      openedResourcesForModalRef.current = false;
      setResourcesOpen?.(false);
    }
  }, [isOpen, activeTab]);

  // Sync raw JSON editor & local reviewAuthorInput when settings update externally.
  useEffect(() => {
    setReviewAuthorInput(settings.general.reviewAuthorName);
    if (isOpen && !isJsonDirty) {
      setRawJson(serializeAppSettings(settings));
    }
  }, [isOpen, isJsonDirty, settings]);

  // Cancel active keymap recording when leaving the keymaps tab.
  useEffect(() => {
    if (activeTab !== 'keymaps' && recordingActionId !== null) {
      setRecordingActionId(null);
      setShowModifierHint(false);
    }
  }, [activeTab, recordingActionId]);

  // Load OS-installed fonts when modal opens.
  useEffect(() => {
    if (!isOpen) return;
    let cancelled = false;

    const cached = getCachedSystemFonts();
    if (cached.length > 0) {
      setSystemFonts(cached);
    }

    setIsLoadingFonts(true);
    void loadSystemFonts(false)
      .then((fonts) => {
        if (!cancelled && isMountedRef.current) {
          setSystemFonts(fonts);
        }
      })
      .finally(() => {
        if (!cancelled && isMountedRef.current) {
          setIsLoadingFonts(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [isOpen]);

  // Interactive capture-phase keymap recorder.
  useEffect(() => {
    if (!isOpen || activeTab !== 'keymaps' || recordingActionId === null) {
      delete document.body.dataset.recordingKeymap;
      return;
    }

    document.body.dataset.recordingKeymap = 'true';

    const handleCaptureKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        event.stopPropagation();
        event.stopImmediatePropagation();
        setRecordingActionId(null);
        setShowModifierHint(false);
        return;
      }

      const nextBinding = keyboardEventToBinding(event);
      if (nextBinding) {
        event.preventDefault();
        event.stopPropagation();
        event.stopImmediatePropagation();
        updateKeymap(recordingActionId, nextBinding);
        setRecordingActionId(null);
        setShowModifierHint(false);
        return;
      }

      if (!PURE_MODIFIER_KEY_NAMES.has(event.key)) {
        event.preventDefault();
        event.stopPropagation();
        event.stopImmediatePropagation();
        setShowModifierHint(true);
      }
    };

    window.addEventListener('keydown', handleCaptureKeyDown, true);
    return () => {
      delete document.body.dataset.recordingKeymap;
      window.removeEventListener('keydown', handleCaptureKeyDown, true);
    };
  }, [isOpen, activeTab, recordingActionId, updateKeymap]);

  // Capture trigger focus on open, focus close control, and restore on close.
  useEffect(() => {
    if (!isOpen) return;
    const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const fallbackTarget =
      active?.closest('.menu-item-wrapper')?.querySelector<HTMLElement>('.menu-button') ??
      active;
    const initialTarget = resourcesFocusReturnRef.current?.current ?? fallbackTarget;
    closeButtonRef.current?.focus();
    return () => {
      const returnTarget = resourcesFocusReturnRef.current?.current ?? initialTarget;
      if (returnTarget && returnTarget.isConnected) {
        returnTarget.focus();
      }
      if (resourcesFocusReturnRef.current) {
        resourcesFocusReturnRef.current.current = null;
      }
    };
  }, [isOpen]);

  // Modal-level Escape & Tab focus-trap handler (disabled while recording a keymap).
  useEffect(() => {
    if (!isOpen || recordingActionId !== null) return;

    const handleModalKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        onClose();
        return;
      }

      if (event.key !== 'Tab' || !dialogRef.current) return;
      const focusable = Array.from(
        dialogRef.current.querySelectorAll<HTMLElement>(
          'a[href], button, input, select, textarea, summary, [tabindex], [contenteditable="true"]',
        ),
      ).filter((element) => {
        if (
          element.matches(':disabled') ||
          element.tabIndex < 0 ||
          element.closest('[inert], [aria-hidden="true"]')
        ) {
          return false;
        }
        const style = window.getComputedStyle(element);
        return (
          style.visibility !== 'hidden' &&
          style.display !== 'none' &&
          element.getClientRects().length > 0
        );
      });

      if (focusable.length === 0) return;
      const first = focusable[0];
      const last = focusable[focusable.length - 1];

      if (!dialogRef.current.contains(document.activeElement)) {
        event.preventDefault();
        (event.shiftKey ? last : first).focus();
      } else if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    };

    window.addEventListener('keydown', handleModalKeyDown);
    return () => window.removeEventListener('keydown', handleModalKeyDown);
  }, [isOpen, recordingActionId, onClose]);

  const filteredFonts = useMemo(() => {
    const query = fontSearch.trim().toLowerCase();
    return systemFonts.filter((font) => {
      if (monospaceOnly && !font.monospaced) return false;
      if (query && !font.family.toLowerCase().includes(query)) return false;
      return true;
    });
  }, [systemFonts, fontSearch, monospaceOnly]);

  const lineHeightOptions = useMemo(() => {
    if (LINE_HEIGHT_PRESETS.includes(settings.editor.lineHeight)) {
      return LINE_HEIGHT_PRESETS;
    }
    return [...LINE_HEIGHT_PRESETS, settings.editor.lineHeight].sort((a, b) => a - b);
  }, [settings.editor.lineHeight]);

  const keymapConflicts = useMemo(
    () => findKeymapConflicts(settings.keymaps),
    [settings.keymaps],
  );

  const totalConflictingActions = useMemo(
    () =>
      Object.values(keymapConflicts).filter((conflicts) => conflicts.length > 0).length,
    [keymapConflicts],
  );

  const groupedKeymaps = useMemo(() => {
    const query = keymapSearch.trim().toLowerCase();
    return KEYMAP_CATEGORY_ORDER.map((category) => {
      const items = KEYMAP_DEFINITIONS.filter((definition) => {
        if (definition.category !== category) return false;
        if (!query) return true;
        const localizedLabel = translateDynamicKey(definition.labelKey).toLowerCase();
        const bindingDisplay = formatBindingForDisplay(
          settings.keymaps[definition.id] ?? definition.defaultBinding,
        ).toLowerCase();
        return (
          localizedLabel.includes(query) ||
          definition.id.toLowerCase().includes(query) ||
          bindingDisplay.includes(query)
        );
      });
      return { category, items };
    }).filter((group) => group.items.length > 0);
  }, [keymapSearch, settings.keymaps, translateDynamicKey]);

  const jsonValidation = useMemo(() => parseAppSettingsJson(rawJson), [rawJson]);

  if (!isOpen) return null;

  const handleRefreshFonts = async () => {
    setIsLoadingFonts(true);
    try {
      const fonts = await loadSystemFonts(true);
      if (isMountedRef.current) {
        setSystemFonts(fonts);
      }
    } finally {
      if (isMountedRef.current) {
        setIsLoadingFonts(false);
      }
    }
  };

  const handleResetCurrentSection = () => {
    const defaults = cloneAppSettings(DEFAULT_APP_SETTINGS);
    switch (activeTab) {
      case 'general':
        updateSettings((prev) => ({
          ...prev,
          general: defaults.general,
          preview: defaults.preview,
        }));
        break;
      case 'editor':
        updateEditor({
          fontFamily: defaults.editor.fontFamily,
          fontSize: defaults.editor.fontSize,
          lineHeight: defaults.editor.lineHeight,
          letterSpacing: defaults.editor.letterSpacing,
          fontWeight: defaults.editor.fontWeight,
          tabSize: defaults.editor.tabSize,
          lineNumbers: defaults.editor.lineNumbers,
          renderWhitespace: defaults.editor.renderWhitespace,
          autoClosingBrackets: defaults.editor.autoClosingBrackets,
          fontLigatures: defaults.editor.fontLigatures,
          wordWrap: defaults.editor.wordWrap,
          minimap: defaults.editor.minimap,
          bracketPairColorization: defaults.editor.bracketPairColorization,
          smoothScrolling: defaults.editor.smoothScrolling,
          compileOnSave: defaults.editor.compileOnSave,
        });
        break;
      case 'cursor':
        updateEditor({
          cursorBlinking: DEFAULT_CURSOR_BLINKING,
          cursorStyle: DEFAULT_CURSOR_STYLE,
          cursorSmoothCaretAnimation: defaults.editor.cursorSmoothCaretAnimation,
        });
        break;
      case 'resources':
        break;
      case 'keymaps':
        setRecordingActionId(null);
        setShowModifierHint(false);
        resetSection('keymaps');
        break;
      case 'json':
        break;
    }
  };

  const handleResetAll = () => {
    setRecordingActionId(null);
    setShowModifierHint(false);
    setIsJsonDirty(false);
    setJsonFeedback(null);
    resetAllSettings();
  };

  const handleRevealSettingsFile = async () => {
    if (!settingsPath) return;
    try {
      await invoke('reveal_in_file_manager', { path: settingsPath });
      if (isMountedRef.current) {
        setJsonFeedback(null);
      }
    } catch (err) {
      if (isMountedRef.current) {
        setJsonFeedback({
          kind: 'revealError',
          message: formatErrorMessage(err),
        });
      }
    }
  };

  const handleFormatJson = () => {
    const parsed = parseAppSettingsJson(rawJson);
    if (!parsed.ok) return;
    const formatted = serializeAppSettings(parsed.settings);
    setRawJson(formatted);
    setIsJsonDirty(formatted !== serializeAppSettings(settings));
    setJsonFeedback(null);
  };

  const handleApplyJson = () => {
    const result = applyRawJson(rawJson);
    if (!result.ok) {
      setJsonFeedback({ kind: 'applyError', message: result.error });
      return;
    }
    setRawJson(serializeAppSettings(result.settings));
    setIsJsonDirty(false);
    setJsonFeedback({ kind: 'applied' });
    clearFeedbackTimer();
    feedbackTimerRef.current = window.setTimeout(() => {
      if (isMountedRef.current) {
        setJsonFeedback((current) => (current?.kind === 'applied' ? null : current));
      }
    }, 3000);
  };

  const handleReloadCurrentJson = () => {
    setRawJson(serializeAppSettings(settings));
    setIsJsonDirty(false);
    setJsonFeedback(null);
  };

  const navItems: Array<{
    id: SettingsModalTab;
    label: string;
    icon: React.ReactNode;
  }> = [
    {
      id: 'general',
      label: t('menu:settings.tabs.general'),
      icon: <SlidersHorizontal size={15} aria-hidden="true" />,
    },
    {
      id: 'editor',
      label: t('menu:settings.tabs.editor'),
      icon: <Type size={15} aria-hidden="true" />,
    },
    {
      id: 'cursor',
      label: t('menu:settings.tabs.cursor'),
      icon: <TextCursor size={15} aria-hidden="true" />,
    },
    {
      id: 'resources',
      label: t('menu:settings.tabs.resources'),
      icon: <Package size={15} aria-hidden="true" />,
    },
    {
      id: 'keymaps',
      label: t('menu:settings.tabs.keymaps'),
      icon: <Keyboard size={15} aria-hidden="true" />,
    },
    {
      id: 'json',
      label: t('menu:settings.tabs.json'),
      icon: <Braces size={15} aria-hidden="true" />,
    },
  ];

  const isBundledDefaultFont = settings.editor.fontFamily.trim() === '';
  const resolvedPreviewFont = resolveEditorFontFamily(settings.editor.fontFamily);
  const recordingDefinition = recordingActionId
    ? getKeymapDefinition(recordingActionId)
    : null;

  return (
    <div className="modal-overlay" onClick={onClose}>
      <div
        ref={dialogRef}
        className="modal-card settings-modal-card"
        role="dialog"
        aria-modal="true"
        aria-labelledby="settings-modal-title"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="modal-header">
          <div className="modal-title-group">
            <SlidersHorizontal size={18} className="modal-title-icon" aria-hidden="true" />
            <h3 id="settings-modal-title">{t('menu:settings.title')}</h3>
          </div>
          <button
            ref={closeButtonRef}
            type="button"
            className="btn-modal-close"
            aria-label={t('menu:settings.closeAria')}
            onClick={onClose}
          >
            <X size={17} />
          </button>
        </div>

        <div className="settings-modal-layout">
          <nav
            className="settings-modal-sidebar"
            aria-label={t('menu:settings.navAria')}
          >
            {navItems.map((item) => {
              const isActive = activeTab === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  className={`settings-nav-item${isActive ? ' is-active' : ''}`}
                  aria-current={isActive ? 'page' : undefined}
                  onClick={() => setActiveTab(item.id)}
                >
                  {item.icon}
                  <span>{item.label}</span>
                </button>
              );
            })}
          </nav>

          <div className="settings-modal-panel">
            {activeTab === 'general' && (
              <div className="settings-section-stack">
                {/* Theme Selector */}
                <section className="settings-section-block">
                  <div className="settings-section-heading">
                    <h4>{t('menu:settings.general.themeLabel')}</h4>
                    <p>{t('menu:settings.general.themeDescription')}</p>
                  </div>
                  <div className="settings-theme-grid">
                    {THEME_OPTIONS.map((option) => {
                      const isSelected = settings.general.theme === option.id;
                      return (
                        <button
                          key={option.id}
                          type="button"
                          className={`settings-theme-card${isSelected ? ' is-selected' : ''}`}
                          aria-pressed={isSelected}
                          onClick={() => updateGeneral({ theme: option.id })}
                        >
                          <div className="settings-theme-card-top">
                            <span className="settings-theme-swatches" aria-hidden="true">
                              {option.swatches.map((swatch, index) => (
                                <span
                                  key={`${option.id}-${index}`}
                                  className="settings-theme-swatch-dot"
                                  style={{ backgroundColor: swatch }}
                                />
                              ))}
                            </span>
                            {isSelected && (
                              <Check
                                size={14}
                                className="settings-check-icon"
                                aria-hidden="true"
                              />
                            )}
                          </div>
                          <div className="settings-theme-card-title">
                            {t(option.labelKey)}
                          </div>
                          <div className="settings-theme-card-desc">
                            {t(option.descriptionKey)}
                          </div>
                        </button>
                      );
                    })}
                  </div>
                </section>

                {/* Interface Language */}
                <section className="settings-section-block">
                  <div className="settings-row-split">
                    <div className="settings-section-heading">
                      <label htmlFor="settings-language-select">
                        {t('menu:settings.general.languageLabel')}
                      </label>
                      <p>{t('menu:settings.general.languageDescription')}</p>
                    </div>
                    <select
                      id="settings-language-select"
                      className="modal-input settings-select-compact"
                      value={settings.general.language}
                      onChange={(event) =>
                        updateGeneral({
                          language: event.target.value as SupportedLanguage,
                        })
                      }
                    >
                      {SUPPORTED_LANGUAGES.map((lang) => (
                        <option key={lang} value={lang}>
                          {t(`common:languages.${lang}`)}
                        </option>
                      ))}
                    </select>
                  </div>
                </section>

                {/* Interface Zoom */}
                <section className="settings-section-block">
                  <div className="settings-field-head">
                    <div className="settings-section-heading">
                      <label htmlFor="settings-ui-zoom-range">
                        {t('menu:settings.general.uiZoomLabel')}
                      </label>
                      <p>{t('menu:settings.general.uiZoomDescription')}</p>
                    </div>
                    <span className="settings-value-badge">
                      {t('menu:settings.general.percentValue', {
                        percent: settings.general.uiZoomPercent,
                      })}
                    </span>
                  </div>
                  <ZoomControlRow
                    id="settings-ui-zoom-range"
                    value={settings.general.uiZoomPercent}
                    min={MIN_UI_ZOOM_PERCENT}
                    max={MAX_UI_ZOOM_PERCENT}
                    sliderStep={UI_ZOOM_SLIDER_STEP}
                    buttonStep={UI_ZOOM_STEP}
                    defaultValue={DEFAULT_UI_ZOOM_PERCENT}
                    decreaseAriaLabel={t('menu:settings.general.uiZoomDecreaseAria')}
                    increaseAriaLabel={t('menu:settings.general.uiZoomIncreaseAria')}
                    resetLabel={t('menu:settings.general.uiZoomReset')}
                    onChange={(uiZoomPercent) => updateGeneral({ uiZoomPercent })}
                  />
                  <p className="settings-field-hint">
                    {t('menu:settings.general.uiZoomShortcutHint', {
                      in: formatBindingForDisplay(settings.keymaps['view.uiZoomIn']),
                      out: formatBindingForDisplay(settings.keymaps['view.uiZoomOut']),
                      reset: formatBindingForDisplay(settings.keymaps['view.uiZoomReset']),
                    })}
                  </p>
                </section>

                {/* Default PDF Preview Zoom */}
                <section className="settings-section-block">
                  <div className="settings-field-head">
                    <div className="settings-section-heading">
                      <label htmlFor="settings-preview-zoom-range">
                        {t('menu:settings.general.previewZoomLabel')}
                      </label>
                      <p>{t('menu:settings.general.previewZoomDescription')}</p>
                    </div>
                    <span className="settings-value-badge">
                      {t('menu:settings.general.percentValue', {
                        percent: settings.preview.defaultZoomPercent,
                      })}
                    </span>
                  </div>
                  <div className="settings-zoom-row">
                    <input
                      id="settings-preview-zoom-range"
                      type="range"
                      className="settings-range"
                      min={MIN_PREVIEW_ZOOM_PERCENT}
                      max={MAX_PREVIEW_ZOOM_PERCENT}
                      step={PREVIEW_ZOOM_SLIDER_STEP}
                      value={settings.preview.defaultZoomPercent}
                      onChange={(event) =>
                        updatePreview({ defaultZoomPercent: Number(event.target.value) })
                      }
                    />
                    <button
                      type="button"
                      className="settings-pill-btn"
                      disabled={
                        settings.preview.defaultZoomPercent === DEFAULT_PREVIEW_ZOOM_PERCENT
                      }
                      onClick={() =>
                        updatePreview({ defaultZoomPercent: DEFAULT_PREVIEW_ZOOM_PERCENT })
                      }
                    >
                      {t('menu:settings.general.previewZoomReset')}
                    </button>
                  </div>
                </section>

                {/* Review Author Name */}
                <section className="settings-section-block">
                  <div className="settings-section-heading">
                    <label htmlFor="settings-review-author-input">
                      {t('menu:settings.general.reviewAuthorName')}
                    </label>
                    <p>{t('menu:settings.general.reviewAuthorNameDescription')}</p>
                  </div>
                  <input
                    id="settings-review-author-input"
                    type="text"
                    className="modal-input settings-text-input"
                    maxLength={80}
                    value={reviewAuthorInput}
                    placeholder={t('menu:settings.general.reviewAuthorNamePlaceholder')}
                    onChange={(event) => {
                      const nextValue = event.target.value;
                      setReviewAuthorInput(nextValue);
                      if (nextValue === nextValue.trim()) {
                        updateGeneral({ reviewAuthorName: nextValue });
                      }
                    }}
                    onBlur={() => {
                      const normalized = reviewAuthorInput.trim().slice(0, 80);
                      setReviewAuthorInput(normalized);
                      if (normalized !== settings.general.reviewAuthorName) {
                        updateGeneral({ reviewAuthorName: normalized });
                      }
                    }}
                    onKeyDown={(event) => {
                      if (event.key === 'Enter') {
                        event.currentTarget.blur();
                      }
                    }}
                  />
                </section>

                {/* Software Updates */}
                {updateNotifier && (
                  <section className="settings-section-block">
                    <div className="settings-section-heading">
                      <h4>{t('menu:settings.general.updatesLabel')}</h4>
                      <p>{t('menu:settings.general.updatesDescription')}</p>
                    </div>
                    <div className="settings-updates-card">
                      <div className="settings-updates-status">
                        <div className="settings-updates-meta-row">
                          {updateNotifier.updateResult?.currentVersion && (
                            <span className="settings-value-badge">
                              {t('menu:settings.general.updatesCurrentVersion', {
                                version: `v${updateNotifier.updateResult.currentVersion}`,
                              })}
                            </span>
                          )}
                          {updateNotifier.isChecking ? (
                            <span className="settings-updates-pill is-checking" role="status">
                              <Loader2 size={12} className="spin" aria-hidden="true" />
                              <span>{t('menu:settings.general.updatesChecking')}</span>
                            </span>
                          ) : updateNotifier.checkError ? (
                            <span className="settings-updates-pill is-error" role="status">
                              <AlertCircle size={12} aria-hidden="true" />
                              <span>{t('menu:settings.general.updatesError')}</span>
                            </span>
                          ) : updateNotifier.updateResult?.updateAvailable ? (
                            <span className="settings-updates-pill is-update" role="status">
                              <Sparkles size={12} aria-hidden="true" />
                              <span>
                                {t('menu:settings.general.updatesAvailable', {
                                  latest: `v${updateNotifier.updateResult.latestVersion}`,
                                })}
                              </span>
                            </span>
                          ) : updateNotifier.updateResult ? (
                            <span className="settings-updates-pill is-up-to-date" role="status">
                              <CheckCircle2 size={12} aria-hidden="true" />
                              <span>{t('menu:settings.general.updatesUpToDate')}</span>
                            </span>
                          ) : (
                            <span className="settings-updates-pill">
                              <span>{t('menu:settings.general.updatesNotChecked')}</span>
                            </span>
                          )}
                        </div>
                        {!updateNotifier.isChecking && updateNotifier.checkError && (
                          <p className="settings-updates-error-text">{updateNotifier.checkError}</p>
                        )}
                      </div>
                      <div className="settings-updates-actions">
                        <button
                          type="button"
                          className="settings-pill-btn"
                          disabled={updateNotifier.isChecking}
                          onClick={updateNotifier.onCheckForUpdates}
                        >
                          <RefreshCw
                            size={12}
                            className={updateNotifier.isChecking ? 'spin' : undefined}
                            aria-hidden="true"
                          />
                          <span>
                            {updateNotifier.isChecking
                              ? t('menu:settings.general.updatesChecking')
                              : t('menu:settings.general.updatesCheckButton')}
                          </span>
                        </button>
                        {updateNotifier.updateResult?.updateAvailable && (
                          <button
                            type="button"
                            className="settings-pill-btn is-active"
                            onClick={updateNotifier.onOpenUpdateModal}
                          >
                            <Sparkles size={12} aria-hidden="true" />
                            <span>{t('menu:settings.general.updatesViewButton')}</span>
                          </button>
                        )}
                      </div>
                    </div>
                  </section>
                )}
              </div>
            )}

            {activeTab === 'editor' && (
              <div className="settings-section-stack">
                {/* Font Family Picker */}
                <section className="settings-section-block">
                  <div className="settings-font-header">
                    <label className="modal-label" htmlFor="settings-font-search-input">
                      {t('menu:settings.editor.fontFamilyLabel')}
                    </label>
                    <div className="settings-font-actions">
                      <button
                        type="button"
                        className={`settings-pill-btn${isBundledDefaultFont ? ' is-active' : ''}`}
                        onClick={() => updateEditor({ fontFamily: '' })}
                      >
                        {isBundledDefaultFont && <Check size={12} aria-hidden="true" />}
                        <span>{t('menu:settings.editor.bundledDefaultButton')}</span>
                      </button>
                      <button
                        type="button"
                        className="settings-pill-btn"
                        aria-label={t('menu:settings.editor.refreshFontsAria')}
                        disabled={isLoadingFonts}
                        onClick={() => {
                          void handleRefreshFonts();
                        }}
                      >
                        <RefreshCw
                          size={12}
                          className={isLoadingFonts ? 'spin' : undefined}
                          aria-hidden="true"
                        />
                        <span>{t('menu:settings.editor.refreshFonts')}</span>
                      </button>
                    </div>
                  </div>

                  <div className="settings-font-toolbar">
                    <div className="settings-search-wrap">
                      <Search size={13} className="settings-search-icon" aria-hidden="true" />
                      <input
                        id="settings-font-search-input"
                        type="text"
                        className="modal-input settings-search-input"
                        value={fontSearch}
                        onChange={(event) => setFontSearch(event.target.value)}
                        placeholder={t('menu:settings.editor.searchFontsPlaceholder')}
                        aria-label={t('menu:settings.editor.searchFontsAria')}
                      />
                    </div>
                    <label className="settings-checkbox-inline">
                      <input
                        type="checkbox"
                        checked={monospaceOnly}
                        onChange={(event) => setMonospaceOnly(event.target.checked)}
                      />
                      <span>{t('menu:settings.editor.monospaceOnly')}</span>
                    </label>
                  </div>

                  <div
                    className="settings-font-list"
                    role="listbox"
                    aria-label={t('menu:settings.editor.fontFamilyLabel')}
                  >
                    {isLoadingFonts && systemFonts.length === 0 ? (
                      <div className="settings-font-empty">
                        {t('menu:settings.editor.loadingFonts')}
                      </div>
                    ) : systemFonts.length === 0 ? (
                      <div className="settings-font-empty">
                        {t('menu:settings.editor.noSystemFontsHint')}
                      </div>
                    ) : filteredFonts.length === 0 ? (
                      <div className="settings-font-empty">
                        {t('menu:settings.editor.noMatchingFonts')}
                      </div>
                    ) : (
                      filteredFonts.map((font) => {
                        const isSelected = settings.editor.fontFamily === font.family;
                        return (
                          <button
                            key={font.family}
                            type="button"
                            role="option"
                            aria-selected={isSelected}
                            className={`settings-font-option${isSelected ? ' is-selected' : ''}`}
                            onClick={() => updateEditor({ fontFamily: font.family })}
                          >
                            <span
                              className="settings-font-name"
                              style={{ fontFamily: resolveEditorFontFamily(font.family) }}
                            >
                              {font.family}
                            </span>
                            <span className="settings-font-meta">
                              {font.monospaced && (
                                <span className="settings-mono-badge">
                                  {t('menu:settings.editor.monoBadge')}
                                </span>
                              )}
                              {isSelected && (
                                <Check
                                  size={13}
                                  className="settings-check-icon"
                                  aria-hidden="true"
                                />
                              )}
                            </span>
                          </button>
                        );
                      })
                    )}
                  </div>
                </section>

                {/* Base Font Size & Letter Spacing */}
                <section className="settings-section-block">
                  <div className="settings-grid">
                    <div className="modal-field">
                      <div className="settings-field-head">
                        <label className="modal-label" htmlFor="settings-font-size-range">
                          {t('menu:settings.editor.fontSizeLabel')}
                        </label>
                        <span className="settings-value-badge">
                          {t('menu:settings.editor.fontSizeValue', {
                            size: settings.editor.fontSize,
                          })}
                        </span>
                      </div>
                      <input
                        id="settings-font-size-range"
                        type="range"
                        className="settings-range"
                        min={MIN_FONT_SIZE}
                        max={MAX_FONT_SIZE}
                        step={1}
                        value={settings.editor.fontSize}
                        onChange={(event) =>
                          updateEditor({ fontSize: Number(event.target.value) })
                        }
                      />
                      <p className="settings-field-hint">
                        {t('menu:settings.editor.fontSizeZoomHint')}
                      </p>
                    </div>

                    <div className="modal-field">
                      <div className="settings-field-head">
                        <label className="modal-label" htmlFor="settings-letter-spacing-range">
                          {t('menu:settings.editor.letterSpacingLabel')}
                        </label>
                        <span className="settings-value-badge">
                          {t('menu:settings.editor.letterSpacingValue', {
                            value: settings.editor.letterSpacing,
                          })}
                        </span>
                      </div>
                      <input
                        id="settings-letter-spacing-range"
                        type="range"
                        className="settings-range"
                        min={MIN_LETTER_SPACING}
                        max={MAX_LETTER_SPACING}
                        step={0.5}
                        value={settings.editor.letterSpacing}
                        onChange={(event) =>
                          updateEditor({ letterSpacing: Number(event.target.value) })
                        }
                      />
                    </div>
                  </div>
                </section>

                {/* Typography Controls */}
                <section className="settings-section-block">
                  <div className="modal-field">
                    <span className="modal-label">
                      {t('menu:settings.editor.lineHeightLabel')}
                    </span>
                    <div className="settings-preset-group">
                      {lineHeightOptions.map((lh) => {
                        const isSelected = settings.editor.lineHeight === lh;
                        return (
                          <button
                            key={lh}
                            type="button"
                            className={`settings-pill-btn${isSelected ? ' is-active' : ''}`}
                            aria-pressed={isSelected}
                            onClick={() => updateEditor({ lineHeight: lh })}
                          >
                            {lh === 0
                              ? t('menu:settings.editor.lineHeightAuto')
                              : lh.toFixed(1)}
                          </button>
                        );
                      })}
                    </div>
                  </div>

                  <div className="settings-grid settings-grid-three">
                    <div className="modal-field">
                      <label className="modal-label" htmlFor="settings-font-weight-select">
                        {t('menu:settings.editor.fontWeightLabel')}
                      </label>
                      <select
                        id="settings-font-weight-select"
                        className="modal-input settings-select"
                        value={settings.editor.fontWeight}
                        onChange={(event) =>
                          updateEditor({
                            fontWeight: event.target.value as EditorFontWeight,
                          })
                        }
                      >
                        {EDITOR_FONT_WEIGHTS.map((weight) => (
                          <option key={weight} value={weight}>
                            {t(`menu:settings.editor.fontWeightOptions.${weight}`)}
                          </option>
                        ))}
                      </select>
                    </div>

                    <div className="modal-field">
                      <label className="modal-label" htmlFor="settings-tab-size-select">
                        {t('menu:settings.editor.tabSizeLabel')}
                      </label>
                      <select
                        id="settings-tab-size-select"
                        className="modal-input settings-select"
                        value={settings.editor.tabSize}
                        onChange={(event) =>
                          updateEditor({
                            tabSize: Number(event.target.value) as EditorTabSize,
                          })
                        }
                      >
                        {EDITOR_TAB_SIZES.map((size) => (
                          <option key={size} value={size}>
                            {t('menu:settings.editor.tabSizeSpaces', { count: size })}
                          </option>
                        ))}
                      </select>
                    </div>

                    <div className="modal-field">
                      <label className="modal-label" htmlFor="settings-line-numbers-select">
                        {t('menu:settings.editor.lineNumbersLabel')}
                      </label>
                      <select
                        id="settings-line-numbers-select"
                        className="modal-input settings-select"
                        value={settings.editor.lineNumbers}
                        onChange={(event) =>
                          updateEditor({
                            lineNumbers: event.target.value as EditorLineNumbersMode,
                          })
                        }
                      >
                        {EDITOR_LINE_NUMBER_MODES.map((mode) => (
                          <option key={mode} value={mode}>
                            {t(`menu:settings.editor.lineNumberOptions.${mode}`)}
                          </option>
                        ))}
                      </select>
                    </div>
                  </div>

                  <div className="settings-grid">
                    <div className="modal-field">
                      <label className="modal-label" htmlFor="settings-render-whitespace-select">
                        {t('menu:settings.editor.renderWhitespaceLabel')}
                      </label>
                      <select
                        id="settings-render-whitespace-select"
                        className="modal-input settings-select"
                        value={settings.editor.renderWhitespace}
                        onChange={(event) =>
                          updateEditor({
                            renderWhitespace: event.target.value as EditorRenderWhitespaceMode,
                          })
                        }
                      >
                        {EDITOR_RENDER_WHITESPACE_MODES.map((mode) => (
                          <option key={mode} value={mode}>
                            {t(`menu:settings.editor.renderWhitespaceOptions.${mode}`)}
                          </option>
                        ))}
                      </select>
                    </div>

                    <div className="modal-field">
                      <label className="modal-label" htmlFor="settings-auto-closing-select">
                        {t('menu:settings.editor.autoClosingBracketsLabel')}
                      </label>
                      <select
                        id="settings-auto-closing-select"
                        className="modal-input settings-select"
                        value={settings.editor.autoClosingBrackets}
                        onChange={(event) =>
                          updateEditor({
                            autoClosingBrackets: event.target.value as EditorAutoClosingMode,
                          })
                        }
                      >
                        {EDITOR_AUTO_CLOSING_MODES.map((mode) => (
                          <option key={mode} value={mode}>
                            {t(`menu:settings.editor.autoClosingBracketsOptions.${mode}`)}
                          </option>
                        ))}
                      </select>
                    </div>
                  </div>

                  <div className="modal-field">
                    <span className="modal-label">
                      {t('menu:settings.editor.togglesLabel')}
                    </span>
                    <div className="settings-toggles-row">
                      <label className="settings-checkbox-card">
                        <input
                          type="checkbox"
                          checked={settings.editor.fontLigatures}
                          onChange={(event) =>
                            updateEditor({ fontLigatures: event.target.checked })
                          }
                        />
                        <span>{t('menu:settings.editor.fontLigaturesLabel')}</span>
                      </label>
                      <label className="settings-checkbox-card">
                        <input
                          type="checkbox"
                          checked={settings.editor.wordWrap}
                          onChange={(event) =>
                            updateEditor({ wordWrap: event.target.checked })
                          }
                        />
                        <span>{t('menu:settings.editor.wordWrapLabel')}</span>
                      </label>
                      <label className="settings-checkbox-card">
                        <input
                          type="checkbox"
                          checked={settings.editor.minimap}
                          onChange={(event) =>
                            updateEditor({ minimap: event.target.checked })
                          }
                        />
                        <span>{t('menu:settings.editor.minimapLabel')}</span>
                      </label>
                      <label className="settings-checkbox-card">
                        <input
                          type="checkbox"
                          checked={settings.editor.bracketPairColorization}
                          onChange={(event) =>
                            updateEditor({ bracketPairColorization: event.target.checked })
                          }
                        />
                        <span>{t('menu:settings.editor.bracketPairColorizationLabel')}</span>
                      </label>
                      <label className="settings-checkbox-card">
                        <input
                          type="checkbox"
                          checked={settings.editor.smoothScrolling}
                          onChange={(event) =>
                            updateEditor({ smoothScrolling: event.target.checked })
                          }
                        />
                        <span>{t('menu:settings.editor.smoothScrollingLabel')}</span>
                      </label>
                      <label className="settings-checkbox-card">
                        <input
                          type="checkbox"
                          checked={settings.editor.compileOnSave}
                          onChange={(event) =>
                            updateEditor({ compileOnSave: event.target.checked })
                          }
                        />
                        <span>
                          {t('menu:settings.editor.compileOnSaveLabel', {
                            shortcut: formatBindingForDisplay(settings.keymaps['file.save']),
                          })}
                        </span>
                      </label>
                    </div>
                  </div>
                </section>

                {/* Live Preview */}
                <section className="settings-section-block">
                  <div className="settings-section-title-row">
                    <Eye size={14} aria-hidden="true" />
                    <span>{t('menu:settings.editor.livePreviewTitle')}</span>
                  </div>
                  <pre
                    className="settings-preview-box"
                    aria-label={t('menu:settings.editor.previewAriaLabel')}
                    style={{
                      fontFamily: resolvedPreviewFont,
                      fontSize: `${settings.editor.fontSize}px`,
                      lineHeight:
                        settings.editor.lineHeight === 0 ? 1.5 : settings.editor.lineHeight,
                      letterSpacing: `${settings.editor.letterSpacing}px`,
                      fontWeight: settings.editor.fontWeight,
                      fontVariantLigatures: settings.editor.fontLigatures
                        ? 'normal'
                        : 'none',
                      fontFeatureSettings: settings.editor.fontLigatures
                        ? '"liga" 1, "calt" 1'
                        : '"liga" 0, "calt" 0',
                    }}
                  >
                    <code>{PREVIEW_SNIPPET}</code>
                  </pre>
                </section>
              </div>
            )}

            {activeTab === 'cursor' && (
              <div className="settings-section-stack">
                <section className="settings-section-block">
                  <div className="settings-section-heading">
                    <h4>{t('menu:settings.cursor.blinkingLabel')}</h4>
                    <p>{t('menu:settings.cursor.blinkingDescription')}</p>
                  </div>
                  <div className="settings-option-cards">
                    {CURSOR_BLINKING_STYLES.map((option) => {
                      const isSelected = settings.editor.cursorBlinking === option;
                      return (
                        <button
                          key={option}
                          type="button"
                          className={`settings-option-card${isSelected ? ' is-selected' : ''}`}
                          aria-pressed={isSelected}
                          onClick={() => updateEditor({ cursorBlinking: option })}
                        >
                          <span>{t(`menu:view.cursorBlinkingOptions.${option}`)}</span>
                          {isSelected && (
                            <Check
                              size={13}
                              className="settings-check-icon"
                              aria-hidden="true"
                            />
                          )}
                        </button>
                      );
                    })}
                  </div>
                </section>

                <section className="settings-section-block">
                  <div className="settings-section-heading">
                    <h4>{t('menu:settings.cursor.styleLabel')}</h4>
                    <p>{t('menu:settings.cursor.styleDescription')}</p>
                  </div>
                  <div className="settings-option-cards">
                    {CURSOR_STYLES.map((option) => {
                      const isSelected = settings.editor.cursorStyle === option;
                      return (
                        <button
                          key={option}
                          type="button"
                          className={`settings-option-card${isSelected ? ' is-selected' : ''}`}
                          aria-pressed={isSelected}
                          onClick={() => updateEditor({ cursorStyle: option })}
                        >
                          <span className="settings-cursor-card-label">
                            <span
                              className={`settings-cursor-sample is-${option}`}
                              aria-hidden="true"
                            />
                            <span>{t(`menu:view.cursorStyleOptions.${option}`)}</span>
                          </span>
                          {isSelected && (
                            <Check
                              size={13}
                              className="settings-check-icon"
                              aria-hidden="true"
                            />
                          )}
                        </button>
                      );
                    })}
                  </div>
                </section>

                <section className="settings-section-block">
                  <div className="settings-row-split">
                    <div className="settings-section-heading">
                      <label htmlFor="settings-smooth-caret-select">
                        {t('menu:settings.cursor.smoothCaretLabel')}
                      </label>
                      <p>{t('menu:settings.cursor.smoothCaretDescription')}</p>
                    </div>
                    <select
                      id="settings-smooth-caret-select"
                      className="modal-input settings-select-compact"
                      value={settings.editor.cursorSmoothCaretAnimation}
                      onChange={(event) =>
                        updateEditor({
                          cursorSmoothCaretAnimation: event.target.value as EditorSmoothCaretMode,
                        })
                      }
                    >
                      {EDITOR_SMOOTH_CARET_MODES.map((mode) => (
                        <option key={mode} value={mode}>
                          {t(`menu:settings.cursor.smoothCaretOptions.${mode}`)}
                        </option>
                      ))}
                    </select>
                  </div>
                </section>

                <section className="settings-section-block">
                  <div className="settings-section-title-row">
                    <TextCursor size={14} aria-hidden="true" />
                    <span>{t('menu:settings.cursor.previewTitle')}</span>
                  </div>
                  <div className="settings-cursor-preview-box">
                    <code
                      className="settings-cursor-preview-code"
                      style={{ fontFamily: resolvedPreviewFont }}
                    >
                      <span>\section&#123;Introduction&#125;</span>
                      <span
                        key={`${settings.editor.cursorStyle}-${settings.editor.cursorBlinking}`}
                        className={`settings-cursor-preview-caret is-${settings.editor.cursorStyle} is-blink-${settings.editor.cursorBlinking}`}
                        aria-hidden="true"
                      />
                    </code>
                    <span className="settings-value-badge">
                      {t('menu:settings.cursor.previewSummary', {
                        style: t(`menu:view.cursorStyleOptions.${settings.editor.cursorStyle}`),
                        blinking: t(
                          `menu:view.cursorBlinkingOptions.${settings.editor.cursorBlinking}`,
                        ),
                      })}
                    </span>
                  </div>
                  <p className="settings-field-hint">
                    {t('menu:settings.cursor.reducedMotionHint')}
                  </p>
                </section>
              </div>
            )}

            {activeTab === 'resources' && (
              <div className="settings-section-stack">
                {resources ? (
                  <ProjectResourcesContent
                    resources={resources}
                    pandoc={pandoc}
                    projectName={projectName ?? ''}
                    engine={engine}
                    onRecompile={onRecompile}
                    onSelectLine={onSelectLine}
                    onClose={onClose}
                    embedded
                  />
                ) : (
                  <>
                    <div className="settings-resources-empty">
                      <Package size={18} aria-hidden="true" />
                      <span>{t('menu:settings.resources.unavailable')}</span>
                    </div>
                    {pandoc && <PandocExportToolSection pandoc={pandoc} />}
                  </>
                )}
              </div>
            )}

            {activeTab === 'keymaps' && (
              <div className="settings-section-stack">
                <div className="settings-keymap-toolbar">
                  <div className="settings-search-wrap">
                    <Search size={13} className="settings-search-icon" aria-hidden="true" />
                    <input
                      type="text"
                      className="modal-input settings-search-input"
                      value={keymapSearch}
                      onChange={(event) => setKeymapSearch(event.target.value)}
                      placeholder={t('menu:settings.keymaps.searchPlaceholder')}
                      aria-label={t('menu:settings.keymaps.searchAria')}
                    />
                  </div>
                  <button
                    type="button"
                    className="btn-secondary settings-toolbar-btn"
                    onClick={() => {
                      setRecordingActionId(null);
                      setShowModifierHint(false);
                      resetAllKeymaps();
                    }}
                  >
                    <RotateCcw size={13} aria-hidden="true" />
                    <span>{t('menu:settings.keymaps.resetAll')}</span>
                  </button>
                </div>

                {recordingDefinition && (
                  <div className="settings-banner settings-banner-info" role="status">
                    <Keyboard size={15} aria-hidden="true" />
                    <div className="settings-banner-text">
                      <div>
                        {t('menu:settings.keymaps.recordingBanner', {
                          action: translateDynamicKey(recordingDefinition.labelKey),
                        })}
                      </div>
                      {showModifierHint && (
                        <div className="settings-banner-subtext">
                          {t('menu:settings.keymaps.modifierHint')}
                        </div>
                      )}
                    </div>
                  </div>
                )}

                {totalConflictingActions > 0 && (
                  <div className="settings-banner settings-banner-warning" role="alert">
                    <AlertTriangle size={15} aria-hidden="true" />
                    <span>
                      {t('menu:settings.keymaps.conflictSummary', {
                        count: totalConflictingActions,
                      })}
                    </span>
                  </div>
                )}

                {groupedKeymaps.length === 0 ? (
                  <div className="settings-font-empty">
                    {t('menu:settings.keymaps.noMatches', { query: keymapSearch })}
                  </div>
                ) : (
                  groupedKeymaps.map((group) => (
                    <section key={group.category} className="settings-keymap-group">
                      <div className="settings-keymap-category">
                        {t(`menu:settings.keymaps.categories.${group.category}`)}
                      </div>
                      <div className="settings-keymap-list">
                        {group.items.map((definition) => {
                          const currentBinding =
                            settings.keymaps[definition.id] ?? definition.defaultBinding;
                          const isDefault = currentBinding === DEFAULT_KEYMAPS[definition.id];
                          const isRecording = recordingActionId === definition.id;
                          const conflictIds = keymapConflicts[definition.id] ?? [];
                          const conflictLabels = conflictIds
                            .map((conflictId) =>
                              translateDynamicKey(getKeymapDefinition(conflictId).labelKey),
                            )
                            .join(', ');

                          return (
                            <div
                              key={definition.id}
                              className={`settings-keymap-row${isRecording ? ' is-recording' : ''}${
                                conflictIds.length > 0 ? ' has-conflict' : ''
                              }`}
                            >
                              <div className="settings-keymap-info">
                                <div className="settings-keymap-title-row">
                                  <span className="settings-keymap-label">
                                    {translateDynamicKey(definition.labelKey)}
                                  </span>
                                  <span className="settings-scope-badge">
                                    {t(`menu:settings.keymaps.scopes.${definition.scope}`)}
                                  </span>
                                </div>
                                <div className="settings-keymap-id">{definition.id}</div>
                                {conflictIds.length > 0 && (
                                  <div className="settings-keymap-conflict">
                                    <AlertTriangle size={12} aria-hidden="true" />
                                    <span>
                                      {t('menu:settings.keymaps.conflictBadge', {
                                        actions: conflictLabels,
                                      })}
                                    </span>
                                  </div>
                                )}
                              </div>

                              <div className="settings-keymap-controls">
                                <kbd className="settings-keymap-kbd">
                                  {isRecording
                                    ? t('menu:settings.keymaps.recordingButton')
                                    : formatBindingForDisplay(currentBinding)}
                                </kbd>
                                <button
                                  type="button"
                                  className={`settings-pill-btn${isRecording ? ' is-active' : ''}`}
                                  onClick={() => {
                                    setShowModifierHint(false);
                                    setRecordingActionId(isRecording ? null : definition.id);
                                  }}
                                >
                                  {isRecording
                                    ? t('menu:settings.keymaps.cancelRecord')
                                    : t('menu:settings.keymaps.recordButton')}
                                </button>
                                {!isDefault && (
                                  <button
                                    type="button"
                                    className="settings-pill-btn"
                                    onClick={() => resetKeymap(definition.id)}
                                  >
                                    {t('menu:settings.keymaps.resetAction')}
                                  </button>
                                )}
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    </section>
                  ))
                )}
              </div>
            )}

            {activeTab === 'json' && (
              <div className="settings-section-stack settings-json-stack">
                <section className="settings-section-block">
                  <div className="settings-json-path-header">
                    <span className="modal-label">
                      {t('menu:settings.json.pathLabel')}
                    </span>
                    <button
                      type="button"
                      className="settings-pill-btn"
                      disabled={!settingsPath}
                      onClick={() => {
                        void handleRevealSettingsFile();
                      }}
                    >
                      <FolderOpen size={12} aria-hidden="true" />
                      <span>{t('menu:settings.json.revealButton')}</span>
                    </button>
                  </div>
                  <div className="settings-json-path-box">
                    {settingsPath ?? t('menu:settings.json.pathUnavailable')}
                  </div>
                </section>

                <section className="settings-section-block settings-json-editor-block">
                  <div className="settings-json-editor-header">
                    <label className="modal-label" htmlFor="settings-json-textarea">
                      {t('menu:settings.json.editorLabel')}
                    </label>
                    <div className="settings-json-actions">
                      <button
                        type="button"
                        className="settings-pill-btn"
                        disabled={!jsonValidation.ok}
                        onClick={handleFormatJson}
                      >
                        {t('menu:settings.json.formatButton')}
                      </button>
                      <button
                        type="button"
                        className="settings-pill-btn"
                        onClick={handleReloadCurrentJson}
                      >
                        <RefreshCw size={12} aria-hidden="true" />
                        <span>{t('menu:settings.json.reloadButton')}</span>
                      </button>
                      <button
                        type="button"
                        className="settings-pill-btn is-active"
                        disabled={!jsonValidation.ok}
                        onClick={handleApplyJson}
                      >
                        <Check size={12} aria-hidden="true" />
                        <span>{t('menu:settings.json.applyButton')}</span>
                      </button>
                    </div>
                  </div>

                  <textarea
                    id="settings-json-textarea"
                    className="settings-json-textarea"
                    value={rawJson}
                    spellCheck={false}
                    onChange={(event) => {
                      setRawJson(event.target.value);
                      setIsJsonDirty(true);
                      setJsonFeedback(null);
                    }}
                  />

                  <div className="settings-json-status-row">
                    {jsonValidation.ok ? (
                      <div className="settings-json-status is-valid">
                        <CheckCircle2 size={14} aria-hidden="true" />
                        <span>{t('menu:settings.json.validStatus')}</span>
                      </div>
                    ) : (
                      <div className="settings-json-status is-invalid" role="alert">
                        <AlertCircle size={14} aria-hidden="true" />
                        <span>
                          {t('menu:settings.json.invalidStatus', {
                            error: jsonValidation.error,
                          })}
                        </span>
                      </div>
                    )}

                    {jsonFeedback?.kind === 'applied' && (
                      <span className="settings-json-feedback is-valid">
                        {t('menu:settings.json.appliedStatus')}
                      </span>
                    )}
                    {jsonFeedback?.kind === 'applyError' && (
                      <span className="settings-json-feedback is-invalid" role="alert">
                        {t('menu:settings.json.invalidStatus', {
                          error: jsonFeedback.message,
                        })}
                      </span>
                    )}
                    {jsonFeedback?.kind === 'revealError' && (
                      <span className="settings-json-feedback is-invalid" role="alert">
                        {t('menu:settings.json.revealError', {
                          error: jsonFeedback.message,
                        })}
                      </span>
                    )}
                  </div>
                </section>
              </div>
            )}
          </div>
        </div>

        <div className="modal-footer settings-modal-footer">
          <div className="settings-footer-left">
            <button
              type="button"
              className="btn-secondary"
              disabled={activeTab === 'resources' || activeTab === 'json'}
              onClick={handleResetCurrentSection}
            >
              <RotateCcw size={14} aria-hidden="true" />
              <span>{t('menu:settings.footer.resetSection')}</span>
            </button>
            <button type="button" className="btn-secondary" onClick={handleResetAll}>
              <RotateCcw size={14} aria-hidden="true" />
              <span>{t('menu:settings.footer.resetAll')}</span>
            </button>
          </div>
          <button type="button" className="btn-primary" onClick={onClose}>
            <span>{t('common:actions.done')}</span>
          </button>
        </div>
      </div>
    </div>
  );
};
