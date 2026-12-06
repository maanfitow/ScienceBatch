import React, { useCallback, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { ExternalLink, FolderOpen } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { translateBackendError } from '../i18n/backendMessages';

export interface ExportSuccessToastProps {
  filePath: string;
  warning?: string | null;
}

function splitExportPath(fullPath: string): { fileName: string; directory: string | null } {
  const lastSlash = Math.max(fullPath.lastIndexOf('/'), fullPath.lastIndexOf('\\'));
  if (lastSlash === -1) {
    return { fileName: fullPath, directory: null };
  }
  const fileName = fullPath.slice(lastSlash + 1) || fullPath;
  let directory = fullPath.slice(0, lastSlash);
  if (lastSlash === 0 && fullPath.startsWith('/')) {
    directory = '/';
  } else if (/^[a-zA-Z]:$/.test(directory)) {
    directory = `${directory}\\`;
  }
  return {
    fileName,
    directory: directory || null,
  };
}

export const ExportSuccessToast: React.FC<ExportSuccessToastProps> = ({
  filePath,
  warning,
}) => {
  const { t } = useTranslation(['editor', 'errors']);
  const [pendingAction, setPendingAction] = useState<'open' | 'reveal' | null>(null);
  const { fileName, directory } = splitExportPath(filePath);

  const runAction = useCallback(async (
    action: 'open' | 'reveal',
    command: 'open_exported_file' | 'reveal_in_file_manager',
    errorTitleKey: 'errors:export.openFileFailed' | 'errors:export.revealFileFailed',
  ) => {
    if (pendingAction !== null) return;
    setPendingAction(action);
    try {
      await invoke(command, { path: filePath });
    } catch (err: unknown) {
      toast.error(t(errorTitleKey), {
        description: translateBackendError(err),
      });
    } finally {
      setPendingAction(null);
    }
  }, [filePath, pendingAction, t]);

  return (
    <div className="export-toast-body">
      <div
        className="export-toast-path"
        title={filePath}
        onPointerDown={(e) => e.stopPropagation()}
      >
        <span className="export-toast-filename">{fileName}</span>
        {directory ? <span className="export-toast-dir">{directory}</span> : null}
      </div>

      {warning ? (
        <div className="export-toast-warning">{warning}</div>
      ) : null}

      <div className="export-toast-actions">
        <button
          type="button"
          className="export-toast-btn export-toast-btn-primary"
          title={t('editor:export.openFileTooltip')}
          disabled={pendingAction !== null}
          onPointerDown={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.stopPropagation();
            void runAction('open', 'open_exported_file', 'errors:export.openFileFailed');
          }}
        >
          <ExternalLink size={13} strokeWidth={1.85} aria-hidden="true" />
          <span>{t('editor:export.openFile')}</span>
        </button>

        <button
          type="button"
          className="export-toast-btn export-toast-btn-secondary"
          title={t('editor:export.showInFolderTooltip')}
          disabled={pendingAction !== null}
          onPointerDown={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.stopPropagation();
            void runAction('reveal', 'reveal_in_file_manager', 'errors:export.revealFileFailed');
          }}
        >
          <FolderOpen size={13} strokeWidth={1.85} aria-hidden="true" />
          <span>{t('editor:export.showInFolder')}</span>
        </button>
      </div>
    </div>
  );
};
