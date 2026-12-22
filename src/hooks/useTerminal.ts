import { useState, useEffect, useCallback, useMemo, useRef } from 'react';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { toast } from 'sonner';
import i18n from '../i18n';
import { translateBackendError } from '../i18n/backendMessages';
import {
  disposeTerminalInstance,
  ensureTerminalOutputListener,
} from '../components/terminal/terminalInstanceRegistry';
import type {
  TerminalAgentChangedPayload,
  TerminalDockPosition,
  TerminalExitPayload,
  TerminalProfileId,
  TerminalSessionInfo,
  TerminalSpawnRequest,
  TerminalTabItem,
} from '../types';

const STORAGE_KEY = 'sciencebatch_terminal_panel_v1';

export interface TerminalPanelLayoutState {
  isOpen: boolean;
  dock: TerminalDockPosition;
  bottomSize: number;
}

const DEFAULT_LAYOUT: TerminalPanelLayoutState = {
  isOpen: false,
  dock: 'left',
  bottomSize: 28,
};

function clampBottomSize(value: unknown): number {
  if (typeof value !== 'number' || !Number.isFinite(value)) return DEFAULT_LAYOUT.bottomSize;
  return Math.max(18, Math.min(60, Math.round(value)));
}

function estimateInitialPtySize(): { cols: number; rows: number } {
  const clampCols = (n: number) => Math.max(20, Math.min(500, Math.floor(n)));
  const clampRows = (n: number) => Math.max(5, Math.min(200, Math.floor(n)));

  if (typeof document !== 'undefined') {
    const host =
      document.querySelector<HTMLElement>('.terminal-xterm-host') ??
      document.querySelector<HTMLElement>('.terminal-body') ??
      document.querySelector<HTMLElement>('.sidebar-tool-panel-content');
    if (host && host.clientWidth > 40 && host.clientHeight > 40) {
      const usableWidth = Math.max(120, host.clientWidth - 28);
      const usableHeight = Math.max(80, host.clientHeight - 16);
      return {
        cols: clampCols(usableWidth / 7.4),
        rows: clampRows(usableHeight / 14),
      };
    }
  }

  return { cols: 80, rows: 24 };
}

function loadStoredLayout(): TerminalPanelLayoutState {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_LAYOUT;
    const parsed = JSON.parse(raw) as Partial<TerminalPanelLayoutState> & { dock?: string };
    // Migrate legacy 'right' dock position to 'left'
    const dock: TerminalDockPosition = parsed.dock === 'bottom' ? 'bottom' : 'left';
    return {
      isOpen: typeof parsed.isOpen === 'boolean' ? parsed.isOpen : DEFAULT_LAYOUT.isOpen,
      dock,
      bottomSize: clampBottomSize(parsed.bottomSize),
    };
  } catch {
    return DEFAULT_LAYOUT;
  }
}

export interface SpawnTerminalOptions {
  cwd?: string | null;
  args?: string[];
  activatePanel?: boolean;
}

export interface UseTerminalOptions {
  projectRoot: string | null;
}

export interface UseTerminalResult {
  layout: TerminalPanelLayoutState;
  sessions: TerminalTabItem[];
  activeSessionId: string | null;
  runningCount: number;
  openPanel: () => void;
  togglePanel: () => void;
  closePanel: () => void;
  setDock: (dock: TerminalDockPosition) => void;
  setPanelSize: (dock: TerminalDockPosition, size: number) => void;
  ensureShellIfEmpty: () => void;
  spawnSession: (profile?: TerminalProfileId, options?: SpawnTerminalOptions) => Promise<TerminalTabItem | null>;
  restartSession: (sessionId: string) => Promise<TerminalTabItem | null>;
  closeSession: (sessionId: string) => Promise<void>;
  setActiveSessionId: (sessionId: string | null) => void;
  updateDetectedProfile: (sessionId: string, detectedProfile: TerminalProfileId) => void;
}

export function useTerminal({ projectRoot }: UseTerminalOptions): UseTerminalResult {
  const [layout, setLayout] = useState<TerminalPanelLayoutState>(() => loadStoredLayout());
  const [sessions, setSessions] = useState<TerminalTabItem[]>([]);
  const [activeSessionId, setActiveSessionId] = useState<string | null>(null);

  const layoutRef = useRef(layout);
  layoutRef.current = layout;
  const sessionsRef = useRef(sessions);
  sessionsRef.current = sessions;
  const activeSessionIdRef = useRef(activeSessionId);
  activeSessionIdRef.current = activeSessionId;
  const projectRootRef = useRef(projectRoot);
  projectRootRef.current = projectRoot;
  const prevProjectRootRef = useRef<string | null>(projectRoot);
  const autoSpawnInFlightRef = useRef(false);

  const runningCount = useMemo(
    () => sessions.filter((tab) => !tab.exited).length,
    [sessions],
  );

  // Persist layout state
  useEffect(() => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(layout));
    } catch {
      // Ignore storage quota or private browsing errors.
    }
  }, [layout]);

  // Listen for PTY process exit events without auto-closing the tab
  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    let unlisten: UnlistenFn | undefined;

    void listen<TerminalExitPayload>('terminal-exit', (event) => {
      if (disposed) return;
      const { sessionId, exitCode } = event.payload;
      setSessions((prev) =>
        prev.map((tab) =>
          tab.sessionId === sessionId
            ? {
                ...tab,
                exited: true,
                exitCode: exitCode ?? null,
                detectedProfile: tab.profile,
              }
            : tab,
        ),
      );
    })
      .then((stop) => {
        if (disposed) {
          stop();
        } else {
          unlisten = stop;
        }
      })
      .catch(() => undefined);

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  // Listen for foreground agent profile changes emitted by backend process inspection
  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    let unlisten: UnlistenFn | undefined;

    void listen<TerminalAgentChangedPayload>('terminal-agent-changed', (event) => {
      if (disposed) return;
      const { sessionId, detectedProfile } = event.payload;
      setSessions((prev) =>
        prev.map((tab) =>
          tab.sessionId === sessionId && !tab.exited && tab.detectedProfile !== detectedProfile
            ? { ...tab, detectedProfile }
            : tab,
        ),
      );
    })
      .then((stop) => {
        if (disposed) {
          stop();
        } else {
          unlisten = stop;
        }
      })
      .catch(() => undefined);

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const updateDetectedProfile = useCallback(
    (sessionId: string, detectedProfile: TerminalProfileId) => {
      setSessions((prev) =>
        prev.map((tab) =>
          tab.sessionId === sessionId && !tab.exited && tab.detectedProfile !== detectedProfile
            ? { ...tab, detectedProfile }
            : tab,
        ),
      );
    },
    [],
  );

  const spawnSession = useCallback(
    async (
      profile: TerminalProfileId = 'shell',
      options?: SpawnTerminalOptions,
    ): Promise<TerminalTabItem | null> => {
      if (!isTauri()) {
        return null;
      }

      ensureTerminalOutputListener();
      const currentRoot = projectRootRef.current;
      const estimated = estimateInitialPtySize();
      const request: TerminalSpawnRequest = {
        cwd: options?.cwd !== undefined ? options.cwd : currentRoot,
        projectRoot: currentRoot,
        cols: estimated.cols,
        rows: estimated.rows,
        profile,
        ...(options?.args && options.args.length > 0 ? { args: options.args } : {}),
      };

      try {
        const info = await invoke<TerminalSessionInfo>('terminal_spawn', { request });
        const item: TerminalTabItem = {
          ...info,
          exited: false,
          exitCode: null,
          detectedProfile: info.profile,
          initialCols: estimated.cols,
          initialRows: estimated.rows,
        };
        setSessions((prev) => [...prev, item]);
        setActiveSessionId(item.sessionId);
        if (options?.activatePanel !== false) {
          setLayout((prev) => ({
            ...prev,
            isOpen: true,
          }));
        }
        return item;
      } catch (err) {
        toast.error(i18n.t('terminal:errors.spawnFailedTitle'), {
          description: translateBackendError(err),
        });
        return null;
      }
    },
    [],
  );

  const ensureShellIfEmpty = useCallback(() => {
    if (!isTauri()) return;
    const hasActive = sessionsRef.current.some((tab) => !tab.exited);
    if (sessionsRef.current.length === 0 && !hasActive && !autoSpawnInFlightRef.current) {
      autoSpawnInFlightRef.current = true;
      void spawnSession('shell', { activatePanel: false }).finally(() => {
        autoSpawnInFlightRef.current = false;
      });
    }
  }, [spawnSession]);

  // Clean up project-scoped terminal sessions when projectRoot changes or closes
  useEffect(() => {
    const prevRoot = prevProjectRootRef.current;
    if (prevRoot === projectRoot) return;
    prevProjectRootRef.current = projectRoot;

    if (!prevRoot) return;

    if (isTauri()) {
      void invoke<number>('terminal_kill_for_project', { projectRoot: prevRoot }).catch(() => undefined);
    }

    const removedSessions = sessionsRef.current.filter((tab) => tab.projectRoot === prevRoot);
    for (const tab of removedSessions) {
      disposeTerminalInstance(tab.sessionId);
    }

    setSessions((prev) => {
      const remaining = prev.filter((tab) => tab.projectRoot !== prevRoot);
      if (remaining.length === prev.length) return prev;
      if (
        activeSessionIdRef.current &&
        !remaining.some((tab) => tab.sessionId === activeSessionIdRef.current)
      ) {
        setActiveSessionId(remaining[0]?.sessionId ?? null);
      }
      return remaining;
    });
  }, [projectRoot]);

  const openPanel = useCallback(() => {
    setLayout((prev) => ({
      ...prev,
      isOpen: true,
    }));
    ensureShellIfEmpty();
  }, [ensureShellIfEmpty]);

  const togglePanel = useCallback(() => {
    const current = layoutRef.current;
    if (current.isOpen) {
      setLayout((prev) => ({ ...prev, isOpen: false }));
      return;
    }

    setLayout((prev) => ({ ...prev, isOpen: true }));
    ensureShellIfEmpty();
  }, [ensureShellIfEmpty]);

  const closePanel = useCallback(() => {
    setLayout((prev) => (prev.isOpen ? { ...prev, isOpen: false } : prev));
  }, []);

  const setDock = useCallback((dock: TerminalDockPosition) => {
    setLayout((prev) => (prev.dock === dock ? prev : { ...prev, dock }));
  }, []);

  const setPanelSize = useCallback((dock: TerminalDockPosition, size: number) => {
    if (dock !== 'bottom') return;
    setLayout((prev) => {
      const next = clampBottomSize(size);
      return prev.bottomSize === next ? prev : { ...prev, bottomSize: next };
    });
  }, []);

  const restartSession = useCallback(
    async (sessionId: string): Promise<TerminalTabItem | null> => {
      const existing = sessionsRef.current.find((tab) => tab.sessionId === sessionId);
      if (!existing || !isTauri()) return null;

      if (!existing.exited) {
        await invoke('terminal_kill', { sessionId }).catch(() => undefined);
      }
      disposeTerminalInstance(sessionId);

      ensureTerminalOutputListener();
      const estimated = estimateInitialPtySize();
      const request: TerminalSpawnRequest = {
        cwd: existing.cwd || projectRootRef.current,
        projectRoot: existing.projectRoot ?? projectRootRef.current,
        cols: estimated.cols,
        rows: estimated.rows,
        profile: existing.profile,
      };

      try {
        const info = await invoke<TerminalSessionInfo>('terminal_spawn', { request });
        const replacement: TerminalTabItem = {
          ...info,
          exited: false,
          exitCode: null,
          detectedProfile: info.profile,
          initialCols: estimated.cols,
          initialRows: estimated.rows,
        };
        setSessions((prev) =>
          prev.map((tab) => (tab.sessionId === sessionId ? replacement : tab)),
        );
        if (activeSessionIdRef.current === sessionId) {
          setActiveSessionId(replacement.sessionId);
        }
        return replacement;
      } catch (err) {
        toast.error(i18n.t('terminal:errors.spawnFailedTitle'), {
          description: translateBackendError(err),
        });
        return null;
      }
    },
    [],
  );

  const closeSession = useCallback(async (sessionId: string): Promise<void> => {
    const existing = sessionsRef.current.find((tab) => tab.sessionId === sessionId);
    if (existing && !existing.exited && isTauri()) {
      await invoke('terminal_kill', { sessionId }).catch(() => undefined);
    }
    disposeTerminalInstance(sessionId);

    setSessions((prev) => {
      const idx = prev.findIndex((tab) => tab.sessionId === sessionId);
      if (idx === -1) return prev;
      const next = prev.filter((tab) => tab.sessionId !== sessionId);
      if (activeSessionIdRef.current === sessionId) {
        const fallback = next[idx] ?? next[idx - 1] ?? null;
        setActiveSessionId(fallback?.sessionId ?? null);
      }
      return next;
    });
  }, []);

  return {
    layout,
    sessions,
    activeSessionId,
    runningCount,
    openPanel,
    togglePanel,
    closePanel,
    setDock,
    setPanelSize,
    ensureShellIfEmpty,
    spawnSession,
    restartSession,
    closeSession,
    setActiveSessionId,
    updateDetectedProfile,
  };
}
