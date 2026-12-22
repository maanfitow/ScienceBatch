import React, { useState, useMemo, useEffect, useCallback, useRef } from 'react';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { useTranslation } from 'react-i18next';
import {
  ListTree,
  Search,
  X,
  FileText,
  ChevronRight,
  ChevronDown,
  ChevronsDownUp,
  ChevronsUpDown,
  Copy,
  Link2,
  ArrowRight,
} from 'lucide-react';
import { toast } from 'sonner';
import { EngineType } from '../../types/compiler';
import { OutlineItem } from '../../types/sidebar';
import { ContextMenu, type ContextMenuAction } from '../ContextMenu';
import {
  parseDocumentOutline,
  buildOutlineTree,
  findActiveOutlineId,
  type OutlineTreeNode,
} from './outlineParser';

interface DocumentOutlineViewProps {
  engine: EngineType;
  sourceCode: string;
  activeFilePath: string | null;
  activeCursorLine?: number | null;
  mainFilePath?: string | null;
  projectRoot?: string | null;
  onSelectFile?: (path: string) => Promise<void> | void;
  onSelectLine: (line: number, file?: string | null) => void;
  onClose?: () => void;
}

interface VisibleOutlineRow {
  node: OutlineTreeNode;
  parentId: string | null;
  hasChildren: boolean;
  isExpanded: boolean;
  firstChildId: string | null;
}

function normalizePathForCompare(path: string | null | undefined): string | null {
  if (!path) return null;
  return path.replace(/\\/g, '/').replace(/\/+/g, '/');
}

function getFallbackLevelLabel(level: number): string {
  const labels = ['P', 'C', 'H1', 'H2', 'H3', 'H4', 'H5'];
  return labels[level] || `H${level}`;
}

function filterOutlineTree(nodes: OutlineTreeNode[], query: string): OutlineTreeNode[] {
  const result: OutlineTreeNode[] = [];
  for (const node of nodes) {
    const filteredChildren = filterOutlineTree(node.children, query);
    const matchesSelf =
      node.item.title.toLowerCase().includes(query) ||
      (node.item.label?.toLowerCase().includes(query) ?? false);
    if (matchesSelf || filteredChildren.length > 0) {
      result.push({
        ...node,
        children: filteredChildren,
      });
    }
  }
  return result;
}

function collectExpandableIds(nodes: OutlineTreeNode[]): string[] {
  const ids: string[] = [];
  const walk = (list: OutlineTreeNode[]) => {
    for (const node of list) {
      if (node.children.length > 0) {
        ids.push(node.item.id);
        walk(node.children);
      }
    }
  };
  walk(nodes);
  return ids;
}

function flattenVisibleTree(
  nodes: OutlineTreeNode[],
  collapsedIds: Set<string>,
  forceExpand: boolean,
  parentId: string | null = null,
  acc: VisibleOutlineRow[] = []
): VisibleOutlineRow[] {
  for (const node of nodes) {
    const hasChildren = node.children.length > 0;
    const isExpanded = hasChildren && (forceExpand || !collapsedIds.has(node.item.id));
    const firstChildId = isExpanded ? node.children[0]?.item.id ?? null : null;
    acc.push({
      node,
      parentId,
      hasChildren,
      isExpanded,
      firstChildId,
    });
    if (isExpanded) {
      flattenVisibleTree(node.children, collapsedIds, forceExpand, node.item.id, acc);
    }
  }
  return acc;
}

export const DocumentOutlineView: React.FC<DocumentOutlineViewProps> = ({
  engine,
  sourceCode,
  activeFilePath,
  activeCursorLine,
  onSelectLine,
  onClose,
}) => {
  const { t } = useTranslation(['sidebar', 'common']);
  const [filterQuery, setFilterQuery] = useState('');
  const [collapsedIds, setCollapsedIds] = useState<Set<string>>(() => new Set());
  const [focusedId, setFocusedId] = useState<string | null>(null);
  const [eventCursorLine, setEventCursorLine] = useState<number | null>(null);
  const [contextMenu, setContextMenu] = useState<{
    x: number;
    y: number;
    item: OutlineItem;
  } | null>(null);

  const rowRefs = useRef<Map<string, HTMLDivElement>>(new Map());

  // Fallback cursor-line listener when rendered standalone or before parent state syncs
  useEffect(() => {
    setEventCursorLine(null);
  }, [activeFilePath]);

  useEffect(() => {
    const handleCursorLineChanged = (event: Event) => {
      const detail = (event as CustomEvent<{ line?: number; filePath?: string | null }>).detail;
      if (typeof detail?.line !== 'number' || !Number.isFinite(detail.line)) return;
      const incomingPath = normalizePathForCompare(detail.filePath ?? null);
      const currentPath = normalizePathForCompare(activeFilePath);
      if (incomingPath !== currentPath) return;
      setEventCursorLine(detail.line);
    };

    window.addEventListener('sciencebatch:cursor-line-changed', handleCursorLineChanged);
    return () => {
      window.removeEventListener('sciencebatch:cursor-line-changed', handleCursorLineChanged);
    };
  }, [activeFilePath]);

  const effectiveCursorLine = activeCursorLine ?? eventCursorLine;

  const activeFileName = useMemo(() => {
    const fallbackName = t('sidebar:outline.documentFallback');
    if (!activeFilePath) return fallbackName;
    return activeFilePath.split(/[/\\]/).pop() || fallbackName;
  }, [activeFilePath, t]);

  const [outlineItems, setOutlineItems] = useState<OutlineItem[]>(() =>
    activeFilePath ? parseDocumentOutline(engine, sourceCode, activeFilePath, activeFileName) : []
  );
  const lastOutlineContextRef = useRef<string | null>(null);

  useEffect(() => {
    if (!activeFilePath) {
      lastOutlineContextRef.current = null;
      setOutlineItems([]);
      return;
    }

    const contextKey = `${engine}::${activeFilePath}::${activeFileName}`;
    const isContextSwitch = lastOutlineContextRef.current !== contextKey;
    lastOutlineContextRef.current = contextKey;

    if (!isTauri()) {
      setOutlineItems(parseDocumentOutline(engine, sourceCode, activeFilePath, activeFileName));
      return;
    }

    let cancelled = false;
    const runParse = () => {
      void invoke<{ items: OutlineItem[] }>('editor_parse_outline', {
        request: {
          engine,
          source: sourceCode,
          filePath: activeFilePath,
          fileName: activeFileName,
        },
      })
        .then((response) => {
          if (!cancelled) {
            setOutlineItems(response.items);
          }
        })
        .catch(() => {
          if (!cancelled) {
            setOutlineItems(
              parseDocumentOutline(engine, sourceCode, activeFilePath, activeFileName)
            );
          }
        });
    };

    if (isContextSwitch) {
      runParse();
      return () => {
        cancelled = true;
      };
    }

    const timerId = window.setTimeout(runParse, 60);
    return () => {
      cancelled = true;
      window.clearTimeout(timerId);
    };
  }, [engine, sourceCode, activeFilePath, activeFileName]);

  const treeNodes = useMemo(() => buildOutlineTree(outlineItems), [outlineItems]);

  const normalizedQuery = filterQuery.trim().toLowerCase();
  const isFiltering = normalizedQuery.length > 0;

  const visibleTree = useMemo(() => {
    if (!isFiltering) return treeNodes;
    return filterOutlineTree(treeNodes, normalizedQuery);
  }, [treeNodes, isFiltering, normalizedQuery]);

  const expandableIds = useMemo(() => collectExpandableIds(treeNodes), [treeNodes]);
  const hasExpandableNodes = expandableIds.length > 0;
  const allCollapsed =
    hasExpandableNodes && expandableIds.every((id) => collapsedIds.has(id));

  // Prune stale collapsed IDs when outline items change
  useEffect(() => {
    const validIds = new Set(expandableIds);
    setCollapsedIds((prev) => {
      let changed = false;
      const next = new Set<string>();
      for (const id of prev) {
        if (validIds.has(id)) {
          next.add(id);
        } else {
          changed = true;
        }
      }
      return changed ? next : prev;
    });
  }, [expandableIds]);

  const visibleRows = useMemo(
    () => flattenVisibleTree(visibleTree, collapsedIds, isFiltering),
    [visibleTree, collapsedIds, isFiltering]
  );

  const activeItemId = useMemo(
    () => findActiveOutlineId(outlineItems, effectiveCursorLine),
    [outlineItems, effectiveCursorLine]
  );

  const handleItemClick = useCallback(
    (item: OutlineItem) => {
      setFocusedId(item.id);
      onSelectLine(item.line, item.filePath);
    },
    [onSelectLine]
  );

  const toggleNodeCollapsed = useCallback((id: string) => {
    setCollapsedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  }, []);

  const expandAll = useCallback(() => {
    setCollapsedIds(new Set());
  }, []);

  const collapseAll = useCallback(() => {
    setCollapsedIds(new Set(expandableIds));
  }, [expandableIds]);

  const handleToggleAll = useCallback(() => {
    if (!hasExpandableNodes) return;
    if (allCollapsed) {
      expandAll();
    } else {
      collapseAll();
    }
  }, [hasExpandableNodes, allCollapsed, expandAll, collapseAll]);

  const focusRowById = useCallback((id: string | null) => {
    if (!id) return;
    setFocusedId(id);
    rowRefs.current.get(id)?.focus();
  }, []);

  const handleRowKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>, rowIndex: number) => {
      const current = visibleRows[rowIndex];
      if (!current) return;

      switch (e.key) {
        case 'ArrowDown': {
          e.preventDefault();
          const nextRow = visibleRows[rowIndex + 1];
          if (nextRow) focusRowById(nextRow.node.item.id);
          break;
        }
        case 'ArrowUp': {
          e.preventDefault();
          const prevRow = visibleRows[rowIndex - 1];
          if (prevRow) focusRowById(prevRow.node.item.id);
          break;
        }
        case 'ArrowRight': {
          e.preventDefault();
          if (current.hasChildren && !current.isExpanded) {
            toggleNodeCollapsed(current.node.item.id);
          } else if (current.hasChildren && current.isExpanded && current.firstChildId) {
            focusRowById(current.firstChildId);
          }
          break;
        }
        case 'ArrowLeft': {
          e.preventDefault();
          if (current.hasChildren && current.isExpanded && !isFiltering) {
            toggleNodeCollapsed(current.node.item.id);
          } else if (current.parentId) {
            focusRowById(current.parentId);
          }
          break;
        }
        case 'Home': {
          e.preventDefault();
          const first = visibleRows[0];
          if (first) focusRowById(first.node.item.id);
          break;
        }
        case 'End': {
          e.preventDefault();
          const last = visibleRows[visibleRows.length - 1];
          if (last) focusRowById(last.node.item.id);
          break;
        }
        case 'Enter':
        case ' ': {
          e.preventDefault();
          handleItemClick(current.node.item);
          break;
        }
      }
    },
    [visibleRows, focusRowById, toggleNodeCollapsed, isFiltering, handleItemClick]
  );

  const copyToClipboard = useCallback(async (text: string, successMessage: string) => {
    try {
      await navigator.clipboard.writeText(text);
      toast.success(successMessage);
    } catch {
      toast.error(t('sidebar:outline.toast.copyFailed'));
    }
  }, [t]);

  const contextMenuActions: ContextMenuAction[] = useMemo(() => {
    if (!contextMenu) return [];
    const { item } = contextMenu;
    const actions: ContextMenuAction[] = [
      {
        label: t('sidebar:outline.contextMenu.jumpToSection'),
        icon: <ArrowRight size={13} />,
        shortcut: `L${item.line}`,
        onSelect: () => handleItemClick(item),
      },
      {
        label: t('sidebar:outline.contextMenu.copyTitle'),
        icon: <Copy size={13} />,
        onSelect: () => {
          void copyToClipboard(item.title, t('sidebar:outline.toast.titleCopied'));
        },
      },
    ];

    if (item.label) {
      const refText = engine === 'typst' ? `@${item.label}` : `\\ref{${item.label}}`;
      actions.push({
        label: t('sidebar:outline.contextMenu.copyReference'),
        icon: <Link2 size={13} />,
        shortcut: refText,
        onSelect: () => {
          void copyToClipboard(refText, t('sidebar:outline.toast.referenceCopied'));
        },
      });
    }

    if (hasExpandableNodes && !isFiltering) {
      actions.push(
        {
          label: t('sidebar:outline.contextMenu.expandAll'),
          icon: <ChevronsUpDown size={13} />,
          separatorBefore: true,
          disabled: collapsedIds.size === 0,
          onSelect: expandAll,
        },
        {
          label: t('sidebar:outline.contextMenu.collapseAll'),
          icon: <ChevronsDownUp size={13} />,
          disabled: allCollapsed,
          onSelect: collapseAll,
        }
      );
    }

    return actions;
  }, [
    contextMenu,
    handleItemClick,
    copyToClipboard,
    engine,
    hasExpandableNodes,
    isFiltering,
    collapsedIds.size,
    allCollapsed,
    expandAll,
    collapseAll,
    t,
  ]);

  const tabStopId = useMemo(() => {
    if (focusedId && visibleRows.some((r) => r.node.item.id === focusedId)) {
      return focusedId;
    }
    if (activeItemId && visibleRows.some((r) => r.node.item.id === activeItemId)) {
      return activeItemId;
    }
    return visibleRows[0]?.node.item.id ?? null;
  }, [focusedId, activeItemId, visibleRows]);

  return (
    <div className="outline-view-container">
      {/* Header */}
      <div className="outline-view-header">
        <div className="outline-header-left">
          <span className="outline-view-title">{t('sidebar:outline.title')}</span>
          <span className="outline-active-file-pill" title={activeFilePath || ''}>
            <FileText size={11} className="outline-file-icon" aria-hidden="true" />
            <span className="truncate">{activeFileName}</span>
          </span>
        </div>
        <div className="outline-view-header-actions">
          <span className="outline-count-badge" title={t('sidebar:outline.detectedSectionsTooltip')}>
            {outlineItems.length}
          </span>
          <button
            type="button"
            className="btn-outline-header-action"
            onClick={handleToggleAll}
            disabled={!hasExpandableNodes || isFiltering}
            title={
              isFiltering
                ? t('sidebar:outline.clearFilterToToggle')
                : allCollapsed
                  ? t('sidebar:outline.expandAllTooltip')
                  : t('sidebar:outline.collapseAllTooltip')
            }
            aria-label={
              allCollapsed
                ? t('sidebar:outline.expandAllTooltip')
                : t('sidebar:outline.collapseAllTooltip')
            }
          >
            {allCollapsed ? <ChevronsUpDown size={14} /> : <ChevronsDownUp size={14} />}
          </button>
          {onClose && (
            <button
              type="button"
              className="btn-outline-header-action"
              onClick={onClose}
              title={t('sidebar:outline.closePanel')}
              aria-label={t('sidebar:outline.closePanel')}
            >
              <X size={14} />
            </button>
          )}
        </div>
      </div>

      {/* Filter Input */}
      <div className="outline-filter-wrapper">
        <div className="outline-filter-box">
          <Search size={13} className="outline-filter-icon" aria-hidden="true" />
          <input
            type="text"
            className="outline-filter-input"
            placeholder={t('sidebar:outline.filterPlaceholder')}
            aria-label={t('sidebar:outline.filterAriaLabel')}
            value={filterQuery}
            onChange={(e) => setFilterQuery(e.target.value)}
          />
          {filterQuery && (
            <button
              type="button"
              className="outline-clear-filter-btn"
              onClick={() => setFilterQuery('')}
              title={t('sidebar:outline.clearFilter')}
              aria-label={t('sidebar:outline.clearFilter')}
            >
              <X size={12} />
            </button>
          )}
        </div>
      </div>

      {/* Outline Tree */}
      <div className="outline-items-list" role="tree" aria-label={t('sidebar:outline.treeAriaLabel')}>
        {visibleRows.length === 0 ? (
          <div className="outline-empty-state">
            <ListTree size={28} className="outline-empty-icon" aria-hidden="true" />
            <p className="outline-empty-text">
              {isFiltering
                ? t('sidebar:outline.noMatchingHeadings')
                : t('sidebar:outline.noHeadingsDetected')}
            </p>
            <span className="outline-empty-hint">
              {engine === 'typst'
                ? t('sidebar:outline.emptyHintTypst')
                : t('sidebar:outline.emptyHintLatex')}
            </span>
          </div>
        ) : (
          visibleRows.map((row, rowIndex) => {
            const { node, hasChildren, isExpanded } = row;
            const { item, depth } = node;
            const isActive = item.id === activeItemId;
            const levelClass = `level-${Math.min(Math.max(item.level, 0), 6)}`;
            const kindLabel = item.kindLabel || getFallbackLevelLabel(item.level);
            const headingMatch = /^H(\d+)$/.exec(kindLabel);
            const kindTitle =
              kindLabel === 'Part' || kindLabel === 'P'
                ? t('sidebar:outline.kinds.part')
                : kindLabel === 'Ch' || kindLabel === 'C'
                  ? t('sidebar:outline.kinds.chapter')
                  : kindLabel === 'Frame'
                    ? t('sidebar:outline.kinds.frame')
                    : headingMatch
                      ? t('sidebar:outline.kinds.headingLevel', { level: headingMatch[1] })
                      : kindLabel;

            return (
              <div
                key={item.id}
                ref={(el) => {
                  if (el) {
                    rowRefs.current.set(item.id, el);
                  } else {
                    rowRefs.current.delete(item.id);
                  }
                }}
                role="treeitem"
                aria-level={depth + 1}
                aria-expanded={hasChildren ? isExpanded : undefined}
                aria-selected={isActive}
                tabIndex={item.id === tabStopId ? 0 : -1}
                className={`outline-tree-row${isActive ? ' is-active' : ''}`}
                style={{ paddingLeft: `${depth * 14 + 6}px` }}
                onClick={() => handleItemClick(item)}
                onFocus={() => setFocusedId(item.id)}
                onKeyDown={(e) => handleRowKeyDown(e, rowIndex)}
                onContextMenu={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  setFocusedId(item.id);
                  setContextMenu({ x: e.clientX, y: e.clientY, item });
                }}
                title={t('sidebar:outline.itemTooltip', { title: item.title, line: item.line })}
              >
                {hasChildren ? (
                  <button
                    type="button"
                    tabIndex={-1}
                    className="outline-chevron-btn"
                    disabled={isFiltering}
                    onClick={(e) => {
                      e.stopPropagation();
                      if (!isFiltering) {
                        toggleNodeCollapsed(item.id);
                      }
                    }}
                    aria-label={
                      isExpanded
                        ? t('sidebar:outline.collapseSection')
                        : t('sidebar:outline.expandSection')
                    }
                    title={
                      isFiltering
                        ? t('sidebar:outline.clearFilterToToggle')
                        : isExpanded
                          ? t('sidebar:outline.collapseSection')
                          : t('sidebar:outline.expandSection')
                    }
                  >
                    {isExpanded ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
                  </button>
                ) : (
                  <span className="outline-chevron-spacer" aria-hidden="true" />
                )}
                <span className={`outline-level-badge ${levelClass}`} title={kindTitle}>
                  {kindLabel}
                </span>
                <span className="outline-item-title">{item.title}</span>
                {item.label && (
                  <span
                    className="outline-item-label-tag"
                    title={t('sidebar:outline.labelTooltip', { label: item.label })}
                  >
                    @{item.label}
                  </span>
                )}
                <span className="outline-item-line-badge">L{item.line}</span>
              </div>
            );
          })
        )}
      </div>

      {contextMenu && (
        <ContextMenu
          x={contextMenu.x}
          y={contextMenu.y}
          actions={contextMenuActions}
          onClose={() => setContextMenu(null)}
        />
      )}
    </div>
  );
};
