import React, { useState, useEffect, useCallback, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { Panel, PanelGroup, PanelResizeHandle } from 'react-resizable-panels';
import { useHotkeys } from 'react-hotkeys-hook';
import { Toaster, toast } from 'sonner';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

import { MenuBar, type EditorMenuAction } from './components/MenuBar';
import { Toolbar } from './components/Toolbar';
import { PdfView } from './components/PdfView';
import { WelcomeScreen } from './components/WelcomeScreen';
import { NewProjectModal } from './components/NewProjectModal';
import { CloneRepositoryModal } from './components/CloneRepositoryModal';
import { WorkspaceTabs } from './components/WorkspaceTabs';
import { UpdateModal } from './components/UpdateModal';
import { SettingsModal, type SettingsModalTab } from './components/SettingsModal';
import { SidebarActivityBar, SidebarContentPanels } from './components/sidebar';
import { WritingRibbon } from './components/writing/WritingRibbon';
import { TerminalPanel, AssistantSetupModal } from './components/terminal';
import { AppTooltipLayer } from './components/AppTooltipLayer';

import { useRecentProjects, useCompiler, useExport, useProject, useProjectResources, useSidebar, useUpdateNotifier, useComments, useTerminal, useAssistants, toProjectRelativePath } from './hooks';
import { usePandoc } from './hooks/usePandoc';
import { useGitOperation } from './hooks/useGitOperation';
import { useWorkspaceAutomation } from './hooks/useWorkspaceAutomation';
import { useTheme } from './themes/ThemeContext';
import { useSettings } from './settings/SettingsContext';
import { matchesKeymapEvent, toHotkeySpec } from './settings/keymaps';
import { ViewMode, type AssistantId, type CommentThread } from './types';
import type { SidebarToolId } from './types/sidebar';
import {
  DEFAULT_UI_ZOOM_PERCENT,
  UI_ZOOM_STEP,
  clampUiZoomPercent,
} from './types/settings';
import { tabIsDirty, type WorkspaceTab } from './types/workspace';
import type { ProjectResourceSnapshot } from './types/projectResources';
import type { ProjectResourceOperation } from './types/projectResources';
import type { WritingEditorBridge, WritingEditorState } from './types/writing';
import { inspectPackageEligibility } from './editor/writing';
import { validateWorkspaceEdit } from './editor/workspaceAutomationBridge';
import { captureProjectSnapshot } from './editor/projectResourceSnapshot';
import type { AutomationEditorBridge, WorkspaceAutomationReply, WorkspaceAutomationRequest } from './types/automation';
import './App.css';

const normalizeWorkspacePath = (path: string): string => {
  const value = path.replace(/\\/g, '/');
  const drive = value.match(/^[A-Za-z]:/)?.[0] ?? '';
  const isAbsolute = value.startsWith('/') || Boolean(drive);
  const parts = value.slice(drive.length).split('/');
  const normalized: string[] = [];
  for (const part of parts) {
    if (!part || part === '.') continue;
    if (part === '..' && normalized.length && normalized[normalized.length - 1] !== '..') normalized.pop();
    else if (part !== '..' || !isAbsolute) normalized.push(part);
  }
  const prefix = drive ? `${drive}/` : value.startsWith('/') ? '/' : '';
  return `${prefix}${normalized.join('/')}` || prefix || '.';
};

const resolveMainFilePath = (projectRoot: string, mainFilePath: string): string => {
  const path = mainFilePath.replace(/\\/g, '/');
  return path.startsWith('/') || /^[A-Za-z]:\//.test(path) ? path : `${projectRoot}/${path}`;
};

const waitForRenderTurn = () => new Promise<void>(resolve => {
  let finished = false;
  let frame = 0;
  let timer = 0;
  const finish = () => {
    if (finished) return;
    finished = true;
    window.cancelAnimationFrame(frame);
    window.clearTimeout(timer);
    resolve();
  };
  timer = window.setTimeout(finish, 50);
  frame = window.requestAnimationFrame(finish);
});

const isRecordingKeymap = (): boolean =>
  typeof document !== 'undefined' && document.body.dataset.recordingKeymap === 'true';

const isTargetInMonaco = (target: EventTarget | null): boolean =>
  target instanceof Element && Boolean(target.closest('.monaco-editor'));

const isTargetInTerminal = (target: EventTarget | null): boolean =>
  target instanceof Element && Boolean(target.closest('.xterm, .terminal-panel-input'));

const isNonMonacoFormTag = (target: EventTarget | null): boolean =>
  target instanceof Element
  && !target.closest('.monaco-editor')
  && ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName);

const isInCommentComposer = (target: EventTarget | null): boolean =>
  target instanceof Element && Boolean(target.closest('.comments-composer-input'));

const hasHotkeySpec = (spec: string | string[]): boolean =>
  Array.isArray(spec) ? spec.length > 0 : spec.trim().length > 0;

export const App: React.FC = () => {
  const { t } = useTranslation(['editor', 'errors', 'common']);
  const { theme } = useTheme();
  const { settings, updateGeneral, updateEditor } = useSettings();
  // Navigation & Workspace UI State
  const [viewMode, setViewMode] = useState<ViewMode>('welcome');
  const sidebar = useSidebar();
  const [isNewProjectModalOpen, setIsNewProjectModalOpen] = useState<boolean>(false);
  const [newProjectModalInitialTab, setNewProjectModalInitialTab] = useState<'create' | 'import'>('create');
  const [isCloneRepositoryModalOpen, setIsCloneRepositoryModalOpen] = useState(false);
  const [isSettingsModalOpen, setIsSettingsModalOpen] = useState(false);
  const [settingsModalInitialTab, setSettingsModalInitialTab] = useState<SettingsModalTab>('general');
  const cloneInProgressRef = React.useRef(false);

  const openSettingsModal = useCallback((tab: SettingsModalTab = 'general') => {
    setSettingsModalInitialTab(tab);
    setIsSettingsModalOpen(true);
  }, []);

  const handleToggleWordWrap = useCallback(() => {
    updateEditor({ wordWrap: !settings.editor.wordWrap });
  }, [settings.editor.wordWrap, updateEditor]);

  const handleUiZoomIn = useCallback(() => {
    updateGeneral({
      uiZoomPercent: clampUiZoomPercent(settings.general.uiZoomPercent + UI_ZOOM_STEP),
    });
  }, [settings.general.uiZoomPercent, updateGeneral]);

  const handleUiZoomOut = useCallback(() => {
    updateGeneral({
      uiZoomPercent: clampUiZoomPercent(settings.general.uiZoomPercent - UI_ZOOM_STEP),
    });
  }, [settings.general.uiZoomPercent, updateGeneral]);

  const handleUiZoomReset = useCallback(() => {
    updateGeneral({ uiZoomPercent: DEFAULT_UI_ZOOM_PERCENT });
  }, [updateGeneral]);

  // Diagnostics & Inverse Search Line Navigation
  const jumpSeqRef = React.useRef(0);
  const [jumpRequest, setJumpRequest] = useState<{ line: number; column?: number; seq: number } | null>(null);
  const [cursorLocation, setCursorLocation] = useState<{ line: number; filePath: string | null } | null>(null);
  const [writingBridge, setWritingBridge] = useState<WritingEditorBridge | null>(null);
  const [writingEditorState, setWritingEditorState] = useState<WritingEditorState>(() => ({
    language: 'latex',
    editable: false,
    available: false,
    reason: t('editor:writing.selectLatexSource'),
    source: '',
    cursorOffset: 0,
    canAddPackages: false,
  }));

  // Modular Domain Hooks
  const {
    recentProjects,
    recordRecentProject,
    removeRecentProject,
  } = useRecentProjects();

  const compiler = useCompiler({ defaultZoomPercent: settings.preview.defaultZoomPercent });
  const exportService = useExport();
  const pandoc = usePandoc();
  const updateNotifier = useUpdateNotifier();
  const compileWorkspaceDelegateRef = React.useRef<() => Promise<void>>(async () => undefined);
  const compileForProject = useCallback(async () => {
    await compileWorkspaceDelegateRef.current();
  }, []);

  useEffect(() => {
    const preventNativeContextMenu = (event: MouseEvent) => {
      if ((event.target as Element | null)?.closest('.monaco-editor, .xterm')) return;
      event.preventDefault();
    };
    window.addEventListener('contextmenu', preventNativeContextMenu, true);
    return () => window.removeEventListener('contextmenu', preventNativeContextMenu, true);
  }, []);

  useEffect(() => {
    const handleCursorLineChanged = (event: Event) => {
      const detail = (event as CustomEvent<{ line?: number; filePath?: string | null }>).detail;
      if (typeof detail?.line !== 'number' || !Number.isFinite(detail.line)) return;
      const nextLine = detail.line;
      const nextFilePath = detail.filePath ?? null;
      setCursorLocation((prev) =>
        prev && prev.line === nextLine && prev.filePath === nextFilePath
          ? prev
          : { line: nextLine, filePath: nextFilePath }
      );
    };
    window.addEventListener('sciencebatch:cursor-line-changed', handleCursorLineChanged);
    return () => window.removeEventListener('sciencebatch:cursor-line-changed', handleCursorLineChanged);
  }, []);

  const project = useProject({
    compile: compileForProject,
    clearCompilationAndDiagnostics: compiler.clearCompilationAndDiagnostics,
    recordRecentProject,
    removeRecentProject,
    onEnterEditorMode: () => setViewMode('editor'),
    onEnterWelcomeMode: () => setViewMode('welcome'),
  });
  const projectRef = React.useRef(project);
  projectRef.current = project;
  const comments = useComments({
    projectRoot: project.projectRoot,
    configuredAuthor: settings.general.reviewAuthorName,
  });
  const terminal = useTerminal({ projectRoot: project.projectRoot });
  const assistants = useAssistants({ projectRoot: project.projectRoot });
  const [isAssistantSetupOpen, setIsAssistantSetupOpen] = useState(false);
  const [assistantSetupInitialId, setAssistantSetupInitialId] = useState<AssistantId | undefined>(undefined);

  const isTerminalInSidebar = Boolean(
    project.projectRoot &&
    terminal.layout.dock === 'left' &&
    sidebar.state.isOpen &&
    (sidebar.state.activeTopTool === 'terminal' || sidebar.state.activeBottomTool === 'terminal'),
  );
  const isTerminalBottom = Boolean(
    terminal.layout.isOpen && (terminal.layout.dock === 'bottom' || !project.projectRoot),
  );
  const terminalVisible = viewMode === 'editor' && (isTerminalBottom || isTerminalInSidebar);

  // Ensure terminal never stays active in Left Sidebar when docked at Bottom
  useEffect(() => {
    if (
      terminal.layout.dock === 'bottom' &&
      (sidebar.state.activeTopTool === 'terminal' || sidebar.state.activeBottomTool === 'terminal')
    ) {
      sidebar.closeToolById('terminal');
    }
  }, [
    terminal.layout.dock,
    sidebar.state.activeTopTool,
    sidebar.state.activeBottomTool,
    sidebar.closeToolById,
  ]);

  // Auto-spawn a shell session when the terminal becomes visible with no sessions
  useEffect(() => {
    if (terminalVisible && terminal.sessions.length === 0) {
      terminal.ensureShellIfEmpty();
    }
  }, [terminalVisible, terminal.sessions.length, terminal.ensureShellIfEmpty]);

  const handleOpenAssistantSetup = useCallback((assistantId?: AssistantId) => {
    setAssistantSetupInitialId(assistantId);
    setIsAssistantSetupOpen(true);
  }, []);

  const ensureComfortableTerminalSidebarWidth = useCallback(() => {
    if (sidebar.state.panelWidth < 26) {
      sidebar.setPanelWidth(28);
    }
  }, [sidebar.state.panelWidth, sidebar.setPanelWidth]);

  const handleActivityBarToggleTool = useCallback(
    (toolId: SidebarToolId) => {
      if (toolId === 'terminal') {
        if (terminal.layout.dock === 'bottom') {
          terminal.closePanel();
          terminal.setDock('left');
          ensureComfortableTerminalSidebarWidth();
          sidebar.openTool('terminal');
          terminal.ensureShellIfEmpty();
        } else {
          const currentlyVisible =
            sidebar.state.isOpen &&
            (sidebar.state.activeTopTool === 'terminal' ||
              sidebar.state.activeBottomTool === 'terminal');
          sidebar.toggleTool('terminal');
          if (!currentlyVisible) {
            ensureComfortableTerminalSidebarWidth();
            terminal.ensureShellIfEmpty();
          }
        }
        return;
      }
      sidebar.toggleTool(toolId);
    },
    [
      terminal.layout.dock,
      terminal.closePanel,
      terminal.setDock,
      terminal.ensureShellIfEmpty,
      ensureComfortableTerminalSidebarWidth,
      sidebar.openTool,
      sidebar.toggleTool,
      sidebar.state.isOpen,
      sidebar.state.activeTopTool,
      sidebar.state.activeBottomTool,
    ],
  );

  const handleToggleTerminal = useCallback(() => {
    if (viewMode !== 'editor') return;
    if (terminal.layout.dock === 'left' && projectRef.current.projectRoot) {
      const currentlyVisible =
        sidebar.state.isOpen &&
        (sidebar.state.activeTopTool === 'terminal' ||
          sidebar.state.activeBottomTool === 'terminal');
      sidebar.toggleTool('terminal');
      if (!currentlyVisible) {
        ensureComfortableTerminalSidebarWidth();
        terminal.ensureShellIfEmpty();
      }
    } else {
      terminal.togglePanel();
    }
  }, [
    viewMode,
    terminal.layout.dock,
    terminal.ensureShellIfEmpty,
    terminal.togglePanel,
    ensureComfortableTerminalSidebarWidth,
    sidebar.state.isOpen,
    sidebar.state.activeTopTool,
    sidebar.state.activeBottomTool,
    sidebar.toggleTool,
  ]);
  const handleToggleTerminalRef = React.useRef(handleToggleTerminal);
  handleToggleTerminalRef.current = handleToggleTerminal;

  const handleToggleTerminalDock = useCallback(() => {
    if (terminal.layout.dock === 'left') {
      sidebar.closeToolById('terminal');
      terminal.setDock('bottom');
      terminal.openPanel();
    } else {
      terminal.closePanel();
      terminal.setDock('left');
      if (projectRef.current.projectRoot) {
        ensureComfortableTerminalSidebarWidth();
        sidebar.openTool('terminal');
        terminal.ensureShellIfEmpty();
      } else {
        terminal.openPanel();
      }
    }
  }, [
    terminal.layout.dock,
    terminal.setDock,
    terminal.openPanel,
    terminal.closePanel,
    terminal.ensureShellIfEmpty,
    ensureComfortableTerminalSidebarWidth,
    sidebar.closeToolById,
    sidebar.openTool,
  ]);

  const handleLaunchAssistantFromModal = useCallback(
    (assistantId: AssistantId) => {
      setIsAssistantSetupOpen(false);
      if (terminal.layout.dock === 'left' && projectRef.current.projectRoot) {
        terminal.closePanel();
        sidebar.openTool('terminal');
        void terminal.spawnSession(assistantId, { activatePanel: false });
      } else {
        void terminal.spawnSession(assistantId, { activatePanel: true });
      }
    },
    [terminal.layout.dock, terminal.closePanel, terminal.spawnSession, sidebar.openTool],
  );
  const commentsRef = React.useRef(comments);
  commentsRef.current = comments;
  const compilerRef = React.useRef(compiler);
  compilerRef.current = compiler;
  const workspaceSnapshot = captureProjectSnapshot(project);
  const workspaceSnapshotRef = React.useRef(workspaceSnapshot);
  workspaceSnapshotRef.current = workspaceSnapshot;
  const isWorkspaceSnapshotCurrent = useCallback((fingerprint: string) => workspaceSnapshotRef.current?.fingerprint === fingerprint, []);
  const projectResources = useProjectResources(workspaceSnapshot, isWorkspaceSnapshotCurrent);
  const prevResourcesOpenRef = React.useRef(false);
  useEffect(() => {
    if (projectResources.isOpen && !prevResourcesOpenRef.current) {
      openSettingsModal('resources');
    }
    prevResourcesOpenRef.current = projectResources.isOpen;
  }, [projectResources.isOpen, openSettingsModal]);
  const handleCloseSettingsModal = useCallback(() => {
    setIsSettingsModalOpen(false);
    setSettingsModalInitialTab('general');
    projectResources.setIsOpen(false);
  }, [projectResources.setIsOpen]);
  useEffect(() => {
    projectResources.setSidebarVisible(Boolean(project.projectRoot && sidebar.state.isOpen
      && (sidebar.state.activeTopTool === 'dependencies' || sidebar.state.activeBottomTool === 'dependencies')));
  }, [project.projectRoot, projectResources.setSidebarVisible, sidebar.state.activeBottomTool, sidebar.state.activeTopTool, sidebar.state.isOpen]);
  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | undefined;
    void listen<{ id: string; jobId: string; operation: string; kind: string }>('workspace-automation-disconnected', event => {
      const payload = event.payload;
      if (payload.operation === 'workspace.resources.prepare_project' && payload.kind === 'resource-preparation') {
        void projectResources.cancelJob(payload.jobId);
      }
    }).then(stop => {
      if (disposed) stop(); else unlisten = stop;
    }).catch(() => undefined);
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [projectResources.cancelJob]);
  const downloadAndCompileRef = React.useRef<() => Promise<void>>(async () => {});
  const compileLiveWorkspace = useCallback(async (providedSnapshot?: ProjectResourceSnapshot, options?: { allowResourceDownload?: boolean }) => {
    const current = projectRef.current;
    const snapshot = providedSnapshot ?? captureProjectSnapshot(current);
    if (!Object.keys(snapshot.overlays).length) {
      toast.error(t('errors:compiler.noSourceTitle'), { description: t('errors:compiler.noSourceDescription') });
      return;
    }
    const allowDownload = Boolean(options?.allowResourceDownload);
    const jobId = `desktop-${globalThis.crypto?.randomUUID?.() ?? `${Date.now()}-${Math.random().toString(16).slice(2)}`}`;
    const result = await compilerRef.current.compileWorkspace({
      jobId,
      engine: snapshot.engine,
      projectRoot: snapshot.projectRoot,
      mainFile: snapshot.mainFile,
      overlays: snapshot.overlays,
      allowedRoots: snapshot.allowedRoots,
      workspaceIdentity: snapshot.workspaceIdentity,
      templateAssets: snapshot.templateAssets,
      timeoutSeconds: allowDownload ? 300 : 120,
      ...(allowDownload ? { allowResourceDownload: true } : {}),
    }, () => isWorkspaceSnapshotCurrent(snapshot.fingerprint));
    if (!result || !isWorkspaceSnapshotCurrent(snapshot.fingerprint)) return;
    if (result.success) {
      if (allowDownload) {
        projectResources.markCacheUpdated();
      } else {
        projectResources.clearRecovery();
      }
      return;
    }
    if (result.error?.code === 'worker.busy') {
      toast.info(result.error.message);
      return;
    }
    const details = result.error?.details;
    if (details && typeof details === 'object') {
      const indexedMisses = (details as Record<string, unknown>).missingResources;
      if (Array.isArray(indexedMisses)) projectResources.offerRecoveryPaths(indexedMisses, snapshot.fingerprint);
    }
    const isOfflineMissingResource = result.error?.code === 'cache.unavailable_offline';
    const possibleMissingResource = isOfflineMissingResource
      || Boolean(result.error?.code.startsWith('resources.'))
      || result.errors.some(item => /resource|file not found|not found|missing/i.test(item.message));
    if (possibleMissingResource) {
      toast.error(t('errors:compiler.missingResourcesTitle'), {
        description: result.error?.message ?? result.errors[0]?.message ?? t('errors:compiler.missingResourcesDescription'),
        action: snapshot.engine === 'latex'
          ? { label: t('editor:resources.downloadAndCompileAction'), onClick: () => { void downloadAndCompileRef.current(); } }
          : { label: t('editor:resources.openDialogAction'), onClick: projectResources.open },
      });
    }
  }, [isWorkspaceSnapshotCurrent, projectResources.analyze, projectResources.clearRecovery, projectResources.offerRecoveryPaths, projectResources.open, t]);
  const handleDownloadAndCompile = useCallback(async () => {
    const current = projectRef.current;
    if (current.engine === 'latex' && projectResources.isPlanFresh) {
      if (projectResources.activeJobId) {
        projectResources.open();
        return;
      }
      const summary = projectResources.plan?.summary;
      const needsPrepare = Boolean(
        summary && (summary.missingResources > 0 || summary.invalidResources > 0 || projectResources.plan?.bundleMetadataState === 'missing'),
      );
      if (needsPrepare) {
        const ok = await projectResources.prepare();
        if (!ok) return;
      }
    }
    await compileLiveWorkspace(undefined, { allowResourceDownload: true });
  }, [compileLiveWorkspace, projectResources.activeJobId, projectResources.isPlanFresh, projectResources.open, projectResources.plan, projectResources.prepare]);
  downloadAndCompileRef.current = handleDownloadAndCompile;
  compileWorkspaceDelegateRef.current = () => compileLiveWorkspace();
  const automationEditorBridgeRef = React.useRef<AutomationEditorBridge | null>(null);
  const handleAutomationEditorBridgeChange = useCallback((bridge: AutomationEditorBridge | null) => {
    automationEditorBridgeRef.current = bridge;
  }, []);

  const handleWorkspaceAutomationRequest = useCallback(async (request: WorkspaceAutomationRequest): Promise<WorkspaceAutomationReply> => {
    const current = projectRef.current;
    const args = request.args ?? {};
    const respond = (data: unknown): WorkspaceAutomationReply => ({ schemaVersion: 1, id: request.id, ok: true, data });
    const reject = (code: string, message: string, details?: unknown, diagnostics?: unknown[]): WorkspaceAutomationReply => ({ schemaVersion: 1, id: request.id, ok: false, error: { code, message, ...(details !== undefined ? { details } : {}), ...(diagnostics ? { diagnostics } : {}) } });
    const stringArg = (key: string) => typeof args[key] === 'string' ? args[key] as string : null;
    const numberArg = (key: string) => typeof args[key] === 'number' && Number.isInteger(args[key]) ? args[key] as number : null;
    const allowedRoots = Array.isArray(args.allowedRoots) ? args.allowedRoots.filter((item): item is string => typeof item === 'string') : [];
    const currentRoot = current.projectRoot;
    const currentGeneration = current.getProjectGeneration();
    const checkExpectedContext = () => {
      if (!Object.prototype.hasOwnProperty.call(args, 'expectedProjectRoot') || args.expectedProjectRoot !== currentRoot
        || numberArg('workspaceGeneration') !== currentGeneration) {
        return reject('conflict.project', 'The workspace project changed since it was inspected.', { projectRoot: currentRoot, workspaceGeneration: currentGeneration });
      }
      if (current.getWorkspaceExportLeaseId() && ['workspace.openProject', 'workspace.openFile', 'workspace.activate', 'workspace.apply', 'workspace.save', 'workspace.close', 'workspace.compile', 'workspace.resources.analyze', 'workspace.resources.plan', 'workspace.resources.list', 'workspace.resources.prepare_project'].includes(request.operation)) {
        return reject('workspace.busy', 'A PDF export is finalizing the current workspace snapshot.');
      }
      if (current.worktreeUpdateBusy) return reject('git.locked', 'A Git worktree update is in progress.');
      return null;
    };
    const authorizeCurrentRoot = async (): Promise<string | null | WorkspaceAutomationReply> => {
      if (!currentRoot) return null;
      try { return await invoke<string>('workspace_validate_root', { projectRoot: currentRoot, allowedRoots }); }
      catch (error) { return reject('path.outside_roots', String(error)); }
    };
    const contextStillCurrent = () => projectRef.current.projectRoot === currentRoot
      && projectRef.current.getProjectGeneration() === currentGeneration;
    const documentInfo = (tab: WorkspaceTab, includeContent = false) => ({
      id: tab.id,
      path: tab.path && currentRoot ? tab.path.replace(`${currentRoot}/`, '').replace(/\\/g, '/') : tab.path,
      name: tab.name,
      ...(includeContent ? { content: tab.content } : {}),
      saved: tab.content === tab.savedContent,
      revision: current.getDocumentRevision(tab.id),
    });
    try {
      switch (request.operation) {
        case 'workspace.inspect':
          return respond({
            instance: 'current',
            projectRoot: currentRoot,
            projectName: current.projectName,
            engine: current.engine,
            mainFile: current.mainFilePath,
            workspaceGeneration: currentGeneration,
            documents: current.tabs.filter(tab => tab.kind === 'source').map(tab => documentInfo(tab)),
          });
        case 'workspace.read': {
          const conflict = checkExpectedContext();
          if (conflict) return conflict;
          const authorizedRoot = await authorizeCurrentRoot();
          if (authorizedRoot && typeof authorizedRoot !== 'string') return authorizedRoot;
          if (!contextStillCurrent()) return reject('conflict.project', 'The project changed while access was being checked.');
          const id = stringArg('documentId');
          const tab = id ? current.tabs.find(item => item.id === id && item.kind === 'source') : undefined;
          if (tab) return contextStillCurrent() ? respond(documentInfo(tab, true)) : reject('conflict.project', 'The project changed while the document was being read.');
          const path = stringArg('path');
          if (!path || !authorizedRoot || typeof authorizedRoot !== 'string') return reject('document.unavailable', 'Select an open document or provide a project-relative path.');
          const fullPath = path.startsWith(authorizedRoot) ? path : `${authorizedRoot}/${path}`;
          const normalized = normalizeWorkspacePath(fullPath);
          const normalizedRoot = normalizeWorkspacePath(authorizedRoot);
          if (normalized !== normalizedRoot && !normalized.startsWith(`${normalizedRoot}/`)) return reject('path.outside_project', 'The requested file is outside the open project.');
          const openDocument = current.tabs.find(item => item.kind === 'source' && item.path && normalizeWorkspacePath(item.path) === normalized);
          if (openDocument) return respond(documentInfo(openDocument, true));
          const relativeFile = normalized.slice(normalizedRoot.length + 1);
          const result = await invoke<{ content: string }>('workspace_read_disk', { projectRoot: authorizedRoot, file: relativeFile, allowedRoots });
          const content = result.content;
          if (!contextStillCurrent()) return reject('conflict.project', 'The project changed while the file was being read.');
          return respond({ path: relativeFile, content, saved: true, revision: null });
        }
        case 'workspace.openProject': {
          const conflict = checkExpectedContext();
          if (conflict) return conflict;
          const path = stringArg('path');
          if (!path) return reject('argument.invalid', 'A project path is required.');
          let authorizedTarget: string;
          try { authorizedTarget = await invoke<string>('workspace_validate_root', { projectRoot: path, allowedRoots }); }
          catch (error) { return reject('path.outside_roots', String(error)); }
          if (!contextStillCurrent()) return reject('conflict.project', 'The workspace changed while project access was being checked.');
          if (current.tabs.some(tabIsDirty)) return reject('conflict.dirty', 'Unsaved documents must be saved before switching projects.');
          const opened = await current.openFolder(authorizedTarget, true);
          if (opened) {
            let latest = projectRef.current;
            for (let attempt = 0; attempt < 30 && latest.projectRoot !== authorizedTarget; attempt++) {
              await waitForRenderTurn();
              latest = projectRef.current;
            }
            if (latest.projectRoot !== authorizedTarget) {
              return reject('conflict.project', 'The workspace changed while the project was opening.');
            }
          }
          return opened ? respond({ projectRoot: projectRef.current.projectRoot, workspaceGeneration: projectRef.current.getProjectGeneration() }) : reject('project.open', 'The requested project could not be opened.');
        }
        case 'workspace.openFile': {
          const conflict = checkExpectedContext();
          if (conflict) return conflict;
          const authorizedRoot = await authorizeCurrentRoot();
          if (authorizedRoot && typeof authorizedRoot !== 'string') return authorizedRoot;
          if (!authorizedRoot) return reject('project.unavailable', 'Open a project before opening a project file.');
          if (!contextStillCurrent()) return reject('conflict.project', 'The project changed while access was being checked.');
          const requestedPath = stringArg('path');
          if (!requestedPath) return reject('argument.invalid', 'A project-relative file path is required.');
          const fullPath = requestedPath.startsWith(authorizedRoot) ? requestedPath : `${authorizedRoot}/${requestedPath}`;
          const normalized = normalizeWorkspacePath(fullPath);
          const normalizedRoot = normalizeWorkspacePath(authorizedRoot);
          if (normalized !== normalizedRoot && !normalized.startsWith(`${normalizedRoot}/`)) return reject('path.outside_project', 'The requested file is outside the open project.');
          const relativeFile = fullPath.replace(/\\/g, '/').slice(normalizedRoot.length + 1);
          const opened = await invoke<{ content: string }>('workspace_read_disk', { projectRoot: authorizedRoot, file: relativeFile, allowedRoots });
          if (projectRef.current.projectRoot !== currentRoot || current.getProjectGeneration() !== currentGeneration) return reject('conflict.project', 'The project changed while the file was being opened.');
          await current.selectFile(fullPath, true, opened.content);
          if (projectRef.current.projectRoot !== currentRoot || projectRef.current.getProjectGeneration() !== currentGeneration) return reject('conflict.project', 'The project changed while the file was being opened.');
          const tabId = `source:${fullPath}`;
          let latest = projectRef.current;
          for (let attempt = 0; attempt < 30 && !latest.tabs.some(item => item.id === tabId); attempt++) {
            await waitForRenderTurn();
            if (!contextStillCurrent()) return reject('conflict.project', 'The workspace changed while the file was opening.');
            latest = projectRef.current;
          }
          if (!contextStillCurrent()) return reject('conflict.project', 'The workspace changed while the file was opening.');
          const tab = latest.tabs.find(item => item.id === tabId);
          return tab ? respond({ document: documentInfo(tab), activeDocumentId: projectRef.current.activeTabId }) : reject('file.open', 'The requested file could not be opened as a source document.');
        }
        case 'workspace.activate': {
          const conflict = checkExpectedContext();
          if (conflict) return conflict;
          const id = stringArg('documentId');
          if (!id || !current.tabs.some(tab => tab.id === id)) return reject('document.unavailable', 'The requested workspace document is not open.');
          current.activateTab(id);
          return respond({ documentId: id, active: true });
        }
        case 'workspace.apply': {
          const conflict = checkExpectedContext();
          if (conflict) return conflict;
          const authorizedRoot = await authorizeCurrentRoot();
          if (authorizedRoot && typeof authorizedRoot !== 'string') return authorizedRoot;
          if (!contextStillCurrent()) return reject('conflict.project', 'The project changed while access was being checked.');
          const documentId = stringArg('documentId');
          const expectedRevision = numberArg('expectedRevision');
          const start = numberArg('start');
          const end = numberArg('end');
          const text = stringArg('text');
          if (!documentId || expectedRevision === null || start === null || end === null || text === null) return reject('argument.invalid', 'A document ID, expected revision, edit range, and replacement text are required.');
          const tab = current.tabs.find(item => item.id === documentId && item.kind === 'source');
          if (!tab) return reject('document.unavailable', 'The requested source document is not open.');
          if (current.getDocumentRevision(documentId) !== expectedRevision) return reject('conflict.revision', 'The document changed since the requested revision.', { currentRevision: current.getDocumentRevision(documentId) });
          current.activateTab(documentId);
          let editor = automationEditorBridgeRef.current;
          for (let attempt = 0; attempt < 30 && editor?.getDocumentId() !== documentId; attempt++) {
            await waitForRenderTurn();
            editor = automationEditorBridgeRef.current;
          }
          if (!editor || editor.getDocumentId() !== documentId) return reject('document.inactive', 'The requested document could not be activated in the editor.');
          const latest = projectRef.current;
          const liveTab = latest.tabs.find(item => item.id === documentId && item.kind === 'source');
          if (!liveTab || latest.projectRoot !== currentRoot || latest.getProjectGeneration() !== currentGeneration
            || latest.getDocumentRevision(documentId) !== expectedRevision) {
            return reject('conflict.revision', 'The project or document changed while the edit was being prepared.', { currentRevision: latest.getDocumentRevision(documentId) });
          }
          const editError = validateWorkspaceEdit(liveTab.content, start, end, text);
          if (editError === 'range.splits_surrogate') return reject('argument.invalid_range', 'Edit offsets must not split a Unicode character. Offsets use UTF-16 code units.');
          if (editError === 'range.invalid') return reject('argument.invalid_range', 'The edit range is outside the current document.');
          if (editError === 'text.invalid_unicode') return reject('argument.invalid_text', 'Replacement text contains an invalid Unicode surrogate.');
          if (editError === 'document.too_large') return reject('limit.text_bytes', 'The edited document would exceed the 8 MiB text limit.');
          const leaseId = `${request.id}:apply`;
          try {
            await invoke('acquire_workspace_repository_lock', { projectRoot: authorizedRoot, leaseId });
            const beforeApply = projectRef.current;
            if (beforeApply.projectRoot !== currentRoot || beforeApply.getProjectGeneration() !== currentGeneration
              || beforeApply.getDocumentRevision(documentId) !== expectedRevision) {
              return reject('conflict.revision', 'The project or document changed before the edit was applied.', { currentRevision: beforeApply.getDocumentRevision(documentId) });
            }
            let nextRevision: number | null = null;
            for (let attempt = 0; attempt < 30 && nextRevision === null; attempt++) {
              const latest = projectRef.current;
              const latestTab = latest.tabs.find(item => item.id === documentId && item.kind === 'source');
              if (!latestTab || latest.projectRoot !== currentRoot || latest.getProjectGeneration() !== currentGeneration
                || latest.getDocumentRevision(documentId) !== expectedRevision) {
                return reject('conflict.revision', 'The project or document changed while the edit was being applied.', { currentRevision: latest.getDocumentRevision(documentId) });
              }
              const currentEditor = automationEditorBridgeRef.current;
              if (currentEditor?.getDocumentId() === documentId) {
                nextRevision = currentEditor.apply({ documentId, expectedRevision, start, end, text });
              }
              if (nextRevision === null) await waitForRenderTurn();
            }
            if (nextRevision === null) return reject('conflict.revision', 'The editor changed while the edit was being applied.', { currentRevision: projectRef.current.getDocumentRevision(documentId) });
            return respond({ documentId, revision: nextRevision, undoAvailable: true });
          } catch (error) {
            const message = String(error);
            return reject(message.includes('git.locked') ? 'git.locked' : 'workspace.operation_failed', message);
          } finally {
            await invoke('release_workspace_repository_lock', { leaseId }).catch(() => undefined);
          }
        }
        case 'workspace.save': {
          const conflict = checkExpectedContext();
          if (conflict) return conflict;
          const authorizedRoot = await authorizeCurrentRoot();
          if (authorizedRoot && typeof authorizedRoot !== 'string') return authorizedRoot;
          if (!contextStillCurrent()) return reject('conflict.project', 'The project changed while access was being checked.');
          const documentId = stringArg('documentId');
          const expectedRevision = numberArg('expectedRevision');
          if (!documentId || expectedRevision === null) return reject('argument.invalid', 'A document ID and expected revision are required.');
          if (current.getDocumentRevision(documentId) !== expectedRevision) return reject('conflict.revision', 'The document changed since the requested revision.', { currentRevision: current.getDocumentRevision(documentId) });
          const result = await current.saveDocument(documentId, expectedRevision, currentGeneration, allowedRoots);
          if (!result.ok) return reject(result.code, result.message);
          return respond(result);
        }
        case 'workspace.close': {
          const conflict = checkExpectedContext();
          if (conflict) return conflict;
          const authorizedRoot = await authorizeCurrentRoot();
          if (authorizedRoot && typeof authorizedRoot !== 'string') return authorizedRoot;
          if (!contextStillCurrent()) return reject('conflict.project', 'The project changed while access was being checked.');
          const documentId = stringArg('documentId');
          if (documentId) {
            const tab = current.tabs.find(item => item.id === documentId);
            if (!tab) return reject('document.unavailable', 'The requested workspace document is not open.');
            if (tabIsDirty(tab)) return reject('conflict.dirty', 'The document has unsaved changes. Save it before closing.');
            await current.closeTabs(false, documentId);
            let latest = projectRef.current;
            for (let attempt = 0; attempt < 30 && latest.tabs.some(item => item.id === documentId); attempt++) {
              await waitForRenderTurn();
              if (!contextStillCurrent()) return reject('conflict.project', 'The workspace changed while the document was closing.');
              latest = projectRef.current;
            }
            if (!contextStillCurrent() || latest.tabs.some(item => item.id === documentId)) return reject('conflict.project', 'The workspace changed while the document was closing.');
          } else {
            if (current.tabs.some(tabIsDirty)) return reject('conflict.dirty', 'The workspace has unsaved documents. Save them before closing the project.');
            await current.closeProject(true);
            let latest = projectRef.current;
            for (let attempt = 0; attempt < 30 && latest.projectRoot !== null; attempt++) {
              await waitForRenderTurn();
              latest = projectRef.current;
            }
            if (projectRef.current.projectRoot !== null) return reject('conflict.project', 'The workspace changed while the project was closing.');
          }
          return respond({ closed: true, documentId: documentId ?? null });
        }
        case 'workspace.resources.analyze':
        case 'workspace.resources.plan':
        case 'workspace.resources.list':
        case 'workspace.resources.prepare_project': {
          const conflict = checkExpectedContext();
          if (conflict) return conflict;
          const authorizedRoot = await authorizeCurrentRoot();
          if (authorizedRoot && typeof authorizedRoot !== 'string') return authorizedRoot;
          const snapshot = captureProjectSnapshot(current);
          if (!contextStillCurrent() || !isWorkspaceSnapshotCurrent(snapshot.fingerprint)) {
            return reject('conflict.revision', 'The workspace changed while its resource snapshot was being captured.');
          }
          const operation = request.operation.slice('workspace.'.length) as ProjectResourceOperation;
          const jobId = stringArg('jobId') ?? request.id;
          const externalPrepare = operation === 'resources.prepare_project';
          if (externalPrepare && !projectResources.adoptExternalJob(jobId, snapshot)) {
            return reject('worker.busy', 'Another project resource preparation is already active.');
          }
          try {
            const resourceRequest = {
              operation,
              jobId,
              engine: snapshot.engine,
              projectRoot: authorizedRoot,
              mainFile: snapshot.mainFile,
              overlays: snapshot.overlays,
              allowedRoots,
              workspaceIdentity: snapshot.workspaceIdentity,
              templateAssets: snapshot.templateAssets,
              ...(Array.isArray(args.selection) ? { selection: args.selection } : {}),
              ...(stringArg('expectedInputDigest') ? { expectedInputDigest: stringArg('expectedInputDigest') } : {}),
              ...(stringArg('expectedPlanDigest') ? { expectedPlanDigest: stringArg('expectedPlanDigest') } : {}),
              ...(stringArg('cursor') ? { cursor: stringArg('cursor') } : {}),
              ...(numberArg('limit') !== null ? { limit: numberArg('limit') } : {}),
              ...(numberArg('maxDownloadBytes') !== null ? { maxDownloadBytes: numberArg('maxDownloadBytes') } : {}),
              ...(numberArg('maxStorageBytes') !== null ? { maxStorageBytes: numberArg('maxStorageBytes') } : {}),
            };
            const data = await invoke<unknown>('resources_workspace_operation', { request: resourceRequest });
            if (!contextStillCurrent() || !isWorkspaceSnapshotCurrent(snapshot.fingerprint)) {
              return reject('conflict.revision', 'The workspace changed during the resource operation. Analyze it again before preparing.');
            }
            return respond(data);
          } finally {
            if (externalPrepare) projectResources.finishExternalJob(jobId);
          }
        }
        case 'workspace.cancel_resources': {
          const jobId = stringArg('jobId');
          if (!jobId) return reject('argument.invalid', 'A project resource job ID is required.');
          if (jobId !== projectResources.activeJobId) return reject('job.not_found', 'The requested resource preparation is not owned by this workspace session.');
          const cancelled = await invoke<boolean>('cancel_project_resources', { jobId });
          return respond({ jobId, cancelled });
        }
        case 'workspace.compile': {
          const conflict = checkExpectedContext();
          if (conflict) return conflict;
          const authorizedRoot = await authorizeCurrentRoot();
          if (authorizedRoot && typeof authorizedRoot !== 'string') return authorizedRoot;
          if (!contextStillCurrent()) return reject('conflict.project', 'The project changed while access was being checked.');
          const snapshot = captureProjectSnapshot(current);
          const engine = snapshot.engine;
          const relativeMain = snapshot.mainFile;
          const overlays = snapshot.overlays;
          if (!Object.keys(overlays).length) return reject('document.unavailable', 'There is no source document to compile.');
          const isSnapshotCurrent = () => contextStillCurrent() && isWorkspaceSnapshotCurrent(snapshot.fingerprint);
          const timeoutSeconds = numberArg('timeoutSeconds') ?? 120;
          if (timeoutSeconds < 1 || timeoutSeconds > 900) return reject('argument.invalid', 'Compilation timeout must be between 1 and 900 seconds.');
          const jobId = stringArg('jobId') ?? request.id;
          const result = await compilerRef.current.compileWorkspace({
            jobId, engine, projectRoot: authorizedRoot, mainFile: relativeMain, overlays,
            timeoutSeconds, allowedRoots, workspaceIdentity: snapshot.workspaceIdentity,
            templateAssets: snapshot.templateAssets,
          }, isSnapshotCurrent);
          if (!result || !isSnapshotCurrent()) {
            return reject('conflict.stale_result', 'The workspace changed during compilation; the result was not applied to the preview.');
          }
          if (result.error) return reject(result.error.code, result.error.message, result.error.details, result.error.diagnostics);
          if (!result.success) {
            return reject('compile.document_failed', 'The workspace document failed to compile.', {
              jobId,
              errors: result.errors,
              warnings: result.warnings,
            });
          }
          const outputPath = stringArg('outputPath');
          let pdfWritten = false;
          if (outputPath && result.success) {
            if (!isSnapshotCurrent()) {
              return reject('conflict.stale_result', 'The workspace changed before the requested PDF could be exported.');
            }
            const leaseId = `${request.id}:pdf-export`;
            const latestProject = projectRef.current;
            if (!latestProject.acquireWorkspaceExportLease(leaseId)) return reject('workspace.busy', 'Another workspace operation is in progress.');
            const activeEditor = automationEditorBridgeRef.current;
            activeEditor?.setReadOnly(true);
            try {
              if (!isSnapshotCurrent()) return reject('conflict.stale_result', 'The workspace changed before the requested PDF could be exported.');
              await invoke('workspace_export_pdf', {
                outputPath,
                pdfBytes: result.pdfBytes,
                overwrite: args.overwrite === true,
                allowedRoots,
              });
              if (!isSnapshotCurrent()) return reject('conflict.stale_result', 'The workspace changed during PDF export.');
              pdfWritten = true;
            } finally {
              activeEditor?.setReadOnly(false);
              projectRef.current.releaseWorkspaceExportLease(leaseId);
            }
          }
          return respond({ jobId, success: result.success, errors: result.errors, warnings: result.warnings, outputPath: pdfWritten ? outputPath : null, pdfWritten });
        }
        case 'workspace.cancel': {
          const conflict = checkExpectedContext();
          if (conflict) return conflict;
          const jobId = stringArg('jobId');
          if (!jobId) return reject('argument.invalid', 'A workspace compilation job ID is required.');
          await compilerRef.current.cancelWorkspaceCompilation(jobId);
          return respond({ jobId, cancelled: true });
        }
        default:
          return reject('operation.unsupported', `Unsupported workspace operation: ${request.operation}`);
      }
    } catch (error) {
      const outer = error && typeof error === 'object' ? error as Record<string, unknown> : null;
      const nested = outer?.error && typeof outer.error === 'object' ? outer.error as Record<string, unknown> : outer;
      const rawMessage = typeof nested?.message === 'string' ? nested.message : error instanceof Error ? error.message : String(error);
      const code = typeof nested?.code === 'string' ? nested.code : rawMessage.match(/^([a-z][a-z0-9_.-]+):/)?.[1] ?? 'workspace.operation_failed';
      const details = nested?.details ?? outer?.details;
      const diagnostics = Array.isArray(nested?.diagnostics) ? nested.diagnostics : Array.isArray(outer?.diagnostics) ? outer.diagnostics : undefined;
      return reject(code, rawMessage, details, diagnostics);
    }
  }, []);
  useWorkspaceAutomation(handleWorkspaceAutomationRequest, jobId => {
    void compilerRef.current.cancelWorkspaceCompilation(jobId);
  });
  const cloneOperation = useGitOperation(null);
  const handleWritingBridgeChange = useCallback((bridge: WritingEditorBridge | null, state: WritingEditorState) => {
    setWritingBridge(bridge);
    setWritingEditorState(state);
  }, []);
  const activeWorkspaceTab = project.tabs.find(tab => tab.id === project.activeTabId) ?? null;
  const activeRelativeFilePath = useMemo(
    () => toProjectRelativePath(project.projectRoot, project.activeFilePath),
    [project.projectRoot, project.activeFilePath],
  );
  const activeFileComments = useMemo(
    () => comments.threadsForFile(activeRelativeFilePath),
    [comments.threadsForFile, activeRelativeFilePath],
  );
  const hasActiveFileComments = activeFileComments.length > 0;
  const hasActiveSourceEditor = viewMode === 'editor' && activeWorkspaceTab?.kind === 'source';

  useEffect(() => {
    if (
      viewMode !== 'editor' ||
      !project.projectRoot ||
      !activeRelativeFilePath ||
      !hasActiveFileComments ||
      activeWorkspaceTab?.kind !== 'source'
    ) {
      return;
    }
    const contentToReconcile = project.sourceCode;
    const targetRelPath = activeRelativeFilePath;
    const timer = window.setTimeout(() => {
      void commentsRef.current.reconcileFile(targetRelPath, contentToReconcile, false);
    }, 450);
    return () => window.clearTimeout(timer);
  }, [
    viewMode,
    project.projectRoot,
    activeRelativeFilePath,
    project.sourceCode,
    hasActiveFileComments,
    activeWorkspaceTab?.kind,
  ]);
  const isScratchpad = !project.projectRoot && activeWorkspaceTab?.kind === 'source' && activeWorkspaceTab.path === null;
  const isConfiguredMainFile = Boolean(
    project.projectRoot
    && project.mainFilePath
    && project.activeFilePath
    && normalizeWorkspacePath(project.activeFilePath) === normalizeWorkspacePath(resolveMainFilePath(project.projectRoot, project.mainFilePath)),
  );
  const packageEligibility = project.engine === 'latex'
    ? inspectPackageEligibility(project.sourceCode)
    : { eligible: false, reason: undefined };
  const canAddWritingPackages = project.engine === 'latex' && !project.worktreeUpdateBusy
    && (isScratchpad || isConfiguredMainFile)
    && packageEligibility.eligible;
  const openConfiguredMainFile = useCallback(() => {
    if (!project.projectRoot || !project.mainFilePath || project.worktreeUpdateBusy) return;
    void project.selectFile(resolveMainFilePath(project.projectRoot, project.mainFilePath), true);
  }, [project.mainFilePath, project.projectRoot, project.selectFile, project.worktreeUpdateBusy]);

  const openProjectFolder = useCallback((path?: string) => {
    if (cloneInProgressRef.current) return Promise.resolve(false);
    return project.openFolder(path);
  }, [project.openFolder]);

  const cloneRepository = async (url: string, parentDir: string, directoryName: string) => {
    cloneInProgressRef.current = true;
    try {
      const result = await cloneOperation.run<{ projectPath: string }>('clone', 'clone_git_repository', {
        url,
        parentDir,
        directoryName,
      });
      const opened = await project.openFolder(result.projectPath);
      if (!opened) {
        throw Object.assign(
          new Error(t('errors:git.clonedOpenFailed')),
          { projectPath: result.projectPath },
        );
      }
    } finally {
      cloneInProgressRef.current = false;
    }
  };

  const handleCompileCurrent = useCallback(() => {
    void compileLiveWorkspace();
  }, [compileLiveWorkspace]);

  const handleSaveCurrent = useCallback(async () => {
    const currentRoot = projectRef.current.projectRoot;
    const currentActive = projectRef.current.activeFilePath;
    const currentCode = projectRef.current.sourceCode;
    await project.saveFile({ compileAfterSave: settings.editor.compileOnSave });
    const relPath = toProjectRelativePath(currentRoot, currentActive);
    if (relPath && commentsRef.current.threadsForFile(relPath).length > 0) {
      void commentsRef.current.reconcileFile(relPath, currentCode, true);
    }
  }, [project.saveFile, settings.editor.compileOnSave]);

  const handleToggleCompileOnSave = useCallback((enabled: boolean) => {
    updateEditor({ compileOnSave: enabled });
  }, [updateEditor]);

  // Hotkeys
  const compileHotkey = toHotkeySpec(settings.keymaps['file.compile']);
  useHotkeys(
    compileHotkey,
    (e) => {
      if (isRecordingKeymap() || isTargetInMonaco(e.target) || isTargetInTerminal(e.target) || isInCommentComposer(e.target) || e.repeat) return;
      e.preventDefault();
      if (viewMode === 'editor') handleCompileCurrent();
    },
    { enabled: hasHotkeySpec(compileHotkey), enableOnFormTags: true, enableOnContentEditable: true },
    [handleCompileCurrent, viewMode],
  );

  const saveHotkey = toHotkeySpec(settings.keymaps['file.save']);
  useHotkeys(
    saveHotkey,
    (e) => {
      if (isRecordingKeymap() || isTargetInMonaco(e.target) || isTargetInTerminal(e.target) || e.repeat) return;
      e.preventDefault();
      if (viewMode === 'editor') void handleSaveCurrent();
    },
    { enabled: hasHotkeySpec(saveHotkey), enableOnFormTags: true, enableOnContentEditable: true },
    [handleSaveCurrent, viewMode],
  );

  const closeTabHotkey = toHotkeySpec(settings.keymaps['file.closeTab']);
  useHotkeys(
    closeTabHotkey,
    (e) => {
      if (isRecordingKeymap() || isTargetInMonaco(e.target) || isTargetInTerminal(e.target) || e.repeat) return;
      e.preventDefault();
      if (viewMode === 'editor') void project.closeTabs(false);
    },
    { enabled: hasHotkeySpec(closeTabHotkey), enableOnFormTags: true, enableOnContentEditable: true },
    [project.closeTabs, viewMode],
  );

  const closeAllUnpinnedHotkey = toHotkeySpec(settings.keymaps['file.closeAllUnpinned']);
  useHotkeys(
    closeAllUnpinnedHotkey,
    (e) => {
      if (isRecordingKeymap() || isTargetInMonaco(e.target) || isTargetInTerminal(e.target) || e.repeat) return;
      e.preventDefault();
      if (viewMode === 'editor') void project.closeTabs(true);
    },
    { enabled: hasHotkeySpec(closeAllUnpinnedHotkey), enableOnFormTags: true, enableOnContentEditable: true },
    [project.closeTabs, viewMode],
  );

  const toggleSidebarHotkey = toHotkeySpec(settings.keymaps['view.toggleSidebar']);
  useHotkeys(
    toggleSidebarHotkey,
    (e) => {
      if (isRecordingKeymap() || isTargetInMonaco(e.target) || isTargetInTerminal(e.target) || e.repeat) return;
      e.preventDefault();
      if (viewMode === 'editor') sidebar.toggleSidebar();
    },
    { enabled: hasHotkeySpec(toggleSidebarHotkey), enableOnFormTags: true, enableOnContentEditable: true },
    [viewMode, sidebar.toggleSidebar],
  );

  const toggleTerminalHotkey = toHotkeySpec(settings.keymaps['view.toggleTerminal']);
  useHotkeys(
    toggleTerminalHotkey,
    (e) => {
      if (isRecordingKeymap() || isTargetInMonaco(e.target) || e.repeat) return;
      e.preventDefault();
      handleToggleTerminal();
    },
    { enabled: hasHotkeySpec(toggleTerminalHotkey), enableOnFormTags: true, enableOnContentEditable: true },
    [handleToggleTerminal],
  );

  const searchInFilesHotkey = toHotkeySpec(settings.keymaps['view.searchInFiles']);
  useHotkeys(
    searchInFilesHotkey,
    (e) => {
      if (isRecordingKeymap() || isTargetInMonaco(e.target) || isTargetInTerminal(e.target) || e.repeat) return;
      e.preventDefault();
      if (viewMode === 'editor') {
        sidebar.toggleTool('search');
      }
    },
    { enabled: hasHotkeySpec(searchInFilesHotkey), enableOnFormTags: true, enableOnContentEditable: true },
    [viewMode, sidebar.toggleTool],
  );

  const focusFilesHotkey = toHotkeySpec(settings.keymaps['view.focusFiles']);
  useHotkeys(
    focusFilesHotkey,
    (e) => {
      if (isRecordingKeymap() || isTargetInMonaco(e.target) || isTargetInTerminal(e.target) || e.repeat) return;
      e.preventDefault();
      if (viewMode === 'editor') {
        sidebar.toggleTool('files');
      }
    },
    { enabled: hasHotkeySpec(focusFilesHotkey), enableOnFormTags: true, enableOnContentEditable: true },
    [viewMode, sidebar.toggleTool],
  );

  const focusOutlineHotkey = toHotkeySpec(settings.keymaps['view.focusOutline']);
  useHotkeys(
    focusOutlineHotkey,
    (e) => {
      if (isRecordingKeymap() || isTargetInMonaco(e.target) || isTargetInTerminal(e.target) || e.repeat) return;
      e.preventDefault();
      if (viewMode === 'editor') {
        sidebar.toggleTool('outline');
      }
    },
    { enabled: hasHotkeySpec(focusOutlineHotkey), enableOnFormTags: true, enableOnContentEditable: true },
    [viewMode, sidebar.toggleTool],
  );

  const openSettingsHotkey = toHotkeySpec(settings.keymaps['view.openSettings']);
  useHotkeys(
    openSettingsHotkey,
    (e) => {
      if (isRecordingKeymap() || isTargetInMonaco(e.target) || isTargetInTerminal(e.target) || e.repeat) return;
      e.preventDefault();
      openSettingsModal('general');
    },
    { enabled: hasHotkeySpec(openSettingsHotkey), enableOnFormTags: true, enableOnContentEditable: true },
    [openSettingsModal],
  );

  const addCommentHotkey = toHotkeySpec(settings.keymaps['review.addComment']);
  useHotkeys(
    addCommentHotkey,
    (e) => {
      if (isRecordingKeymap() || isTargetInMonaco(e.target) || isTargetInTerminal(e.target) || isInCommentComposer(e.target) || e.repeat) return;
      e.preventDefault();
      if (viewMode === 'editor' && project.projectRoot && activeWorkspaceTab?.kind === 'source') {
        window.dispatchEvent(new CustomEvent('sciencebatch:request-add-comment'));
      }
    },
    { enabled: hasHotkeySpec(addCommentHotkey), enableOnFormTags: true, enableOnContentEditable: true },
    [viewMode, project.projectRoot, activeWorkspaceTab?.kind],
  );

  // Listen to IDE commands dispatched from inside Monaco Editor
  useEffect(() => {
    const handleCompileDocument = () => {
      if (viewMode === 'editor') handleCompileCurrent();
    };
    const handleSaveDocument = () => {
      if (viewMode === 'editor') void handleSaveCurrent();
    };
    const handleToggleSidebar = () => {
      if (viewMode === 'editor') sidebar.toggleSidebar();
    };
    const handleToggleTerminalEvent = () => {
      handleToggleTerminalRef.current();
    };
    const handleOpenSearch = () => {
      if (viewMode === 'editor') sidebar.toggleTool('search');
    };
    const handleOpenFiles = () => {
      if (viewMode === 'editor') sidebar.toggleTool('files');
    };
    const handleOpenOutline = () => {
      if (viewMode === 'editor') sidebar.toggleTool('outline');
    };
    const handleCloseActiveTab = () => {
      if (viewMode === 'editor') void project.closeTabs(false);
    };
    const handleCloseUnpinnedTabs = () => {
      if (viewMode === 'editor') void project.closeTabs(true);
    };
    const handleOpenSettings = () => {
      openSettingsModal('general');
    };

    window.addEventListener('sciencebatch:compile-document', handleCompileDocument);
    window.addEventListener('sciencebatch:save-document', handleSaveDocument);
    window.addEventListener('sciencebatch:toggle-sidebar', handleToggleSidebar);
    window.addEventListener('sciencebatch:toggle-terminal', handleToggleTerminalEvent);
    window.addEventListener('sciencebatch:open-search', handleOpenSearch);
    window.addEventListener('sciencebatch:open-files', handleOpenFiles);
    window.addEventListener('sciencebatch:open-outline', handleOpenOutline);
    window.addEventListener('sciencebatch:close-active-tab', handleCloseActiveTab);
    window.addEventListener('sciencebatch:close-unpinned-tabs', handleCloseUnpinnedTabs);
    window.addEventListener('sciencebatch:open-settings', handleOpenSettings);

    return () => {
      window.removeEventListener('sciencebatch:compile-document', handleCompileDocument);
      window.removeEventListener('sciencebatch:save-document', handleSaveDocument);
      window.removeEventListener('sciencebatch:toggle-sidebar', handleToggleSidebar);
      window.removeEventListener('sciencebatch:toggle-terminal', handleToggleTerminalEvent);
      window.removeEventListener('sciencebatch:open-search', handleOpenSearch);
      window.removeEventListener('sciencebatch:open-files', handleOpenFiles);
      window.removeEventListener('sciencebatch:open-outline', handleOpenOutline);
      window.removeEventListener('sciencebatch:close-active-tab', handleCloseActiveTab);
      window.removeEventListener('sciencebatch:close-unpinned-tabs', handleCloseUnpinnedTabs);
      window.removeEventListener('sciencebatch:open-settings', handleOpenSettings);
    };
  }, [
    viewMode,
    handleCompileCurrent,
    handleSaveCurrent,
    sidebar.toggleSidebar,
    sidebar.toggleTool,
    project.closeTabs,
    openSettingsModal,
  ]);

  const newProjectHotkey = toHotkeySpec(settings.keymaps['file.newProject']);
  useHotkeys(
    newProjectHotkey,
    (e) => {
      if (isRecordingKeymap() || isTargetInTerminal(e.target) || isNonMonacoFormTag(e.target) || e.repeat) return;
      e.preventDefault();
      if (cloneInProgressRef.current) return;
      setNewProjectModalInitialTab('create');
      setIsNewProjectModalOpen(true);
    },
    { enabled: hasHotkeySpec(newProjectHotkey), enableOnFormTags: true, enableOnContentEditable: true },
    [],
  );

  const openImportZipModal = useCallback(() => {
    if (cloneInProgressRef.current) return;
    setNewProjectModalInitialTab('import');
    setIsNewProjectModalOpen(true);
  }, []);

  const importZipHotkey = toHotkeySpec(settings.keymaps['file.importZip']);
  useHotkeys(
    importZipHotkey,
    (e) => {
      if (isRecordingKeymap() || isTargetInTerminal(e.target) || isNonMonacoFormTag(e.target) || e.repeat) return;
      e.preventDefault();
      openImportZipModal();
    },
    { enabled: hasHotkeySpec(importZipHotkey), enableOnFormTags: true, enableOnContentEditable: true },
    [openImportZipModal],
  );

  const openFolderHotkey = toHotkeySpec(settings.keymaps['file.openFolder']);
  useHotkeys(
    openFolderHotkey,
    (e) => {
      if (isRecordingKeymap() || isTargetInTerminal(e.target) || isNonMonacoFormTag(e.target) || e.repeat) return;
      e.preventDefault();
      void openProjectFolder();
    },
    { enabled: hasHotkeySpec(openFolderHotkey), enableOnFormTags: true, enableOnContentEditable: true },
    [openProjectFolder],
  );

  // Global capture-phase keymap handler for Interface Zoom & PDF Zoom (layout-independent)
  useEffect(() => {
    const handleZoomKeyDown = (e: KeyboardEvent) => {
      if (isRecordingKeymap() || e.repeat) return;
      if (isTargetInTerminal(e.target)) return;

      if (matchesKeymapEvent(e, settings.keymaps['view.uiZoomIn'])) {
        e.preventDefault();
        e.stopPropagation();
        handleUiZoomIn();
        return;
      }
      if (matchesKeymapEvent(e, settings.keymaps['view.uiZoomOut'])) {
        e.preventDefault();
        e.stopPropagation();
        handleUiZoomOut();
        return;
      }
      if (matchesKeymapEvent(e, settings.keymaps['view.uiZoomReset'])) {
        e.preventDefault();
        e.stopPropagation();
        handleUiZoomReset();
        return;
      }

      if (viewMode === 'editor' && !isSettingsModalOpen) {
        if (matchesKeymapEvent(e, settings.keymaps['pdf.zoomIn'])) {
          e.preventDefault();
          e.stopPropagation();
          compiler.handleZoomIn();
          return;
        }
        if (matchesKeymapEvent(e, settings.keymaps['pdf.zoomOut'])) {
          e.preventDefault();
          e.stopPropagation();
          compiler.handleZoomOut();
          return;
        }
        if (matchesKeymapEvent(e, settings.keymaps['pdf.zoomReset'])) {
          e.preventDefault();
          e.stopPropagation();
          compiler.handleZoomReset();
        }
      }
    };

    window.addEventListener('keydown', handleZoomKeyDown, true);
    return () => {
      window.removeEventListener('keydown', handleZoomKeyDown, true);
    };
  }, [
    settings.keymaps,
    handleUiZoomIn,
    handleUiZoomOut,
    handleUiZoomReset,
    viewMode,
    isSettingsModalOpen,
    compiler.handleZoomIn,
    compiler.handleZoomOut,
    compiler.handleZoomReset,
  ]);

  // Global safeguard: prevent native browser webview zoom on Ctrl+Wheel, Touchpad Pinch, and Gestures
  useEffect(() => {

    // 1. Capture-phase wheel listener: ALWAYS prevent default on ctrlKey
    // Calling e.preventDefault() here stops the browser engine from scaling the window,
    // while allowing child event listeners (PdfView, EditorView) to process the event.
    const handleCaptureWheel = (e: WheelEvent) => {
      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
      }
    };

    // 2. WebKit gesture events (pinch-to-zoom on Linux/macOS WebKit)
    const handleCaptureGesture = (e: Event) => {
      e.preventDefault();
    };

    // 3. Multi-touch events (prevent pinch-zoom on touch surfaces)
    const handleCaptureTouch = (e: TouchEvent) => {
      if (e.touches.length > 1) {
        e.preventDefault();
      }
    };

    const options = { capture: true, passive: false };
    window.addEventListener('wheel', handleCaptureWheel, options);
    window.addEventListener('gesturestart', handleCaptureGesture, options);
    window.addEventListener('gesturechange', handleCaptureGesture, options);
    window.addEventListener('gestureend', handleCaptureGesture, options);
    window.addEventListener('touchstart', handleCaptureTouch, options);
    window.addEventListener('touchmove', handleCaptureTouch, options);

    document.addEventListener('wheel', handleCaptureWheel, options);
    document.addEventListener('gesturestart', handleCaptureGesture, options);
    document.addEventListener('gesturechange', handleCaptureGesture, options);
    document.addEventListener('gestureend', handleCaptureGesture, options);
    document.addEventListener('touchstart', handleCaptureTouch, options);
    document.addEventListener('touchmove', handleCaptureTouch, options);

    return () => {
      const rmOptions = { capture: true } as EventListenerOptions;
      window.removeEventListener('wheel', handleCaptureWheel, rmOptions);
      window.removeEventListener('gesturestart', handleCaptureGesture, rmOptions);
      window.removeEventListener('gesturechange', handleCaptureGesture, rmOptions);
      window.removeEventListener('gestureend', handleCaptureGesture, rmOptions);
      window.removeEventListener('touchstart', handleCaptureTouch, rmOptions);
      window.removeEventListener('touchmove', handleCaptureTouch, rmOptions);

      document.removeEventListener('wheel', handleCaptureWheel, rmOptions);
      document.removeEventListener('gesturestart', handleCaptureGesture, rmOptions);
      document.removeEventListener('gesturechange', handleCaptureGesture, rmOptions);
      document.removeEventListener('gestureend', handleCaptureGesture, rmOptions);
      document.removeEventListener('touchstart', handleCaptureTouch, rmOptions);
      document.removeEventListener('touchmove', handleCaptureTouch, rmOptions);
    };
  }, []);

  const handleSelectLine = useCallback(async (line: number, file?: string | null, column?: number) => {
    const currentProject = projectRef.current;
    const dispatchJump = () => {
      const seq = ++jumpSeqRef.current;
      setJumpRequest({ line, ...(column && column > 0 ? { column } : {}), seq });
    };

    if (file && currentProject.projectRoot) {
      const normalizedRoot = normalizeWorkspacePath(currentProject.projectRoot);
      const cleanFile = file.replace(/\\/g, '/').replace(/^\.\//, '');
      const isAbsolute = cleanFile.startsWith('/') || /^[A-Za-z]:\//.test(cleanFile);
      const fullPath = normalizeWorkspacePath(isAbsolute ? cleanFile : `${normalizedRoot}/${cleanFile}`);
      const activeNormalized = currentProject.activeFilePath
        ? normalizeWorkspacePath(currentProject.activeFilePath)
        : null;
      const activeTab = currentProject.tabs.find((tab) => tab.id === currentProject.activeTabId);

      if (fullPath !== activeNormalized || activeTab?.kind !== 'source') {
        await currentProject.selectFile(fullPath);
        window.setTimeout(dispatchJump, 80);
        return;
      }
    }

    dispatchJump();
  }, []);

  const handleExportDocx = useCallback(() => {
    void exportService.exportDocx({
      projectRoot: project.projectRoot,
      projectName: project.projectName,
      mainFile: workspaceSnapshot?.mainFile ?? project.mainFilePath ?? project.activeFilePath ?? (project.engine === 'typst' ? 'main.typ' : 'main.tex'),
      sourceCode: project.sourceCode,
      overlays: workspaceSnapshot?.overlays,
      engine: project.engine,
      referenceDoc: pandoc.referenceDocPath,
      pdfBytes: compiler.pdfBytes,
      templateAssets: workspaceSnapshot?.templateAssets ?? project.templateAssets ?? null,
    });
  }, [
    compiler.pdfBytes,
    exportService,
    pandoc.referenceDocPath,
    project.activeFilePath,
    project.engine,
    project.mainFilePath,
    project.projectName,
    project.projectRoot,
    project.sourceCode,
    project.templateAssets,
    workspaceSnapshot?.mainFile,
    workspaceSnapshot?.overlays,
    workspaceSnapshot?.templateAssets,
  ]);

  const handleOpenWordExportSetup = useCallback(() => {
    if (viewMode === 'editor') {
      projectResources.open('tools');
    } else {
      openSettingsModal('resources');
    }
  }, [openSettingsModal, projectResources, viewMode]);

  const handleRequestAddCommentFromEditor = useCallback((draft: {
    startLine: number;
    endLine: number;
    startColumn?: number;
    endColumn?: number;
    quote: string;
  }) => {
    const relPath = toProjectRelativePath(projectRef.current.projectRoot, projectRef.current.activeFilePath);
    if (!relPath) return;
    sidebar.openTool('comments');
    comments.openNewCommentDraft({
      filePath: relPath,
      startLine: draft.startLine,
      endLine: draft.endLine,
      startColumn: draft.startColumn,
      endColumn: draft.endColumn,
      quote: draft.quote,
    });
  }, [comments.openNewCommentDraft, sidebar.openTool]);

  const handleSelectCommentThreadFromEditor = useCallback((threadId: string) => {
    sidebar.openTool('comments');
    comments.setActiveThreadId(threadId);
  }, [comments.setActiveThreadId, sidebar.openTool]);

  const handleJumpToCommentThread = useCallback((thread: CommentThread) => {
    comments.setActiveThreadId(thread.id);
    void handleSelectLine(thread.anchor.startLine, thread.filePath, thread.anchor.startColumn);
  }, [comments.setActiveThreadId, handleSelectLine]);

  const handleRequestAddCommentFromUi = useCallback(() => {
    if (viewMode !== 'editor' || !projectRef.current.projectRoot) return;
    window.dispatchEvent(new CustomEvent('sciencebatch:request-add-comment'));
  }, [viewMode]);

  const handleRenamePath = useCallback(async (oldPath: string, newName: string) => {
    const renamed = await project.renamePath(oldPath, newName);
    if (renamed) {
      void commentsRef.current.refreshComments();
    }
    return renamed;
  }, [project.renamePath]);

  const handleRefreshFiles = useCallback(async () => {
    await project.refreshFiles();
    void commentsRef.current.refreshComments();
  }, [project.refreshFiles]);

  return (
    <div className="app-layout">
      {/* Top Desktop Menu Bar */}
      <MenuBar
        onNewProject={() => {
          if (cloneInProgressRef.current) return;
          setNewProjectModalInitialTab('create');
          setIsNewProjectModalOpen(true);
        }}
        onOpenFolder={() => { void openProjectFolder(); }}
        onImportZip={openImportZipModal}
        onCloneRepository={() => {
          if (!cloneInProgressRef.current) setIsCloneRepositoryModalOpen(true);
        }}
        onSaveFile={() => { void handleSaveCurrent(); }}
        compileOnSave={settings.editor.compileOnSave}
        onImportFiles={() => { void project.importFiles(); }}
        onExportPdf={() => exportService.downloadPdf(compiler.pdfBytes, project.projectName, project.projectRoot)}
        onExportZip={() => exportService.exportZip(project.projectRoot, project.projectName, project.sourceCode, project.engine)}
        onCloseTab={() => { void project.closeTabs(false); }}
        onCloseUnpinnedTabs={() => { void project.closeTabs(true); }}
        onCloseProject={project.closeProject}
        onCompile={handleCompileCurrent}
        onOpenProjectResources={projectResources.open}
        onCancelCompile={compiler.cancelCompilation}
        isCompiling={compiler.isCompiling}
        activeTab={compiler.activeTab}
        onTabChange={compiler.setActiveTab}
        sidebarOpen={sidebar.state.isOpen}
        onToggleSidebar={sidebar.toggleSidebar}
        onToggleSearch={() => sidebar.toggleTool('search')}
        onToggleComments={() => sidebar.toggleTool('comments')}
        onAddComment={handleRequestAddCommentFromUi}
        onToggleOutline={() => sidebar.toggleTool('outline')}
        engine={project.engine}
        onSwitchEngine={project.switchEngine}
        onZoomIn={compiler.handleZoomIn}
        onZoomOut={compiler.handleZoomOut}
        onZoomReset={compiler.handleZoomReset}
        onFitWidth={compiler.handleFitWidth}
        uiZoomPercent={settings.general.uiZoomPercent}
        onUiZoomIn={handleUiZoomIn}
        onUiZoomOut={handleUiZoomOut}
        onUiZoomReset={handleUiZoomReset}
        wordWrap={settings.editor.wordWrap}
        onToggleWordWrap={handleToggleWordWrap}
        onOpenSettings={() => openSettingsModal('general')}
        keymaps={settings.keymaps}
        recentProjects={recentProjects}
        onOpenRecentProject={(path) => openProjectFolder(path)}
        hasOpenProject={viewMode === 'editor'}
        hasProjectFolder={project.projectRoot !== null}
        hasPdf={compiler.pdfBytes !== null && compiler.pdfBytes.length > 0}
        hasActiveSourceEditor={hasActiveSourceEditor}
        onUndo={() => automationEditorBridgeRef.current?.undo()}
        onRedo={() => automationEditorBridgeRef.current?.redo()}
        onFindReplace={() => window.dispatchEvent(new CustomEvent('sciencebatch:open-find-replace'))}
        onEditorAction={(action: EditorMenuAction) => {
          window.dispatchEvent(new CustomEvent('sciencebatch:editor-action', { detail: { action } }));
        }}
        onCheckForUpdates={() => { void updateNotifier.checkForUpdates({ silent: false }); }}
        isCheckingForUpdates={updateNotifier.isChecking}
        pandoc={pandoc}
        onExportDocx={handleExportDocx}
        onOpenWordExportSetup={handleOpenWordExportSetup}
        terminalOpen={terminalVisible}
        onToggleTerminal={handleToggleTerminal}
        onOpenAssistantWizard={() => handleOpenAssistantSetup()}
      />

      {/* Main Workspace Toolbar (Shown only in editor mode) */}
      {viewMode === 'editor' && (
        <Toolbar
          onCompile={handleCompileCurrent}
          onCancelCompile={compiler.cancelCompilation}
          isCompiling={compiler.isCompiling}
          compilationStatus={compiler.compilationStatus}
          statusMessage={compiler.statusMessage}
          zoom={compiler.zoom}
          onZoomIn={compiler.handleZoomIn}
          onZoomOut={compiler.handleZoomOut}
          onZoomReset={compiler.handleZoomReset}
          onFitWidth={compiler.handleFitWidth}
          onDownloadPdf={() => exportService.downloadPdf(compiler.pdfBytes, project.projectName, project.projectRoot)}
          onExportZip={() => exportService.exportZip(project.projectRoot, project.projectName, project.sourceCode, project.engine)}
          hasPdf={compiler.pdfBytes !== null && compiler.pdfBytes.length > 0}
          engine={project.engine}
          onSwitchEngine={project.switchEngine}
          sidebarOpen={sidebar.state.isOpen}
          onToggleSidebar={sidebar.toggleSidebar}
          hasOpenProject={project.projectRoot !== null}
          compileOnSave={settings.editor.compileOnSave}
          onToggleCompileOnSave={handleToggleCompileOnSave}
          keymaps={settings.keymaps}
          pandoc={pandoc}
          onExportDocx={handleExportDocx}
          onOpenWordExportSetup={handleOpenWordExportSetup}
        />
      )}

      {viewMode === 'editor' && (
        <WritingRibbon
          bridge={writingBridge}
          editorState={{ ...writingEditorState, canAddPackages: canAddWritingPackages }}
          onOpenMainFile={project.projectRoot && project.mainFilePath ? openConfiguredMainFile : undefined}
        />
      )}

      {/* Body: Welcome Screen or Split Panels Workspace */}
      {viewMode === 'welcome' ? (
        <WelcomeScreen
        onNewProject={() => {
          if (cloneInProgressRef.current) return;
            setNewProjectModalInitialTab('create');
            setIsNewProjectModalOpen(true);
          }}
        onOpenFolder={() => { void openProjectFolder(); }}
        onCloneRepository={() => setIsCloneRepositoryModalOpen(true)}
        onImportZip={openImportZipModal}
        onQuickScratchpad={(engine) => { if (!cloneInProgressRef.current) project.quickScratchpad(engine); }}
          recentProjects={recentProjects}
          onOpenRecentProject={(path) => openProjectFolder(path)}
          onRemoveRecentProject={removeRecentProject}
        />
      ) : (() => {
        const hasSidebar = Boolean(
          project.projectRoot &&
          sidebar.state.isOpen &&
          (sidebar.state.activeTopTool || sidebar.state.activeBottomTool),
        );
        const hasTerminalInSidebar = Boolean(
          hasSidebar &&
          (sidebar.state.activeTopTool === 'terminal' ||
            sidebar.state.activeBottomTool === 'terminal'),
        );

        const sidebarPanelSize = hasSidebar ? sidebar.state.panelWidth : 0;
        const remainingHorizontal = 100 - sidebarPanelSize;
        const editorPanelSize = Number((remainingHorizontal / 2).toFixed(2));
        const pdfPanelSize = Number((100 - sidebarPanelSize - editorPanelSize).toFixed(2));

        const horizontalPanelGroup = (
          <PanelGroup
            key="workspace-horizontal"
            direction="horizontal"
            className="workspace-panel-group"
          >
            {/* Collapsible Tool Window Content Panels */}
            {hasSidebar && (
              <>
                <Panel
                  id="sidebar"
                  order={1}
                  defaultSize={sidebarPanelSize}
                  minSize={hasTerminalInSidebar ? 18 : 15}
                  maxSize={55}
                  onResize={(size) => sidebar.setPanelWidth(Math.round(size))}
                >
                  <SidebarContentPanels
                    activeTopTool={sidebar.state.activeTopTool}
                    activeBottomTool={sidebar.state.activeBottomTool}
                    splitRatio={sidebar.state.splitRatio}
                    onSplitRatioChange={sidebar.setSplitRatio}
                    onCloseTool={sidebar.closeTool}
                    files={project.projectFiles}
                    activeFilePath={project.activeFilePath}
                    mainFilePath={project.mainFilePath}
                    onSelectFile={project.selectFile}
                    onOpenDiff={(path, repositoryRoot) => /\.(png|jpe?g|svg|webp|gif|bmp|pdf)$/i.test(path) ? void project.selectFile(`${repositoryRoot}/${path}`) : project.openDiff(path, repositoryRoot)}
                    onBranchChanged={() => project.refreshAfterGitUpdate()}
                    onWorktreeUpdateBusyChange={project.setWorktreeUpdateBusy}
                    hasUnsavedChanges={project.tabs.some(tabIsDirty)}
                    onOpenCloneRepository={() => { if (!cloneInProgressRef.current) setIsCloneRepositoryModalOpen(true); }}
                    resources={projectResources}
                    onDownloadAndCompile={() => { void handleDownloadAndCompile(); }}
                    onSetMainFile={project.setMainFile}
                    onCreateFile={project.createFile}
                    onCreateFolder={project.createFolder}
                    onDeleteFile={project.deleteFile}
                    onRenamePath={handleRenamePath}
                    onMovePath={project.movePath}
                    onDeletePath={project.deletePath}
                    onDuplicatePath={project.duplicatePath}
                    onRevealInFileManager={project.revealInFileManager}
                    onRefreshFiles={handleRefreshFiles}
                    onViewImage={(path) => project.selectFile(path)}
                    onImportFiles={project.importFiles}
                    projectRoot={project.projectRoot}
                    projectName={project.projectName}
                    engine={project.engine}
                    sourceCode={project.sourceCode}
                    activeCursorLine={
                      cursorLocation && (
                        cursorLocation.filePath && project.activeFilePath
                          ? normalizeWorkspacePath(cursorLocation.filePath) === normalizeWorkspacePath(project.activeFilePath)
                          : (cursorLocation.filePath ?? null) === (project.activeFilePath ?? null)
                      )
                        ? cursorLocation.line
                        : null
                    }
                    onUpdateSourceCode={project.setSourceCode}
                    onSelectLine={handleSelectLine}
                    comments={comments}
                    hasActiveSourceEditor={hasActiveSourceEditor}
                    onRequestAddComment={handleRequestAddCommentFromUi}
                    onJumpToCommentThread={handleJumpToCommentThread}
                    terminal={terminal}
                    assistants={assistants}
                    terminalFontFamily={settings.editor.fontFamily}
                    terminalFontSize={settings.editor.fontSize}
                    onToggleTerminalDock={handleToggleTerminalDock}
                    onOpenAssistantSetup={handleOpenAssistantSetup}
                  />
                </Panel>
                <PanelResizeHandle className="resize-handle" />
              </>
            )}

            {/* Monaco Editor Panel */}
            <Panel
              id="editor"
              order={2}
              defaultSize={editorPanelSize}
              minSize={18}
            >
              <WorkspaceTabs
                tabs={project.tabs}
                activeTabId={project.activeTabId}
                projectRoot={project.projectRoot}
                sourceCode={project.sourceCode}
                onChange={project.setSourceCode}
                onActivate={project.activateTab}
                onPromote={project.promoteTab}
                onClose={project.closeTabs}
                onPin={project.togglePin}
                errors={compiler.errors}
                warnings={compiler.warnings}
                jumpRequest={jumpRequest}
                engine={project.engine}
                activeFilePath={project.activeFilePath}
                readOnly={project.worktreeUpdateBusy}
                isScratchpad={isScratchpad}
                canAddPackages={canAddWritingPackages}
                onWritingBridgeChange={handleWritingBridgeChange}
                onAutomationBridgeChange={handleAutomationEditorBridgeChange}
                getDocumentRevision={project.getDocumentRevision}
                wordWrap={settings.editor.wordWrap}
                cursorBlinking={settings.editor.cursorBlinking}
                cursorStyle={settings.editor.cursorStyle}
                fontFamily={settings.editor.fontFamily}
                fontSize={settings.editor.fontSize}
                lineHeight={settings.editor.lineHeight}
                letterSpacing={settings.editor.letterSpacing}
                fontLigatures={settings.editor.fontLigatures}
                fontWeight={settings.editor.fontWeight}
                tabSize={settings.editor.tabSize}
                lineNumbers={settings.editor.lineNumbers}
                minimap={settings.editor.minimap}
                renderWhitespace={settings.editor.renderWhitespace}
                bracketPairColorization={settings.editor.bracketPairColorization}
                autoClosingBrackets={settings.editor.autoClosingBrackets}
                smoothScrolling={settings.editor.smoothScrolling}
                cursorSmoothCaretAnimation={settings.editor.cursorSmoothCaretAnimation}
                keymaps={settings.keymaps}
                commentThreads={activeFileComments}
                activeCommentThreadId={comments.activeThreadId}
                onRequestAddComment={handleRequestAddCommentFromEditor}
                onSelectCommentThread={handleSelectCommentThreadFromEditor}
              />
            </Panel>

            <PanelResizeHandle className="resize-handle" />

            {/* PDF & Diagnostics Preview Panel */}
            <Panel
              id="pdf"
              order={3}
              defaultSize={pdfPanelSize}
              minSize={18}
            >
              <PdfView
                pdfBytes={compiler.pdfBytes}
                sourceMap={compiler.sourceMap}
                zoom={compiler.zoom}
                onZoomChange={compiler.setZoom}
                onAutoFitZoom={compiler.applyAutoFitZoom}
                onZoomIn={compiler.handleZoomIn}
                onZoomOut={compiler.handleZoomOut}
                onZoomReset={compiler.handleZoomReset}
                onFitWidth={compiler.handleFitWidth}
                isCompiling={compiler.isCompiling}
                compilationStatus={compiler.compilationStatus}
                errors={compiler.errors}
                warnings={compiler.warnings}
                rawLog={compiler.rawLog}
                activeTab={compiler.activeTab}
                onTabChange={compiler.setActiveTab}
                onRetryCompile={handleCompileCurrent}
                onDownloadAndCompile={() => { void handleDownloadAndCompile(); }}
                hasMissingResources={projectResources.recoveryPaths.length > 0}
                onSelectLine={handleSelectLine}
                engine={project.engine}
                keymaps={settings.keymaps}
              />
            </Panel>
          </PanelGroup>
        );

        return (
          <main className="workspace-container">
            {/* Workspace Left Activity Icon Bar */}
            {project.projectRoot && (
              <SidebarActivityBar
                topTools={sidebar.state.topTools}
                bottomTools={sidebar.state.bottomTools}
                activeTopTool={sidebar.state.activeTopTool}
                activeBottomTool={sidebar.state.activeBottomTool}
                onToggleTool={handleActivityBarToggleTool}
                onMoveTool={sidebar.moveTool}
                onResetToDefaults={sidebar.resetToDefaults}
                isOpen={sidebar.state.isOpen}
                commentsOpenCount={comments.openCount}
                terminalRunningCount={terminal.runningCount}
              />
            )}

            <PanelGroup
              key="workspace-vertical-dock"
              direction="vertical"
              className="workspace-panel-group"
            >
              <Panel
                id="workspace-main"
                order={1}
                defaultSize={isTerminalBottom ? 100 - terminal.layout.bottomSize : 100}
                minSize={30}
              >
                {horizontalPanelGroup}
              </Panel>
              {isTerminalBottom && (
                <>
                  <PanelResizeHandle className="resize-handle-horizontal" />
                  <Panel
                    id="terminal-bottom"
                    order={2}
                    defaultSize={terminal.layout.bottomSize}
                    minSize={18}
                    maxSize={60}
                    onResize={(size) => terminal.setPanelSize('bottom', Math.round(size))}
                  >
                    <TerminalPanel
                      terminal={terminal}
                      assistants={assistants}
                      projectRoot={project.projectRoot}
                      fontFamily={settings.editor.fontFamily}
                      fontSize={settings.editor.fontSize}
                      onToggleDock={handleToggleTerminalDock}
                      onOpenSetupModal={handleOpenAssistantSetup}
                    />
                  </Panel>
                </>
              )}
            </PanelGroup>
          </main>
        );
      })()}

      {/* New Project Assistant Modal */}
      <NewProjectModal
        isOpen={isNewProjectModalOpen}
        onClose={() => setIsNewProjectModalOpen(false)}
        onCreateProject={project.createProject}
        onImportZipProject={project.importZip}
        initialTab={newProjectModalInitialTab}
      />

      <CloneRepositoryModal
        isOpen={isCloneRepositoryModalOpen}
        running={cloneOperation.running}
        progress={cloneOperation.progress}
        error={cloneOperation.error}
        onClose={() => { if (!cloneOperation.running) setIsCloneRepositoryModalOpen(false); }}
        onOpenExisting={path => project.openFolder(path)}
        onClone={cloneRepository}
      />

      <UpdateModal
        isOpen={updateNotifier.isModalOpen}
        isChecking={updateNotifier.isChecking}
        updateResult={updateNotifier.updateResult}
        checkError={updateNotifier.checkError}
        canAutoInstall={updateNotifier.canAutoInstall}
        installPhase={updateNotifier.installPhase}
        downloadProgress={updateNotifier.downloadProgress}
        installError={updateNotifier.installError}
        onCheckAgain={() => { void updateNotifier.checkForUpdates({ silent: false }); }}
        onInstallUpdate={() => { void updateNotifier.installUpdate(); }}
        onRestartApp={() => { void updateNotifier.restartApp(); }}
        onClose={updateNotifier.closeModal}
      />

      <SettingsModal
        isOpen={isSettingsModalOpen}
        initialTab={settingsModalInitialTab}
        onClose={handleCloseSettingsModal}
        resources={viewMode === 'editor' ? projectResources : undefined}
        pandoc={pandoc}
        projectName={projectResources.activeWorkspaceLabel?.projectName ?? project.projectName}
        engine={project.engine}
        onRecompile={() => { void compileLiveWorkspace(undefined, { allowResourceDownload: true }); }}
        onSelectLine={(line, file) => { void handleSelectLine(line, file); }}
        updateNotifier={{
          isChecking: updateNotifier.isChecking,
          updateResult: updateNotifier.updateResult,
          checkError: updateNotifier.checkError,
          onCheckForUpdates: () => { void updateNotifier.checkForUpdates({ silent: false }); },
          onOpenUpdateModal: updateNotifier.openModal,
        }}
      />

      <AssistantSetupModal
        isOpen={isAssistantSetupOpen}
        initialAssistantId={assistantSetupInitialId}
        projectRoot={project.projectRoot}
        assistants={assistants}
        onClose={() => setIsAssistantSetupOpen(false)}
        onLaunchAssistant={handleLaunchAssistantFromModal}
      />

      <AppTooltipLayer />
      <Toaster position="bottom-center" closeButton theme={theme === 'light' ? 'light' : 'dark'} />
    </div>
  );
};

export default App;
