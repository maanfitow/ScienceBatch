import React, { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import {
  AlertCircle,
  AlertTriangle,
  CheckCircle2,
  CircleDashed,
  Download,
  FileText,
  FolderOpen,
  Loader2,
  RefreshCw,
  ShieldCheck,
  Trash2,
  X,
} from 'lucide-react';
import type { PandocModel } from '../hooks/usePandoc';
import { formatBytes } from './resourceUtils';

export interface PandocToolSectionProps {
  pandoc: PandocModel;
}

type KnownInstallPhase = 'starting' | 'downloading' | 'verifying' | 'extracting' | 'ready' | 'finished';
const KNOWN_INSTALL_PHASES = new Set<KnownInstallPhase>(['starting', 'downloading', 'verifying', 'extracting', 'ready', 'finished']);
function isKnownInstallPhase(phase: string): phase is KnownInstallPhase {
  return KNOWN_INSTALL_PHASES.has(phase as KnownInstallPhase);
}

export const PandocToolSection: React.FC<PandocToolSectionProps> = ({ pandoc }) => {
  const { t } = useTranslation(['resources', 'common']);
  const {
    status,
    isChecking,
    isInstalling,
    isRemoving,
    installProgress,
    installError,
    referenceDocPath,
    ensureChecked,
    recheck,
    install,
    cancelInstall,
    removeManaged,
    chooseReferenceDoc,
    clearReferenceDoc,
  } = pandoc;

  useEffect(() => {
    void ensureChecked();
  }, [ensureChecked]);

  const badgeLabel = (() => {
    if (isChecking && !status) return t('resources:pandoc.badges.checking');
    if (status?.available) {
      if (status.source === 'bundled') return t('resources:pandoc.badges.readyBundled');
      if (status.source === 'managed') return t('resources:pandoc.badges.readyManaged');
      return t('resources:pandoc.badges.readySystem');
    }
    if (status?.detectedUnsupportedVersion) return t('resources:pandoc.badges.unsupported');
    return t('resources:pandoc.badges.notInstalled');
  })();

  const statusToneClass = (() => {
    if (installError) return 'is-invalid';
    if (status?.available) return 'is-ready';
    if (status && !status.available) return 'is-warning';
    return '';
  })();

  const badgeToneClass = (() => {
    if (status?.available) return 'is-ready';
    if (status && !status.available) return 'is-missing';
    return 'is-neutral';
  })();

  const canInstallManaged = Boolean(
    status && !status.managedInstalled && status.canInstallManaged && status.source !== 'bundled',
  );

  const installTotal = installProgress?.totalBytes ?? status?.downloadSizeBytes ?? null;
  const installDownloaded = installProgress?.downloadedBytes ?? 0;
  const installPercent =
    installTotal && installTotal > 0
      ? Math.min(100, Math.round((installDownloaded / installTotal) * 100))
      : null;

  const installPhaseLabel = (() => {
    const rawPhase = installProgress?.phase?.trim().toLowerCase() ?? '';
    if (isKnownInstallPhase(rawPhase)) {
      return t(`resources:pandoc.phases.${rawPhase}`);
    }
    return installProgress?.message || t('resources:pandoc.phases.starting');
  })();

  const pinnedVersion = status?.pinnedVersion ?? '3.14';
  const minimumVersion = status?.minimumVersion ?? '3.1.2';

  return (
    <div className="project-resources-tool-stack">
      <section
        className={`project-resources-status-card ${statusToneClass}`}
        aria-label={t('resources:pandoc.statusAria')}
      >
        <div className="project-resources-tool-head">
          <div className="project-resources-main-status" role="status" aria-live="polite">
            {isChecking || isInstalling || isRemoving ? (
              <Loader2 className="spin" size={18} aria-hidden="true" />
            ) : installError ? (
              <AlertCircle size={18} aria-hidden="true" />
            ) : status?.available ? (
              <CheckCircle2 size={18} aria-hidden="true" />
            ) : status?.detectedUnsupportedVersion ? (
              <AlertTriangle size={18} aria-hidden="true" />
            ) : (
              <CircleDashed size={18} aria-hidden="true" />
            )}
            <div className="project-resources-tool-heading-copy">
              <strong>{t('resources:pandoc.title')}</strong>
              <span className="project-resources-muted">{t('resources:pandoc.subtitle')}</span>
            </div>
          </div>
          <span className={`project-resources-pill ${badgeToneClass}`}>{badgeLabel}</span>
        </div>

        {status?.available && (
          <div className="project-resources-tool-meta">
            <div className="project-resources-metric">
              <span>{t('resources:pandoc.versionLabel')}</span>
              <strong>{status.version ?? pinnedVersion}</strong>
            </div>
            <div className="project-resources-metric">
              <span>{t('resources:pandoc.pathLabel')}</span>
              <strong
                className="project-resources-mono-value"
                title={status.executablePath ?? undefined}
              >
                {status.executablePath ?? '—'}
              </strong>
            </div>
            {status.managedInstalled && status.managedSizeBytes != null && (
              <div className="project-resources-metric">
                <span>{t('resources:pandoc.managedSizeLabel')}</span>
                <strong>{formatBytes(status.managedSizeBytes)}</strong>
              </div>
            )}
          </div>
        )}

        {!status?.available && status?.detectedUnsupportedVersion && (
          <p className="project-resources-note">
            {t('resources:pandoc.unsupportedWarning', {
              version: status.detectedUnsupportedVersion,
              minimum: minimumVersion,
            })}
          </p>
        )}

        {!status?.available && !status?.detectedUnsupportedVersion && (
          <p className="project-resources-note">
            {t('resources:pandoc.notInstalledNote', { minimum: minimumVersion })}
          </p>
        )}

        {status && !status.available && !status.canInstallManaged && (
          <p className="project-resources-muted">
            {t('resources:pandoc.unsupportedPlatformNote', { minimum: minimumVersion })}
          </p>
        )}

        {isInstalling && (
          <div className="project-resources-progress" role="status" aria-live="polite">
            <div className="project-resources-progress-copy">
              <strong>{t('resources:pandoc.installingTitle', { version: pinnedVersion })}</strong>
              <span>
                {installPhaseLabel}
                {' · '}
                {installTotal != null
                  ? t('resources:pandoc.installBytes', {
                      downloaded: formatBytes(installDownloaded),
                      total: formatBytes(installTotal),
                    })
                  : formatBytes(installDownloaded)}
              </span>
            </div>
            <div
              className="project-resources-progress-track"
              role="progressbar"
              aria-label={t('resources:pandoc.installProgressAria')}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={installPercent ?? 0}
            >
              <span
                className={installPercent == null ? 'is-indeterminate' : undefined}
                style={{ width: `${installPercent ?? 35}%` }}
              />
            </div>
            <button
              type="button"
              className="project-resources-cancel"
              onClick={() => void cancelInstall()}
            >
              {t('common:actions.cancel')}
            </button>
          </div>
        )}

        {installError && (
          <p className="project-resources-friendly-error" role="alert">
            {installError}
          </p>
        )}

        <div className="project-resources-tool-actions">
          {!isInstalling && canInstallManaged && (
            <button
              type="button"
              className="project-resources-primary"
              disabled={isChecking || isRemoving}
              onClick={() => void install()}
            >
              <Download size={14} aria-hidden="true" />
              <span>
                {status?.downloadSizeBytes != null
                  ? t('resources:pandoc.installButtonWithSize', {
                      version: pinnedVersion,
                      size: formatBytes(status.downloadSizeBytes),
                    })
                  : t('resources:pandoc.installButton', { version: pinnedVersion })}
              </span>
              <span className="project-resources-verified-tag">
                <ShieldCheck size={12} aria-hidden="true" />
                {t('resources:pandoc.sha256Verified')}
              </span>
            </button>
          )}

          <button
            type="button"
            className="project-resources-secondary"
            disabled={isChecking || isInstalling || isRemoving}
            onClick={() => void recheck()}
          >
            <RefreshCw size={14} className={isChecking ? 'spin' : undefined} aria-hidden="true" />
            <span>{isChecking ? t('resources:pandoc.rechecking') : t('resources:pandoc.recheckPath')}</span>
          </button>

          {!isInstalling && status?.managedInstalled && (
            <button
              type="button"
              className="project-resources-cancel"
              disabled={isChecking || isRemoving}
              onClick={() => void removeManaged()}
            >
              {isRemoving ? (
                <Loader2 size={14} className="spin" aria-hidden="true" />
              ) : (
                <Trash2 size={14} aria-hidden="true" />
              )}
              <span>{t('resources:pandoc.removeManaged')}</span>
            </button>
          )}
        </div>
      </section>

      <section className="project-resources-tool-card">
        <div className="project-resources-tool-card-header">
          <div className="project-resources-tool-heading-copy">
            <div className="project-resources-tool-card-title">
              <FileText size={15} aria-hidden="true" />
              <strong>{t('resources:pandoc.referenceDocLabel')}</strong>
            </div>
            <p className="project-resources-note">{t('resources:pandoc.referenceDocDescription')}</p>
          </div>
        </div>

        <div
          className={`project-resources-reference-path${referenceDocPath ? '' : ' is-empty'}`}
          title={referenceDocPath ?? undefined}
        >
          {referenceDocPath ?? t('resources:pandoc.referenceDocNone')}
        </div>

        <div className="project-resources-tool-actions">
          <button
            type="button"
            className="project-resources-secondary"
            onClick={() => void chooseReferenceDoc()}
          >
            <FolderOpen size={14} aria-hidden="true" />
            <span>{t('resources:pandoc.chooseReferenceDoc')}</span>
          </button>
          {referenceDocPath && (
            <button
              type="button"
              className="project-resources-secondary"
              onClick={clearReferenceDoc}
            >
              <X size={14} aria-hidden="true" />
              <span>{t('resources:pandoc.clearReferenceDoc')}</span>
            </button>
          )}
        </div>
      </section>

      <p className="project-resources-tool-attribution">
        {t('resources:pandoc.attribution', { version: pinnedVersion })}
      </p>
    </div>
  );
};

export const PandocExportToolSection = PandocToolSection;
