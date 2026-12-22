import React from 'react';
import { useTranslation } from 'react-i18next';
import { Panel, PanelGroup, PanelResizeHandle } from 'react-resizable-panels';
import { FileItem } from '../../types';
import { SidebarToolId } from '../../types/sidebar';
import { SidebarActivityBar } from './SidebarActivityBar';
import { FileTree } from '../FileTree';
import { GlobalSearchView } from './GlobalSearchView';
import { DocumentOutlineView } from './DocumentOutlineView';
import { GitStatusView } from './GitStatusView';
import { RemotePanel } from './RemotePanel';
import { DependenciesPanel } from './DependenciesPanel';
import { CommentsPanel } from './CommentsPanel';
import { TerminalPanel } from '../terminal';
import type { useProjectResources } from '../../hooks/useProjectResources';
import type { UseTerminalResult } from '../../hooks/useTerminal';
import type { UseAssistantsResult } from '../../hooks/useAssistants';
import type { AssistantId } from '../../types';
import { toProjectRelativePath, type UseCommentsResult } from '../../hooks/useComments';
import type { CommentThread } from '../../types/comments';

interface WorkspaceSidebarProps {
  // FileTree Props
  files: FileItem[];
  activeFilePath: string | null;
  mainFilePath: string | null;
  onSelectFile: (path: string) => Promise<void> | void;
  onSetMainFile: (path: string) => void;
  onCreateFile: (parentDir: string, name: string) => void;
  onCreateFolder: (parentDir: string, name: string) => void;
  onDeleteFile: (path: string) => void;
  onViewImage?: (path: string, name: string) => void;
  onImportFiles?: () => void;
  projectRoot: string | null;
  projectName: string;
  engine: 'latex' | 'typst';

  // Editor & Project Props
  sourceCode: string;
  onUpdateSourceCode: (code: string) => void;
  onSelectLine: (line: number, file?: string | null) => void;
  onOpenDiff?: (path: string, repositoryRoot: string) => void;
  onBranchChanged?: () => Promise<void | boolean> | void | boolean;
  onWorktreeUpdateBusyChange?: (busy: boolean) => void;
  hasUnsavedChanges?: boolean;
  onOpenCloneRepository?: () => void;

  // Sidebar State & Actions
  topTools: SidebarToolId[];
  bottomTools: SidebarToolId[];
  activeTopTool: SidebarToolId | null;
  activeBottomTool: SidebarToolId | null;
  isOpen: boolean;
  splitRatio: number;
  onToggleTool: (id: SidebarToolId) => void;
  onMoveTool: (id: SidebarToolId, targetGroup: 'top' | 'bottom', targetIndex?: number) => void;
  onCloseTool: (slot: 'top' | 'bottom') => void;
  onResetToDefaults: () => void;
  onSplitRatioChange: (ratio: number) => void;
  resources?: ReturnType<typeof useProjectResources>;
  comments?: UseCommentsResult;
  hasActiveSourceEditor?: boolean;
  onRequestAddComment?: () => void;
  onJumpToCommentThread?: (thread: CommentThread) => void;
  terminal?: UseTerminalResult;
  assistants?: UseAssistantsResult;
  terminalFontFamily?: string;
  terminalFontSize?: number;
  onToggleTerminalDock?: () => void;
  onOpenAssistantSetup?: (assistantId?: AssistantId) => void;
}

export const WorkspaceSidebar: React.FC<WorkspaceSidebarProps> = ({
  files,
  activeFilePath,
  mainFilePath,
  onSelectFile,
  onSetMainFile,
  onCreateFile,
  onCreateFolder,
  onDeleteFile,
  onViewImage,
  onImportFiles,
  projectRoot,
  projectName,
  engine,
  sourceCode,
  onUpdateSourceCode,
  onSelectLine,
  onOpenDiff,
  onBranchChanged,
  onWorktreeUpdateBusyChange,
  hasUnsavedChanges,
  onOpenCloneRepository,
  topTools,
  bottomTools,
  activeTopTool,
  activeBottomTool,
  isOpen,
  splitRatio,
  onToggleTool,
  onMoveTool,
  onCloseTool,
  onResetToDefaults,
  onSplitRatioChange,
  resources,
  comments,
  hasActiveSourceEditor = false,
  onRequestAddComment,
  onJumpToCommentThread,
  terminal,
  assistants,
  terminalFontFamily = '',
  terminalFontSize = 14,
  onToggleTerminalDock,
  onOpenAssistantSetup,
}) => {
  const { t } = useTranslation(['sidebar', 'common']);
  const isSplit = Boolean(isOpen && activeTopTool && activeBottomTool);
  const hasActivePanel = Boolean(isOpen && (activeTopTool || activeBottomTool));

  const renderTool = (toolId: SidebarToolId, slot: 'top' | 'bottom') => {
    switch (toolId) {
      case 'files':
        return (
          <div className="sidebar-tool-panel-content">
            <FileTree
              files={files}
              activeFilePath={activeFilePath}
              mainFilePath={mainFilePath}
              onSelectFile={onSelectFile}
              onSetMainFile={onSetMainFile}
              onCreateFile={onCreateFile}
              onCreateFolder={onCreateFolder}
              onDeleteFile={onDeleteFile}
              onViewImage={onViewImage}
              onImportFiles={onImportFiles}
              projectRoot={projectRoot || ''}
              projectName={projectName}
              engine={engine}
              onClose={() => onCloseTool(slot)}
            />
          </div>
        );

      case 'search':
        return (
          <div className="sidebar-tool-panel-content">
            <GlobalSearchView
              projectFiles={files}
              projectRoot={projectRoot}
              activeFilePath={activeFilePath}
              sourceCode={sourceCode}
              onUpdateSourceCode={onUpdateSourceCode}
              onSelectFile={onSelectFile}
              onSelectLine={onSelectLine}
              onClose={() => onCloseTool(slot)}
            />
          </div>
        );

      case 'comments':
        return comments ? (
          <div className="sidebar-tool-panel-content">
            <CommentsPanel
              comments={comments}
              projectRoot={projectRoot}
              activeRelativeFilePath={toProjectRelativePath(projectRoot, activeFilePath)}
              activeSourceCode={sourceCode}
              hasActiveSourceEditor={hasActiveSourceEditor}
              onRequestAddComment={() => onRequestAddComment?.()}
              onJumpToThread={(thread) => {
                if (onJumpToCommentThread) {
                  onJumpToCommentThread(thread);
                } else {
                  comments.setActiveThreadId(thread.id);
                  onSelectLine(thread.anchor.startLine, thread.filePath);
                }
              }}
              onClose={() => onCloseTool(slot)}
            />
          </div>
        ) : null;

      case 'outline':
        return (
          <div className="sidebar-tool-panel-content">
            <DocumentOutlineView
              engine={engine}
              sourceCode={sourceCode}
              activeFilePath={activeFilePath}
              mainFilePath={mainFilePath}
              projectRoot={projectRoot}
              onSelectFile={onSelectFile}
              onSelectLine={onSelectLine}
              onClose={() => onCloseTool(slot)}
            />
          </div>
        );

      case 'git':
        return (
          <div className="sidebar-tool-panel-content">
            <GitStatusView
              projectRoot={projectRoot}
              projectName={projectName}
              onSelectFile={onSelectFile}
              onOpenDiff={onOpenDiff}
              onBranchChanged={onBranchChanged}
              onWorktreeUpdateBusyChange={onWorktreeUpdateBusyChange}
              hasUnsavedChanges={hasUnsavedChanges}
              onClose={() => onCloseTool(slot)}
            />
          </div>
        );

      case 'remote':
        return (
          <div className="sidebar-tool-panel-content">
            <RemotePanel
              projectRoot={projectRoot}
              projectName={projectName}
              onOpenCloneRepository={onOpenCloneRepository}
              onClose={() => onCloseTool(slot)}
            />
          </div>
        );

      case 'dependencies':
        return resources
          ? (
            <DependenciesPanel
              resources={resources}
              onClose={() => onCloseTool(slot)}
              onSelectLine={onSelectLine}
              engine={engine}
            />
          )
          : <div className="sidebar-tool-panel-content">{t('sidebar:workspace.openProjectDependencies')}</div>;

      case 'terminal':
        return terminal && assistants ? (
          <div className="sidebar-tool-panel-content">
            <TerminalPanel
              terminal={terminal}
              assistants={assistants}
              projectRoot={projectRoot}
              fontFamily={terminalFontFamily}
              fontSize={terminalFontSize}
              onToggleDock={onToggleTerminalDock}
              onClose={() => onCloseTool(slot)}
              onOpenSetupModal={(assistantId) => onOpenAssistantSetup?.(assistantId)}
            />
          </div>
        ) : null;

      default:
        return null;
    }
  };

  return (
    <div className="workspace-sidebar-root">
      {/* 1. Left Narrow Activity Icon Bar */}
      <SidebarActivityBar
        topTools={topTools}
        bottomTools={bottomTools}
        activeTopTool={activeTopTool}
        activeBottomTool={activeBottomTool}
        onToggleTool={onToggleTool}
        onMoveTool={onMoveTool}
        onResetToDefaults={onResetToDefaults}
        isOpen={isOpen}
        commentsOpenCount={comments?.openCount ?? 0}
        terminalRunningCount={terminal?.runningCount ?? 0}
      />

      {/* 2. Tool Content Panels (If open and tool selected) */}
      {hasActivePanel && (
        <div className="workspace-sidebar-panels">
          {isSplit && activeTopTool && activeBottomTool ? (
            <PanelGroup 
              direction="vertical"
              onLayout={(sizes) => {
                if (sizes && sizes.length >= 2 && sizes[0] > 0) {
                  onSplitRatioChange(Math.round(sizes[0]));
                }
              }}
            >
              <Panel defaultSize={splitRatio} minSize={15} maxSize={85}>
                {renderTool(activeTopTool, 'top')}
              </Panel>
              <PanelResizeHandle className="resize-handle-horizontal" />
              <Panel defaultSize={100 - splitRatio} minSize={15} maxSize={85}>
                {renderTool(activeBottomTool, 'bottom')}
              </Panel>
            </PanelGroup>
          ) : activeTopTool ? (
            renderTool(activeTopTool, 'top')
          ) : activeBottomTool ? (
            renderTool(activeBottomTool, 'bottom')
          ) : null}
        </div>
      )}
    </div>
  );
};
