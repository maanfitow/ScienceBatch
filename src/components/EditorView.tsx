import React, { useRef, useEffect, useLayoutEffect, useCallback, useState, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import '../editor/monacoSetup';
import Editor, { OnMount, BeforeMount } from '@monaco-editor/react';
import type * as monacoType from 'monaco-editor';
import type { Monaco } from '@monaco-editor/react';
import { invoke } from '@tauri-apps/api/core';
import { registerLatexLanguage } from '../editor/latexLanguage';
import { registerLatexLanguageSupport } from '../editor/latexCompletion';
import { registerLatexCodeActions } from '../editor/latexCodeActions';
import { lintLatexDocument } from '../editor/latexLinter';
import { registerTypstLanguageSupport } from '../editor/typstLanguage';
import { registerTypstCompletion } from '../editor/typstCompletion';
import { registerBibtexLanguage } from '../editor/bibtexLanguage';
import { useTheme, registerMonacoCustomThemes } from '../themes/ThemeContext';
import { DiagnosticItem, type CommentThread } from '../types';
import {
  CURSOR_PREFERENCES_CHANGED_EVENT,
  EDITOR_PREFERENCES_CHANGED_EVENT,
  clampEditorFontSize,
  clampEditorLetterSpacing,
  clampEditorLineHeight,
  isCursorBlinkingStyle,
  isCursorStyle,
  isEditorFontWeight,
  isEditorTabSize,
  readStoredCursorBlinking,
  readStoredCursorStyle,
  readStoredFontFamily,
  readStoredFontLigatures,
  readStoredFontSize,
  readStoredFontWeight,
  readStoredLetterSpacing,
  readStoredLineHeight,
  readStoredTabSize,
  resolveEditorFontFamily,
  type CursorBlinkingStyle,
  type CursorStyle,
  type EditorFontWeight,
  type EditorPreferences,
  type EditorTabSize,
} from '../types/editor';
import {
  type EditorAutoClosingMode,
  type EditorLineNumbersMode,
  type EditorRenderWhitespaceMode,
  type EditorSmoothCaretMode,
  type KeymapSettings,
} from '../types/settings';
import {
  DEFAULT_KEYMAPS,
  KEYMAP_DEFINITIONS,
  toMonacoKeybinding,
  type KeymapActionId,
} from '../settings/keymaps';
import type { WritingEditorBridge, WritingEditorState, WritingLanguage } from '../types/writing';

export type { CursorBlinkingStyle, CursorStyle, EditorFontWeight, EditorTabSize };
import type { AutomationEditorBridge } from '../types/automation';
import { createWritingEditorBridge } from '../editor/writingBridge';
import { createWorkspaceAutomationBridge } from '../editor/workspaceAutomationBridge';
import { getWritingSymbolAdapter } from '../editor/writing/adapters';
import { registerEditorClipboardCopy } from '../editor/editorClipboard';
import i18n from '../i18n';

const LARGE_DOCUMENT_INTERACTIVE_LIMIT = 1024 * 1024;
const COMMENT_HOVER_PREVIEW_LIMIT = 160;

function escapeMarkdownText(value: string): string {
  return value.replace(/([\\`*_{}[\]()#+\-!|><])/g, '\\$1');
}

function eligibleWritingLanguage(engine: WritingLanguage, activeFilePath: string | null | undefined, isScratchpad: boolean): WritingLanguage | null {
  if (activeFilePath) {
    if (engine === 'latex' && /\.tex$/i.test(activeFilePath)) return 'latex';
    if (engine === 'typst' && /\.typ$/i.test(activeFilePath)) return 'typst';
    return null;
  }
  return isScratchpad ? engine : null;
}

function buildWritingEditorState({
  language, eligibleLanguage, source, cursorOffset, canAddPackages, readOnly, hasMultipleSelections,
}: {
  language: WritingLanguage;
  eligibleLanguage: WritingLanguage | null;
  source: string;
  cursorOffset: number;
  canAddPackages: boolean;
  readOnly: boolean;
  hasMultipleSelections: boolean;
}): WritingEditorState {
  // The contextual lexer is intentionally synchronous because it gates ribbon
  // insertions. Large documents remain editable, but skip this optional scan.
  // This prevents every keystroke in a multi-megabyte source from rescanning it.
  if (source.length > LARGE_DOCUMENT_INTERACTIVE_LIMIT) {
    return {
      language,
      editable: eligibleLanguage !== null && !readOnly && !hasMultipleSelections,
      available: false,
      reason: i18n.t('writing:editorState.largeDocument'),
      source: '',
      cursorOffset: 0,
      canAddPackages: false,
    };
  }
  const context = eligibleLanguage
    ? getWritingSymbolAdapter(eligibleLanguage).classifyContext(source, cursorOffset)
    : { context: 'blocked' as const, reason: i18n.t('writing:editorState.editableSourceRequired') };
  const editable = eligibleLanguage !== null && !readOnly && !hasMultipleSelections;
  const available = editable && context.context !== 'blocked';
  return {
    language,
    editable,
    available,
    reason: available ? '' : readOnly ? i18n.t('writing:editorState.readOnly') : hasMultipleSelections ? i18n.t('writing:editorState.singleSelectionOnly') : context.reason || i18n.t('writing:editorState.supportedContextRequired'),
    source,
    cursorOffset,
    canAddPackages: canAddPackages && eligibleLanguage === 'latex' && !readOnly,
  };
}

interface EditorViewProps {
  value: string;
  onChange: (value: string) => void;
  errors?: DiagnosticItem[];
  warnings?: DiagnosticItem[];
  jumpRequest?: { line: number; column?: number; seq: number } | null;
  jumpToLine?: number | null;
  engine?: 'latex' | 'typst';
  activeFilePath?: string | null;
  readOnly?: boolean;
  documentId?: string;
  openDocumentIds?: string[];
  openDocumentIdsKey?: string;
  isScratchpad?: boolean;
  canAddPackages?: boolean;
  onWritingBridgeChange?: (bridge: WritingEditorBridge | null, state: WritingEditorState, releasedBridge?: WritingEditorBridge) => void;
  onAutomationBridgeChange?: (bridge: AutomationEditorBridge | null) => void;
  onCursorLineChange?: (line: number) => void;
  getDocumentRevision?: (documentId: string) => number;
  wordWrap?: boolean;
  cursorBlinking?: CursorBlinkingStyle;
  cursorStyle?: CursorStyle;
  fontFamily?: string;
  fontSize?: number;
  lineHeight?: number;
  letterSpacing?: number;
  fontLigatures?: boolean;
  fontWeight?: EditorFontWeight;
  tabSize?: EditorTabSize;
  minimap?: boolean;
  lineNumbers?: EditorLineNumbersMode;
  renderWhitespace?: EditorRenderWhitespaceMode;
  bracketPairColorization?: boolean;
  autoClosingBrackets?: EditorAutoClosingMode;
  smoothScrolling?: boolean;
  cursorSmoothCaretAnimation?: EditorSmoothCaretMode;
  keymaps?: KeymapSettings;
  commentThreads?: CommentThread[];
  activeCommentThreadId?: string | null;
  onRequestAddComment?: (draft: {
    startLine: number;
    endLine: number;
    startColumn?: number;
    endColumn?: number;
    quote: string;
  }) => void;
  onSelectCommentThread?: (threadId: string) => void;
}

export const EditorView: React.FC<EditorViewProps> = ({
  value,
  onChange,
  errors = [],
  warnings = [],
  jumpRequest,
  jumpToLine,
  engine = 'latex',
  activeFilePath,
  readOnly = false,
  documentId = activeFilePath || 'scratchpad',
  openDocumentIds = [documentId],
  openDocumentIdsKey = openDocumentIds.join('\u0000'),
  isScratchpad = false,
  canAddPackages = false,
  onWritingBridgeChange,
  onAutomationBridgeChange,
  onCursorLineChange,
  getDocumentRevision,
  wordWrap,
  cursorBlinking,
  cursorStyle,
  fontFamily,
  fontSize: fontSizeProp,
  lineHeight,
  letterSpacing,
  fontLigatures,
  fontWeight,
  tabSize,
  minimap: minimapProp,
  lineNumbers: lineNumbersProp,
  renderWhitespace,
  bracketPairColorization,
  autoClosingBrackets,
  smoothScrolling,
  cursorSmoothCaretAnimation,
  keymaps,
  commentThreads,
  activeCommentThreadId,
  onRequestAddComment,
  onSelectCommentThread,
}) => {
  const { monacoTheme } = useTheme();
  const { t, i18n: reactI18n } = useTranslation(['writing', 'editor']);
  const activeLanguage = reactI18n.language;
  const editorContainerRef = useRef<HTMLDivElement>(null);
  const editorRef = useRef<monacoType.editor.IStandaloneCodeEditor | null>(null);
  const monacoRef = useRef<Monaco | null>(null);
  const [isEditorMounted, setIsEditorMounted] = useState(false);
  const modelUrisRef = useRef<Map<string, monacoType.Uri>>(new Map());
  const lintTimerRef = useRef<number | null>(null);
  const previousValueRef = useRef(value);
  const latestValueRef = useRef(value);
  const preReloadValueRef = useRef(value);
  const editorViewStateRef = useRef<monacoType.editor.ICodeEditorViewState | null>(null);
  const frozenViewStateRef = useRef<monacoType.editor.ICodeEditorViewState | null>(null);
  const awaitingExternalContentRef = useRef(false);
  const readOnlyRef = useRef(readOnly);
  const baseReadOnlyRef = useRef(readOnly);
  const exportFreezeRef = useRef(false);
  const restoreFrameRef = useRef<number | null>(null);
  const clearViewStateFrameRef = useRef<number | null>(null);
  const viewStateListenersRef = useRef<monacoType.IDisposable[]>([]);
  const writingBridgeRef = useRef<WritingEditorBridge | null>(null);
  const automationBridgeRef = useRef<AutomationEditorBridge | null>(null);
  const clipboardCommandRef = useRef<monacoType.IDisposable | null>(null);
  const cursorListenerRef = useRef<monacoType.IDisposable | null>(null);
  const jumpHighlightCollectionRef = useRef<monacoType.editor.IEditorDecorationsCollection | null>(null);
  const jumpHighlightTimerRef = useRef<number | null>(null);
  const commentDecorationsCollectionRef = useRef<monacoType.editor.IEditorDecorationsCollection | null>(null);
  const commentPropsRef = useRef({
    commentThreads,
    activeCommentThreadId,
    onRequestAddComment,
    onSelectCommentThread,
  });
  commentPropsRef.current = {
    commentThreads,
    activeCommentThreadId,
    onRequestAddComment,
    onSelectCommentThread,
  };
  const lastAppliedJumpSeqRef = useRef<number>(0);
  const latestJumpRequestRef = useRef(jumpRequest);
  latestJumpRequestRef.current = jumpRequest;
  const writingListenersRef = useRef<monacoType.IDisposable[]>([]);
  const writingStateRef = useRef<WritingEditorState>({ language: engine, editable: false, available: false, reason: i18n.t('writing:editorState.unavailable'), source: value, cursorOffset: 0, canAddPackages: false });
  const writingPropsRef = useRef({ engine, activeFilePath, canAddPackages, onWritingBridgeChange, onAutomationBridgeChange, onCursorLineChange, getDocumentRevision, documentId, isScratchpad });
  const writingContextKey = `${engine}\u0000${documentId}\u0000${activeFilePath ?? ''}\u0000${isScratchpad}\u0000${readOnly}`;
  const writingContextKeyRef = useRef(writingContextKey);
  const writingContextRevisionRef = useRef(0);
  if (writingContextKeyRef.current !== writingContextKey) {
    writingContextKeyRef.current = writingContextKey;
    writingContextRevisionRef.current += 1;
  }
  writingPropsRef.current = { engine, activeFilePath, canAddPackages, onWritingBridgeChange, onAutomationBridgeChange, onCursorLineChange, getDocumentRevision, documentId, isScratchpad };
  const emitCursorLine = useCallback((line: number, filePath: string | null | undefined) => {
    writingPropsRef.current.onCursorLineChange?.(line);
    window.dispatchEvent(
      new CustomEvent('sciencebatch:cursor-line-changed', {
        detail: { line, filePath: filePath ?? null },
      })
    );
  }, []);
  baseReadOnlyRef.current = readOnly;
  readOnlyRef.current = readOnly || exportFreezeRef.current;
  latestValueRef.current = value;
  const cloneViewState = (state: monacoType.editor.ICodeEditorViewState | null) => state ? structuredClone(state) : null;
  const editorModelPath = activeFilePath || `inmemory://sciencebatch/document/${encodeURIComponent(documentId)}`;

  // Bounded code font size state
  const [storedFontSize, setStoredFontSize] = useState<number>(readStoredFontSize);
  const [storedFontFamily, setStoredFontFamily] = useState<string>(readStoredFontFamily);
  const [storedLineHeight, setStoredLineHeight] = useState<number>(readStoredLineHeight);
  const [storedLetterSpacing, setStoredLetterSpacing] = useState<number>(readStoredLetterSpacing);
  const [storedFontLigatures, setStoredFontLigatures] = useState<boolean>(readStoredFontLigatures);
  const [storedFontWeight, setStoredFontWeight] = useState<EditorFontWeight>(readStoredFontWeight);
  const [storedTabSize, setStoredTabSize] = useState<EditorTabSize>(readStoredTabSize);

  const [storedWordWrap, setStoredWordWrap] = useState<boolean>(() => {
    const saved = localStorage.getItem('sciencebatch:editor-word-wrap');
    return saved === null ? true : saved === 'true';
  });
  const [storedCursorBlinking, setStoredCursorBlinking] = useState<CursorBlinkingStyle>(readStoredCursorBlinking);
  const [storedCursorStyle, setStoredCursorStyle] = useState<CursorStyle>(readStoredCursorStyle);

  useEffect(() => {
    const handleWordWrapChanged = (e: Event) => {
      const detail = (e as CustomEvent<{ wordWrap?: boolean }>).detail;
      if (typeof detail?.wordWrap === 'boolean') {
        setStoredWordWrap(detail.wordWrap);
      }
    };
    window.addEventListener('sciencebatch:word-wrap-changed', handleWordWrapChanged);
    return () => window.removeEventListener('sciencebatch:word-wrap-changed', handleWordWrapChanged);
  }, []);

  useEffect(() => {
    const handleCursorPreferencesChanged = (e: Event) => {
      const detail = (e as CustomEvent<{ cursorBlinking?: unknown; cursorStyle?: unknown }>).detail;
      if (isCursorBlinkingStyle(detail?.cursorBlinking)) {
        setStoredCursorBlinking(detail.cursorBlinking);
      }
      if (isCursorStyle(detail?.cursorStyle)) {
        setStoredCursorStyle(detail.cursorStyle);
      }
    };
    window.addEventListener(CURSOR_PREFERENCES_CHANGED_EVENT, handleCursorPreferencesChanged);
    return () => window.removeEventListener(CURSOR_PREFERENCES_CHANGED_EVENT, handleCursorPreferencesChanged);
  }, []);

  useEffect(() => {
    const handleEditorPreferencesChanged = (e: Event) => {
      const detail = (e as CustomEvent<Partial<EditorPreferences>>).detail;
      if (!detail) return;
      if (typeof detail.fontFamily === 'string') {
        setStoredFontFamily(detail.fontFamily);
      }
      if (typeof detail.fontSize === 'number') {
        setStoredFontSize(clampEditorFontSize(detail.fontSize));
      }
      if (typeof detail.lineHeight === 'number') {
        setStoredLineHeight(clampEditorLineHeight(detail.lineHeight));
      }
      if (typeof detail.letterSpacing === 'number') {
        setStoredLetterSpacing(clampEditorLetterSpacing(detail.letterSpacing));
      }
      if (typeof detail.fontLigatures === 'boolean') {
        setStoredFontLigatures(detail.fontLigatures);
      }
      if (isEditorFontWeight(detail.fontWeight)) {
        setStoredFontWeight(detail.fontWeight);
      }
      if (isEditorTabSize(detail.tabSize)) {
        setStoredTabSize(detail.tabSize);
      }
      if (isCursorBlinkingStyle(detail.cursorBlinking)) {
        setStoredCursorBlinking(detail.cursorBlinking);
      }
      if (isCursorStyle(detail.cursorStyle)) {
        setStoredCursorStyle(detail.cursorStyle);
      }
    };
    window.addEventListener(EDITOR_PREFERENCES_CHANGED_EVENT, handleEditorPreferencesChanged);
    return () => window.removeEventListener(EDITOR_PREFERENCES_CHANGED_EVENT, handleEditorPreferencesChanged);
  }, []);

  const isLargeDocument = value.length > LARGE_DOCUMENT_INTERACTIVE_LIMIT;
  const effectiveWordWrap = wordWrap ?? storedWordWrap;
  const resolvedWordWrapOption: 'on' | 'off' =
    isLargeDocument
      ? 'off'
      : effectiveWordWrap
        ? 'on'
        : 'off';
  const effectiveCursorBlinking = cursorBlinking ?? storedCursorBlinking;
  const effectiveCursorStyle = cursorStyle ?? storedCursorStyle;
  const effectiveFontFamily = fontFamily ?? storedFontFamily;
  const resolvedFontFamily = resolveEditorFontFamily(effectiveFontFamily);
  const effectiveFontSize = fontSizeProp !== undefined ? clampEditorFontSize(fontSizeProp) : storedFontSize;
  const effectiveLineHeight = lineHeight !== undefined ? clampEditorLineHeight(lineHeight) : storedLineHeight;
  const effectiveLetterSpacing = letterSpacing !== undefined ? clampEditorLetterSpacing(letterSpacing) : storedLetterSpacing;
  const effectiveFontLigatures = fontLigatures ?? storedFontLigatures;
  const effectiveFontWeight = fontWeight ?? storedFontWeight;
  const effectiveTabSize = tabSize ?? storedTabSize;
  const effectiveMinimap = minimapProp ?? true;
  const effectiveMinimapEnabled = !isLargeDocument && effectiveMinimap;
  const effectiveLineNumbers = lineNumbersProp ?? 'on';
  const effectiveRenderWhitespace = renderWhitespace ?? 'selection';
  const effectiveBracketPairColorization = bracketPairColorization ?? true;
  const effectiveAutoClosingBrackets = autoClosingBrackets ?? 'languageDefined';
  const effectiveSmoothScrolling = smoothScrolling ?? true;
  const effectiveCursorSmoothCaretAnimation = cursorSmoothCaretAnimation ?? 'off';
  const effectiveKeymaps = keymaps ?? DEFAULT_KEYMAPS;

  const effectiveTabSizeRef = useRef(effectiveTabSize);
  effectiveTabSizeRef.current = effectiveTabSize;
  const effectiveKeymapsRef = useRef(effectiveKeymaps);
  effectiveKeymapsRef.current = effectiveKeymaps;

  useEffect(() => {
    editorRef.current?.updateOptions({ wordWrap: resolvedWordWrapOption });
  }, [resolvedWordWrapOption]);

  useEffect(() => {
    editorRef.current?.updateOptions({
      cursorBlinking: effectiveCursorBlinking,
      cursorStyle: effectiveCursorStyle,
      cursorSmoothCaretAnimation: effectiveCursorSmoothCaretAnimation,
    });
  }, [effectiveCursorBlinking, effectiveCursorStyle, effectiveCursorSmoothCaretAnimation]);

  useEffect(() => {
    editorRef.current?.updateOptions({
      minimap: {
        enabled: effectiveMinimapEnabled,
        side: 'right',
        maxColumn: 80,
      },
      lineNumbers: effectiveLineNumbers,
      renderWhitespace: effectiveRenderWhitespace,
      autoClosingBrackets: effectiveAutoClosingBrackets,
      bracketPairColorization: { enabled: effectiveBracketPairColorization },
      smoothScrolling: effectiveSmoothScrolling,
    });
  }, [
    effectiveMinimapEnabled,
    effectiveLineNumbers,
    effectiveRenderWhitespace,
    effectiveAutoClosingBrackets,
    effectiveBracketPairColorization,
    effectiveSmoothScrolling,
  ]);

  useEffect(() => {
    const editor = editorRef.current;
    if (!editor) return;
    editor.updateOptions({
      fontFamily: resolvedFontFamily,
      fontSize: effectiveFontSize,
      lineHeight: effectiveLineHeight,
      letterSpacing: effectiveLetterSpacing,
      fontLigatures: effectiveFontLigatures,
      fontWeight: effectiveFontWeight,
      tabSize: effectiveTabSize,
    });
    editor.getModel()?.updateOptions({ tabSize: effectiveTabSize });
  }, [
    resolvedFontFamily,
    effectiveFontSize,
    effectiveLineHeight,
    effectiveLetterSpacing,
    effectiveFontLigatures,
    effectiveFontWeight,
    effectiveTabSize,
  ]);

  useEffect(() => {
    monacoRef.current?.editor.remeasureFonts();
  }, [
    resolvedFontFamily,
    effectiveFontSize,
    effectiveLineHeight,
    effectiveLetterSpacing,
    effectiveFontLigatures,
    effectiveFontWeight,
  ]);

  useEffect(() => {
    editorRef.current?.getModel()?.updateOptions({ tabSize: effectiveTabSize });
  }, [documentId, editorModelPath, effectiveTabSize]);

  const keymapsSignature = useMemo(
    () => KEYMAP_DEFINITIONS.map((def) => `${def.id}:${effectiveKeymaps[def.id] ?? ''}`).join('|'),
    [effectiveKeymaps],
  );

  useEffect(() => {
    const editor = editorRef.current;
    const monaco = monacoRef.current;
    if (!isEditorMounted || !editor || !monaco) return;

    const currentKeymaps = effectiveKeymapsRef.current;
    const actionDefinitions: Array<{
      id: KeymapActionId;
      label: string;
      run: () => void;
    }> = [
      {
        id: 'file.compile',
        label: 'Compile Document',
        run: () => window.dispatchEvent(new CustomEvent('sciencebatch:compile-document')),
      },
      {
        id: 'file.save',
        label: 'Save File',
        run: () => window.dispatchEvent(new CustomEvent('sciencebatch:save-document')),
      },
      {
        id: 'view.toggleSidebar',
        label: 'Toggle Sidebar',
        run: () => window.dispatchEvent(new CustomEvent('sciencebatch:toggle-sidebar')),
      },
      {
        id: 'view.toggleTerminal',
        label: 'Toggle Terminal',
        run: () => window.dispatchEvent(new CustomEvent('sciencebatch:toggle-terminal')),
      },
      {
        id: 'view.searchInFiles',
        label: 'Search in Files',
        run: () => window.dispatchEvent(new CustomEvent('sciencebatch:open-search')),
      },
      {
        id: 'file.closeTab',
        label: 'Close Tab',
        run: () => window.dispatchEvent(new CustomEvent('sciencebatch:close-active-tab')),
      },
      {
        id: 'file.closeAllUnpinned',
        label: 'Close All Unpinned Tabs',
        run: () => window.dispatchEvent(new CustomEvent('sciencebatch:close-unpinned-tabs')),
      },
      {
        id: 'view.focusFiles',
        label: 'Focus File Explorer',
        run: () => window.dispatchEvent(new CustomEvent('sciencebatch:open-files')),
      },
      {
        id: 'view.focusOutline',
        label: 'Focus Document Outline',
        run: () => window.dispatchEvent(new CustomEvent('sciencebatch:open-outline')),
      },
      {
        id: 'view.openSettings',
        label: 'Open Settings',
        run: () => window.dispatchEvent(new CustomEvent('sciencebatch:open-settings')),
      },
    ];

    const disposables = actionDefinitions.map(({ id, label, run }) => {
      const kb = toMonacoKeybinding(monaco, currentKeymaps[id]);
      return editor.addAction({
        id: `sciencebatch.${id}`,
        label,
        keybindings: kb !== null ? [kb] : undefined,
        run: () => {
          if (document.body.dataset.recordingKeymap === 'true') return;
          run();
        },
      });
    });

    const addCommentKb = toMonacoKeybinding(monaco, currentKeymaps['review.addComment']);
    const addCommentDisposable = editor.addAction({
      id: 'sciencebatch.review.addComment',
      label: t('editor:comments.addCommentAction'),
      keybindings: addCommentKb !== null ? [addCommentKb] : undefined,
      contextMenuGroupId: 'navigation',
      contextMenuOrder: 1.5,
      run: () => {
        if (document.body.dataset.recordingKeymap === 'true') return;
        const model = editor.getModel();
        if (!model || model.isDisposed()) return;
        const selection = editor.getSelection();
        if (selection && !selection.isEmpty()) {
          commentPropsRef.current.onRequestAddComment?.({
            startLine: selection.startLineNumber,
            endLine: selection.endLineNumber,
            startColumn: selection.startColumn,
            endColumn: selection.endColumn,
            quote: model.getValueInRange(selection),
          });
          return;
        }
        const pos = editor.getPosition() ?? selection?.getStartPosition();
        const line = pos ? pos.lineNumber : 1;
        commentPropsRef.current.onRequestAddComment?.({
          startLine: line,
          endLine: line,
          quote: model.getLineContent(line),
        });
      },
    });

    return () => {
      disposables.forEach((disposable) => disposable.dispose());
      addCommentDisposable.dispose();
    };
  }, [isEditorMounted, keymapsSignature, t]);

  // Global safeguard: intercept window.open calls to open external URLs in the OS default browser
  useEffect(() => {
    const originalOpen = window.open;
    window.open = (url?: string | URL, target?: string, features?: string) => {
      if (url) {
        const urlStr = url.toString();
        if (/^https?:\/\//i.test(urlStr) || /^mailto:/i.test(urlStr)) {
          invoke('open_external_url', { url: urlStr }).catch((err) => {
            console.error('Failed to open URL via window.open safeguard:', err);
          });
          return null;
        }
      }
      return originalOpen ? originalOpen.call(window, url, target, features) : null;
    };

    return () => {
      window.open = originalOpen;
    };
  }, []);

  // Publish compiler diagnostics (red/yellow wavy underlines)
  const syncCompilerMarkers = useCallback(() => {
    if (!editorRef.current || !monacoRef.current) return;
    const model = editorRef.current.getModel();
    if (!model) return;

    const markers: monacoType.editor.IMarkerData[] = [];

    const isMatchingFile = (itemFile?: string | null) => {
      if (!itemFile) return true;
      if (!activeFilePath) return true;
      const cleanItem = itemFile.replace(/^\.\//, '');
      const cleanActive = activeFilePath.replace(/^\.\//, '');
      return cleanActive.endsWith(cleanItem) || cleanActive === cleanItem;
    };

    // Map compiler errors to red wavy underlines
    errors.forEach((err) => {
      if (!isMatchingFile(err.file)) {
        return;
      }
      if (!err.line || err.line < 1 || err.line > model.getLineCount()) {
        return;
      }
      const lineNum = err.line;
      const lineContent = model.getLineContent(lineNum);
      if (lineContent.trim().startsWith('%') || lineContent.trim().length === 0) {
        return;
      }
      const maxCol = model.getLineMaxColumn(lineNum);
      const tipText = err.suggestion ? `\n\nSuggested Fix: ${err.suggestion}` : '';

      markers.push({
        severity: monacoRef.current!.MarkerSeverity.Error,
        message: `${err.message}${tipText}`,
        startLineNumber: lineNum,
        startColumn: 1,
        endLineNumber: lineNum,
        endColumn: maxCol,
      });
    });

    // Map compiler warnings to yellow wavy underlines
    warnings.forEach((warn) => {
      if (!isMatchingFile(warn.file)) {
        return;
      }
      if (!warn.line || warn.line < 1 || warn.line > model.getLineCount()) {
        return;
      }
      const lineNum = warn.line;
      const lineContent = model.getLineContent(lineNum);
      if (lineContent.trim().startsWith('%') || lineContent.trim().length === 0) {
        return;
      }
      const maxCol = model.getLineMaxColumn(lineNum);
      const tipText = warn.suggestion ? `\n\nSuggested Fix: ${warn.suggestion}` : '';

      markers.push({
        severity: monacoRef.current!.MarkerSeverity.Warning,
        message: `${warn.message}${tipText}`,
        startLineNumber: lineNum,
        startColumn: 1,
        endLineNumber: lineNum,
        endColumn: maxCol,
      });
    });

    // Set markers on the compiler marker owner
    monacoRef.current.editor.setModelMarkers(model, 'sciencebatch-compiler', markers);
  }, [errors, warnings, activeFilePath]);

  // Sync compiler markers when errors or warnings change
  useEffect(() => {
    syncCompilerMarkers();
  }, [syncCompilerMarkers]);

  // Trigger real-time linting when engine is latex or clear when switched to typst
  useEffect(() => {
    if (!editorRef.current || !monacoRef.current) return;
    const model = editorRef.current.getModel();
    if (!model) return;

    if (engine === 'latex') {
      lintLatexDocument(model, monacoRef.current);
    } else {
      // Clear LaTeX heuristic linter markers when viewing Typst
      monacoRef.current.editor.setModelMarkers(model, 'latex-realtime-linter', []);
    }
  }, [engine]);

  const applyJumpToEditor = useCallback((
    editor: monacoType.editor.IStandaloneCodeEditor,
    targetLine: number,
    targetColumn = 1,
  ) => {
    const model = editor.getModel();
    if (!model || model.isDisposed()) return;

    const lineCount = Math.max(1, model.getLineCount());
    const lineNumber = Math.min(Math.max(1, Math.floor(targetLine)), lineCount);
    const maxColumn = Math.max(1, model.getLineMaxColumn(lineNumber));
    const column = Math.min(Math.max(1, Math.floor(targetColumn)), maxColumn);

    editor.revealLineInCenter(lineNumber);
    editor.setPosition({ lineNumber, column });
    editor.focus();

    if (jumpHighlightTimerRef.current !== null) {
      window.clearTimeout(jumpHighlightTimerRef.current);
      jumpHighlightTimerRef.current = null;
    }
    jumpHighlightCollectionRef.current?.clear();
    jumpHighlightCollectionRef.current = editor.createDecorationsCollection([
      {
        range: {
          startLineNumber: lineNumber,
          startColumn: 1,
          endLineNumber: lineNumber,
          endColumn: maxColumn,
        },
        options: {
          isWholeLine: true,
          className: 'monaco-inverse-search-highlight',
        },
      },
    ]);

    jumpHighlightTimerRef.current = window.setTimeout(() => {
      jumpHighlightCollectionRef.current?.clear();
      jumpHighlightTimerRef.current = null;
    }, 1200);
  }, []);

  // Jump to specific line/column when requested by diagnostics, outline, search, or PDF inverse search
  useEffect(() => {
    if (!editorRef.current) return;
    if (jumpRequest) {
      if (jumpRequest.seq === lastAppliedJumpSeqRef.current) return;
      lastAppliedJumpSeqRef.current = jumpRequest.seq;
      applyJumpToEditor(editorRef.current, jumpRequest.line, jumpRequest.column ?? 1);
      return;
    }
    if (jumpToLine) {
      applyJumpToEditor(editorRef.current, jumpToLine, 1);
    }
  }, [jumpRequest, jumpToLine, applyJumpToEditor]);

  const editorLanguage = activeFilePath?.endsWith('.bib')
    ? 'bibtex'
    : (activeFilePath?.endsWith('.typ') || (!activeFilePath && engine === 'typst')
      ? 'typst'
      : 'latex');

  const handleEditorBeforeMount: BeforeMount = (monaco) => {
    registerMonacoCustomThemes(monaco);
    registerLatexLanguage(monaco);
    registerLatexCodeActions(monaco);
    registerTypstLanguageSupport(monaco);
    registerBibtexLanguage(monaco);
  };

  const handleEditorDidMount: OnMount = (editor, monaco) => {
    clipboardCommandRef.current?.dispose();
    editorRef.current = editor;
    monacoRef.current = monaco;
    modelUrisRef.current.set(documentId, monaco.Uri.parse(editorModelPath));
    const openIds = new Set(openDocumentIds);
    for (const [id, modelUri] of modelUrisRef.current) {
      if (openIds.has(id)) continue;
      monaco.editor.getModel(modelUri)?.dispose();
      modelUrisRef.current.delete(id);
    }
    clipboardCommandRef.current = registerEditorClipboardCopy(monaco, editor, {
      getCopyFailedTitle: () => i18n.t('errors:clipboard.copyFailed'),
      getClipboardUnavailableMessage: () => i18n.t('errors:clipboard.textUnavailable'),
    });
    const writingBridge = createWritingEditorBridge(editor, monaco, {
      documentId: writingPropsRef.current.documentId,
      getDocumentId: () => writingPropsRef.current.documentId,
      getLanguage: () => writingPropsRef.current.engine,
      getContextRevision: () => writingContextRevisionRef.current,
      isEditable: () => {
        const currentProps = writingPropsRef.current;
        const model = editor.getModel();
        const eligibleLanguage = eligibleWritingLanguage(currentProps.engine, currentProps.activeFilePath, currentProps.isScratchpad);
        return !readOnlyRef.current
          && editorRef.current === editor
          && eligibleLanguage !== null
          && model !== null
          && !model.isDisposed();
      },
    });
    writingBridgeRef.current = writingBridge;
    const automationBridge = createWorkspaceAutomationBridge(editor, monaco, {
      getDocumentId: () => writingPropsRef.current.documentId,
      getRevision: () => writingPropsRef.current.getDocumentRevision?.(writingPropsRef.current.documentId) ?? 0,
      getSource: () => latestValueRef.current,
      isEditable: () => !readOnlyRef.current && editorRef.current === editor,
      setReadOnly: frozen => {
        exportFreezeRef.current = frozen;
        readOnlyRef.current = baseReadOnlyRef.current || frozen;
        editor.updateOptions({ readOnly: readOnlyRef.current });
      },
    });
    automationBridgeRef.current = automationBridge;
    writingPropsRef.current.onAutomationBridgeChange?.(automationBridge);
    const publishWritingState = () => {
      const model = editor.getModel();
      const position = editor.getPosition();
      const source = model?.getValue() ?? latestValueRef.current;
      const cursorOffset = model && position ? model.getOffsetAt(position) : 0;
      const currentProps = writingPropsRef.current;
      const eligibleLanguage = eligibleWritingLanguage(currentProps.engine, currentProps.activeFilePath, currentProps.isScratchpad);
      const hasMultipleSelections = (editor.getSelections()?.length ?? 0) > 1;
      const state = buildWritingEditorState({
        language: currentProps.engine,
        eligibleLanguage,
        source,
        cursorOffset,
        canAddPackages: currentProps.canAddPackages,
        readOnly: readOnlyRef.current,
        hasMultipleSelections,
      });
      const previousState = writingStateRef.current;
      const stateUnchanged = previousState.language === state.language
        && previousState.editable === state.editable
        && previousState.available === state.available
        && previousState.reason === state.reason
        && previousState.source === state.source
        && previousState.cursorOffset === state.cursorOffset
        && previousState.canAddPackages === state.canAddPackages;
      writingStateRef.current = state;
      if (!stateUnchanged) currentProps.onWritingBridgeChange?.(writingBridge, state);
    };
    writingListenersRef.current = [
      editor.onDidChangeCursorSelection(publishWritingState),
      editor.onDidChangeModelContent(publishWritingState),
    ];
    const saveViewState = () => {
      if (readOnlyRef.current || frozenViewStateRef.current) return;
      editorViewStateRef.current = cloneViewState(editor.saveViewState());
    };
    const restoreAfterExternalContent = () => {
      const model = editor.getModel();
      if (!awaitingExternalContentRef.current || !model || !frozenViewStateRef.current) return;
      if (model.getValue() === preReloadValueRef.current || model.getValue() !== latestValueRef.current) return;
      const viewState = frozenViewStateRef.current;
      if (restoreFrameRef.current !== null) cancelAnimationFrame(restoreFrameRef.current);
      restoreFrameRef.current = requestAnimationFrame(() => {
        restoreFrameRef.current = null;
        if (editorRef.current !== editor || editor.getModel()?.getValue() !== latestValueRef.current) return;
        editor.restoreViewState(viewState);
        editorViewStateRef.current = viewState;
        awaitingExternalContentRef.current = false;
        frozenViewStateRef.current = null;
        if (clearViewStateFrameRef.current !== null) cancelAnimationFrame(clearViewStateFrameRef.current);
        clearViewStateFrameRef.current = null;
      });
    };
    viewStateListenersRef.current = [
      editor.onDidChangeCursorSelection(saveViewState),
      editor.onDidScrollChange(saveViewState),
      editor.onDidChangeModelContent(restoreAfterExternalContent),
    ].filter((listener): listener is monacoType.IDisposable => Boolean(listener));
    saveViewState();

    // Register custom themes
    registerMonacoCustomThemes(monaco);

    // Register languages & completion
    registerLatexLanguage(monaco);
    registerLatexLanguageSupport(monaco);
    registerLatexCodeActions(monaco);
    registerTypstLanguageSupport(monaco);
    registerTypstCompletion(monaco);
    registerBibtexLanguage(monaco);

    const model = editor.getModel();
    if (model) {
      // Explicitly enforce the correct language on initial mount
      monaco.editor.setModelLanguage(model, editorLanguage);
      model.updateOptions({ tabSize: effectiveTabSizeRef.current });

      if (engine === 'latex') {
        lintLatexDocument(model, monaco);
      }
      syncCompilerMarkers();

      const initialPosition = editor.getPosition();
      if (initialPosition) {
        emitCursorLine(initialPosition.lineNumber, writingPropsRef.current.activeFilePath);
      }
    }
    cursorListenerRef.current?.dispose();
    cursorListenerRef.current = editor.onDidChangeCursorPosition((event) => {
      emitCursorLine(event.position.lineNumber, writingPropsRef.current.activeFilePath);
    });
    publishWritingState();

    // Register external link opener for Monaco's link detector (handles Ctrl + Click and "Follow link")
    const linkDetector = (editor as any).getContribution('editor.linkDetector');
    if (linkDetector && linkDetector.openerService) {
      linkDetector.openerService.registerOpener({
        open: async (target: any) => {
          try {
            const urlStr = typeof target === 'string'
              ? target
              : (target?.toString ? target.toString() : String(target));
            if (/^https?:\/\//i.test(urlStr) || /^mailto:/i.test(urlStr)) {
              await invoke('open_external_url', { url: urlStr });
              return true;
            }
          } catch (err) {
            console.error('Failed to open external link in system browser:', err);
          }
          return false;
        },
      });
    }

    setIsEditorMounted(true);

    const pendingJump = latestJumpRequestRef.current;
    if (pendingJump && pendingJump.seq !== lastAppliedJumpSeqRef.current) {
      lastAppliedJumpSeqRef.current = pendingJump.seq;
      applyJumpToEditor(editor, pendingJump.line, pendingJump.column ?? 1);
    } else {
      editor.focus();
    }
  };

  // Keep Monaco model language in sync when editorLanguage changes (e.g. engine switch or file selection)
  useEffect(() => {
    if (editorRef.current && monacoRef.current) {
      const model = editorRef.current.getModel();
      if (model) {
        const currentLang = model.getLanguageId();
        if (currentLang !== editorLanguage) {
          monacoRef.current.editor.setModelLanguage(model, editorLanguage);
        }
      }
    }
  }, [editorLanguage]);

  useLayoutEffect(() => {
    if (readOnly && !frozenViewStateRef.current) {
      frozenViewStateRef.current = cloneViewState(editorRef.current?.saveViewState() ?? editorViewStateRef.current);
      preReloadValueRef.current = value;
      awaitingExternalContentRef.current = true;
    } else if (!readOnly && frozenViewStateRef.current) {
      if (clearViewStateFrameRef.current !== null) cancelAnimationFrame(clearViewStateFrameRef.current);
      clearViewStateFrameRef.current = requestAnimationFrame(() => {
        clearViewStateFrameRef.current = null;
        if (!readOnlyRef.current && latestValueRef.current === preReloadValueRef.current) {
          awaitingExternalContentRef.current = false;
          frozenViewStateRef.current = null;
        }
      });
    }
  }, [readOnly, value]);

  useEffect(() => {
    const changed = previousValueRef.current !== value;
    previousValueRef.current = value;
    if (changed && awaitingExternalContentRef.current && value !== preReloadValueRef.current && clearViewStateFrameRef.current !== null) {
      cancelAnimationFrame(clearViewStateFrameRef.current);
      clearViewStateFrameRef.current = null;
    }
  }, [value]);

  useEffect(() => () => {
    viewStateListenersRef.current.forEach(listener => listener.dispose());
    writingListenersRef.current.forEach(listener => listener.dispose());
    cursorListenerRef.current?.dispose();
    cursorListenerRef.current = null;
    const bridge = writingBridgeRef.current;
    if (bridge) writingPropsRef.current.onWritingBridgeChange?.(null, writingStateRef.current, bridge);
    writingBridgeRef.current = null;
    writingPropsRef.current.onAutomationBridgeChange?.(null);
    automationBridgeRef.current = null;
    if (restoreFrameRef.current !== null) cancelAnimationFrame(restoreFrameRef.current);
    if (clearViewStateFrameRef.current !== null) cancelAnimationFrame(clearViewStateFrameRef.current);
    if (lintTimerRef.current !== null) {
      window.clearTimeout(lintTimerRef.current);
      lintTimerRef.current = null;
    }
    if (jumpHighlightTimerRef.current !== null) {
      window.clearTimeout(jumpHighlightTimerRef.current);
      jumpHighlightTimerRef.current = null;
    }
    jumpHighlightCollectionRef.current?.clear();
    jumpHighlightCollectionRef.current = null;
    commentDecorationsCollectionRef.current?.clear();
    commentDecorationsCollectionRef.current = null;
    const monaco = monacoRef.current;
    if (monaco) {
      for (const uri of modelUrisRef.current.values()) monaco.editor.getModel(uri)?.dispose();
    }
    modelUrisRef.current.clear();
  }, []);

  useEffect(() => {
    const monaco = monacoRef.current;
    if (!monaco) return;
    const uri = monaco.Uri.parse(editorModelPath);
    modelUrisRef.current.set(documentId, uri);
    const openIds = new Set(openDocumentIds);
    for (const [id, modelUri] of modelUrisRef.current) {
      if (openIds.has(id)) continue;
      monaco.editor.getModel(modelUri)?.dispose();
      modelUrisRef.current.delete(id);
    }
  }, [documentId, editorModelPath, openDocumentIdsKey]);

  useEffect(() => {
    const editor = editorRef.current;
    if (!editor) return;
    const model = editor.getModel();
    const position = editor.getPosition();
    if (model && position) {
      emitCursorLine(position.lineNumber, activeFilePath);
    }
  }, [activeFilePath, documentId, emitCursorLine]);

  useEffect(() => () => {
    clipboardCommandRef.current?.dispose();
    clipboardCommandRef.current = null;
  }, []);

  useEffect(() => {
    const editor = editorRef.current;
    const model = editor?.getModel();
    if (!editor || !model) return;
    const position = editor.getPosition();
    const source = model.getValue();
    const cursorOffset = position ? model.getOffsetAt(position) : 0;
    const eligibleLanguage = eligibleWritingLanguage(engine, activeFilePath, isScratchpad);
    const hasMultipleSelections = (editor.getSelections()?.length ?? 0) > 1;
    const state = buildWritingEditorState({
      language: engine,
      eligibleLanguage,
      source,
      cursorOffset,
      canAddPackages,
      readOnly,
      hasMultipleSelections,
    });
    writingStateRef.current = state;
    const bridge = writingBridgeRef.current;
    if (bridge) onWritingBridgeChange?.(bridge, state);
  }, [activeFilePath, activeLanguage, canAddPackages, engine, isScratchpad, onWritingBridgeChange, readOnly]);

  const handleEditorChange = (val: string | undefined) => {
    if (readOnlyRef.current) return;
    const text = val || '';
    onChange(text);

    // Run debounced linter if editing LaTeX
    if (editorLanguage === 'latex') {
      if (lintTimerRef.current) {
        window.clearTimeout(lintTimerRef.current);
      }

      lintTimerRef.current = window.setTimeout(() => {
        if (editorRef.current && monacoRef.current) {
          const model = editorRef.current.getModel();
          if (model) {
            lintLatexDocument(model, monacoRef.current);
          }
        }
      }, 400);
    }
  };

  useEffect(() => {
    if (!editorRef.current) return;
    readOnlyRef.current = readOnly || exportFreezeRef.current;
    editorRef.current.updateOptions({ readOnly: readOnlyRef.current });
  }, [readOnly]);

  useEffect(() => {
    const handleFindReplace = () => {
      const editor = editorRef.current;
      if (!editor) return;
      editor.focus();
      void editor.getAction('editor.action.startFindReplaceAction')?.run();
    };
    const handleEditorAction = (e: Event) => {
      const editor = editorRef.current;
      if (!editor) return;
      const action = (e as CustomEvent<{ action?: string }>).detail?.action;
      switch (action) {
        case 'cut':
          editor.focus();
          editor.trigger('menubar', 'editor.action.clipboardCutAction', null);
          break;
        case 'copy':
          editor.focus();
          editor.trigger('menubar', 'editor.action.clipboardCopyAction', null);
          break;
        case 'paste':
          editor.focus();
          editor.trigger('menubar', 'editor.action.clipboardPasteAction', null);
          break;
        case 'comment':
          editor.focus();
          void editor.getAction('editor.action.commentLine')?.run();
          break;
        case 'commandPalette':
          editor.focus();
          void editor.getAction('editor.action.quickCommand')?.run();
          break;
      }
    };
    window.addEventListener('sciencebatch:open-find-replace', handleFindReplace);
    window.addEventListener('sciencebatch:editor-action', handleEditorAction);
    const handleRequestAddComment = () => {
      const editor = editorRef.current;
      const model = editor?.getModel();
      if (!editor || !model || model.isDisposed()) return;
      const selection = editor.getSelection();
      if (selection && !selection.isEmpty()) {
        commentPropsRef.current.onRequestAddComment?.({
          startLine: selection.startLineNumber,
          endLine: selection.endLineNumber,
          startColumn: selection.startColumn,
          endColumn: selection.endColumn,
          quote: model.getValueInRange(selection),
        });
        return;
      }
      const pos = editor.getPosition() ?? selection?.getStartPosition();
      const line = pos ? pos.lineNumber : 1;
      commentPropsRef.current.onRequestAddComment?.({
        startLine: line,
        endLine: line,
        quote: model.getLineContent(line),
      });
    };
    window.addEventListener('sciencebatch:request-add-comment', handleRequestAddComment);
    return () => {
      window.removeEventListener('sciencebatch:open-find-replace', handleFindReplace);
      window.removeEventListener('sciencebatch:editor-action', handleEditorAction);
      window.removeEventListener('sciencebatch:request-add-comment', handleRequestAddComment);
    };
  }, []);

  // Sync review comment decorations & glyph margin hover cards
  useEffect(() => {
    commentDecorationsCollectionRef.current?.clear();
    const editor = editorRef.current;
    const monaco = monacoRef.current;
    if (!isEditorMounted || !editor || !monaco) return;

    const model = editor.getModel();
    if (!model || model.isDisposed()) return;

    const activeThreads = (commentThreads ?? []).filter((thread) => !thread.anchor.detached);
    if (activeThreads.length === 0) {
      commentDecorationsCollectionRef.current = null;
      return;
    }

    const lineCount = Math.max(1, model.getLineCount());
    const decorations: monacoType.editor.IModelDeltaDecoration[] = activeThreads.map((thread) => {
      const startLine = Math.min(Math.max(1, thread.anchor.startLine), lineCount);
      const endLine = Math.min(Math.max(startLine, thread.anchor.endLine), lineCount);
      const startMaxCol = Math.max(1, model.getLineMaxColumn(startLine));
      const endMaxCol = Math.max(1, model.getLineMaxColumn(endLine));

      const rawStartCol = thread.anchor.startColumn;
      const rawEndCol = thread.anchor.endColumn;
      const hasValidColumns =
        typeof rawStartCol === 'number' &&
        typeof rawEndCol === 'number' &&
        rawStartCol >= 1 &&
        rawEndCol >= 1 &&
        rawStartCol <= startMaxCol &&
        rawEndCol <= endMaxCol &&
        (startLine < endLine || rawEndCol > rawStartCol);

      const range: monacoType.IRange = hasValidColumns
        ? {
            startLineNumber: startLine,
            startColumn: rawStartCol,
            endLineNumber: endLine,
            endColumn: rawEndCol,
          }
        : {
            startLineNumber: startLine,
            startColumn: 1,
            endLineNumber: endLine,
            endColumn: endMaxCol,
          };

      const isActive = thread.id === activeCommentThreadId;
      const isResolved = thread.status === 'resolved';
      const hasAgentMessage = thread.messages.some((msg) => msg.authorKind === 'agent');

      const className = [
        'monaco-comment-highlight',
        isActive ? 'monaco-comment-highlight-active' : '',
        isResolved ? 'monaco-comment-highlight-resolved' : '',
      ]
        .filter(Boolean)
        .join(' ');

      const glyphMarginClassName = [
        'monaco-comment-glyph',
        isResolved ? 'monaco-comment-glyph-resolved' : 'monaco-comment-glyph-open',
        isActive ? 'monaco-comment-glyph-active' : '',
        hasAgentMessage ? 'monaco-comment-glyph-agent' : '',
      ]
        .filter(Boolean)
        .join(' ');

      const firstMessage = thread.messages[0];
      const author = firstMessage?.author || t('editor:comments.defaultAuthor');
      const statusLabel = isResolved
        ? t('editor:comments.statusResolved')
        : t('editor:comments.statusOpen');
      const replyCount = Math.max(0, thread.messages.length - 1);
      const replyText =
        replyCount > 0
          ? ` · ${t('editor:comments.replyCount', { count: replyCount })}`
          : '';
      const rawPreview = (firstMessage?.body ?? '').replace(/\s+/g, ' ').trim();
      const preview =
        rawPreview.length > COMMENT_HOVER_PREVIEW_LIMIT
          ? `${rawPreview.slice(0, COMMENT_HOVER_PREVIEW_LIMIT - 1)}…`
          : rawPreview;
      const hoverValue = preview
        ? `**${escapeMarkdownText(author)}** · ${escapeMarkdownText(statusLabel)}${escapeMarkdownText(replyText)}\n\n${escapeMarkdownText(preview)}`
        : `**${escapeMarkdownText(author)}** · ${escapeMarkdownText(statusLabel)}${escapeMarkdownText(replyText)}`;

      return {
        range,
        options: {
          isWholeLine: !hasValidColumns,
          className,
          glyphMarginClassName,
          glyphMarginHoverMessage: {
            value: hoverValue,
            isTrusted: false,
          },
          stickiness: monaco.editor.TrackedRangeStickiness.NeverGrowsWhenTypingAtEdges,
        },
      };
    });

    commentDecorationsCollectionRef.current = editor.createDecorationsCollection(decorations);
  }, [isEditorMounted, commentThreads, activeCommentThreadId, activeFilePath, documentId, t]);

  // Select comment thread when clicking the glyph margin
  useEffect(() => {
    const editor = editorRef.current;
    const monaco = monacoRef.current;
    if (!isEditorMounted || !editor || !monaco) return;

    const disposable = editor.onMouseDown((event) => {
      if (event.target.type !== monaco.editor.MouseTargetType.GUTTER_GLYPH_MARGIN) {
        return;
      }
      const line = event.target.position?.lineNumber;
      if (!line) return;

      const matching = (commentPropsRef.current.commentThreads ?? []).filter(
        (thread) =>
          !thread.anchor.detached &&
          line >= thread.anchor.startLine &&
          line <= thread.anchor.endLine,
      );
      if (matching.length === 0) return;

      const activeId = commentPropsRef.current.activeCommentThreadId;
      matching.sort((a, b) => {
        const aOpen = a.status === 'open' ? 0 : 1;
        const bOpen = b.status === 'open' ? 0 : 1;
        if (aOpen !== bOpen) return aOpen - bOpen;
        const aActive = a.id === activeId ? 0 : 1;
        const bActive = b.id === activeId ? 0 : 1;
        if (aActive !== bActive) return aActive - bActive;
        const aDist = Math.abs(line - a.anchor.startLine);
        const bDist = Math.abs(line - b.anchor.startLine);
        if (aDist !== bDist) return aDist - bDist;
        return (a.anchor.endLine - a.anchor.startLine) - (b.anchor.endLine - b.anchor.startLine);
      });

      commentPropsRef.current.onSelectCommentThread?.(matching[0].id);
    });

    return () => {
      disposable.dispose();
    };
  }, [isEditorMounted]);

  const bracketPairColorizationOption = useMemo(
    () => ({ enabled: effectiveBracketPairColorization }),
    [effectiveBracketPairColorization],
  );

  const editorOptions = useMemo<monacoType.editor.IStandaloneEditorConstructionOptions>(
    () => ({
      readOnly,
      fontSize: effectiveFontSize,
      mouseWheelZoom: false,
      fontFamily: resolvedFontFamily,
      lineHeight: effectiveLineHeight,
      letterSpacing: effectiveLetterSpacing,
      fontLigatures: effectiveFontLigatures,
      fontWeight: effectiveFontWeight,
      fixedOverflowWidgets: true,
      useShadowDOM: false,
      links: true,
      hover: {
        enabled: true,
        delay: 300,
        sticky: true,
      },
      minimap: {
        enabled: effectiveMinimapEnabled,
        side: 'right',
        maxColumn: 80,
      },
      lineNumbers: effectiveLineNumbers,
      renderWhitespace: effectiveRenderWhitespace,
      autoClosingBrackets: effectiveAutoClosingBrackets,
      roundedSelection: false,
      scrollBeyondLastLine: false,
      automaticLayout: true,
      tabSize: effectiveTabSize,
      insertSpaces: true,
      // A single multi-megabyte visual line is expensive to wrap and lay
      // out. Keep normal documents wrapped while large sources stay usable.
      wordWrap: resolvedWordWrapOption,
      largeFileOptimizations: true,
      maxTokenizationLineLength: 20000,
      stopRenderingLineAfter: 10000,
      bracketPairColorization: bracketPairColorizationOption,
      wordBasedSuggestions: 'off',
      quickSuggestions: !isLargeDocument,
      suggestOnTriggerCharacters: !isLargeDocument,
      // Monaco's WordHighlighter can reject pending work when its model is replaced.
      occurrencesHighlight: 'off',
      snippetSuggestions: 'inline',
      acceptSuggestionOnEnter: 'on',
      tabCompletion: 'on',
      suggest: {
        showKeywords: true,
        showSnippets: true,
        showFunctions: true,
        showReferences: true,
        showWords: false,
        preview: true,
        filterGraceful: true,
        localityBonus: true,
        shareSuggestSelections: true,
        showStatusBar: true,
      },
      smoothScrolling: effectiveSmoothScrolling,
      cursorBlinking: effectiveCursorBlinking,
      cursorStyle: effectiveCursorStyle,
      cursorSmoothCaretAnimation: effectiveCursorSmoothCaretAnimation,
      renderLineHighlight: 'all',
      overviewRulerBorder: false,
      glyphMargin: true,
      lightbulb: {
        enabled: 'on' as any,
      },
    }),
    [
      readOnly,
      effectiveFontSize,
      resolvedFontFamily,
      effectiveLineHeight,
      effectiveLetterSpacing,
      effectiveFontLigatures,
      effectiveFontWeight,
      effectiveTabSize,
      effectiveMinimapEnabled,
      effectiveLineNumbers,
      effectiveRenderWhitespace,
      effectiveAutoClosingBrackets,
      bracketPairColorizationOption,
      isLargeDocument,
      resolvedWordWrapOption,
      effectiveSmoothScrolling,
      effectiveCursorBlinking,
      effectiveCursorStyle,
      effectiveCursorSmoothCaretAnimation,
    ],
  );

  return (
    <div ref={editorContainerRef} className="editor-container">
      <Editor
        height="100%"
        path={editorModelPath}
        defaultLanguage={editorLanguage}
        language={editorLanguage}
        theme={monacoTheme}
        value={value}
        keepCurrentModel
        onChange={handleEditorChange}
        beforeMount={handleEditorBeforeMount}
        onMount={handleEditorDidMount}
        options={editorOptions}
      />
    </div>
  );
};
