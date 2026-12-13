import React, { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { invoke } from '@tauri-apps/api/core';
import {
  AlertCircle,
  ArrowRight,
  CheckCircle2,
  Download,
  ExternalLink,
  LoaderCircle,
  RefreshCw,
  RotateCcw,
  Sparkles,
  X,
} from 'lucide-react';
import { toast } from 'sonner';
import { getIntlLocale } from '../i18n';
import { translateBackendError } from '../i18n/backendMessages';
import type {
  UpdateCheckResult,
  UpdateDownloadProgress,
  UpdateInstallPhase,
} from '../hooks/useUpdateNotifier';
import { formatBytes } from './resourceUtils';

interface UpdateModalProps {
  isOpen: boolean;
  isChecking: boolean;
  updateResult: UpdateCheckResult | null;
  checkError: string | null;
  canAutoInstall?: boolean;
  installPhase?: UpdateInstallPhase;
  downloadProgress?: UpdateDownloadProgress;
  installError?: string | null;
  onCheckAgain: () => void;
  onInstallUpdate?: () => void;
  onRestartApp?: () => void;
  onClose: () => void;
}

const formatPublishedDate = (isoDate: string | null): string | null => {
  if (!isoDate) return null;
  const parsed = new Date(isoDate);
  if (Number.isNaN(parsed.getTime())) return null;
  return parsed.toLocaleDateString(getIntlLocale(), {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
  });
};

export const UpdateModal: React.FC<UpdateModalProps> = ({
  isOpen,
  isChecking,
  updateResult,
  checkError,
  canAutoInstall = false,
  installPhase = 'idle',
  downloadProgress = { downloadedBytes: 0, totalBytes: null, percent: null },
  installError = null,
  onCheckAgain,
  onInstallUpdate,
  onRestartApp,
  onClose,
}) => {
  const { t } = useTranslation(['menu', 'common']);
  const isBusyInstalling = installPhase === 'downloading' || installPhase === 'installing';

  useEffect(() => {
    if (!isOpen) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !isBusyInstalling) {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [isOpen, isBusyInstalling, onClose]);

  if (!isOpen) return null;

  const currentVersion = updateResult?.currentVersion ?? '0.7.1';
  const publishedDate = formatPublishedDate(updateResult?.publishedAt ?? null);
  const progressPercent = downloadProgress.percent;
  const progressBytesLabel =
    downloadProgress.totalBytes && downloadProgress.totalBytes > 0
      ? `${formatBytes(downloadProgress.downloadedBytes)} / ${formatBytes(downloadProgress.totalBytes)}`
      : downloadProgress.downloadedBytes > 0
        ? formatBytes(downloadProgress.downloadedBytes)
        : null;

  const handleDownloadRelease = async () => {
    if (!updateResult?.downloadUrl) return;
    try {
      await invoke('open_external_url', { url: updateResult.downloadUrl });
    } catch (err) {
      toast.error(t('menu:updateModal.openReleaseError'), {
        description: translateBackendError(err),
      });
    }
  };

  return (
    <div className="modal-overlay" onClick={isBusyInstalling ? undefined : onClose}>
      <div
        className="modal-card update-modal-card"
        role="dialog"
        aria-modal="true"
        aria-labelledby="update-modal-title"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="modal-header">
          <div className="modal-title-group">
            <Sparkles size={18} className="modal-title-icon" />
            <h3 id="update-modal-title">{t('menu:updateModal.title')}</h3>
          </div>
          <button
            type="button"
            className="btn-modal-close"
            aria-label={t('menu:updateModal.closeAria')}
            disabled={isBusyInstalling}
            onClick={onClose}
          >
            <X size={17} />
          </button>
        </div>

        <div className="modal-body">
          <div className="update-version-row">
            <span className="update-version-label">{t('menu:updateModal.installedVersion')}</span>
            <div className="update-version-pair">
              <span className="update-version-badge">v{currentVersion}</span>
              {updateResult?.updateAvailable && (
                <>
                  <ArrowRight size={13} className="update-version-arrow" aria-hidden="true" />
                  <span className="update-version-badge update-version-badge-new">
                    v{updateResult.latestVersion}
                  </span>
                </>
              )}
            </div>
          </div>

          {isChecking && (
            <div className="update-status-card update-status-checking" role="status" aria-live="polite">
              <LoaderCircle size={18} className="spin" />
              <div>
                <div className="update-status-title">{t('menu:updateModal.checkingTitle')}</div>
                <div className="update-status-subtitle">
                  {t('menu:updateModal.checkingSubtitle')}
                </div>
              </div>
            </div>
          )}

          {!isChecking && checkError && (
            <div className="update-status-card update-status-error" role="alert">
              <AlertCircle size={18} />
              <div>
                <div className="update-status-title">{t('menu:updateModal.errorTitle')}</div>
                <div className="update-status-subtitle">{translateBackendError(checkError)}</div>
              </div>
            </div>
          )}

          {!isChecking && !checkError && updateResult && updateResult.updateAvailable && (
            <div className="update-status-card update-status-available">
              <div className="update-available-header">
                <div>
                  <div className="update-status-title">
                    {updateResult.releaseName ||
                      t('menu:updateModal.releaseFallbackName', { tag: updateResult.latestTag })}
                  </div>
                  <div className="update-status-subtitle">
                    {publishedDate
                      ? t('menu:updateModal.versionAvailableWithDate', {
                          version: updateResult.latestVersion,
                          date: publishedDate,
                        })
                      : t('menu:updateModal.versionAvailable', {
                          version: updateResult.latestVersion,
                        })}
                  </div>
                </div>
                <span className="update-new-badge">{t('menu:updateModal.newReleaseBadge')}</span>
              </div>

              {updateResult.releaseNotes && (
                <div className="update-release-notes" aria-label={t('menu:updateModal.releaseNotesAria')}>
                  {updateResult.releaseNotes}
                </div>
              )}

              {isBusyInstalling && (
                <div className="update-progress-panel" role="status" aria-live="polite">
                  <div className="update-progress-header">
                    <span className="update-progress-label">
                      <LoaderCircle size={13} className="spin" aria-hidden="true" />
                      <span>
                        {installPhase === 'installing'
                          ? t('menu:updateModal.installingProgress')
                          : progressPercent !== null
                            ? t('menu:updateModal.downloadingProgressPercent', {
                                percent: progressPercent,
                              })
                            : t('menu:updateModal.downloadingProgress')}
                      </span>
                    </span>
                    {progressBytesLabel && (
                      <span className="update-progress-bytes">{progressBytesLabel}</span>
                    )}
                  </div>
                  <div className="update-progress-track">
                    <div
                      className={`update-progress-fill${
                        progressPercent === null && installPhase === 'downloading'
                          ? ' is-indeterminate'
                          : ''
                      }`}
                      style={
                        progressPercent !== null
                          ? { width: `${progressPercent}%` }
                          : undefined
                      }
                    />
                  </div>
                </div>
              )}

              {installPhase === 'readyToRestart' && (
                <div className="update-ready-banner" role="status">
                  <CheckCircle2 size={16} aria-hidden="true" />
                  <div>
                    <div className="update-status-title">{t('menu:updateModal.readyToRestartTitle')}</div>
                    <div className="update-status-subtitle">
                      {t('menu:updateModal.readyToRestartSubtitle')}
                    </div>
                  </div>
                </div>
              )}

              {installPhase === 'error' && installError && (
                <div className="update-install-error" role="alert">
                  <AlertCircle size={15} aria-hidden="true" />
                  <span>{installError}</span>
                </div>
              )}

              {!canAutoInstall && installPhase !== 'readyToRestart' && !isBusyInstalling && (
                <p className="update-manual-note">{t('menu:updateModal.manualInstallHint')}</p>
              )}
            </div>
          )}

          {!isChecking && !checkError && updateResult && !updateResult.updateAvailable && (
            <div
              className={`update-status-card ${updateResult.noPublishedReleases ? '' : 'update-status-current'}`}
              role="status"
            >
              {updateResult.noPublishedReleases ? <RefreshCw size={18} /> : <CheckCircle2 size={18} />}
              <div>
                <div className="update-status-title">
                  {updateResult.noPublishedReleases
                    ? t('menu:updateModal.noReleasesTitle')
                    : t('menu:updateModal.upToDateTitle')}
                </div>
                <div className="update-status-subtitle">
                  {updateResult.noPublishedReleases
                    ? t('menu:updateModal.noReleasesSubtitle', { version: currentVersion })
                    : t('menu:updateModal.upToDateSubtitle', {
                        version: currentVersion,
                        tag: updateResult.latestTag,
                      })}
                </div>
              </div>
            </div>
          )}

          {!isChecking && !checkError && !updateResult && (
            <div className="update-status-card">
              <RefreshCw size={18} />
              <div>
                <div className="update-status-title">{t('menu:updateModal.readyTitle')}</div>
                <div className="update-status-subtitle">
                  {t('menu:updateModal.readySubtitle')}
                </div>
              </div>
            </div>
          )}

          <div className="modal-footer">
            <button
              type="button"
              className="btn-secondary"
              disabled={isBusyInstalling}
              onClick={onClose}
            >
              {installPhase === 'readyToRestart'
                ? t('menu:updateModal.restartLater')
                : t('common:actions.close')}
            </button>

            {installPhase !== 'readyToRestart' && (
              <button
                type="button"
                className={updateResult?.updateAvailable ? 'btn-secondary' : 'btn-primary'}
                disabled={isChecking || isBusyInstalling}
                onClick={onCheckAgain}
              >
                <RefreshCw size={14} className={isChecking ? 'spin' : undefined} />
                <span>
                  {isChecking
                    ? t('menu:updateModal.checkingButton')
                    : t('menu:updateModal.checkAgainButton')}
                </span>
              </button>
            )}

            {updateResult?.updateAvailable && installPhase === 'readyToRestart' && onRestartApp && (
              <button
                type="button"
                className="btn-primary"
                onClick={onRestartApp}
              >
                <RotateCcw size={14} />
                <span>{t('menu:updateModal.restartNow')}</span>
              </button>
            )}

            {updateResult?.updateAvailable && installPhase !== 'readyToRestart' && canAutoInstall && onInstallUpdate && (
              <>
                <button
                  type="button"
                  className="btn-secondary"
                  disabled={isBusyInstalling}
                  onClick={() => void handleDownloadRelease()}
                >
                  <ExternalLink size={14} />
                  <span>{t('menu:updateModal.openGithubRelease')}</span>
                </button>
                <button
                  type="button"
                  className="btn-primary"
                  disabled={isBusyInstalling}
                  onClick={onInstallUpdate}
                >
                  {isBusyInstalling ? (
                    <LoaderCircle size={14} className="spin" />
                  ) : (
                    <Download size={14} />
                  )}
                  <span>
                    {installPhase === 'error'
                      ? t('menu:updateModal.retryInstall')
                      : isBusyInstalling
                        ? t('menu:updateModal.installingButton')
                        : t('menu:updateModal.downloadAndInstall', {
                            version: updateResult.latestVersion,
                          })}
                  </span>
                </button>
              </>
            )}

            {updateResult?.updateAvailable && installPhase !== 'readyToRestart' && !canAutoInstall && (
              <button
                type="button"
                className="btn-primary"
                onClick={() => void handleDownloadRelease()}
              >
                <Download size={14} />
                <span>{t('menu:updateModal.downloadRelease')}</span>
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
