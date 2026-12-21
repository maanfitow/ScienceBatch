import React, { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { 
  FolderTree, 
  Search, 
  MessageSquareText,
  ListTree, 
  GitBranch,
  Cloud,
  PackageSearch,
  Terminal,
  MoveUp, 
  MoveDown, 
  RotateCcw,
  LucideIcon
} from 'lucide-react';
import { SidebarToolId } from '../../types/sidebar';
import { ContextMenu, ContextMenuAction } from '../ContextMenu';

interface ToolMeta {
  id: SidebarToolId;
  icon: LucideIcon;
  shortcut?: string;
}

const TOOLS_CONFIG: Record<SidebarToolId, ToolMeta> = {
  files: {
    id: 'files',
    icon: FolderTree,
    shortcut: 'Alt+1',
  },
  search: {
    id: 'search',
    icon: Search,
    shortcut: 'Ctrl+Shift+F',
  },
  comments: {
    id: 'comments',
    icon: MessageSquareText,
  },
  git: {
    id: 'git',
    icon: GitBranch,
    shortcut: 'Ctrl+Shift+G',
  },
  remote: {
    id: 'remote',
    icon: Cloud,
  },
  dependencies: {
    id: 'dependencies',
    icon: PackageSearch,
  },
  outline: {
    id: 'outline',
    icon: ListTree,
    shortcut: 'Alt+7',
  },
  terminal: {
    id: 'terminal',
    icon: Terminal,
    shortcut: 'Ctrl+`',
  },
};

interface SidebarActivityBarProps {
  topTools: SidebarToolId[];
  bottomTools: SidebarToolId[];
  activeTopTool: SidebarToolId | null;
  activeBottomTool: SidebarToolId | null;
  onToggleTool: (id: SidebarToolId) => void;
  onMoveTool: (id: SidebarToolId, targetGroup: 'top' | 'bottom', targetIndex?: number) => void;
  onResetToDefaults: () => void;
  isOpen: boolean;
  commentsOpenCount?: number;
  terminalRunningCount?: number;
}

export const SidebarActivityBar: React.FC<SidebarActivityBarProps> = ({
  topTools,
  bottomTools,
  activeTopTool,
  activeBottomTool,
  onToggleTool,
  onMoveTool,
  onResetToDefaults,
  isOpen,
  commentsOpenCount = 0,
  terminalRunningCount = 0,
}) => {
  const { t } = useTranslation(['sidebar', 'common']);
  const [draggedTool, setDraggedTool] = useState<SidebarToolId | null>(null);
  const [dropTarget, setDropTarget] = useState<{
    group: 'top' | 'bottom';
    index?: number;
    isSeparator?: boolean;
  } | null>(null);

  const [contextMenu, setContextMenu] = useState<{
    toolId: SidebarToolId;
    currentGroup: 'top' | 'bottom';
    x: number;
    y: number;
  } | null>(null);

  // Drag & Drop handlers
  const handleDragStart = (e: React.DragEvent, id: SidebarToolId) => {
    setDraggedTool(id);
    e.dataTransfer.setData('text/plain', id);
    e.dataTransfer.effectAllowed = 'move';
  };

  const handleDragEnd = () => {
    setDraggedTool(null);
    setDropTarget(null);
  };

  const handleDragOver = (e: React.DragEvent, group: 'top' | 'bottom', index?: number) => {
    e.preventDefault();
    e.dataTransfer.dropEffect = 'move';
    if (!dropTarget || dropTarget.group !== group || dropTarget.index !== index || dropTarget.isSeparator) {
      setDropTarget({ group, index, isSeparator: false });
    }
  };

  const handleSeparatorDragOver = (e: React.DragEvent) => {
    e.preventDefault();
    e.dataTransfer.dropEffect = 'move';
    if (!dropTarget?.isSeparator) {
      setDropTarget({ group: 'bottom', isSeparator: true });
    }
  };

  const handleDrop = (e: React.DragEvent, group: 'top' | 'bottom', index?: number) => {
    e.preventDefault();
    const toolId = (e.dataTransfer.getData('text/plain') as SidebarToolId) || draggedTool;
    if (toolId) {
      onMoveTool(toolId, group, index);
    }
    setDraggedTool(null);
    setDropTarget(null);
  };

  const handleContextMenu = (e: React.MouseEvent, toolId: SidebarToolId, currentGroup: 'top' | 'bottom') => {
    e.preventDefault();
    e.stopPropagation();
    setContextMenu({
      toolId,
      currentGroup,
      x: e.clientX,
      y: e.clientY,
    });
  };

  const renderToolButton = (toolId: SidebarToolId, group: 'top' | 'bottom', index: number) => {
    const meta = TOOLS_CONFIG[toolId];
    if (!meta) return null;
    const Icon = meta.icon;
    const label = t(`sidebar:activityBar.tools.${toolId}`);
    const tooltip = meta.shortcut
      ? t('sidebar:activityBar.toolTooltipWithShortcut', { label, shortcut: meta.shortcut })
      : t('sidebar:activityBar.toolTooltip', { label });
    const isActive = isOpen && (
      (group === 'top' && activeTopTool === toolId) ||
      (group === 'bottom' && activeBottomTool === toolId)
    );
    const isBeingDragged = draggedTool === toolId;
    const isTarget = dropTarget && dropTarget.group === group && dropTarget.index === index && !dropTarget.isSeparator;

    return (
      <div 
        key={toolId}
        className={`activity-bar-item-wrapper ${isTarget ? 'drop-target-active' : ''}`}
        onDragOver={(e) => handleDragOver(e, group, index)}
        onDrop={(e) => handleDrop(e, group, index)}
      >
        <button
          className={`activity-bar-btn ${isActive ? 'active' : ''} ${isBeingDragged ? 'dragging' : ''}`}
          onClick={() => onToggleTool(toolId)}
          onContextMenu={(e) => handleContextMenu(e, toolId, group)}
          draggable
          onDragStart={(e) => handleDragStart(e, toolId)}
          onDragEnd={handleDragEnd}
          title={tooltip}
          data-tooltip-placement="right"
          aria-label={label}
        >
          <Icon size={19} className="activity-bar-icon" />
          {toolId === 'comments' && commentsOpenCount > 0 && (
            <span className="activity-bar-badge" aria-hidden="true">
              {commentsOpenCount > 99 ? '99+' : commentsOpenCount}
            </span>
          )}
          {toolId === 'terminal' && terminalRunningCount > 0 && (
            <span className="activity-bar-running-dot" aria-hidden="true" />
          )}
          {isActive && <div className="activity-bar-active-indicator" />}
        </button>
      </div>
    );
  };

  const contextMenuActions: ContextMenuAction[] = contextMenu ? [
    contextMenu.currentGroup === 'top'
      ? {
          label: t('sidebar:activityBar.contextMenu.moveToBottom'),
          icon: <MoveDown size={14} />,
          onSelect: () => onMoveTool(contextMenu.toolId, 'bottom'),
        }
      : {
          label: t('sidebar:activityBar.contextMenu.moveToTop'),
          icon: <MoveUp size={14} />,
          onSelect: () => onMoveTool(contextMenu.toolId, 'top'),
        },
    {
      label: t('sidebar:activityBar.contextMenu.resetLayout'),
      icon: <RotateCcw size={14} />,
      separatorBefore: true,
      onSelect: onResetToDefaults,
    },
  ] : [];

  return (
    <aside className="activity-bar-container" aria-label={t('sidebar:activityBar.ariaLabel')}>
      {/* Top Icons Group */}
      <div 
        className={`activity-bar-group activity-bar-top ${dropTarget?.group === 'top' && dropTarget.index === undefined ? 'group-drop-target' : ''}`}
        onDragOver={(e) => handleDragOver(e, 'top')}
        onDrop={(e) => handleDrop(e, 'top')}
      >
        {topTools.map((id, index) => renderToolButton(id, 'top', index))}
      </div>

      {/* Tool Group Separator */}
      <div 
        className={`activity-bar-separator-container ${dropTarget?.isSeparator ? 'separator-drop-target' : ''}`}
        onDragOver={handleSeparatorDragOver}
        onDrop={(e) => handleDrop(e, 'bottom', 0)}
        title={t('sidebar:activityBar.separatorTooltip')}
      >
        <div className="activity-bar-separator-line" />
        <div className="activity-bar-separator-handle" />
      </div>

      {/* Bottom Icons Group */}
      <div 
        className={`activity-bar-group activity-bar-bottom ${dropTarget?.group === 'bottom' && dropTarget.index === undefined && !dropTarget.isSeparator ? 'group-drop-target' : ''}`}
        onDragOver={(e) => handleDragOver(e, 'bottom')}
        onDrop={(e) => handleDrop(e, 'bottom')}
      >
        {bottomTools.map((id, index) => renderToolButton(id, 'bottom', index))}
      </div>

      {/* Context Menu for right-click on icons */}
      {contextMenu && (
        <ContextMenu
          x={contextMenu.x}
          y={contextMenu.y}
          actions={contextMenuActions}
          onClose={() => setContextMenu(null)}
        />
      )}
    </aside>
  );
};
