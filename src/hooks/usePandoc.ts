import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import i18n from '../i18n';
import { translateBackendError } from '../i18n/backendMessages';

export type PandocSource = 'bundled' | 'managed' | 'system';

export interface PandocStatus {
  available: boolean;
  source: PandocSource | null;
  version: string | null;
  executablePath: string | null;
  managedInstalled: boolean;
  managedSizeBytes: number | null;
  detectedUnsupportedVersion: string | null;
  pinnedVersion: string;
  minimumVersion: string;
  downloadSizeBytes: number | null;
  canInstallManaged: boolean;
}

export interface PandocInstallProgress {
  jobId: string;
  phase: string;
  downloadedBytes: number;
  totalBytes: number | null;
  message: string;
}

const PANDOC_REFERENCE_DOC_STORAGE_KEY = 'sciencebatch:pandocReferenceDoc';

function readStoredReferenceDoc(): string | null {
  try {
    if (typeof window === 'undefined' || !window.localStorage) return null;
    const saved = window.localStorage.getItem(PANDOC_REFERENCE_DOC_STORAGE_KEY);
    return saved && saved.trim().length > 0 ? saved : null;
  } catch {
    return null;
  }
}

function writeStoredReferenceDoc(path: string | null): void {
  try {
    if (typeof window === 'undefined' || !window.localStorage) return;
    if (path && path.trim().length > 0) {
      window.localStorage.setItem(PANDOC_REFERENCE_DOC_STORAGE_KEY, path);
    } else {
      window.localStorage.removeItem(PANDOC_REFERENCE_DOC_STORAGE_KEY);
    }
  } catch {
    // Ignore storage access errors in restricted environments.
  }
}

function makeInstallJobId(): string {
  const id = globalThis.crypto?.randomUUID?.() ?? `${Date.now()}-${Math.random().toString(16).slice(2)}`;
  return `pandoc-${id}`;
}

export function usePandoc() {
  const [status, setStatus] = useState<PandocStatus | null>(null);
  const [isChecking, setIsChecking] = useState(false);
  const [isInstalling, setIsInstalling] = useState(false);
  const [isRemoving, setIsRemoving] = useState(false);
  const [installProgress, setInstallProgress] = useState<PandocInstallProgress | null>(null);
  const [installError, setInstallError] = useState<string | null>(null);
  const [referenceDocPath, setReferenceDocPath] = useState<string | null>(readStoredReferenceDoc);

  const mountedRef = useRef(true);
  const statusRef = useRef<PandocStatus | null>(null);
  const checkingRef = useRef(false);
  const checkPromiseRef = useRef<Promise<PandocStatus | null> | null>(null);
  const installingRef = useRef(false);
  const removingRef = useRef(false);
  const activeJobIdRef = useRef<string | null>(null);
  const cancelRequestedRef = useRef<string | null>(null);
  const unlistenRef = useRef<UnlistenFn | null>(null);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (unlistenRef.current) {
        unlistenRef.current();
        unlistenRef.current = null;
      }
    };
  }, []);

  const recheck = useCallback(async (): Promise<PandocStatus | null> => {
    if (checkingRef.current && checkPromiseRef.current) {
      return checkPromiseRef.current;
    }

    checkingRef.current = true;
    if (mountedRef.current) {
      setIsChecking(true);
    }

    const promise = (async () => {
      try {
        const nextStatus = await invoke<PandocStatus>('get_pandoc_status');
        if (!mountedRef.current) return null;
        statusRef.current = nextStatus;
        setStatus(nextStatus);
        return nextStatus;
      } catch {
        return statusRef.current;
      } finally {
        checkingRef.current = false;
        checkPromiseRef.current = null;
        if (mountedRef.current) {
          setIsChecking(false);
        }
      }
    })();

    checkPromiseRef.current = promise;
    return promise;
  }, []);

  const ensureChecked = useCallback(async (): Promise<PandocStatus | null> => {
    if (statusRef.current !== null || checkingRef.current) {
      return checkPromiseRef.current ?? statusRef.current;
    }
    return recheck();
  }, [recheck]);

  const install = useCallback(async (): Promise<PandocStatus | null> => {
    if (installingRef.current || removingRef.current) return null;

    const jobId = makeInstallJobId();
    installingRef.current = true;
    activeJobIdRef.current = jobId;
    cancelRequestedRef.current = null;

    if (mountedRef.current) {
      setIsInstalling(true);
      setInstallError(null);
      setInstallProgress(null);
    }

    let localUnlisten: UnlistenFn | undefined;
    try {
      localUnlisten = await listen<PandocInstallProgress>('pandoc-install-progress', (event) => {
        if (!mountedRef.current || event.payload.jobId !== jobId) return;
        setInstallProgress(event.payload);
      });

      if (!mountedRef.current) {
        localUnlisten();
        return null;
      }
      unlistenRef.current = localUnlisten;

      const nextStatus = await invoke<PandocStatus>('install_managed_pandoc', { jobId });
      if (!mountedRef.current) return null;

      statusRef.current = nextStatus;
      setStatus(nextStatus);
      setInstallError(null);
      return nextStatus;
    } catch (err: unknown) {
      if (mountedRef.current) {
        if (cancelRequestedRef.current === jobId) {
          setInstallError(null);
        } else {
          const translated = translateBackendError(err);
          setInstallError(translated || i18n.t('errors:backend.codes.export.pandoc_download_failed'));
        }
      }
      return null;
    } finally {
      if (localUnlisten && unlistenRef.current === localUnlisten) {
        localUnlisten();
        unlistenRef.current = null;
      }
      if (cancelRequestedRef.current === jobId) {
        cancelRequestedRef.current = null;
      }
      activeJobIdRef.current = null;
      installingRef.current = false;
      if (mountedRef.current) {
        setIsInstalling(false);
        setInstallProgress(null);
      }
    }
  }, []);

  const cancelInstall = useCallback(async (): Promise<boolean> => {
    const jobId = activeJobIdRef.current;
    if (!jobId) return false;
    cancelRequestedRef.current = jobId;
    try {
      const cancelled = await invoke<boolean>('cancel_pandoc_install', { jobId });
      if (!cancelled && cancelRequestedRef.current === jobId) {
        cancelRequestedRef.current = null;
      }
      return cancelled;
    } catch {
      if (cancelRequestedRef.current === jobId) {
        cancelRequestedRef.current = null;
      }
      return false;
    }
  }, []);

  const removeManaged = useCallback(async (): Promise<PandocStatus | null> => {
    if (installingRef.current || removingRef.current) return null;
    removingRef.current = true;
    if (mountedRef.current) {
      setIsRemoving(true);
      setInstallError(null);
    }

    try {
      const nextStatus = await invoke<PandocStatus>('remove_managed_pandoc');
      if (!mountedRef.current) return null;
      statusRef.current = nextStatus;
      setStatus(nextStatus);
      return nextStatus;
    } catch (err: unknown) {
      if (mountedRef.current) {
        const translated = translateBackendError(err);
        setInstallError(translated || i18n.t('errors:backend.codes.export.pandoc_failed'));
      }
      return null;
    } finally {
      removingRef.current = false;
      if (mountedRef.current) {
        setIsRemoving(false);
      }
    }
  }, []);

  const chooseReferenceDoc = useCallback(async (): Promise<string | null> => {
    try {
      const selected = await open({
        title: i18n.t('resources:pandoc.chooseReferenceDocTitle'),
        filters: [{ name: i18n.t('resources:pandoc.docxFilterName'), extensions: ['docx'] }],
        multiple: false,
        directory: false,
      });
      if (typeof selected === 'string' && selected.trim().length > 0) {
        writeStoredReferenceDoc(selected);
        if (mountedRef.current) {
          setReferenceDocPath(selected);
        }
        return selected;
      }
      return null;
    } catch {
      return null;
    }
  }, []);

  const clearReferenceDoc = useCallback(() => {
    writeStoredReferenceDoc(null);
    if (mountedRef.current) {
      setReferenceDocPath(null);
    }
  }, []);

  return {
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
  };
}

export type PandocModel = ReturnType<typeof usePandoc>;
