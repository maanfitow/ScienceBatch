import { useState, useCallback, useRef } from 'react';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { translateBackendError } from '../i18n/backendMessages';
import type {
  AssistantEnvironmentStatus,
  AssistantSetupPreview,
  AssistantSetupRequest,
  AssistantSetupResult,
} from '../types';

export interface UseAssistantsOptions {
  projectRoot: string | null;
}

export interface UseAssistantsResult {
  environment: AssistantEnvironmentStatus | null;
  isDetecting: boolean;
  isApplying: boolean;
  error: string | null;
  refreshEnvironment: (overrideProjectRoot?: string | null) => Promise<AssistantEnvironmentStatus | null>;
  previewSetup: (request: AssistantSetupRequest) => Promise<AssistantSetupPreview | null>;
  applySetup: (request: AssistantSetupRequest) => Promise<AssistantSetupResult | null>;
}

export function useAssistants({ projectRoot }: UseAssistantsOptions): UseAssistantsResult {
  const [environment, setEnvironment] = useState<AssistantEnvironmentStatus | null>(null);
  const [isDetecting, setIsDetecting] = useState(false);
  const [isApplying, setIsApplying] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const projectRootRef = useRef(projectRoot);
  projectRootRef.current = projectRoot;
  const detectSeqRef = useRef(0);

  const refreshEnvironment = useCallback(
    async (overrideProjectRoot?: string | null): Promise<AssistantEnvironmentStatus | null> => {
      if (!isTauri()) {
        setEnvironment(null);
        return null;
      }

      const seq = ++detectSeqRef.current;
      const targetRoot =
        overrideProjectRoot !== undefined ? overrideProjectRoot : projectRootRef.current;
      setIsDetecting(true);
      setError(null);

      try {
        const result = await invoke<AssistantEnvironmentStatus>('assistant_detect_environment', {
          projectRoot: targetRoot,
        });
        if (seq === detectSeqRef.current) {
          setEnvironment(result);
        }
        return result;
      } catch (err) {
        const message = translateBackendError(err);
        if (seq === detectSeqRef.current) {
          setError(message);
        }
        return null;
      } finally {
        if (seq === detectSeqRef.current) {
          setIsDetecting(false);
        }
      }
    },
    [],
  );

  const previewSetup = useCallback(
    async (request: AssistantSetupRequest): Promise<AssistantSetupPreview | null> => {
      if (!isTauri()) {
        return null;
      }
      try {
        return await invoke<AssistantSetupPreview>('assistant_preview_setup', { request });
      } catch (err) {
        throw new Error(translateBackendError(err));
      }
    },
    [],
  );

  const applySetup = useCallback(
    async (request: AssistantSetupRequest): Promise<AssistantSetupResult | null> => {
      if (!isTauri()) {
        return null;
      }

      setIsApplying(true);
      setError(null);
      try {
        const result = await invoke<AssistantSetupResult>('assistant_apply_setup', { request });
        if (result.environment) {
          setEnvironment(result.environment);
        } else {
          await refreshEnvironment(request.projectRoot ?? projectRootRef.current);
        }
        return result;
      } catch (err) {
        const message = translateBackendError(err);
        setError(message);
        throw new Error(message);
      } finally {
        setIsApplying(false);
      }
    },
    [refreshEnvironment],
  );

  return {
    environment,
    isDetecting,
    isApplying,
    error,
    refreshEnvironment,
    previewSetup,
    applySetup,
  };
}
