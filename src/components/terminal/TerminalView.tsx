import React, { useCallback, useEffect, useRef } from 'react';
import '@xterm/xterm/css/xterm.css';
import type { ITheme } from '@xterm/xterm';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { useTheme } from '../../themes/ThemeContext';
import { useSettings } from '../../settings/SettingsContext';
import { resolveEditorFontFamily } from '../../types/editor';
import type { TerminalDockPosition, TerminalProfileId } from '../../types';
import {
  attachTerminalInstance,
  ensureFontsReadyAtlasSync,
  getOrCreateTerminalInstance,
  scheduleClearAllTerminalTextureAtlases,
  TERMINAL_LINE_HEIGHT,
  type ManagedTerminalInstance,
} from './terminalInstanceRegistry';

export interface TerminalViewProps {
  sessionId: string;
  profile: TerminalProfileId;
  dock: TerminalDockPosition;
  isVisible: boolean;
  exited: boolean;
  initialCols?: number;
  initialRows?: number;
  fontFamily: string;
  fontSize: number;
  onDetectedProfileChange?: (sessionId: string, detectedProfile: TerminalProfileId) => void;
}

function readCssVar(styles: CSSStyleDeclaration, name: string, fallback: string): string {
  const value = styles.getPropertyValue(name).trim();
  return value || fallback;
}

function buildXtermTheme(): ITheme {
  const root = document.documentElement;
  const styles = getComputedStyle(root);
  const isLight = root.getAttribute('data-theme') === 'light';

  const bg = readCssVar(
    styles,
    '--raw-log-bg',
    readCssVar(styles, '--bg-primary', isLight ? '#f6f5f1' : '#08090a'),
  );
  const fg = readCssVar(styles, '--text-primary', isLight ? '#111214' : '#f4f4f2');
  const accentPrimary = readCssVar(styles, '--accent-primary', isLight ? '#111214' : '#74eec8');
  const selectionBg = readCssVar(
    styles,
    '--accent-glow',
    isLight ? 'rgba(17, 18, 20, 0.16)' : 'rgba(116, 238, 200, 0.2)',
  );

  return {
    background: bg,
    foreground: fg,
    cursor: accentPrimary,
    cursorAccent: bg,
    selectionBackground: selectionBg,
    selectionInactiveBackground: readCssVar(
      styles,
      '--bg-hover',
      isLight ? '#e2e0d8' : '#25272b',
    ),
    black: isLight ? '#111214' : '#1c1e21',
    red: readCssVar(styles, '--status-error', '#f87171'),
    green: readCssVar(styles, '--status-success', '#74eec8'),
    yellow: readCssVar(styles, '--status-warning', '#fde068'),
    blue: readCssVar(styles, '--accent-info', '#a5d8ff'),
    magenta: readCssVar(styles, '--status-info', readCssVar(styles, '--accent-latex', '#dec2ff')),
    cyan: readCssVar(styles, '--accent-typst', '#74eec8'),
    white: readCssVar(styles, '--text-secondary', isLight ? '#26292e' : '#d4d6dc'),
    brightBlack: readCssVar(styles, '--text-muted', '#7c818c'),
    brightRed: readCssVar(styles, '--status-error', '#fca5a5'),
    brightGreen: readCssVar(styles, '--status-success', '#8ef2d3'),
    brightYellow: readCssVar(styles, '--status-warning', '#fde068'),
    brightBlue: readCssVar(styles, '--accent-info', '#a5d8ff'),
    brightMagenta: readCssVar(styles, '--accent-latex', '#dec2ff'),
    brightCyan: accentPrimary,
    brightWhite: fg,
  };
}

function resolveTerminalFontSize(fontSize: number): number {
  return Math.max(11, Math.min(15, fontSize > 0 ? fontSize - 2 : 12));
}

export const TerminalView: React.FC<TerminalViewProps> = ({
  sessionId,
  profile,
  dock,
  isVisible,
  exited,
  initialCols,
  initialRows,
  fontFamily,
  fontSize,
  onDetectedProfileChange,
}) => {
  const hostRef = useRef<HTMLDivElement>(null);
  const instanceRef = useRef<ManagedTerminalInstance | null>(null);
  const { theme } = useTheme();
  const { settings } = useSettings();

  const resolvedFontFamily = resolveEditorFontFamily(fontFamily);
  const resolvedFontSize = resolveTerminalFontSize(fontSize);

  const isVisibleRef = useRef(isVisible);
  isVisibleRef.current = isVisible;
  const exitedRef = useRef(exited);
  exitedRef.current = exited;
  const profileRef = useRef(profile);
  profileRef.current = profile;
  const initialColsRef = useRef(initialCols);
  initialColsRef.current = initialCols;
  const initialRowsRef = useRef(initialRows);
  initialRowsRef.current = initialRows;
  const keymapsRef = useRef(settings.keymaps);
  keymapsRef.current = settings.keymaps;
  const onDetectedProfileChangeRef = useRef(onDetectedProfileChange);
  onDetectedProfileChangeRef.current = onDetectedProfileChange;
  const prevThemeRef = useRef(theme);
  const prevFontKeyRef = useRef(`${resolvedFontFamily}::${resolvedFontSize}`);

  const scheduleFitAndResize = useRef<(immediate?: boolean) => void>(() => undefined);

  const focusTerminal = useCallback(() => {
    instanceRef.current?.term.focus();
  }, []);

  useEffect(() => {
    const hostEl = hostRef.current;
    if (!hostEl) return;

    let unmounted = false;
    let rafId = 0;
    let debounceTimer: number | null = null;

    const instance = getOrCreateTerminalInstance(sessionId, {
      fontFamily: resolvedFontFamily,
      fontSize: resolvedFontSize,
      theme: buildXtermTheme(),
      isExited: exitedRef.current,
      sessionProfile: profileRef.current,
      initialCols: initialColsRef.current,
      initialRows: initialRowsRef.current,
      keymaps: keymapsRef.current,
      onDetectedProfileChange: onDetectedProfileChangeRef.current,
    });

    instanceRef.current = instance;
    attachTerminalInstance(instance, hostEl);

    const { term, fitAddon } = instance;
    if (term.options.fontFamily !== resolvedFontFamily) {
      term.options.fontFamily = resolvedFontFamily;
    }
    if (term.options.fontSize !== resolvedFontSize) {
      term.options.fontSize = resolvedFontSize;
    }
    if (term.options.lineHeight !== TERMINAL_LINE_HEIGHT) {
      term.options.lineHeight = TERMINAL_LINE_HEIGHT;
    }
    if (term.options.letterSpacing !== 0) {
      term.options.letterSpacing = 0;
    }
    if (term.options.customGlyphs !== true) {
      term.options.customGlyphs = true;
    }
    term.options.theme = buildXtermTheme();
    if (term.options.disableStdin !== exitedRef.current) {
      term.options.disableStdin = exitedRef.current;
    }

    const runFitAndResize = () => {
      if (unmounted || instance.disposed || !instance.opened || !isVisibleRef.current) return;
      if (hostEl.clientWidth <= 0 || hostEl.clientHeight <= 0) return;

      try {
        fitAddon.fit();
        if (term.rows > 0) {
          term.refresh(0, term.rows - 1);
        }
      } catch {
        return;
      }

      if (
        isTauri() &&
        !exitedRef.current &&
        term.cols > 0 &&
        term.rows > 0 &&
        (term.cols !== instance.lastCols || term.rows !== instance.lastRows)
      ) {
        instance.lastCols = term.cols;
        instance.lastRows = term.rows;
        void invoke('terminal_resize', {
          sessionId,
          cols: term.cols,
          rows: term.rows,
        }).catch(() => undefined);
      }
    };

    const scheduleImmediateFit = () => {
      if (unmounted || instance.disposed) return;
      if (rafId) window.cancelAnimationFrame(rafId);
      rafId = window.requestAnimationFrame(() => {
        rafId = 0;
        runFitAndResize();
      });
    };

    const requestFitAndResize = (immediate = false) => {
      if (unmounted || instance.disposed) return;
      if (immediate) {
        if (debounceTimer !== null) {
          window.clearTimeout(debounceTimer);
          debounceTimer = null;
        }
        scheduleImmediateFit();
        return;
      }

      if (debounceTimer !== null) {
        window.clearTimeout(debounceTimer);
      }
      debounceTimer = window.setTimeout(() => {
        debounceTimer = null;
        scheduleImmediateFit();
      }, 60);
    };

    scheduleFitAndResize.current = requestFitAndResize;

    const resizeObserver = new ResizeObserver(() => {
      requestFitAndResize(false);
    });
    resizeObserver.observe(hostEl);

    ensureFontsReadyAtlasSync();

    if (isVisibleRef.current) {
      requestFitAndResize(true);
      term.focus();
    }

    return () => {
      unmounted = true;
      if (rafId) window.cancelAnimationFrame(rafId);
      if (debounceTimer !== null) window.clearTimeout(debounceTimer);
      scheduleFitAndResize.current = () => undefined;
      resizeObserver.disconnect();
      if (instance.mountEl.parentElement === hostEl) {
        hostEl.removeChild(instance.mountEl);
      }
      instanceRef.current = null;
    };
  }, [sessionId]);

  // Keep mutable instance metadata in sync without recreating the Terminal instance
  useEffect(() => {
    const instance = instanceRef.current;
    if (!instance) return;
    instance.isExited = exited;
    instance.sessionProfile = profile;
    instance.keymaps = settings.keymaps;
    instance.onDetectedProfileChange = onDetectedProfileChange;
    instance.term.options.disableStdin = exited;
  }, [exited, profile, settings.keymaps, onDetectedProfileChange]);

  // Sync theme variables when active app theme changes
  useEffect(() => {
    if (prevThemeRef.current === theme) return;
    prevThemeRef.current = theme;
    const instance = instanceRef.current;
    if (!instance || instance.disposed) return;
    const frameId = window.requestAnimationFrame(() => {
      if (!instance.disposed && instanceRef.current === instance) {
        instance.term.options.theme = buildXtermTheme();
        scheduleClearAllTerminalTextureAtlases();
      }
    });
    return () => window.cancelAnimationFrame(frameId);
  }, [theme]);

  // Sync font settings
  useEffect(() => {
    const fontKey = `${resolvedFontFamily}::${resolvedFontSize}`;
    if (prevFontKeyRef.current === fontKey) return;
    prevFontKeyRef.current = fontKey;
    const instance = instanceRef.current;
    if (!instance || instance.disposed) return;
    instance.term.options.fontFamily = resolvedFontFamily;
    instance.term.options.fontSize = resolvedFontSize;
    instance.term.options.lineHeight = TERMINAL_LINE_HEIGHT;
    instance.term.options.letterSpacing = 0;
    instance.term.options.customGlyphs = true;
    scheduleClearAllTerminalTextureAtlases();
    scheduleFitAndResize.current(true);
  }, [resolvedFontFamily, resolvedFontSize]);

  // Fit, refresh, resize PTY, and focus when visibility or dock position changes
  useEffect(() => {
    if (!isVisible) return;
    scheduleFitAndResize.current(true);
    const frameId = window.requestAnimationFrame(() => {
      instanceRef.current?.term.focus();
    });
    return () => window.cancelAnimationFrame(frameId);
  }, [isVisible, dock]);

  return (
    <div className="terminal-xterm-frame" onMouseDown={focusTerminal}>
      <div ref={hostRef} className="terminal-xterm-host" />
    </div>
  );
};
