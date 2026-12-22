import type { Monaco } from '@monaco-editor/react';
import { isTauri } from '@tauri-apps/api/core';
import typstCompletionsJson from '../../crates/sciencebatch-core/data/typst_completions.json' with { type: 'json' };
import {
  getProjectFiles,
  getProjectImages,
  getProjectBibFiles,
  getProjectSubfiles,
  getProjectCustomCommands,
  getProjectBibKeys,
} from './projectContext';
import { requestCoreCompletions } from './coreCompletionBridge';
import { getCachedSystemFonts, loadSystemFonts } from './systemFonts';
import { classifyTypstContext } from './writing/typstContext';
import { TYPST_WRITING_SYMBOLS } from './writing/typstSymbols';

let typstCompletionDisposable: { dispose: () => void } | null = null;

const tr = (key: string, fallback: string, params?: Record<string, string | number>): string =>
  (
    globalThis as {
      __sciencebatchTranslate?: (
        key: string,
        fallback: string,
        params?: Record<string, string | number>,
      ) => string;
    }
  ).__sciencebatchTranslate?.(`editor:${key}`, fallback, params) ?? fallback;

function getTypstCompletionKey(name: string): string {
  return name.replace(/[^a-zA-Z0-9_]+/g, '_');
}

interface TypstCompletionItemDef {
  name: string;
  kind?: number;
  insertText: string; // without leading '#'
  detail: string;
  documentation: string;
}

const TYPST_COMPLETIONS: TypstCompletionItemDef[] = typstCompletionsJson as TypstCompletionItemDef[];

/**
 * Registers Typst completion and snippets in Monaco Editor.
 */
export function registerTypstCompletion(monaco: Monaco) {
  void loadSystemFonts();

  // Dispose existing provider to prevent duplicates across hot-reloads
  if (typstCompletionDisposable) {
    typstCompletionDisposable.dispose();
    typstCompletionDisposable = null;
  }

  typstCompletionDisposable = monaco.languages.registerCompletionItemProvider('typst', {
    triggerCharacters: ['#', '=', '$', '<', '@', '"', '/', '.'],
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    provideCompletionItems: (model: any, position: any) => {
      if (isTauri()) {
        return requestCoreCompletions(
          monaco,
          {
            engine: 'typst',
            source: model.getValue(),
            line: position.lineNumber,
            column: position.column,
            projectFiles: getProjectFiles(),
            systemFonts: getCachedSystemFonts().map((font) => font.family),
            customMacros: Array.from(getProjectCustomCommands()),
            bibKeys: Array.from(getProjectBibKeys()),
          },
          tr,
        );
      }

      // Several Typst completion cases inspect the full document to classify
      // context or collect labels. Keep interactive completion bounded for
      // large sources while leaving those documents fully editable/compilable.
      const sourceLength = typeof model.getValueLength === 'function' ? model.getValueLength() : model.getValue().length;
      if (sourceLength > 1024 * 1024) return { suggestions: [] };
      const lineContent = model.getLineContent(position.lineNumber);
      const textUntilPosition = lineContent.substring(0, position.column - 1);
      const fullSource = model.getValue();
      const cursorOffset = model.getOffsetAt(position);

      // Native Typst symbols are completed only in math. In markup, require an
      // explicit #sym. qualifier so a bare word is never turned into code.
      const symbolContext = classifyTypstContext(fullSource, cursorOffset).context;
      const mathSymbolPrefix = symbolContext === 'math-inline' || symbolContext === 'math-display'
        ? textUntilPosition.match(/([a-zA-Z][a-zA-Z0-9.]*)$/)?.[1]
        : undefined;
      const markupSymbolPrefix = textUntilPosition.match(/#sym\.([a-zA-Z][a-zA-Z0-9.]*)?$/);
      const markupHashOffset = markupSymbolPrefix
        ? cursorOffset - (markupSymbolPrefix[1]?.length ?? 0) - '#sym.'.length
        : -1;
      const markupContext = markupSymbolPrefix
        ? classifyTypstContext(
          `${fullSource.slice(0, markupHashOffset)}${' '.repeat(cursorOffset - markupHashOffset)}${fullSource.slice(cursorOffset)}`,
          markupHashOffset,
        ).context
        : 'blocked';
      if (mathSymbolPrefix || (markupSymbolPrefix && markupContext === 'text')) {
        const prefix = mathSymbolPrefix ?? markupSymbolPrefix?.[1] ?? '';
        const startColumn = mathSymbolPrefix
          ? position.column - mathSymbolPrefix.length
          : position.column - (markupSymbolPrefix?.[1]?.length ?? 0);
        const symbolRange = {
          startLineNumber: position.lineNumber,
          endLineNumber: position.lineNumber,
          startColumn,
          endColumn: position.column,
        };
        // eslint-disable-next-line @typescript-eslint/no-explicit-any
        const symbolSuggestions: any[] = TYPST_WRITING_SYMBOLS
            .filter((symbol) => !prefix || [symbol.nativeIdentifier, symbol.name, ...symbol.aliases].some((value) => value.toLowerCase().includes(prefix.toLowerCase())))
            .map((symbol, index) => {
              const markup = Boolean(markupSymbolPrefix);
              const label = markup ? `#sym.${symbol.nativeIdentifier}` : symbol.nativeIdentifier;
              return {
                label,
                kind: monaco.languages.CompletionItemKind.Value,
                insertText: symbol.nativeIdentifier,
                detail: `${symbol.name} (${symbol.glyph})`,
                documentation: tr('completion.typst.symbolDocumentation', `Built-in Typst symbol: ${symbol.nativeIdentifier}`, {
                  id: symbol.nativeIdentifier,
                }),
                range: symbolRange,
                sortText: `${symbol.nativeIdentifier.startsWith(prefix) ? '00' : '10'}_${String(index).padStart(3, '0')}_${symbol.nativeIdentifier}`,
                filterText: `${symbol.nativeIdentifier} ${symbol.name} ${symbol.aliases.join(' ')}`,
              };
            });
        if (mathSymbolPrefix && 'mat'.startsWith(prefix.toLowerCase())) {
          symbolSuggestions.push({
            label: 'mat',
            kind: monaco.languages.CompletionItemKind.Function,
            insertText: 'mat(delim: "(", ${1:1, 2; 3, 4})',
            insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
            detail: tr('completion.typst.matDetail', 'Matrix expression'),
            documentation: tr(
              'completion.typst.matDocumentation',
              'Creates a matrix in Typst math using commas for columns and semicolons for rows.',
            ),
            range: symbolRange,
            sortText: '00_mat_matrix',
            filterText: 'mat matrix',
          });
        }
        return { suggestions: symbolSuggestions };
      }

      // Case 1: Typing image path in #image("..."
      const imgMatch = textUntilPosition.match(/(?:#?image\s*\(\s*)"([^"]*)$/);
      if (imgMatch) {
        const images = getProjectImages();
        const prefix = imgMatch[1] || '';
        const imgRange = {
          startLineNumber: position.lineNumber,
          endLineNumber: position.lineNumber,
          startColumn: position.column - prefix.length,
          endColumn: position.column,
        };

        return {
          suggestions: images.map((imgPath, idx) => ({
            label: imgPath,
            kind: monaco.languages.CompletionItemKind.File,
            insertText: imgPath,
            detail: tr('completion.typst.imageDetail', 'Project Image Asset'),
            documentation: tr('completion.typst.imageDocumentation', `Insert image path: ${imgPath}`, { path: imgPath }),
            range: imgRange,
            sortText: `00_img_${String(idx).padStart(3, '0')}_${imgPath}`,
          })),
        };
      }

      // Case 2: Typing bibliography path in #bibliography("..."
      const bibMatch = textUntilPosition.match(/(?:#?bibliography\s*\(\s*)"([^"]*)$/);
      if (bibMatch) {
        const bibFiles = getProjectBibFiles();
        const prefix = bibMatch[1] || '';
        const bibRange = {
          startLineNumber: position.lineNumber,
          endLineNumber: position.lineNumber,
          startColumn: position.column - prefix.length,
          endColumn: position.column,
        };

        return {
          suggestions: bibFiles.map((bFile, idx) => ({
            label: bFile,
            kind: monaco.languages.CompletionItemKind.File,
            insertText: bFile,
            detail: tr('completion.typst.bibDetail', 'Project Bibliography File (.bib)'),
            documentation: tr('completion.typst.bibDocumentation', `Typst bibliography source: ${bFile}`, { path: bFile }),
            range: bibRange,
            sortText: `00_bib_${String(idx).padStart(3, '0')}_${bFile}`,
          })),
        };
      }

      // Case 3: Typing include path in #include "..."
      const incMatch = textUntilPosition.match(/(?:#?include\s+)"([^"]*)$/);
      if (incMatch) {
        const subfiles = getProjectSubfiles('typst');
        const prefix = incMatch[1] || '';
        const incRange = {
          startLineNumber: position.lineNumber,
          endLineNumber: position.lineNumber,
          startColumn: position.column - prefix.length,
          endColumn: position.column,
        };

        return {
          suggestions: subfiles.map((sFile, idx) => ({
            label: sFile,
            kind: monaco.languages.CompletionItemKind.File,
            insertText: sFile,
            detail: tr('completion.typst.includeDetail', 'Typst Submodule File (.typ)'),
            documentation: tr('completion.typst.includeDocumentation', `Include Typst file: ${sFile}`, { path: sFile }),
            range: incRange,
            sortText: `00_inc_${String(idx).padStart(3, '0')}_${sFile}`,
          })),
        };
      }

      // Case 3.5: Typing font family in font: "..." or font: ("..."
      const fontMatch = textUntilPosition.match(/(?:^|[\s,(])font:\s*(?:\([^)]*)?"([^"]*)$/);
      if (fontMatch) {
        const prefix = fontMatch[1] || '';
        const fontRange = {
          startLineNumber: position.lineNumber,
          endLineNumber: position.lineNumber,
          startColumn: position.column - prefix.length,
          endColumn: position.column,
        };

        return {
          suggestions: getCachedSystemFonts().map((font, idx) => ({
            label: font.family,
            kind: monaco.languages.CompletionItemKind.Value,
            insertText: font.family,
            detail: tr('completion.typst.systemFontDetail', 'System font'),
            range: fontRange,
            sortText: `00_font_${String(idx).padStart(4, '0')}_${font.family}`,
            filterText: font.family,
          })),
        };
      }

      // Case 4: Cross-reference @label in document
      const refMatch = textUntilPosition.match(/@([a-zA-Z0-9_:-]*)$/);
      if (refMatch) {
        const fullContent = model.getValue();
        const labelRegex = /<([a-zA-Z0-9_:-]+)>/g;
        const labels = new Set<string>();
        let match: RegExpExecArray | null;

        while ((match = labelRegex.exec(fullContent)) !== null) {
          if (match[1]) {
            labels.add(match[1].trim());
          }
        }

        const prefix = refMatch[1] || '';
        const refRange = {
          startLineNumber: position.lineNumber,
          endLineNumber: position.lineNumber,
          startColumn: position.column - prefix.length,
          endColumn: position.column,
        };

        const labelSuggestions = Array.from(labels).map((lbl, idx) => ({
          label: `@${lbl}`,
          kind: monaco.languages.CompletionItemKind.Reference,
          insertText: lbl,
          detail: tr('completion.typst.refDetail', 'Typst Cross-reference Target'),
          documentation: tr('completion.typst.refDocumentation', `Reference label: <${lbl}>`, { label: lbl }),
          range: refRange,
          sortText: `00_ref_${String(idx).padStart(3, '0')}_${lbl}`,
        }));

        if (labelSuggestions.length > 0) {
          return { suggestions: labelSuggestions };
        }
      }

      // Check if user is typing a command with '#' prefix (e.g. '#' or '#a' or '#align')
      const hashMatch = textUntilPosition.match(/#([a-zA-Z_0-9.]*)$/);
      const isHashPrefixed = hashMatch !== null;
      const hashPrefixLen = isHashPrefixed ? hashMatch[0].length : 0;
      const hashPrefix = isHashPrefixed ? hashMatch[1].toLowerCase() : '';

      const word = model.getWordUntilPosition(position);
      const range = {
        startLineNumber: position.lineNumber,
        endLineNumber: position.lineNumber,
        // When '#' is prefixed, span from the '#' character so replacement replaces '#' cleanly without '##'
        startColumn: isHashPrefixed ? position.column - hashPrefixLen : word.startColumn,
        endColumn: position.column,
      };

      // Generate suggestions from the Typst catalog
      // eslint-disable-next-line @typescript-eslint/no-explicit-any
      const suggestions: any[] = TYPST_COMPLETIONS.map((item) => {
        const nameLower = item.name.toLowerCase();
        const label = isHashPrefixed ? `#${item.name}` : item.name;
        const insertText = isHashPrefixed ? `#${item.insertText}` : item.insertText;
        const filterText = label;
        const completionKey = getTypstCompletionKey(item.name);
        const detail = tr(`typstCompletions.${completionKey}.detail`, item.detail);
        const documentation = tr(`typstCompletions.${completionKey}.documentation`, item.documentation);

        // Rank prefix matches highest (e.g. typing '#a' prioritizes '#align')
        let priority = '20';
        if (isHashPrefixed && hashPrefix.length > 0) {
          if (nameLower === hashPrefix) {
            priority = '00'; // Exact match
          } else if (nameLower.startsWith(hashPrefix)) {
            priority = '05'; // Prefix match (e.g. '#a' -> '#align')
          } else if (nameLower.includes(hashPrefix)) {
            priority = '30'; // Substring match
          } else {
            priority = '50';
          }
        } else if (!isHashPrefixed && word.word.length > 0) {
          const wLower = word.word.toLowerCase();
          if (nameLower.startsWith(wLower)) {
            priority = '05';
          }
        }

        return {
          label,
          kind: item.kind ?? monaco.languages.CompletionItemKind.Snippet,
          insertText,
          insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
          detail,
          documentation: {
            value: `### \`${label}\`\n\n${documentation}`,
          },
          range,
          sortText: `${priority}_${label}`,
          filterText,
        };
      });

      // When NOT typing with '#' prefix, also include markup shortcuts (= Heading, $ Math $)
      if (!isHashPrefixed) {
        suggestions.push(
          {
            label: '= Heading 1',
            kind: monaco.languages.CompletionItemKind.Snippet,
            insertText: '= ${1:Section Title} <${2:sec:label}>\n',
            insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
            detail: tr('completion.typst.heading1Detail', 'Top-level section heading'),
            documentation: tr('completion.typst.heading1Documentation', 'Top-level section heading with cross-reference label'),
            range,
            sortText: '40_=1',
            filterText: '= Heading 1',
          },
          {
            label: '== Heading 2',
            kind: monaco.languages.CompletionItemKind.Snippet,
            insertText: '== ${1:Subsection Title} <${2:subsec:label}>\n',
            insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
            detail: tr('completion.typst.heading2Detail', 'Second-level subsection heading'),
            documentation: tr('completion.typst.heading2Documentation', 'Second-level subsection heading with cross-reference label'),
            range,
            sortText: '40_=2',
            filterText: '== Heading 2',
          },
          {
            label: '$ equation $ (block)',
            kind: monaco.languages.CompletionItemKind.Snippet,
            insertText: '$ ${1:E = m c^2} $ <${2:eq:label}>\n',
            insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
            detail: tr('completion.typst.blockMathDetail', 'Display math equation block'),
            documentation: tr('completion.typst.blockMathDocumentation', 'Display math equation block with reference label'),
            range,
            sortText: '40_$eq',
            filterText: '$ equation',
          }
        );
      }

      return { suggestions };
    },
  });
}
