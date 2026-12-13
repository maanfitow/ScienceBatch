import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { check, type Update } from '@tauri-apps/plugin-updater';
import { relaunch } from '@tauri-apps/plugin-process';
import { toast } from 'sonner';
import i18n from '../i18n';
import { translateBackendError } from '../i18n/backendMessages';

const RELEASES_FALLBACK_URL = 'https://github.com/maanfitow/ScienceBatch/releases';

export interface UpdateCheckResult {
  currentVersion: string;
  latestVersion: string;
  latestTag: string;
  updateAvailable: boolean;
  noPublishedReleases: boolean;
  releaseName: string;
  releaseNotes: string;
  downloadUrl: string;
  publishedAt: string | null;
}

export type UpdateInstallPhase =
  | 'idle'
  | 'downloading'
  | 'installing'
  | 'readyToRestart'
  | 'error';

export interface UpdateDownloadProgress {
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number | null;
}

export interface CheckForUpdatesOptions {
  silent?: boolean;
}

export interface UseUpdateNotifierReturn {
  isChecking: boolean;
  updateResult: UpdateCheckResult | null;
  checkError: string | null;
  isModalOpen: boolean;
  canAutoInstall: boolean;
  installPhase: UpdateInstallPhase;
  downloadProgress: UpdateDownloadProgress;
  installError: string | null;
  openModal: () => void;
  closeModal: () => void;
  checkForUpdates: (options?: CheckForUpdatesOptions) => Promise<void>;
  installUpdate: () => Promise<void>;
  restartApp: () => Promise<void>;
}

const EMPTY_DOWNLOAD_PROGRESS: UpdateDownloadProgress = {
  downloadedBytes: 0,
  totalBytes: null,
  percent: null,
};

function normalizeTag(version: string): string {
  const trimmed = version.trim();
  if (!trimmed) return '';
  return trimmed.startsWith('v') || trimmed.startsWith('V') ? trimmed : `v${trimmed}`;
}

export function useUpdateNotifier(): UseUpdateNotifierReturn {
  const [isChecking, setIsChecking] = useState<boolean>(false);
  const [updateResult, setUpdateResult] = useState<UpdateCheckResult | null>(null);
  const [checkError, setCheckError] = useState<string | null>(null);
  const [isModalOpen, setIsModalOpen] = useState<boolean>(false);
  const [canAutoInstall, setCanAutoInstall] = useState<boolean>(false);
  const [installPhase, setInstallPhase] = useState<UpdateInstallPhase>('idle');
  const [downloadProgress, setDownloadProgress] = useState<UpdateDownloadProgress>(
    EMPTY_DOWNLOAD_PROGRESS,
  );
  const [installError, setInstallError] = useState<string | null>(null);

  const mountedRef = useRef<boolean>(true);
  const inFlightRef = useRef<boolean>(false);
  const installingRef = useRef<boolean>(false);
  const pendingUpdaterRef = useRef<Update | null>(null);

  const releasePendingUpdater = useCallback((nextUpdate: Update | null) => {
    const previous = pendingUpdaterRef.current;
    if (previous && previous !== nextUpdate) {
      void previous.close().catch(() => {});
    }
    pendingUpdaterRef.current = nextUpdate;
  }, []);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      const pending = pendingUpdaterRef.current;
      pendingUpdaterRef.current = null;
      if (pending) {
        void pending.close().catch(() => {});
      }
    };
  }, []);

  const openModal = useCallback(() => {
    setIsModalOpen(true);
  }, []);

  const closeModal = useCallback(() => {
    setIsModalOpen(false);
  }, []);

  const checkForUpdates = useCallback(async (options?: CheckForUpdatesOptions) => {
    const silent = options?.silent ?? false;

    if (!silent) {
      setIsModalOpen(true);
    }

    if (inFlightRef.current || installingRef.current) {
      return;
    }

    inFlightRef.current = true;
    setIsChecking(true);
    setCheckError(null);

    try {
      const [backendSettlement, updaterSettlement] = await Promise.allSettled([
        invoke<UpdateCheckResult>('check_for_updates'),
        check(),
      ]);

      const nativeUpdate =
        updaterSettlement.status === 'fulfilled' ? updaterSettlement.value : null;

      if (!mountedRef.current) {
        if (nativeUpdate) {
          void nativeUpdate.close().catch(() => {});
        }
        return;
      }

      releasePendingUpdater(nativeUpdate);
      setCanAutoInstall(Boolean(nativeUpdate));
      setInstallPhase((prev) => (prev === 'readyToRestart' ? prev : 'idle'));
      setInstallError(null);
      setDownloadProgress(EMPTY_DOWNLOAD_PROGRESS);

      let resolvedResult: UpdateCheckResult | null = null;
      if (backendSettlement.status === 'fulfilled') {
        resolvedResult = backendSettlement.value;
        if (nativeUpdate) {
          const normalizedVersion = nativeUpdate.version.replace(/^v/i, '').trim();
          resolvedResult = {
            ...resolvedResult,
            currentVersion:
              nativeUpdate.currentVersion.replace(/^v/i, '').trim() ||
              resolvedResult.currentVersion,
            latestVersion: normalizedVersion || resolvedResult.latestVersion,
            latestTag: resolvedResult.latestTag || normalizeTag(nativeUpdate.version),
            updateAvailable: true,
            noPublishedReleases: false,
            releaseName:
              resolvedResult.releaseName ||
              normalizeTag(nativeUpdate.version),
            releaseNotes: resolvedResult.releaseNotes || nativeUpdate.body || '',
            publishedAt: resolvedResult.publishedAt ?? nativeUpdate.date ?? null,
          };
        }
      } else if (nativeUpdate) {
        const normalizedVersion = nativeUpdate.version.replace(/^v/i, '').trim();
        const tag = normalizeTag(nativeUpdate.version);
        resolvedResult = {
          currentVersion: nativeUpdate.currentVersion.replace(/^v/i, '').trim() || '0.8.0',
          latestVersion: normalizedVersion,
          latestTag: tag,
          updateAvailable: true,
          noPublishedReleases: false,
          releaseName: tag,
          releaseNotes: nativeUpdate.body ?? '',
          downloadUrl: `${RELEASES_FALLBACK_URL}/tag/${encodeURIComponent(tag)}`,
          publishedAt: nativeUpdate.date ?? null,
        };
      } else {
        throw backendSettlement.reason;
      }

      setUpdateResult(resolvedResult);
      setCheckError(null);

      if (silent && resolvedResult.updateAvailable) {
        toast.info(i18n.t('editor:updates.availableTitle', { version: resolvedResult.latestVersion }), {
          description: resolvedResult.releaseName || i18n.t('editor:updates.availableDescription'),
          action: {
            label: i18n.t('editor:updates.viewDetails'),
            onClick: () => setIsModalOpen(true),
          },
        });
      }
    } catch (err) {
      if (!mountedRef.current) return;
      releasePendingUpdater(null);
      setCanAutoInstall(false);
      const message = translateBackendError(err, null, i18n.t('errors:updates.checkFailed'));
      if (!silent) {
        setCheckError(message || i18n.t('errors:updates.checkFailed'));
      }
    } finally {
      inFlightRef.current = false;
      if (mountedRef.current) {
        setIsChecking(false);
      }
    }
  }, [releasePendingUpdater]);

  const installUpdate = useCallback(async () => {
    const pendingUpdate = pendingUpdaterRef.current;
    if (!pendingUpdate || installingRef.current) {
      return;
    }

    installingRef.current = true;
    setInstallPhase('downloading');
    setInstallError(null);
    setDownloadProgress(EMPTY_DOWNLOAD_PROGRESS);

    let downloadedBytes = 0;
    let totalBytes: number | null = null;

    try {
      await pendingUpdate.downloadAndInstall((event) => {
        if (!mountedRef.current) return;
        switch (event.event) {
          case 'Started': {
            totalBytes =
              typeof event.data.contentLength === 'number' && event.data.contentLength > 0
                ? event.data.contentLength
                : null;
            setDownloadProgress({
              downloadedBytes: 0,
              totalBytes,
              percent: totalBytes ? 0 : null,
            });
            break;
          }
          case 'Progress': {
            downloadedBytes += event.data.chunkLength;
            const percent =
              totalBytes && totalBytes > 0
                ? Math.min(100, Math.round((downloadedBytes / totalBytes) * 100))
                : null;
            setDownloadProgress({
              downloadedBytes,
              totalBytes,
              percent,
            });
            break;
          }
          case 'Finished': {
            setInstallPhase('installing');
            setDownloadProgress({
              downloadedBytes: totalBytes ?? downloadedBytes,
              totalBytes: totalBytes ?? (downloadedBytes > 0 ? downloadedBytes : null),
              percent: 100,
            });
            break;
          }
        }
      });

      if (!mountedRef.current) return;
      releasePendingUpdater(null);
      setCanAutoInstall(false);
      setInstallPhase('readyToRestart');
    } catch (err) {
      if (!mountedRef.current) return;
      const message = translateBackendError(err, null, i18n.t('errors:updates.installFailed'));
      setInstallPhase('error');
      setInstallError(message || i18n.t('errors:updates.installFailed'));
    } finally {
      installingRef.current = false;
    }
  }, [releasePendingUpdater]);

  const restartApp = useCallback(async () => {
    try {
      await relaunch();
    } catch (err) {
      const message = translateBackendError(err, null, i18n.t('errors:updates.restartFailed'));
      toast.error(message || i18n.t('errors:updates.restartFailed'));
    }
  }, []);

  useEffect(() => {
    if (typeof navigator !== 'undefined' && navigator.onLine === false) return;

    let cancelled = false;
    const runStartupCheck = async () => {
      if (cancelled) return;
      await checkForUpdates({ silent: true });
    };
    void runStartupCheck();

    return () => {
      cancelled = true;
    };
  }, [checkForUpdates]);

  return {
    isChecking,
    updateResult,
    checkError,
    isModalOpen,
    canAutoInstall,
    installPhase,
    downloadProgress,
    installError,
    openModal,
    closeModal,
    checkForUpdates,
    installUpdate,
    restartApp,
  };
}
