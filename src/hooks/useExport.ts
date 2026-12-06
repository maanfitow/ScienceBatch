import { useCallback } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { save } from '@tauri-apps/plugin-dialog';
import { join, documentDir } from '@tauri-apps/api/path';
import { toast } from 'sonner';
import { EngineType } from '../types';
import i18n from '../i18n';
import { translateBackendError, translateExportWarning } from '../i18n/backendMessages';
import { extractPdfVisualProfile } from '../components/pdfVisualProfile';

interface DocxExportResult {
  outputPath: string;
  engine: string;
  pandocVersion: string;
  pandocSource: string;
  warnings: string[];
}

export function useExport() {
  const resolveDefaultExportPath = useCallback(async (projectRoot: string | null, defaultFileName: string): Promise<string> => {
    if (projectRoot) {
      try {
        return await join(projectRoot, defaultFileName);
      } catch {
        const sep = projectRoot.includes('\\') ? '\\' : '/';
        return projectRoot.endsWith(sep)
          ? `${projectRoot}${defaultFileName}`
          : `${projectRoot}${sep}${defaultFileName}`;
      }
    }
    try {
      const docs = await documentDir();
      return await join(docs, defaultFileName);
    } catch {
      return defaultFileName;
    }
  }, []);

  const downloadPdf = useCallback(async (
    pdfBytes: Uint8Array | null,
    projectName: string,
    projectRoot: string | null,
  ) => {
    if (!pdfBytes || pdfBytes.length === 0) {
      toast.error(i18n.t('errors:export.noPdf'));
      return;
    }

    try {
      const defaultName = projectName ? `${projectName}.pdf` : 'document.pdf';
      const initialPath = await resolveDefaultExportPath(projectRoot, defaultName);
      const filePath = await save({
        title: i18n.t('editor:export.savePdfTitle'),
        defaultPath: initialPath,
        filters: [{ name: i18n.t('editor:export.pdfFilterName'), extensions: ['pdf'] }],
      });

      if (!filePath) return;

      await invoke('save_pdf_to_file', {
        path: filePath,
        bytes: Array.from(pdfBytes),
      });

      toast.success(i18n.t('editor:export.pdfSaved'), { description: filePath });
    } catch (err: unknown) {
      console.warn('Native save dialog error, falling back:', err);
      try {
        const blob = new Blob([pdfBytes as unknown as BlobPart], { type: 'application/pdf' });
        const url = URL.createObjectURL(blob);
        const link = document.createElement('a');
        link.href = url;
        link.download = 'document.pdf';
        document.body.appendChild(link);
        link.click();
        document.body.removeChild(link);
        URL.revokeObjectURL(url);
        toast.success(i18n.t('editor:export.pdfDownloaded'));
      } catch {
        toast.error(i18n.t('errors:export.pdfExportFailed'));
      }
    }
  }, [resolveDefaultExportPath]);

  const exportZip = useCallback(async (
    projectRoot: string | null,
    projectName: string,
    sourceCode: string,
    engine: EngineType,
  ) => {
    try {
      const defaultName = projectName ? `${projectName}_source.zip` : 'project_source.zip';
      const initialPath = await resolveDefaultExportPath(projectRoot, defaultName);
      const filePath = await save({
        title: i18n.t('editor:export.exportZipTitle'),
        defaultPath: initialPath,
        filters: [{ name: i18n.t('editor:export.zipFilterName'), extensions: ['zip'] }],
      });

      if (!filePath) return;

      toast.loading(i18n.t('editor:export.packagingZip'), { id: 'export-zip' });
      await invoke('export_project_to_zip', {
        destPath: filePath,
        projectDir: projectRoot,
        sourceContent: sourceCode,
        engine,
      });

      toast.success(i18n.t('editor:export.zipExported'), {
        id: 'export-zip',
        description: filePath,
      });
    } catch (err: unknown) {
      console.error('Failed to export ZIP:', err);
      toast.error(i18n.t('errors:export.zipExportFailed'), {
        id: 'export-zip',
        description: translateBackendError(err),
      });
    }
  }, [resolveDefaultExportPath]);

  const exportDocx = useCallback(async (options: {
    projectRoot: string | null;
    projectName: string;
    mainFile: string;
    sourceCode: string;
    overlays?: Record<string, string>;
    engine: EngineType;
    referenceDoc?: string | null;
    pdfBytes?: Uint8Array | null;
    compileForReference?: () => Promise<Uint8Array | null>;
  }) => {
    try {
      const defaultName = `${options.projectName || 'document'}.docx`;
      const initialPath = await resolveDefaultExportPath(options.projectRoot, defaultName);
      const filePath = await save({
        title: i18n.t('editor:export.exportDocxTitle'),
        defaultPath: initialPath,
        filters: [{ name: i18n.t('editor:export.docxFilterName'), extensions: ['docx'] }],
      });

      if (!filePath) return;

      toast.loading(i18n.t('editor:export.exportingDocx'), { id: 'export-docx' });

      let effectivePdfBytes = options.pdfBytes && options.pdfBytes.length > 0 ? options.pdfBytes : null;
      if (!effectivePdfBytes && options.compileForReference) {
        try {
          const compiled = await options.compileForReference();
          if (compiled && compiled.length > 0) {
            effectivePdfBytes = compiled;
          }
        } catch {
          // Fall back gracefully to source-only DOCX export if on-demand compile fails.
        }
      }

      const visualProfile = effectivePdfBytes
        ? await extractPdfVisualProfile(effectivePdfBytes).catch(() => null)
        : null;

      const result = await invoke<DocxExportResult>('export_project_to_docx', {
        request: {
          destPath: filePath,
          engine: options.engine,
          projectDir: options.projectRoot,
          mainFile: options.mainFile,
          sourceContent: options.sourceCode,
          overlays: options.overlays,
          referenceDoc: options.referenceDoc || null,
          visualProfile,
        },
      });

      if (result?.warnings && result.warnings.length > 0) {
        toast.success(i18n.t('editor:export.docxExportedWithWarnings'), {
          id: 'export-docx',
          description: `${filePath} — ${translateExportWarning(result.warnings[0])}`,
        });
      } else {
        toast.success(i18n.t('editor:export.docxExported'), {
          id: 'export-docx',
          description: filePath,
        });
      }
    } catch (err: unknown) {
      console.error('Failed to export DOCX:', err);
      toast.error(i18n.t('errors:export.docxExportFailed'), {
        id: 'export-docx',
        description: translateBackendError(err),
      });
    }
  }, [resolveDefaultExportPath]);

  return {
    downloadPdf,
    exportZip,
    exportDocx,
  };
}
