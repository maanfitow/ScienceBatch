import React, { useEffect, useId, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { writeText as writeClipboardTextPlugin } from '@tauri-apps/plugin-clipboard-manager';
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  ChevronRight,
  Copy,
  ExternalLink,
  FolderOpen,
  Globe,
  Loader2,
  Play,
  RefreshCw,
  Sparkles,
  Terminal as TerminalIcon,
  X,
} from 'lucide-react';
import { toast } from 'sonner';
import { translateBackendError } from '../../i18n/backendMessages';
import type { UseAssistantsResult } from '../../hooks/useAssistants';
import type {
  AssistantId,
  AssistantSetupPreview,
  AssistantSetupRequest,
  AssistantStatus,
  RegistrationScope,
  SetupFileAction,
} from '../../types';
import { AgentIcon } from './AgentIcons';

export interface AssistantSetupModalProps {
  isOpen: boolean;
  initialAssistantId?: AssistantId;
  projectRoot: string | null;
  assistants: UseAssistantsResult;
  onClose: () => void;
  onLaunchAssistant: (assistantId: AssistantId) => void;
}

const DEFAULT_ASSISTANT_CARDS: readonly AssistantStatus[] = [
  {
    id: 'agy',
    name: 'Antigravity (agy)',
    command: 'agy',
    installed: false,
    supportsMcp: true,
    binaryPath: null,
    version: null,
    mcpProjectConfigured: false,
    mcpGlobalConfigured: false,
    skillsInstalledCount: 0,
    skillsTotalCount: 8,
    installCommand: 'npm install -g @antigravity/cli',
    docsUrl: 'https://antigravity.google',
  },
  {
    id: 'claude',
    name: 'Claude Code',
    command: 'claude',
    installed: false,
    supportsMcp: true,
    binaryPath: null,
    version: null,
    mcpProjectConfigured: false,
    mcpGlobalConfigured: false,
    skillsInstalledCount: 0,
    skillsTotalCount: 8,
    installCommand: 'npm install -g @anthropic-ai/claude-code',
    docsUrl: 'https://docs.anthropic.com/en/docs/claude-code',
  },
  {
    id: 'codex',
    name: 'Codex CLI',
    command: 'codex',
    installed: false,
    supportsMcp: true,
    binaryPath: null,
    version: null,
    mcpProjectConfigured: false,
    mcpGlobalConfigured: false,
    skillsInstalledCount: 0,
    skillsTotalCount: 8,
    installCommand: 'npm install -g @openai/codex',
    docsUrl: 'https://github.com/openai/codex',
  },
  {
    id: 'opencode',
    name: 'OpenCode',
    command: 'opencode',
    installed: false,
    supportsMcp: true,
    binaryPath: null,
    version: null,
    mcpProjectConfigured: false,
    mcpGlobalConfigured: false,
    skillsInstalledCount: 0,
    skillsTotalCount: 8,
    installCommand: 'npm install -g opencode-ai',
    docsUrl: 'https://opencode.ai/docs',
  },
  {
    id: 'pi',
    name: 'Pi',
    command: 'pi',
    installed: false,
    supportsMcp: false,
    binaryPath: null,
    version: null,
    mcpProjectConfigured: false,
    mcpGlobalConfigured: false,
    skillsInstalledCount: 0,
    skillsTotalCount: 8,
    installCommand: 'npm install -g @mariozechner/pi-coding-agent',
    docsUrl: 'https://shittycodingagent.ai',
  },
  {
    id: 'grok',
    name: 'Grok CLI',
    command: 'grok',
    installed: false,
    supportsMcp: true,
    binaryPath: null,
    version: null,
    mcpProjectConfigured: false,
    mcpGlobalConfigured: false,
    skillsInstalledCount: 0,
    skillsTotalCount: 8,
    installCommand: 'npm install -g @vibe-kit/grok-cli',
    docsUrl: 'https://github.com/superagent-ai/grok-cli',
  },
];

async function copyPlainText(text: string): Promise<void> {
  if (isTauri()) {
    await writeClipboardTextPlugin(text);
    return;
  }
  if (!navigator.clipboard?.writeText) {
    throw new Error('Clipboard unavailable');
  }
  await navigator.clipboard.writeText(text);
}

function formatVersionBadge(version: string | null): string | null {
  if (!version) return null;
  const normalized = version.replace(/^v/i, '').trim();
  return normalized ? `v${normalized}` : null;
}

function isAssistantConfigured(assistant: AssistantStatus): boolean {
  const totalSkills = assistant.skillsTotalCount > 0 ? assistant.skillsTotalCount : 8;
  return (
    assistant.mcpProjectConfigured ||
    assistant.mcpGlobalConfigured ||
    assistant.skillsInstalledCount >= totalSkills
  );
}

export const AssistantSetupModal: React.FC<AssistantSetupModalProps> = ({
  isOpen,
  initialAssistantId,
  projectRoot,
  assistants,
  onClose,
  onLaunchAssistant,
}) => {
  const { t } = useTranslation(['terminal', 'errors']);
  const titleId = useId();
  const modalCardRef = useRef<HTMLDivElement>(null);
  const { environment, isDetecting, isApplying, refreshEnvironment, previewSetup, applySetup } =
    assistants;

  const [selectedAssistant, setSelectedAssistant] = useState<AssistantId>(
    initialAssistantId ?? 'claude',
  );
  const [scope, setScope] = useState<RegistrationScope>(() => (projectRoot ? 'project' : 'global'));
  const [registerMcp, setRegisterMcp] = useState(true);
  const [installSkills, setInstallSkills] = useState(true);
  const [allowWrite, setAllowWrite] = useState(false);
  const [allowResourceDownload, setAllowResourceDownload] = useState(false);

  const [preview, setPreview] = useState<AssistantSetupPreview | null>(null);
  const [isPreviewLoading, setIsPreviewLoading] = useState(false);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const hasAutoSelectedRef = useRef(false);

  const runningInTauri = isTauri();

  const cards = useMemo<readonly AssistantStatus[]>(() => {
    if (environment?.assistants?.length) {
      return environment.assistants;
    }
    return DEFAULT_ASSISTANT_CARDS;
  }, [environment]);

  const installedCards = useMemo(() => cards.filter((c) => c.installed), [cards]);
  const missingCards = useMemo(() => cards.filter((c) => !c.installed), [cards]);

  // Sync initial selection when opening the modal
  useEffect(() => {
    if (!isOpen) {
      hasAutoSelectedRef.current = false;
      return;
    }
    if (initialAssistantId) {
      setSelectedAssistant(initialAssistantId);
      hasAutoSelectedRef.current = true;
    } else if (!hasAutoSelectedRef.current && installedCards.length > 0) {
      setSelectedAssistant(installedCards[0].id);
      hasAutoSelectedRef.current = true;
    }
  }, [isOpen, initialAssistantId, installedCards]);

  // Focus modal card on open and close on Escape
  useEffect(() => {
    if (!isOpen) return;
    const frameId = window.requestAnimationFrame(() => {
      modalCardRef.current?.focus();
    });
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        event.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', handleKeyDown, true);
    return () => {
      window.cancelAnimationFrame(frameId);
      window.removeEventListener('keydown', handleKeyDown, true);
    };
  }, [isOpen, onClose]);

  // Keep scope valid when projectRoot closes or opens
  useEffect(() => {
    if (!projectRoot && scope === 'project') {
      setScope('global');
    }
  }, [projectRoot, scope]);

  // Refresh environment whenever modal opens or projectRoot changes while open
  useEffect(() => {
    if (!isOpen) return;
    void refreshEnvironment(projectRoot);
  }, [isOpen, projectRoot, refreshEnvironment]);

  const activeAssistantCard = useMemo(
    () => cards.find((item) => item.id === selectedAssistant) ?? cards[0],
    [cards, selectedAssistant],
  );

  const effectiveScope: RegistrationScope = projectRoot ? scope : 'global';
  const effectiveRegisterMcp = activeAssistantCard.supportsMcp && registerMcp;
  const hasAnySetupOption = effectiveRegisterMcp || installSkills;

  const setupRequest = useMemo<AssistantSetupRequest>(
    () => ({
      assistant: activeAssistantCard.id,
      scope: effectiveScope,
      projectRoot: projectRoot ?? null,
      registerMcp: effectiveRegisterMcp,
      installSkills,
      allowWrite: effectiveRegisterMcp ? allowWrite : false,
      allowResourceDownload: effectiveRegisterMcp ? allowResourceDownload : false,
    }),
    [
      activeAssistantCard.id,
      effectiveScope,
      projectRoot,
      effectiveRegisterMcp,
      installSkills,
      allowWrite,
      allowResourceDownload,
    ],
  );

  // Live preview whenever setup options change while modal is open
  useEffect(() => {
    if (!isOpen || !runningInTauri || !hasAnySetupOption) {
      setPreview(null);
      setPreviewError(null);
      setIsPreviewLoading(false);
      return;
    }

    let cancelled = false;
    setIsPreviewLoading(true);
    setPreviewError(null);

    void previewSetup(setupRequest)
      .then((nextPreview) => {
        if (!cancelled) {
          setPreview(nextPreview);
        }
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setPreview(null);
          setPreviewError(err instanceof Error ? err.message : translateBackendError(err));
        }
      })
      .finally(() => {
        if (!cancelled) {
          setIsPreviewLoading(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [isOpen, runningInTauri, hasAnySetupOption, setupRequest, previewSetup]);

  if (!isOpen) {
    return null;
  }

  const markCopied = (key: string) => {
    setCopiedId(key);
    window.setTimeout(() => {
      setCopiedId((prev) => (prev === key ? null : prev));
    }, 1600);
  };

  const handleCopyCommand = async (assistant: AssistantStatus) => {
    try {
      await copyPlainText(assistant.installCommand);
      markCopied(`cmd:${assistant.id}`);
      toast.success(t('terminal:wizard.copiedCommandToast', { name: assistant.name }));
    } catch (err) {
      toast.error(t('terminal:errors.copyFailedTitle'), {
        description: err instanceof Error ? err.message : String(err),
      });
    }
  };

  const handleCopySnippet = async (path: string, content: string) => {
    try {
      await copyPlainText(content);
      markCopied(`file:${path}`);
      toast.success(t('terminal:wizard.copiedPreviewToast'));
    } catch (err) {
      toast.error(t('terminal:errors.copyFailedTitle'), {
        description: err instanceof Error ? err.message : String(err),
      });
    }
  };

  const handleOpenInstallGuide = async (url: string) => {
    if (!runningInTauri) return;
    try {
      await invoke('open_external_url', { url });
    } catch (err) {
      toast.error(t('terminal:errors.openGuideFailedTitle'), {
        description: translateBackendError(err),
      });
    }
  };

  const handleApply = async () => {
    if (!runningInTauri || !hasAnySetupOption) return;
    try {
      const result = await applySetup(setupRequest);
      if (!result) return;
      await refreshEnvironment(projectRoot);
      const refreshedPreview = await previewSetup(setupRequest).catch(() => null);
      if (refreshedPreview) {
        setPreview(refreshedPreview);
      }
      toast.success(
        t('terminal:wizard.applySuccessTitle', { name: activeAssistantCard.name }),
        {
          description: t('terminal:wizard.applySuccessFiles', {
            files: result.writtenFiles.length,
            skills: result.installedSkillsCount,
          }),
        },
      );
    } catch (err) {
      toast.error(t('terminal:errors.applyFailedTitle'), {
        description: err instanceof Error ? err.message : translateBackendError(err),
      });
    }
  };

  const cliStatus = environment?.cli;
  const cliPillClass = cliStatus?.found
    ? cliStatus.isFallback
      ? 'is-fallback'
      : 'is-found'
    : 'is-missing';
  const cliPillLabel = cliStatus?.found
    ? cliStatus.isFallback
      ? t('terminal:wizard.cliFallback')
      : t('terminal:wizard.cliFound')
    : t('terminal:wizard.cliMissing');

  const getActionLabel = (action: SetupFileAction) => {
    switch (action) {
      case 'create':
        return t('terminal:wizard.actionCreate');
      case 'update':
        return t('terminal:wizard.actionUpdate');
      case 'unchanged':
      default:
        return t('terminal:wizard.actionUnchanged');
    }
  };

  const totalSkills = activeAssistantCard.skillsTotalCount > 0 ? activeAssistantCard.skillsTotalCount : 8;
  const activeVersionBadge = formatVersionBadge(activeAssistantCard.version);
  const scopeDisplayLabel =
    effectiveScope === 'project'
      ? t('terminal:wizard.scopeProject')
      : t('terminal:wizard.scopeGlobal');

  const isConfiguredInSelectedScope = activeAssistantCard.supportsMcp
    ? (effectiveScope === 'project'
        ? activeAssistantCard.mcpProjectConfigured
        : activeAssistantCard.mcpGlobalConfigured) &&
      activeAssistantCard.skillsInstalledCount >= totalSkills
    : activeAssistantCard.skillsInstalledCount >= totalSkills;

  const renderRailItem = (assistant: AssistantStatus, muted: boolean) => {
    const isSelected = activeAssistantCard.id === assistant.id;
    const versionBadge = formatVersionBadge(assistant.version);
    const configured = isAssistantConfigured(assistant);

    return (
      <button
        key={assistant.id}
        type="button"
        className={`assistant-rail-item ${isSelected ? 'is-selected' : ''} ${muted ? 'is-muted' : ''}`}
        onClick={() => setSelectedAssistant(assistant.id)}
      >
        <span className="assistant-rail-item-icon">
          <AgentIcon profile={assistant.id} size={16} />
        </span>
        <span className="assistant-rail-item-main">
          <span className="assistant-rail-item-name">{assistant.name}</span>
          <span className="assistant-rail-item-meta">
            <code className="assistant-rail-item-cmd">{assistant.command}</code>
            {versionBadge && <span className="assistant-version-pill">{versionBadge}</span>}
          </span>
        </span>
        {configured && (
          <span
            className="assistant-rail-configured-dot"
            title={t('terminal:wizard.configuredBadge')}
            aria-label={t('terminal:wizard.configuredBadge')}
          />
        )}
      </button>
    );
  };

  return (
    <div
      className="modal-overlay"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) {
          onClose();
        }
      }}
    >
      <div
        ref={modalCardRef}
        className="modal-card assistant-setup-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
      >
        {/* Top Modal Header */}
        <header className="assistant-modal-topbar">
          <div className="assistant-modal-title-group">
            <h2 id={titleId} className="assistant-modal-title">
              <Sparkles size={16} className="assistant-wizard-title-icon" />
              <span>{t('terminal:wizard.title')}</span>
            </h2>
            <p className="assistant-modal-subtitle">{t('terminal:wizard.subtitle')}</p>
          </div>

          <div className="assistant-modal-topbar-actions">
            <div
              className="assistant-cli-badge-group"
              title={cliStatus?.path ?? cliStatus?.command ?? 'sciencebatch-cli'}
            >
              <span className="assistant-cli-label">{t('terminal:wizard.cliLabel')}</span>
              <span className={`assistant-pill ${cliPillClass}`}>
                {isDetecting && !cliStatus ? t('terminal:wizard.rechecking') : cliPillLabel}
              </span>
            </div>

            <button
              type="button"
              className="btn btn-secondary btn-sm"
              disabled={!runningInTauri || isDetecting}
              onClick={() => {
                void refreshEnvironment(projectRoot);
              }}
            >
              <RefreshCw size={13} className={isDetecting ? 'animate-spin' : undefined} />
              <span>
                {isDetecting ? t('terminal:wizard.rechecking') : t('terminal:wizard.recheckPath')}
              </span>
            </button>

            <button
              type="button"
              className="btn btn-icon"
              aria-label={t('terminal:wizard.closeModalAria')}
              onClick={onClose}
            >
              <X size={16} />
            </button>
          </div>
        </header>

        {/* Main Master-Detail Body */}
        <div className="assistant-modal-body">
          {/* Left Rail (248px) */}
          <aside className="assistant-modal-rail" aria-label={t('terminal:wizard.assistantsSectionTitle')}>
            <div className="assistant-rail-group">
              <div className="assistant-rail-group-label">
                <span>{t('terminal:wizard.installedGroup')}</span>
                <span className="assistant-rail-group-count">{installedCards.length}</span>
              </div>
              {installedCards.length > 0 ? (
                <div className="assistant-rail-list">
                  {installedCards.map((item) => renderRailItem(item, false))}
                </div>
              ) : (
                <div className="assistant-rail-empty">{t('terminal:wizard.noInstalledAssistants')}</div>
              )}
            </div>

            {missingCards.length > 0 && (
              <div className="assistant-rail-group">
                <div className="assistant-rail-group-label">
                  <span>{t('terminal:wizard.notDetectedGroup')}</span>
                  <span className="assistant-rail-group-count">{missingCards.length}</span>
                </div>
                <div className="assistant-rail-list">
                  {missingCards.map((item) => renderRailItem(item, true))}
                </div>
              </div>
            )}
          </aside>

          {/* Right Detail Pane */}
          <div className="assistant-modal-detail">
            <div className="assistant-modal-detail-scroll">
              {!runningInTauri && (
                <div className="assistant-warning-banner">
                  <AlertTriangle size={15} />
                  <span>{t('terminal:wizard.desktopOnlyNotice')}</span>
                </div>
              )}

              {assistants.error && (
                <div className="assistant-warning-banner is-error">
                  <AlertTriangle size={15} />
                  <span>{assistants.error}</span>
                </div>
              )}

              {/* 1. Agent Header & Launch / Install Actions */}
              <section className="assistant-detail-hero">
                <div className="assistant-detail-identity">
                  <div className="assistant-detail-icon-wrap">
                    <AgentIcon profile={activeAssistantCard.id} size={22} />
                  </div>
                  <div className="assistant-detail-title-col">
                    <div className="assistant-detail-name-row">
                      <h3 className="assistant-detail-name">{activeAssistantCard.name}</h3>
                      <code className="assistant-card-cmd">{activeAssistantCard.command}</code>
                      <span
                        className={`assistant-pill ${activeAssistantCard.installed ? 'is-found' : 'is-missing'}`}
                        title={activeAssistantCard.binaryPath ?? undefined}
                      >
                        {activeAssistantCard.installed
                          ? activeVersionBadge
                            ? `${t('terminal:wizard.statusInstalled')} · ${activeVersionBadge}`
                            : t('terminal:wizard.statusInstalled')
                          : t('terminal:wizard.statusMissing')}
                      </span>
                    </div>

                    <div className="assistant-card-badges">
                      {activeAssistantCard.supportsMcp ? (
                        <>
                          <span
                            className={`assistant-status-badge ${activeAssistantCard.mcpProjectConfigured ? 'is-active' : ''}`}
                          >
                            {t('terminal:wizard.mcpProjectBadge')}
                          </span>
                          <span
                            className={`assistant-status-badge ${activeAssistantCard.mcpGlobalConfigured ? 'is-active' : ''}`}
                          >
                            {t('terminal:wizard.mcpGlobalBadge')}
                          </span>
                        </>
                      ) : (
                        <span className="assistant-status-badge">
                          {t('terminal:wizard.mcpUnsupportedBadge')}
                        </span>
                      )}
                      <span
                        className={`assistant-status-badge ${activeAssistantCard.skillsInstalledCount >= totalSkills ? 'is-active' : ''}`}
                      >
                        {t('terminal:wizard.skillsBadge', {
                          installed: activeAssistantCard.skillsInstalledCount,
                          total: totalSkills,
                        })}
                      </span>
                    </div>
                  </div>
                </div>

                <div className="assistant-detail-hero-actions">
                  {activeAssistantCard.installed ? (
                    <button
                      type="button"
                      className="btn btn-compile btn-sm"
                      onClick={() => onLaunchAssistant(activeAssistantCard.id)}
                    >
                      <Play size={12} fill="currentColor" />
                      <span>{t('terminal:wizard.launchInTerminalButton')}</span>
                    </button>
                  ) : (
                    <>
                      <button
                        type="button"
                        className="btn btn-secondary btn-sm"
                        disabled={!runningInTauri}
                        onClick={() => {
                          void handleOpenInstallGuide(activeAssistantCard.docsUrl);
                        }}
                      >
                        <ExternalLink size={12} />
                        <span>{t('terminal:wizard.installGuideButton')}</span>
                      </button>
                      <button
                        type="button"
                        className="btn btn-secondary btn-sm"
                        onClick={() => {
                          void handleCopyCommand(activeAssistantCard);
                        }}
                        title={activeAssistantCard.installCommand}
                      >
                        {copiedId === `cmd:${activeAssistantCard.id}` ? (
                          <Check size={12} />
                        ) : (
                          <Copy size={12} />
                        )}
                        <span>{t('terminal:wizard.copyCommandButton')}</span>
                      </button>
                    </>
                  )}
                </div>
              </section>

              {!activeAssistantCard.installed && (
                <div className="assistant-install-cmd-bar">
                  <span className="assistant-install-cmd-label">
                    {t('terminal:wizard.installCommandLabel')}
                  </span>
                  <code className="assistant-install-cmd-code">
                    {activeAssistantCard.installCommand}
                  </code>
                </div>
              )}

              {/* 2. Scope, Toggles & Collapsible Advanced MCP Permissions */}
              <section className="assistant-config-card">
                <div className="assistant-field">
                  <span className="assistant-field-label">{t('terminal:wizard.scopeLabel')}</span>
                  <div className="assistant-pill-group" role="radiogroup">
                    <button
                      type="button"
                      role="radio"
                      aria-checked={effectiveScope === 'project'}
                      disabled={!projectRoot}
                      className={`assistant-choice-pill ${effectiveScope === 'project' ? 'is-active' : ''}`}
                      onClick={() => setScope('project')}
                      title={!projectRoot ? t('terminal:wizard.scopeProjectDisabledHint') : undefined}
                    >
                      <FolderOpen size={13} />
                      <span>{t('terminal:wizard.scopeProject')}</span>
                    </button>
                    <button
                      type="button"
                      role="radio"
                      aria-checked={effectiveScope === 'global'}
                      className={`assistant-choice-pill ${effectiveScope === 'global' ? 'is-active' : ''}`}
                      onClick={() => setScope('global')}
                    >
                      <Globe size={13} />
                      <span>{t('terminal:wizard.scopeGlobal')}</span>
                    </button>
                  </div>
                  {!projectRoot && (
                    <p className="assistant-field-hint">
                      {t('terminal:wizard.scopeProjectDisabledHint')}
                    </p>
                  )}
                </div>

                <div className="assistant-field">
                  <span className="assistant-field-label">{t('terminal:wizard.optionsLabel')}</span>
                  <div className="assistant-checkbox-list">
                    <label
                      className={`assistant-checkbox-item ${!activeAssistantCard.supportsMcp ? 'is-disabled' : ''}`}
                    >
                      <input
                        type="checkbox"
                        className="terminal-panel-input"
                        checked={effectiveRegisterMcp}
                        disabled={!activeAssistantCard.supportsMcp}
                        onChange={(e) => setRegisterMcp(e.target.checked)}
                      />
                      <span className="assistant-checkbox-text">
                        <span className="assistant-checkbox-title">
                          {t('terminal:wizard.optionRegisterMcp')}
                        </span>
                        {!activeAssistantCard.supportsMcp && (
                          <span className="assistant-checkbox-hint">
                            {t('terminal:wizard.skillsOnlyNote', {
                              name: activeAssistantCard.name,
                            })}
                          </span>
                        )}
                      </span>
                    </label>

                    <label className="assistant-checkbox-item">
                      <input
                        type="checkbox"
                        className="terminal-panel-input"
                        checked={installSkills}
                        onChange={(e) => setInstallSkills(e.target.checked)}
                      />
                      <span className="assistant-checkbox-text">
                        <span className="assistant-checkbox-title">
                          {t('terminal:wizard.optionInstallSkills', {
                            count: totalSkills,
                          })}
                        </span>
                      </span>
                    </label>
                  </div>
                </div>

                {activeAssistantCard.supportsMcp && (
                  <details className="assistant-advanced-details">
                    <summary className="assistant-advanced-summary">
                      <ChevronRight size={13} className="assistant-advanced-chevron" />
                      <span>{t('terminal:wizard.advancedPermissions')}</span>
                    </summary>
                    <div className="assistant-advanced-body">
                      <label
                        className={`assistant-checkbox-item ${!effectiveRegisterMcp ? 'is-disabled' : ''}`}
                      >
                        <input
                          type="checkbox"
                          className="terminal-panel-input"
                          checked={allowWrite}
                          disabled={!effectiveRegisterMcp}
                          onChange={(e) => setAllowWrite(e.target.checked)}
                        />
                        <span className="assistant-checkbox-text">
                          <span className="assistant-checkbox-title">
                            {t('terminal:wizard.optionAllowWrite')}
                          </span>
                          <span className="assistant-checkbox-hint">
                            {t('terminal:wizard.optionAllowWriteHint')}
                          </span>
                        </span>
                      </label>

                      <label
                        className={`assistant-checkbox-item ${!effectiveRegisterMcp ? 'is-disabled' : ''}`}
                      >
                        <input
                          type="checkbox"
                          className="terminal-panel-input"
                          checked={allowResourceDownload}
                          disabled={!effectiveRegisterMcp}
                          onChange={(e) => setAllowResourceDownload(e.target.checked)}
                        />
                        <span className="assistant-checkbox-text">
                          <span className="assistant-checkbox-title">
                            {t('terminal:wizard.optionAllowResourceDownload')}
                          </span>
                          <span className="assistant-checkbox-hint">
                            {t('terminal:wizard.optionAllowResourceDownloadHint')}
                          </span>
                        </span>
                      </label>
                    </div>
                  </details>
                )}
              </section>

              {/* 3. Full-width Preview Changes Before Applying */}
              <section className="assistant-preview-card">
                <div className="assistant-section-header">
                  <h4 className="assistant-section-title">
                    {t('terminal:wizard.previewSectionTitle')}
                  </h4>
                  {isPreviewLoading && (
                    <span className="assistant-inline-loading">
                      <Loader2 size={13} className="animate-spin" />
                      <span>{t('terminal:wizard.previewLoading')}</span>
                    </span>
                  )}
                </div>

                {!hasAnySetupOption ? (
                  <div className="assistant-preview-empty">{t('terminal:wizard.previewEmpty')}</div>
                ) : previewError ? (
                  <div className="assistant-warning-banner is-error">
                    <AlertTriangle size={15} />
                    <span>{previewError}</span>
                  </div>
                ) : preview ? (
                  <div className="assistant-preview-list">
                    {preview.warnings.length > 0 && (
                      <div className="assistant-warning-banner">
                        <AlertTriangle size={15} />
                        <div className="assistant-warning-list">
                          {preview.warnings.map((warning, idx) => (
                            <div key={idx}>{warning}</div>
                          ))}
                        </div>
                      </div>
                    )}

                    {preview.files.map((file) => (
                      <div key={file.path} className="assistant-preview-block">
                        <div className="assistant-preview-file-header">
                          <div className="assistant-preview-file-meta">
                            <code className="assistant-preview-path" title={file.path}>
                              {file.path}
                            </code>
                            <span className={`assistant-action-badge is-${file.action}`}>
                              {getActionLabel(file.action)}
                            </span>
                          </div>
                          <button
                            type="button"
                            className="btn btn-secondary btn-sm"
                            onClick={() => {
                              void handleCopySnippet(file.path, file.content);
                            }}
                          >
                            {copiedId === `file:${file.path}` ? (
                              <Check size={12} />
                            ) : (
                              <Copy size={12} />
                            )}
                            <span>{t('terminal:wizard.copyPreviewButton')}</span>
                          </button>
                        </div>
                        <pre className="assistant-preview-code">
                          <code>{file.content}</code>
                        </pre>
                      </div>
                    ))}

                    {preview.skillsTargetDir && (
                      <div className="assistant-skills-summary">
                        <div className="assistant-skills-summary-path">
                          {t('terminal:wizard.skillsDirSummary', {
                            dir: preview.skillsTargetDir,
                            count: preview.skillsCount,
                          })}
                        </div>
                        {preview.skillNames.length > 0 && (
                          <div className="assistant-skills-chips">
                            {preview.skillNames.map((name) => (
                              <span key={name} className="assistant-skill-chip">
                                {name}
                              </span>
                            ))}
                          </div>
                        )}
                      </div>
                    )}
                  </div>
                ) : (
                  <div className="assistant-preview-empty">
                    {runningInTauri
                      ? t('terminal:wizard.previewLoading')
                      : t('terminal:wizard.desktopOnlyNotice')}
                  </div>
                )}
              </section>
            </div>

            {/* 4. Sticky Footer */}
            <footer className="assistant-modal-footer">
              <div className="assistant-modal-footer-status">
                <span
                  className={`assistant-footer-dot ${isConfiguredInSelectedScope ? 'is-ready' : ''}`}
                />
                <span>
                  {isConfiguredInSelectedScope
                    ? t('terminal:wizard.statusSummaryConfigured', { scope: scopeDisplayLabel })
                    : t('terminal:wizard.statusSummaryNotConfigured', { scope: scopeDisplayLabel })}
                </span>
              </div>

              <div className="assistant-modal-footer-actions">
                {activeAssistantCard.installed && (
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    onClick={() => onLaunchAssistant(activeAssistantCard.id)}
                  >
                    <TerminalIcon size={13} />
                    <span>{t('terminal:wizard.launchInTerminalButton')}</span>
                  </button>
                )}

                <button
                  type="button"
                  className="btn btn-compile btn-sm"
                  disabled={!runningInTauri || isApplying || isDetecting || !hasAnySetupOption}
                  onClick={() => {
                    void handleApply();
                  }}
                >
                  {isApplying ? (
                    <Loader2 size={13} className="animate-spin" />
                  ) : (
                    <CheckCircle2 size={13} />
                  )}
                  <span>
                    {isApplying
                      ? t('terminal:wizard.applyingButton')
                      : t('terminal:wizard.applyButton')}
                  </span>
                </button>
              </div>
            </footer>
          </div>
        </div>
      </div>
    </div>
  );
};
