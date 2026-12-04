import React, {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import { invoke } from '@tauri-apps/api/core';
import i18n, { normalizeLanguage, setAppLanguage, type SupportedLanguage } from '../i18n';
import { useTheme, type AppTheme } from '../themes/ThemeContext';
import {
  DEFAULT_KEYMAPS,
  normalizeKeymapBinding,
  type KeymapActionId,
} from './keymaps';
import {
  DEFAULT_APP_SETTINGS,
  cloneAppSettings,
  mirrorLegacyLocalStorageSettings,
  normalizeAppSettings,
  parseAppSettingsJson,
  readCachedAppSettings,
  serializeAppSettings,
  writeCachedAppSettings,
  type AppSettings,
  type EditorSettings,
  type GeneralSettings,
  type ParseAppSettingsResult,
  type PreviewSettings,
  type SettingsPatch,
  type SettingsSection,
} from '../types/settings';

const DISK_SAVE_DEBOUNCE_MS = 150;

export type SettingsUpdater =
  | AppSettings
  | SettingsPatch
  | ((prev: AppSettings) => AppSettings);

export interface SettingsContextValue {
  settings: AppSettings;
  settingsPath: string | null;
  isLoadedFromDisk: boolean;
  updateSettings: (updater: SettingsUpdater) => void;
  updateGeneral: (partial: Partial<GeneralSettings>) => void;
  updateEditor: (partial: Partial<EditorSettings>) => void;
  updatePreview: (partial: Partial<PreviewSettings>) => void;
  updateKeymap: (actionId: KeymapActionId, binding: string) => boolean;
  resetKeymap: (actionId: KeymapActionId) => void;
  resetAllKeymaps: () => void;
  resetSection: (section: SettingsSection) => void;
  resetAllSettings: () => void;
  applyRawJson: (rawJson: string) => ParseAppSettingsResult;
}

const noop = () => {};

const SettingsContext = createContext<SettingsContextValue>({
  settings: DEFAULT_APP_SETTINGS,
  settingsPath: null,
  isLoadedFromDisk: false,
  updateSettings: noop,
  updateGeneral: noop,
  updateEditor: noop,
  updatePreview: noop,
  updateKeymap: () => false,
  resetKeymap: noop,
  resetAllKeymaps: noop,
  resetSection: noop,
  resetAllSettings: noop,
  applyRawJson: (rawJson) => parseAppSettingsJson(rawJson),
});

function mergeSettingsPatch(prev: AppSettings, patch: SettingsPatch): AppSettings {
  return normalizeAppSettings({
    schemaVersion: prev.schemaVersion,
    general: patch.general ? { ...prev.general, ...patch.general } : prev.general,
    editor: patch.editor ? { ...prev.editor, ...patch.editor } : prev.editor,
    preview: patch.preview ? { ...prev.preview, ...patch.preview } : prev.preview,
    keymaps: patch.keymaps ? { ...prev.keymaps, ...patch.keymaps } : prev.keymaps,
  });
}

function persistSettingsToDisk(content: string): void {
  try {
    void invoke('save_app_settings', { content }).catch(() => {
      // Ignore outside Tauri runtime or transient write errors.
    });
  } catch {
    // Ignore synchronous invoke failures outside Tauri runtime.
  }
}

export const SettingsProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const { theme, setTheme } = useTheme();
  const [settings, setSettings] = useState<AppSettings>(() => readCachedAppSettings());
  const [settingsPath, setSettingsPath] = useState<string | null>(null);
  const [isLoadedFromDisk, setIsLoadedFromDisk] = useState(false);

  const settingsRef = useRef<AppSettings>(settings);
  settingsRef.current = settings;

  const hasUserMutatedBeforeDiskLoadRef = useRef(false);
  const saveTimerRef = useRef<number | null>(null);
  const pendingSaveContentRef = useRef<string | null>(null);

  const prevSettingsThemeRef = useRef<AppTheme>(settings.general.theme);
  const prevContextThemeRef = useRef<AppTheme>(theme);
  const pendingSyncedThemeRef = useRef<AppTheme | null>(null);
  const prevSettingsLanguageRef = useRef<SupportedLanguage>(settings.general.language);

  const scheduleDiskSave = useCallback((nextSettings: AppSettings) => {
    const serialized = serializeAppSettings(nextSettings);
    pendingSaveContentRef.current = serialized;

    if (saveTimerRef.current !== null) {
      window.clearTimeout(saveTimerRef.current);
    }

    saveTimerRef.current = window.setTimeout(() => {
      saveTimerRef.current = null;
      const content = pendingSaveContentRef.current;
      pendingSaveContentRef.current = null;
      if (content !== null) {
        persistSettingsToDisk(content);
      }
    }, DISK_SAVE_DEBOUNCE_MS);
  }, []);

  const commitSettings = useCallback(
    (
      computeNext: (prev: AppSettings) => AppSettings,
      options: { markUserMutation?: boolean; persistDisk?: boolean } = {},
    ) => {
      const { markUserMutation = true, persistDisk = true } = options;
      if (markUserMutation) {
        hasUserMutatedBeforeDiskLoadRef.current = true;
      }

      const next = normalizeAppSettings(computeNext(settingsRef.current));
      settingsRef.current = next;
      setSettings(next);
      writeCachedAppSettings(next);
      mirrorLegacyLocalStorageSettings(next);

      if (persistDisk) {
        scheduleDiskSave(next);
      }

      return next;
    },
    [scheduleDiskSave],
  );

  // Flush or cancel pending debounced disk write on unmount.
  useEffect(() => {
    return () => {
      if (saveTimerRef.current !== null) {
        window.clearTimeout(saveTimerRef.current);
        saveTimerRef.current = null;
      }
      if (pendingSaveContentRef.current !== null) {
        const content = pendingSaveContentRef.current;
        pendingSaveContentRef.current = null;
        persistSettingsToDisk(content);
      }
    };
  }, []);

  // Load settings path and persisted settings.json from Tauri backend on mount.
  useEffect(() => {
    let cancelled = false;

    const loadFromDisk = async () => {
      try {
        const [resolvedPath, rawJson] = await Promise.all([
          invoke<string>('get_app_settings_path').catch(() => null),
          invoke<string | null>('load_app_settings'),
        ]);

        if (cancelled) return;

        if (typeof resolvedPath === 'string' && resolvedPath.trim().length > 0) {
          setSettingsPath(resolvedPath);
        }

        if (typeof rawJson === 'string') {
          const parsed = parseAppSettingsJson(rawJson);
          if (parsed.ok && !hasUserMutatedBeforeDiskLoadRef.current) {
            settingsRef.current = parsed.settings;
            setSettings(parsed.settings);
            writeCachedAppSettings(parsed.settings);
            mirrorLegacyLocalStorageSettings(parsed.settings);
          } else if (!parsed.ok) {
            console.warn('Ignoring invalid settings.json payload from disk:', parsed.error);
          }
        } else {
          // Initialize settings.json on first run using migrated/cached defaults.
          const initialContent = serializeAppSettings(settingsRef.current);
          await invoke('save_app_settings', { content: initialContent }).catch(() => {});
          if (cancelled) return;
        }

        setIsLoadedFromDisk(true);
      } catch {
        // Gracefully fall back to localStorage cache outside Tauri runtime.
      }
    };

    void loadFromDisk();

    return () => {
      cancelled = true;
    };
  }, []);

  // Sync general.uiZoomPercent with document dataset and Tauri webview zoom.
  useEffect(() => {
    const zoomPercent = settings.general.uiZoomPercent;
    if (typeof document !== 'undefined') {
      document.documentElement.dataset.uiZoom = String(zoomPercent);
    }
    try {
      void invoke('set_webview_zoom', { zoom: zoomPercent / 100 }).catch(() => {});
    } catch {
      // Ignore outside Tauri runtime.
    }
  }, [settings.general.uiZoomPercent]);

  // Synchronize general.theme bidirectionally with ThemeContext without loops.
  useEffect(() => {
    const settingsTheme = settings.general.theme;
    const settingsChanged = settingsTheme !== prevSettingsThemeRef.current;
    const contextChanged = theme !== prevContextThemeRef.current;

    if (settingsChanged) {
      prevSettingsThemeRef.current = settingsTheme;
      if (theme !== settingsTheme) {
        pendingSyncedThemeRef.current = settingsTheme;
        setTheme(settingsTheme);
      } else {
        pendingSyncedThemeRef.current = null;
      }
      return;
    }

    if (contextChanged) {
      prevContextThemeRef.current = theme;
      if (pendingSyncedThemeRef.current !== null) {
        if (theme === pendingSyncedThemeRef.current) {
          pendingSyncedThemeRef.current = null;
        }
        return;
      }
      if (settingsTheme !== theme) {
        prevSettingsThemeRef.current = theme;
        commitSettings((prev) => ({
          ...prev,
          general: { ...prev.general, theme },
        }));
      }
      return;
    }

    // Initial mount reconciliation if cached AppSettings differs from ThemeContext.
    if (theme !== settingsTheme) {
      pendingSyncedThemeRef.current = settingsTheme;
      setTheme(settingsTheme);
    }
  }, [settings.general.theme, theme, setTheme, commitSettings]);

  // Synchronize general.language -> i18n.
  useEffect(() => {
    const targetLanguage = settings.general.language;
    prevSettingsLanguageRef.current = targetLanguage;

    if (normalizeLanguage(i18n.language) !== targetLanguage) {
      void setAppLanguage(targetLanguage);
    }
  }, [settings.general.language]);

  // Synchronize i18n languageChanged -> general.language.
  useEffect(() => {
    const handleLanguageChanged = (lng: string) => {
      const normalized = normalizeLanguage(lng);
      if (prevSettingsLanguageRef.current === normalized) {
        return;
      }
      prevSettingsLanguageRef.current = normalized;
      commitSettings((prev) => {
        if (prev.general.language === normalized) {
          return prev;
        }
        return {
          ...prev,
          general: { ...prev.general, language: normalized },
        };
      });
    };

    i18n.on('languageChanged', handleLanguageChanged);
    return () => {
      i18n.off('languageChanged', handleLanguageChanged);
    };
  }, [commitSettings]);

  const updateSettings = useCallback(
    (updater: SettingsUpdater) => {
      commitSettings((prev) => {
        if (typeof updater === 'function') {
          return updater(prev);
        }
        return mergeSettingsPatch(prev, updater);
      });
    },
    [commitSettings],
  );

  const updateGeneral = useCallback(
    (partial: Partial<GeneralSettings>) => {
      commitSettings((prev) => mergeSettingsPatch(prev, { general: partial }));
    },
    [commitSettings],
  );

  const updateEditor = useCallback(
    (partial: Partial<EditorSettings>) => {
      commitSettings((prev) => mergeSettingsPatch(prev, { editor: partial }));
    },
    [commitSettings],
  );

  const updatePreview = useCallback(
    (partial: Partial<PreviewSettings>) => {
      commitSettings((prev) => mergeSettingsPatch(prev, { preview: partial }));
    },
    [commitSettings],
  );

  const updateKeymap = useCallback(
    (actionId: KeymapActionId, binding: string): boolean => {
      const normalized = normalizeKeymapBinding(binding);
      if (!normalized) {
        return false;
      }
      commitSettings((prev) => ({
        ...prev,
        keymaps: {
          ...prev.keymaps,
          [actionId]: normalized,
        },
      }));
      return true;
    },
    [commitSettings],
  );

  const resetKeymap = useCallback(
    (actionId: KeymapActionId) => {
      commitSettings((prev) => ({
        ...prev,
        keymaps: {
          ...prev.keymaps,
          [actionId]: DEFAULT_KEYMAPS[actionId],
        },
      }));
    },
    [commitSettings],
  );

  const resetAllKeymaps = useCallback(() => {
    commitSettings((prev) => ({
      ...prev,
      keymaps: { ...DEFAULT_KEYMAPS },
    }));
  }, [commitSettings]);

  const resetSection = useCallback(
    (section: SettingsSection) => {
      commitSettings((prev) => {
        const defaults = cloneAppSettings(DEFAULT_APP_SETTINGS);
        switch (section) {
          case 'general':
            return { ...prev, general: defaults.general };
          case 'editor':
            return { ...prev, editor: defaults.editor };
          case 'preview':
            return { ...prev, preview: defaults.preview };
          case 'keymaps':
            return { ...prev, keymaps: defaults.keymaps };
        }
      });
    },
    [commitSettings],
  );

  const resetAllSettings = useCallback(() => {
    commitSettings(() => cloneAppSettings(DEFAULT_APP_SETTINGS));
  }, [commitSettings]);

  const applyRawJson = useCallback(
    (rawJson: string): ParseAppSettingsResult => {
      const parsed = parseAppSettingsJson(rawJson);
      if (!parsed.ok) {
        return parsed;
      }
      commitSettings(() => parsed.settings);
      return parsed;
    },
    [commitSettings],
  );

  const value = useMemo<SettingsContextValue>(
    () => ({
      settings,
      settingsPath,
      isLoadedFromDisk,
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
    }),
    [
      settings,
      settingsPath,
      isLoadedFromDisk,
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
    ],
  );

  return (
    <SettingsContext.Provider value={value}>
      {children}
    </SettingsContext.Provider>
  );
};

export const useSettings = (): SettingsContextValue => useContext(SettingsContext);
