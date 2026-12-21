import type { Monaco } from '@monaco-editor/react';
import { invoke } from '@tauri-apps/api/core';

export type CoreCompletionKind =
  | 'function'
  | 'snippet'
  | 'reference'
  | 'value'
  | 'file'
  | 'class';

export type CoreCompletionDocFormat =
  | 'plain'
  | 'markdownCommand'
  | 'markdownEnvironment';

export interface CoreCompletionRequest {
  engine: 'latex' | 'typst';
  source: string;
  line: number;
  column: number;
  projectFiles: string[];
  systemFonts: string[];
  customMacros: string[];
  bibKeys: string[];
}

export interface CoreCompletionItem {
  label: string;
  kind: CoreCompletionKind;
  insertText: string;
  isSnippet: boolean;
  plainText: string;
  cursorOffset: number;
  selectionEndOffset: number;
  replaceStartCol: number;
  replaceEndCol: number;
  sortText: string;
  filterText: string;
  detail: string;
  documentation: string;
  detailI18nKey?: string;
  docI18nKey?: string;
  i18nParams?: Record<string, string>;
  docFormat: CoreCompletionDocFormat;
}

export interface CoreCompletionResponse {
  items: CoreCompletionItem[];
  triggerContext: string;
}

export interface CoreHoverRequest {
  engine: 'latex' | 'typst';
  source: string;
  line: number;
  column: number;
}

export interface CoreHoverResponse {
  titleI18nKey: string;
  titleFallback: string;
  subject: string;
  detailI18nKey: string;
  detail: string;
  docI18nKey: string;
  documentation: string;
  startLine: number;
  startCol: number;
  endLine: number;
  endCol: number;
}

export type CompletionTranslator = (
  key: string,
  fallback: string,
  params?: Record<string, string | number>,
) => string;

function mapCompletionKind(monaco: Monaco, kind: CoreCompletionKind): number {
  switch (kind) {
    case 'function':
      return monaco.languages.CompletionItemKind.Function;
    case 'snippet':
      return monaco.languages.CompletionItemKind.Snippet;
    case 'reference':
      return monaco.languages.CompletionItemKind.Reference;
    case 'value':
      return monaco.languages.CompletionItemKind.Value;
    case 'file':
      return monaco.languages.CompletionItemKind.File;
    case 'class':
      return monaco.languages.CompletionItemKind.Class;
  }
}

export async function requestCoreCompletions(
  monaco: Monaco,
  request: CoreCompletionRequest,
  translate: CompletionTranslator,
) {
  const response = await invoke<CoreCompletionResponse>('editor_complete', { request });
  const envHeading = translate('completion.latex.environmentHeading', 'Environment');

  const suggestions = response.items.map((item) => {
    const localizedDetail = item.detailI18nKey
      ? translate(item.detailI18nKey, item.detail, item.i18nParams)
      : item.detail;
    const detail =
      item.docFormat === 'markdownEnvironment'
        ? translate('completion.latex.environmentDetail', `Environment: ${localizedDetail}`, {
            detail: localizedDetail,
          })
        : localizedDetail;
    const localizedDoc = item.docI18nKey
      ? translate(item.docI18nKey, item.documentation, item.i18nParams)
      : item.documentation;

    let documentation: string | { value: string } | undefined;
    if (item.docFormat === 'markdownCommand') {
      documentation = { value: `### \`${item.label}\`\n\n${localizedDoc}` };
    } else if (item.docFormat === 'markdownEnvironment') {
      documentation = {
        value: `### ${envHeading} \`${item.label}\`\n\n${localizedDoc}\n\n\`\`\`latex\n${item.insertText}\n\`\`\``,
      };
    } else if (localizedDoc) {
      documentation = localizedDoc;
    }

    return {
      label: item.label,
      kind: mapCompletionKind(monaco, item.kind),
      insertText: item.insertText,
      ...(item.isSnippet
        ? { insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet }
        : {}),
      detail,
      ...(documentation !== undefined ? { documentation } : {}),
      range: {
        startLineNumber: request.line,
        endLineNumber: request.line,
        startColumn: item.replaceStartCol,
        endColumn: item.replaceEndCol,
      },
      sortText: item.sortText,
      filterText: item.filterText,
    };
  });

  return { suggestions };
}

export async function requestCoreHover(
  monaco: Monaco,
  request: CoreHoverRequest,
  translate: CompletionTranslator,
) {
  const response = await invoke<CoreHoverResponse | null>('editor_hover', { request });
  if (!response) return null;

  const title = translate(response.titleI18nKey, response.titleFallback);
  const detail = translate(response.detailI18nKey, response.detail);
  const documentation = translate(response.docI18nKey, response.documentation);

  return {
    range: new monaco.Range(
      response.startLine,
      response.startCol,
      response.endLine,
      response.endCol,
    ),
    contents: [
      { value: `**${title}: \`${response.subject}\`**` },
      { value: `*${detail}*` },
      { value: documentation },
    ],
  };
}
