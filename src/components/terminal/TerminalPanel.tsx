import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { isTauri } from '@tauri-apps/api/core';
import {
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  List,
  PanelBottom,
  PanelLeft,
  Plus,
  RotateCcw,
  Settings2,
  Sparkles,
  Terminal as TerminalIcon,
  X,
} from 'lucide-react';
import type { UseTerminalResult } from '../../hooks/useTerminal';
import type { UseAssistantsResult } from '../../hooks/useAssistants';
import type { AssistantId, AssistantStatus } from '../../types';
import { AgentIcon } from './AgentIcons';
import { TerminalView } from './TerminalView';

export interface TerminalPanelProps {
  terminal: UseTerminalResult;
  assistants: UseAssistantsResult;
  projectRoot: string | null;
  fontFamily: string;
  fontSize: number;
  onToggleDock?: () => void;
  onClose?: () => void;
  onOpenSetupModal: (assistantId?: AssistantId) => void;
}

interface PortalMenuPos {
  top: number;
  left: number;
  maxHeight?: number;
}

function computePortalMenuPos(anchor: HTMLElement, menu: HTMLElement | null): PortalMenuPos {
  const rect = anchor.getBoundingClientRect();
  const viewportPadding = 8;
  const gap = 4;
  const menuWidth = menu?.offsetWidth || 260;
  const menuHeight = menu?.offsetHeight || 280;

  const maxLeft = Math.max(viewportPadding, window.innerWidth - menuWidth - viewportPadding);
  const left = Math.max(viewportPadding, Math.min(rect.left, maxLeft));

  const spaceBelow = window.innerHeight - rect.bottom - gap - viewportPadding;
  const spaceAbove = rect.top - gap - viewportPadding;

  if (spaceBelow >= menuHeight || spaceBelow >= spaceAbove) {
    const top = Math.max(viewportPadding, rect.bottom + gap);
    const maxHeight = spaceBelow < menuHeight ? Math.max(120, spaceBelow) : undefined;
    return { top, left, maxHeight };
  }

  const fittedHeight = Math.min(menuHeight, Math.max(120, spaceAbove));
  const top = Math.max(viewportPadding, rect.top - gap - fittedHeight);
  const maxHeight = spaceAbove < menuHeight ? fittedHeight : undefined;
  return { top, left, maxHeight };
}

function normalizeVersionBadge(version: string | null): string | null {
  if (!version) return null;
  const trimmed = version.replace(/^v/i, '').trim();
  return trimmed ? `v${trimmed}` : null;
}

export const TerminalPanel: React.FC<TerminalPanelProps> = ({
  terminal,
  assistants,
  projectRoot,
  fontFamily,
  fontSize,
  onToggleDock,
  onClose,
  onOpenSetupModal,
}) => {
  const { t } = useTranslation(['terminal']);
  const [launcherOpen, setLauncherOpen] = useState(false);
  const [menuPos, setMenuPos] = useState<PortalMenuPos | null>(null);
  const [tabScrollState, setTabScrollState] = useState({
    canScrollLeft: false,
    canScrollRight: false,
  });
  const [sessionsMenuOpen, setSessionsMenuOpen] = useState(false);
  const [sessionsMenuPos, setSessionsMenuPos] = useState<PortalMenuPos | null>(null);
  const launcherRef = useRef<HTMLDivElement>(null);
  const launcherBtnRef = useRef<HTMLButtonElement>(null);
  const launcherMenuRef = useRef<HTMLDivElement>(null);
  const tabsStripRef = useRef<HTMLDivElement>(null);
  const sessionsMenuTriggerRef = useRef<HTMLButtonElement>(null);
  const sessionsMenuRef = useRef<HTMLDivElement>(null);

  const runningInTauri = isTauri();
  const { layout, sessions, activeSessionId } = terminal;
  const hasTabOverflow = tabScrollState.canScrollLeft || tabScrollState.canScrollRight;
  const sessionIdsKey = sessions.map((s) => s.sessionId).join('\u0000');
  const sessionProfilesKey = sessions.map((s) => s.detectedProfile).join(',');

  useEffect(() => {
    if (!runningInTauri) return;
    if (!assistants.environment && !assistants.isDetecting) {
      void assistants.refreshEnvironment(projectRoot);
    }
  }, [runningInTauri, assistants.environment, assistants.isDetecting, assistants.refreshEnvironment, projectRoot]);

  const installedAssistants = useMemo<AssistantStatus[]>(() => {
    if (!assistants.environment?.assistants) return [];
    return assistants.environment.assistants.filter((item) => item.installed);
  }, [assistants.environment]);

  const updateMenuPosition = useCallback(() => {
    const btn = launcherBtnRef.current;
    if (!btn) return;
    setMenuPos(computePortalMenuPos(btn, launcherMenuRef.current));
  }, []);

  const updateSessionsMenuPosition = useCallback(() => {
    const btn = sessionsMenuTriggerRef.current;
    if (!btn) return;
    setSessionsMenuPos(computePortalMenuPos(btn, sessionsMenuRef.current));
  }, []);

  useLayoutEffect(() => {
    const strip = tabsStripRef.current;
    if (!strip) {
      setTabScrollState((prev) =>
        prev.canScrollLeft || prev.canScrollRight
          ? { canScrollLeft: false, canScrollRight: false }
          : prev
      );
      return;
    }

    const updateTabScrollState = () => {
      const canScrollLeft = strip.scrollLeft > 1;
      const canScrollRight = strip.scrollLeft + strip.clientWidth < strip.scrollWidth - 1;
      setTabScrollState((prev) =>
        prev.canScrollLeft === canScrollLeft && prev.canScrollRight === canScrollRight
          ? prev
          : { canScrollLeft, canScrollRight }
      );
    };

    updateTabScrollState();
    const resizeObserver = new ResizeObserver(updateTabScrollState);
    resizeObserver.observe(strip);
    Array.from(strip.children).forEach((child) => resizeObserver.observe(child));
    strip.addEventListener('scroll', updateTabScrollState, { passive: true });
    return () => {
      resizeObserver.disconnect();
      strip.removeEventListener('scroll', updateTabScrollState);
    };
  }, [sessionIdsKey, sessionProfilesKey]);

  useEffect(() => {
    if (!hasTabOverflow || sessions.length <= 1) {
      setSessionsMenuOpen(false);
    }
  }, [hasTabOverflow, sessions.length]);

  useEffect(() => {
    const strip = tabsStripRef.current;
    if (!strip) return;
    const handleWheel = (event: WheelEvent) => {
      if (event.ctrlKey || event.metaKey) return;
      const max = strip.scrollWidth - strip.clientWidth;
      if (max <= 0) return;
      const scale =
        event.deltaMode === WheelEvent.DOM_DELTA_LINE
          ? 16
          : event.deltaMode === WheelEvent.DOM_DELTA_PAGE
            ? strip.clientWidth
            : 1;
      const delta = (event.deltaX !== 0 ? event.deltaX : event.deltaY) * scale;
      const next = Math.max(0, Math.min(max, strip.scrollLeft + delta));
      if (next !== strip.scrollLeft) {
        event.preventDefault();
        strip.scrollLeft = next;
      }
    };
    strip.addEventListener('wheel', handleWheel, { passive: false });
    return () => strip.removeEventListener('wheel', handleWheel);
  }, []);

  useEffect(() => {
    const strip = tabsStripRef.current;
    if (!strip || !activeSessionId) return;
    const activeTabEl = strip.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');
    if (!activeTabEl) return;

    const stripRect = strip.getBoundingClientRect();
    const tabRect = activeTabEl.getBoundingClientRect();
    const visibleLeft = stripRect.left;
    const visibleRight = visibleLeft + strip.clientWidth;
    const margin = 8;

    if (tabRect.left < visibleLeft) {
      strip.scrollLeft = Math.max(0, strip.scrollLeft - (visibleLeft - tabRect.left) - margin);
    } else if (tabRect.right > visibleRight) {
      strip.scrollLeft = Math.min(
        Math.max(0, strip.scrollWidth - strip.clientWidth),
        strip.scrollLeft + (tabRect.right - visibleRight) + margin
      );
    }
  }, [activeSessionId, sessions.length]);

  useLayoutEffect(() => {
    if (!launcherOpen) {
      setMenuPos(null);
      return;
    }
    updateMenuPosition();
    const handleReposition = () => updateMenuPosition();
    window.addEventListener('resize', handleReposition);
    window.addEventListener('scroll', handleReposition, true);
    return () => {
      window.removeEventListener('resize', handleReposition);
      window.removeEventListener('scroll', handleReposition, true);
    };
  }, [launcherOpen, updateMenuPosition, installedAssistants.length]);

  useLayoutEffect(() => {
    if (!sessionsMenuOpen) {
      setSessionsMenuPos(null);
      return;
    }
    updateSessionsMenuPosition();
    const handleReposition = () => updateSessionsMenuPosition();
    window.addEventListener('resize', handleReposition);
    window.addEventListener('scroll', handleReposition, true);
    return () => {
      window.removeEventListener('resize', handleReposition);
      window.removeEventListener('scroll', handleReposition, true);
    };
  }, [sessionsMenuOpen, updateSessionsMenuPosition, sessions.length]);

  useEffect(() => {
    if (!launcherOpen) return;
    const handleClickOutside = (event: MouseEvent) => {
      const target = event.target as Node;
      const inLauncher = launcherRef.current?.contains(target) ?? false;
      const inMenu = launcherMenuRef.current?.contains(target) ?? false;
      if (!inLauncher && !inMenu) {
        setLauncherOpen(false);
      }
    };
    const handleEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        setLauncherOpen(false);
      }
    };
    document.addEventListener('mousedown', handleClickOutside);
    document.addEventListener('keydown', handleEscape);
    return () => {
      document.removeEventListener('mousedown', handleClickOutside);
      document.removeEventListener('keydown', handleEscape);
    };
  }, [launcherOpen]);

  useEffect(() => {
    if (!sessionsMenuOpen) return;
    const handleClickOutside = (event: MouseEvent) => {
      const target = event.target as Node;
      const inTrigger = sessionsMenuTriggerRef.current?.contains(target) ?? false;
      const inMenu = sessionsMenuRef.current?.contains(target) ?? false;
      if (!inTrigger && !inMenu) {
        setSessionsMenuOpen(false);
      }
    };
    const handleEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        setSessionsMenuOpen(false);
      }
    };
    document.addEventListener('mousedown', handleClickOutside);
    document.addEventListener('keydown', handleEscape);
    return () => {
      document.removeEventListener('mousedown', handleClickOutside);
      document.removeEventListener('keydown', handleEscape);
    };
  }, [sessionsMenuOpen]);

  const scrollTabsBy = (direction: -1 | 1) => {
    const strip = tabsStripRef.current;
    if (!strip) return;
    const step = Math.max(120, Math.floor(strip.clientWidth * 0.72));
    strip.scrollBy({ left: direction * step, behavior: 'smooth' });
  };

  const activatePanelOnSpawn = layout.dock === 'bottom' || !projectRoot;

  const handleSpawnShell = () => {
    setLauncherOpen(false);
    void terminal.spawnSession('shell', { activatePanel: activatePanelOnSpawn });
  };

  const handleSpawnAssistant = (assistantId: AssistantId) => {
    setLauncherOpen(false);
    void terminal.spawnSession(assistantId, { activatePanel: activatePanelOnSpawn });
  };

  const handleOpenConfigure = () => {
    setLauncherOpen(false);
    onOpenSetupModal();
  };

  const nextDock = layout.dock === 'left' ? 'bottom' : 'left';
  const dockTooltip =
    nextDock === 'bottom'
      ? t('terminal:panel.dockBottomTooltip')
      : t('terminal:panel.dockLeftTooltip');

  const handleClosePanel = () => {
    if (onClose) {
      onClose();
    } else {
      terminal.closePanel();
    }
  };

  return (
    <section
      className={`terminal-panel terminal-dock-${layout.dock}`}
      aria-label={t('terminal:panel.title')}
    >
      {/* Header Bar */}
      <header className="terminal-header">
        <div className="terminal-header-left">
          <div className="terminal-tabs-wrapper">
            {hasTabOverflow && (
              <button
                type="button"
                className="btn btn-icon terminal-tabs-scroll-btn"
                title={t('terminal:panel.scrollTabsLeft')}
                aria-label={t('terminal:panel.scrollTabsLeft')}
                disabled={!tabScrollState.canScrollLeft}
                onClick={() => scrollTabsBy(-1)}
              >
                <ChevronLeft size={13} />
              </button>
            )}

            <div
              ref={tabsStripRef}
              className={`terminal-tabs ${tabScrollState.canScrollLeft ? 'can-scroll-left' : ''} ${tabScrollState.canScrollRight ? 'can-scroll-right' : ''}`}
              role="tablist"
              aria-label={t('terminal:panel.title')}
            >
              {sessions.map((session) => {
                const isActive = session.sessionId === activeSessionId;
                const displayTitle =
                  !session.exited && session.profile === 'shell' && session.detectedProfile !== 'shell'
                    ? t(`terminal:panel.profiles.${session.detectedProfile}`)
                    : session.title;

                return (
                  <div
                    key={session.sessionId}
                    role="tab"
                    aria-selected={isActive}
                    tabIndex={0}
                    className={`terminal-tab ${isActive ? 'is-active' : ''} ${session.exited ? 'is-exited' : ''}`}
                    title={`${displayTitle} (${session.cwd})`}
                    onClick={() => terminal.setActiveSessionId(session.sessionId)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        terminal.setActiveSessionId(session.sessionId);
                      }
                    }}
                  >
                    <span
                      className={`terminal-tab-status-dot ${session.exited ? 'is-exited' : 'is-running'}`}
                      title={
                        session.exited
                          ? session.exitCode !== null
                            ? t('terminal:exitBar.exitedWithCode', { code: session.exitCode })
                            : t('terminal:exitBar.exitedUnknown')
                          : undefined
                      }
                    />
                    <AgentIcon
                      profile={session.detectedProfile}
                      size={13}
                      className="terminal-tab-icon"
                    />
                    <span className="terminal-tab-title">{displayTitle}</span>
                    <button
                      type="button"
                      className="terminal-tab-close"
                      aria-label={t('terminal:panel.closeTabAria', { title: displayTitle })}
                      onClick={(e) => {
                        e.stopPropagation();
                        void terminal.closeSession(session.sessionId);
                      }}
                    >
                      <X size={11} />
                    </button>
                  </div>
                );
              })}
            </div>

            {hasTabOverflow && (
              <button
                type="button"
                className="btn btn-icon terminal-tabs-scroll-btn"
                title={t('terminal:panel.scrollTabsRight')}
                aria-label={t('terminal:panel.scrollTabsRight')}
                disabled={!tabScrollState.canScrollRight}
                onClick={() => scrollTabsBy(1)}
              >
                <ChevronRight size={13} />
              </button>
            )}
          </div>

          {/* + Profile Launcher Menu */}
          <div className="terminal-launcher" ref={launcherRef}>
            <button
              ref={launcherBtnRef}
              type="button"
              className={`btn btn-icon terminal-launcher-btn ${launcherOpen ? 'is-open' : ''}`}
              title={t('terminal:panel.newSessionTooltip')}
              aria-label={t('terminal:panel.newSessionAria')}
              aria-haspopup="menu"
              aria-expanded={launcherOpen}
              onClick={() => {
                const next = !launcherOpen;
                setSessionsMenuOpen(false);
                setLauncherOpen(next);
                if (next && runningInTauri) {
                  void assistants.refreshEnvironment(projectRoot);
                }
              }}
            >
              <Plus size={14} />
              <ChevronDown size={11} />
            </button>

            {launcherOpen &&
              createPortal(
                <div
                  ref={launcherMenuRef}
                  className="terminal-launcher-menu"
                  role="menu"
                  style={
                    menuPos
                      ? {
                          top: menuPos.top,
                          left: menuPos.left,
                          ...(menuPos.maxHeight ? { maxHeight: menuPos.maxHeight } : {}),
                        }
                      : { top: 0, left: 0, visibility: 'hidden' }
                  }
                >
                  <button
                    type="button"
                    role="menuitem"
                    className="terminal-launcher-item"
                    onClick={handleSpawnShell}
                  >
                    <span className="terminal-launcher-item-left">
                      <AgentIcon profile="shell" size={13} />
                      <span>{t('terminal:panel.profiles.shell')}</span>
                    </span>
                  </button>

                  {installedAssistants.length > 0 && (
                    <>
                      <div className="terminal-launcher-divider" />
                      <div className="terminal-launcher-section-label">
                        {t('terminal:panel.installedAssistantsSection')}
                      </div>
                      {installedAssistants.map((assistant) => {
                        const versionLabel = normalizeVersionBadge(assistant.version);
                        return (
                          <button
                            key={assistant.id}
                            type="button"
                            role="menuitem"
                            className="terminal-launcher-item"
                            onClick={() => handleSpawnAssistant(assistant.id)}
                          >
                            <span className="terminal-launcher-item-left">
                              <AgentIcon profile={assistant.id} size={13} />
                              <span>{t(`terminal:panel.profiles.${assistant.id}`)}</span>
                            </span>
                            {versionLabel && (
                              <span className="terminal-launcher-badge is-installed">
                                {versionLabel}
                              </span>
                            )}
                          </button>
                        );
                      })}
                    </>
                  )}

                  <div className="terminal-launcher-divider" />
                  <button
                    type="button"
                    role="menuitem"
                    className="terminal-launcher-item is-configure"
                    onClick={handleOpenConfigure}
                  >
                    <span className="terminal-launcher-item-left">
                      <Settings2 size={13} />
                      <span>{t('terminal:panel.configureAssistantsAction')}</span>
                    </span>
                  </button>
                </div>,
                document.body
              )}
          </div>

          {hasTabOverflow && (
            <>
              <button
                ref={sessionsMenuTriggerRef}
                type="button"
                className={`btn btn-icon terminal-sessions-btn ${sessionsMenuOpen ? 'is-open' : ''}`}
                title={t('terminal:panel.sessionsListTooltip', { count: sessions.length })}
                aria-label={t('terminal:panel.sessionsListAria')}
                aria-haspopup="menu"
                aria-expanded={sessionsMenuOpen}
                onClick={() => {
                  const next = !sessionsMenuOpen;
                  setLauncherOpen(false);
                  setSessionsMenuOpen(next);
                }}
              >
                <List size={12} />
                <span>{sessions.length}</span>
              </button>

              {sessionsMenuOpen &&
                createPortal(
                  <div
                    ref={sessionsMenuRef}
                    className="terminal-launcher-menu terminal-sessions-menu"
                    role="menu"
                    aria-label={t('terminal:panel.sessionsListAria')}
                    style={
                      sessionsMenuPos
                        ? {
                            top: sessionsMenuPos.top,
                            left: sessionsMenuPos.left,
                            ...(sessionsMenuPos.maxHeight
                              ? { maxHeight: sessionsMenuPos.maxHeight }
                              : {}),
                          }
                        : { top: 0, left: 0, visibility: 'hidden' }
                    }
                  >
                    <div className="terminal-launcher-section-label">
                      {t('terminal:panel.openSessionsSection', { count: sessions.length })}
                    </div>
                    {sessions.map((session) => {
                      const isActive = session.sessionId === activeSessionId;
                      const displayTitle =
                        !session.exited &&
                        session.profile === 'shell' &&
                        session.detectedProfile !== 'shell'
                          ? t(`terminal:panel.profiles.${session.detectedProfile}`)
                          : session.title;

                      return (
                        <div
                          key={session.sessionId}
                          role="menuitem"
                          tabIndex={0}
                          className={`terminal-session-menu-row ${isActive ? 'is-active' : ''}`}
                          title={`${displayTitle} (${session.cwd})`}
                          onClick={() => {
                            terminal.setActiveSessionId(session.sessionId);
                            setSessionsMenuOpen(false);
                          }}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter' || e.key === ' ') {
                              e.preventDefault();
                              terminal.setActiveSessionId(session.sessionId);
                              setSessionsMenuOpen(false);
                            }
                          }}
                        >
                          <span
                            className={`terminal-tab-status-dot ${session.exited ? 'is-exited' : 'is-running'}`}
                          />
                          <AgentIcon
                            profile={session.detectedProfile}
                            size={13}
                            className="terminal-tab-icon"
                          />
                          <span className="terminal-session-menu-title">{displayTitle}</span>
                          {isActive && <Check size={12} className="terminal-session-menu-check" />}
                          <button
                            type="button"
                            className="terminal-tab-close"
                            aria-label={t('terminal:panel.closeTabAria', { title: displayTitle })}
                            onClick={(e) => {
                              e.stopPropagation();
                              void terminal.closeSession(session.sessionId);
                            }}
                          >
                            <X size={11} />
                          </button>
                        </div>
                      );
                    })}
                  </div>,
                  document.body
                )}
            </>
          )}
        </div>

        <div className="terminal-header-actions">
          <button
            type="button"
            className="btn btn-secondary btn-sm terminal-setup-btn"
            title={t('terminal:panel.setupButtonTooltip')}
            onClick={() => onOpenSetupModal()}
          >
            <Sparkles size={13} />
            <span className="terminal-setup-btn-label">{t('terminal:panel.setupButtonShort')}</span>
          </button>

          <button
            type="button"
            className="btn btn-icon"
            title={dockTooltip}
            aria-label={dockTooltip}
            disabled={!projectRoot && nextDock === 'left'}
            onClick={() => {
              if (onToggleDock) {
                onToggleDock();
              } else {
                terminal.setDock(nextDock);
              }
            }}
          >
            {nextDock === 'bottom' ? <PanelBottom size={15} /> : <PanelLeft size={15} />}
          </button>

          <button
            type="button"
            className="btn btn-icon"
            title={t('terminal:panel.closePanelTooltip')}
            aria-label={t('terminal:panel.closePanelAria')}
            onClick={handleClosePanel}
          >
            <X size={15} />
          </button>
        </div>
      </header>

      {/* Body */}
      <div className="terminal-body">
        {sessions.map((session) => {
          const isVisible = session.sessionId === activeSessionId;
          return (
            <div
              key={session.sessionId}
              className="terminal-session-stage"
              style={{ display: isVisible ? 'flex' : 'none' }}
            >
              {session.exited && (
                <div className="terminal-exit-bar" role="status">
                  <span className="terminal-exit-message">
                    {session.exitCode !== null
                      ? t('terminal:exitBar.exitedWithCode', { code: session.exitCode })
                      : t('terminal:exitBar.exitedUnknown')}
                  </span>
                  <div className="terminal-exit-actions">
                    <button
                      type="button"
                      className="btn btn-secondary btn-sm"
                      onClick={() => {
                        void terminal.restartSession(session.sessionId);
                      }}
                    >
                      <RotateCcw size={12} />
                      <span>{t('terminal:exitBar.restart')}</span>
                    </button>
                    <button
                      type="button"
                      className="btn btn-secondary btn-sm"
                      onClick={() => {
                        void terminal.closeSession(session.sessionId);
                      }}
                    >
                      <X size={12} />
                      <span>{t('terminal:exitBar.close')}</span>
                    </button>
                  </div>
                </div>
              )}

              <TerminalView
                sessionId={session.sessionId}
                profile={session.profile}
                dock={layout.dock}
                isVisible={isVisible}
                exited={session.exited}
                initialCols={session.initialCols}
                initialRows={session.initialRows}
                fontFamily={fontFamily}
                fontSize={fontSize}
                onDetectedProfileChange={terminal.updateDetectedProfile}
              />
            </div>
          );
        })}

        {sessions.length === 0 && (
          <div className="terminal-empty-state">
            <TerminalIcon size={28} className="terminal-empty-icon" />
            <h3 className="terminal-empty-title">{t('terminal:panel.emptyTitle')}</h3>
            <p className="terminal-empty-desc">
              {runningInTauri
                ? t('terminal:panel.emptyDescription')
                : t('terminal:panel.browserRuntimeNotice')}
            </p>
            <div className="terminal-empty-actions">
              <button
                type="button"
                className="btn btn-compile btn-sm"
                disabled={!runningInTauri}
                onClick={handleSpawnShell}
              >
                <TerminalIcon size={13} />
                <span>{t('terminal:panel.launchShellButton')}</span>
              </button>
              <button
                type="button"
                className="btn btn-secondary btn-sm"
                onClick={() => onOpenSetupModal()}
              >
                <Sparkles size={13} />
                <span>{t('terminal:panel.openWizardButton')}</span>
              </button>
            </div>
          </div>
        )}
      </div>
    </section>
  );
};
