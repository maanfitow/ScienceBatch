import React, { useState, useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { invoke } from '@tauri-apps/api/core';
import {
  FolderPlus,
  FolderOpen,
  Save,
  Download,
  X,
  XSquare,
  Play,
  Square,
  Eye,
  AlertTriangle,
  Sidebar,
  ZoomIn,
  ZoomOut,
  RotateCcw,
  Maximize2,
  ExternalLink,
  ChevronRight,
  Check,
  Archive,
  FileText,
  FileCode,
  FileUp,
  Package,
  History,
  GitBranch,
  Undo2,
  Redo2,
  Scissors,
  Copy,
  ClipboardPaste,
  Search,
  FolderSearch,
  MessageSquareCode,
  MessageSquareText,
  MessageSquarePlus,
  ListTree,
  WrapText,
  Terminal,
  RefreshCw,
  SlidersHorizontal,
  Settings,
  FileOutput,
  Wrench,
  Sparkles,
} from 'lucide-react';
import { RecentProject } from '../types';
import { DEFAULT_KEYMAPS, formatBindingForDisplay } from '../settings/keymaps';
import { DEFAULT_UI_ZOOM_PERCENT, type KeymapSettings } from '../types/settings';
import type { PandocModel } from '../hooks/usePandoc';

export type EditorMenuAction = 'cut' | 'copy' | 'paste' | 'comment' | 'commandPalette';

interface MenuBarProps {
  onNewProject: () => void;
  onOpenFolder: () => void;
  onImportZip: () => void;
  onCloneRepository?: () => void;
  onSaveFile: () => void;
  compileOnSave?: boolean;
  onImportFiles?: () => void;
  onExportPdf: () => void;
  onExportZip: () => void;
  onCloseTab?: () => void;
  onCloseUnpinnedTabs?: () => void;
  onCloseProject: () => void;
  onCompile: () => void;
  onOpenProjectResources: () => void;
  onCancelCompile?: () => void;
  isCompiling: boolean;
  activeTab: 'preview' | 'diagnostics';
  onTabChange: (tab: 'preview' | 'diagnostics') => void;
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  onToggleSearch?: () => void;
  onToggleComments?: () => void;
  onAddComment?: () => void;
  onToggleOutline?: () => void;
  engine: 'latex' | 'typst';
  onSwitchEngine: (engine: 'latex' | 'typst') => void;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onZoomReset: () => void;
  onFitWidth?: () => void;
  uiZoomPercent?: number;
  onUiZoomIn?: () => void;
  onUiZoomOut?: () => void;
  onUiZoomReset?: () => void;
  wordWrap?: boolean;
  onToggleWordWrap?: () => void;
  onOpenSettings?: () => void;
  keymaps?: KeymapSettings;
  recentProjects: RecentProject[];
  onOpenRecentProject: (path: string) => void;
  hasOpenProject: boolean;
  hasProjectFolder?: boolean;
  hasPdf?: boolean;
  hasActiveSourceEditor?: boolean;
  onUndo?: () => void;
  onRedo?: () => void;
  onFindReplace?: () => void;
  onEditorAction?: (action: EditorMenuAction) => void;
  onCheckForUpdates?: () => void;
  isCheckingForUpdates?: boolean;
  pandoc?: PandocModel;
  onExportDocx?: () => void;
  onOpenWordExportSetup?: () => void;
  terminalOpen?: boolean;
  onToggleTerminal?: () => void;
  onOpenAssistantWizard?: () => void;
}

export const MenuBar: React.FC<MenuBarProps> = ({
  onNewProject,
  onOpenFolder,
  onImportZip,
  onCloneRepository,
  onSaveFile,
  compileOnSave = false,
  onImportFiles,
  onExportPdf,
  onExportZip,
  onCloseTab,
  onCloseUnpinnedTabs,
  onCloseProject,
  onCompile,
  onOpenProjectResources,
  onCancelCompile,
  isCompiling,
  activeTab,
  onTabChange,
  sidebarOpen,
  onToggleSidebar,
  onToggleSearch,
  onToggleComments,
  onAddComment,
  onToggleOutline,
  engine,
  onSwitchEngine,
  onZoomIn,
  onZoomOut,
  onZoomReset,
  onFitWidth,
  uiZoomPercent = DEFAULT_UI_ZOOM_PERCENT,
  onUiZoomIn,
  onUiZoomOut,
  onUiZoomReset,
  wordWrap = true,
  onToggleWordWrap,
  onOpenSettings,
  keymaps = DEFAULT_KEYMAPS,
  recentProjects,
  onOpenRecentProject,
  hasOpenProject,
  hasProjectFolder,
  hasPdf,
  hasActiveSourceEditor,
  onUndo,
  onRedo,
  onFindReplace,
  onEditorAction,
  onCheckForUpdates,
  isCheckingForUpdates = false,
  pandoc,
  onExportDocx,
  onOpenWordExportSetup,
  terminalOpen = false,
  onToggleTerminal,
  onOpenAssistantWizard,
}) => {
  const { t } = useTranslation(['menu', 'common']);
  const resolvedHasProjectFolder = hasProjectFolder ?? hasOpenProject;
  const resolvedHasPdf = hasPdf ?? true;
  const resolvedHasActiveSourceEditor = hasActiveSourceEditor ?? hasOpenProject;
  const [activeMenu, setActiveMenu] = useState<string | null>(null);
  const [showRecentSubmenu, setShowRecentSubmenu] = useState<boolean>(false);
  const [showExportSubmenu, setShowExportSubmenu] = useState<boolean>(false);
  const [showPdfZoomSubmenu, setShowPdfZoomSubmenu] = useState<boolean>(false);
  const menuBarRef = useRef<HTMLDivElement>(null);

  const closeAllSubmenus = () => {
    setShowRecentSubmenu(false);
    setShowExportSubmenu(false);
    setShowPdfZoomSubmenu(false);
  };

  // Close menus on click outside or Escape
  useEffect(() => {
    const handleClickOutside = (e: MouseEvent) => {
      if (menuBarRef.current && !menuBarRef.current.contains(e.target as Node)) {
        setActiveMenu(null);
        closeAllSubmenus();
      }
    };
    const handleEscape = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && activeMenu !== null) {
        e.preventDefault();
        setActiveMenu(null);
        closeAllSubmenus();
      }
    };
    document.addEventListener('mousedown', handleClickOutside);
    document.addEventListener('keydown', handleEscape);
    return () => {
      document.removeEventListener('mousedown', handleClickOutside);
      document.removeEventListener('keydown', handleEscape);
    };
  }, [activeMenu]);

  useEffect(() => {
    if (showExportSubmenu) {
      void pandoc?.ensureChecked();
    }
  }, [showExportSubmenu, pandoc?.ensureChecked]);

  const MENU_ORDER = ['file', 'edit', 'view', 'tools', 'help'] as const;

  const handleMenuBarKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (!activeMenu) return;
    const currentIndex = MENU_ORDER.indexOf(activeMenu as (typeof MENU_ORDER)[number]);
    if (e.key === 'ArrowRight' && currentIndex >= 0) {
      e.preventDefault();
      const nextMenu = MENU_ORDER[(currentIndex + 1) % MENU_ORDER.length];
      setActiveMenu(nextMenu);
      closeAllSubmenus();
    } else if (e.key === 'ArrowLeft' && currentIndex >= 0) {
      e.preventDefault();
      const prevMenu = MENU_ORDER[(currentIndex - 1 + MENU_ORDER.length) % MENU_ORDER.length];
      setActiveMenu(prevMenu);
      closeAllSubmenus();
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      const dropdown = menuBarRef.current?.querySelector<HTMLElement>('.menu-dropdown');
      if (!dropdown) return;
      const items = Array.from(
        dropdown.querySelectorAll<HTMLElement>('button.menu-dropdown-item:not(:disabled)'),
      ).filter((el) => !el.closest('.menu-submenu'));
      if (items.length === 0) return;
      e.preventDefault();
      const activeIdx = items.indexOf(document.activeElement as HTMLElement);
      const nextIdx = e.key === 'ArrowDown'
        ? (activeIdx < 0 ? 0 : (activeIdx + 1) % items.length)
        : (activeIdx < 0 ? items.length - 1 : (activeIdx - 1 + items.length) % items.length);
      items[nextIdx]?.focus();
    }
  };

  const handleMenuToggle = (name: string) => {
    setActiveMenu((prev) => (prev === name ? null : name));
    closeAllSubmenus();
  };

  const handleMenuHover = (name: string) => {
    if (activeMenu !== null) {
      setActiveMenu(name);
      closeAllSubmenus();
    }
  };

  const closeMenu = () => {
    setActiveMenu(null);
    closeAllSubmenus();
  };

  const renderShortcut = (binding: string) => {
    const formatted = formatBindingForDisplay(binding);
    return formatted ? <span className="menu-shortcut">{formatted}</span> : null;
  };

  const openExternalUrl = async (url: string) => {
    try {
      await invoke('open_external_url', { url });
    } catch (err) {
      console.error('Failed to open external URL:', err);
    }
  };

  const handleSubmenuParentKeyDown = (
    e: React.KeyboardEvent<HTMLButtonElement>,
    isOpen: boolean,
    setOpen: React.Dispatch<React.SetStateAction<boolean>>,
  ) => {
    if (e.key === 'ArrowRight' || e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      e.stopPropagation();
      setOpen(true);
      const wrapper = e.currentTarget.parentElement;
      requestAnimationFrame(() => {
        wrapper?.querySelector<HTMLButtonElement>('.menu-submenu button.menu-dropdown-item:not(:disabled)')?.focus();
      });
    } else if (e.key === 'ArrowLeft' && isOpen) {
      e.preventDefault();
      e.stopPropagation();
      setOpen(false);
    }
  };

  const handleSubmenuKeyDown = (
    e: React.KeyboardEvent<HTMLDivElement>,
    setOpen: React.Dispatch<React.SetStateAction<boolean>>,
  ) => {
    if (e.key === 'ArrowLeft' || e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      setOpen(false);
      const parentBtn = e.currentTarget.parentElement?.querySelector<HTMLButtonElement>('.menu-dropdown-submenu-parent');
      parentBtn?.focus();
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      const items = Array.from(
        e.currentTarget.querySelectorAll<HTMLButtonElement>('button.menu-dropdown-item:not(:disabled)'),
      );
      if (items.length === 0) return;
      e.preventDefault();
      e.stopPropagation();
      const activeIdx = items.indexOf(document.activeElement as HTMLButtonElement);
      const nextIdx = e.key === 'ArrowDown'
        ? (activeIdx < 0 ? 0 : (activeIdx + 1) % items.length)
        : (activeIdx < 0 ? items.length - 1 : (activeIdx - 1 + items.length) % items.length);
      items[nextIdx]?.focus();
    }
  };

  return (
    <div className="menu-bar-container" ref={menuBarRef} onKeyDown={handleMenuBarKeyDown}>
      {/* File Menu */}
      <div className="menu-item-wrapper">
        <button
          type="button"
          data-menu-id="file"
          className={`menu-button ${activeMenu === 'file' ? 'menu-button-active' : ''}`}
          onClick={() => handleMenuToggle('file')}
          onMouseEnter={() => handleMenuHover('file')}
        >
          {t('menu:topLevel.file')}
        </button>

        {activeMenu === 'file' && (
          <div className="menu-dropdown" role="menu">
            <button type="button" className="menu-dropdown-item" onClick={() => { onNewProject(); closeMenu(); }}>
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <FolderPlus size={14} />
                </span>
                <span>{t('menu:file.newProject')}</span>
              </div>
              {renderShortcut(keymaps['file.newProject'])}
            </button>

            <button type="button" className="menu-dropdown-item" onClick={() => { onOpenFolder(); closeMenu(); }}>
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <FolderOpen size={14} />
                </span>
                <span>{t('menu:file.openFolder')}</span>
              </div>
              {renderShortcut(keymaps['file.openFolder'])}
            </button>

            <button type="button" className="menu-dropdown-item" onClick={() => { onImportZip(); closeMenu(); }}>
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <Archive size={14} />
                </span>
                <span>{t('menu:file.importZip')}</span>
              </div>
              {renderShortcut(keymaps['file.importZip'])}
            </button>

            <button
              type="button"
              className="menu-dropdown-item"
              disabled={!onCloneRepository}
              onClick={() => { onCloneRepository?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <GitBranch size={14} />
                </span>
                <span>{t('menu:file.cloneRepository')}</span>
              </div>
            </button>

            {/* Recent Projects Submenu */}
            <div
              className="menu-submenu-wrapper"
              onMouseEnter={() => setShowRecentSubmenu(true)}
              onMouseLeave={() => setShowRecentSubmenu(false)}
            >
              <button
                type="button"
                className={`menu-dropdown-item menu-dropdown-submenu-parent${showRecentSubmenu ? ' is-submenu-open' : ''}`}
                aria-haspopup="menu"
                aria-expanded={showRecentSubmenu}
                onClick={() => setShowRecentSubmenu((prev) => !prev)}
                onKeyDown={(e) => handleSubmenuParentKeyDown(e, showRecentSubmenu, setShowRecentSubmenu)}
              >
                <div className="menu-item-left">
                  <span className="menu-item-icon" aria-hidden="true">
                    <History size={14} />
                  </span>
                  <span>{t('menu:file.openRecent')}</span>
                </div>
                <ChevronRight size={13} />
              </button>

              {showRecentSubmenu && (
                <div
                  className="menu-submenu"
                  role="menu"
                  onKeyDown={(e) => handleSubmenuKeyDown(e, setShowRecentSubmenu)}
                >
                  {recentProjects.length > 0 ? (
                    recentProjects.slice(0, 6).map((proj) => (
                      <button
                        type="button"
                        key={proj.path}
                        className="menu-dropdown-item"
                        onClick={() => { onOpenRecentProject(proj.path); closeMenu(); }}
                      >
                        <div className="menu-item-left">
                          <span className="recent-proj-badge">{proj.engine.toUpperCase()}</span>
                          <span className="menu-recent-name">{proj.name}</span>
                        </div>
                      </button>
                    ))
                  ) : (
                    <div className="menu-dropdown-item menu-item-disabled">
                      <span>{t('menu:file.noRecentProjects')}</span>
                    </div>
                  )}
                </div>
              )}
            </div>

            {hasOpenProject && (
              <>
                <div className="menu-divider" />

                <button type="button" className="menu-dropdown-item" onClick={() => { onSaveFile(); closeMenu(); }}>
                  <div className="menu-item-left">
                    <span className="menu-item-icon" aria-hidden="true">
                      <Save size={14} />
                    </span>
                    <span>{t(compileOnSave ? 'menu:file.saveAndCompile' : 'menu:file.save')}</span>
                  </div>
                  {renderShortcut(keymaps['file.save'])}
                </button>

                {resolvedHasProjectFolder && (
                  <button
                    type="button"
                    className="menu-dropdown-item"
                    disabled={!onImportFiles}
                    onClick={() => { onImportFiles?.(); closeMenu(); }}
                  >
                    <div className="menu-item-left">
                      <span className="menu-item-icon" aria-hidden="true">
                        <FileUp size={14} />
                      </span>
                      <span>{t('menu:file.importFiles')}</span>
                    </div>
                  </button>
                )}

                {/* Export Document Submenu */}
                <div
                  className="menu-submenu-wrapper"
                  onMouseEnter={() => setShowExportSubmenu(true)}
                  onMouseLeave={() => setShowExportSubmenu(false)}
                >
                  <button
                    type="button"
                    className={`menu-dropdown-item menu-dropdown-submenu-parent${showExportSubmenu ? ' is-submenu-open' : ''}`}
                    aria-haspopup="menu"
                    aria-expanded={showExportSubmenu}
                    onClick={() => setShowExportSubmenu((prev) => !prev)}
                    onKeyDown={(e) => handleSubmenuParentKeyDown(e, showExportSubmenu, setShowExportSubmenu)}
                  >
                    <div className="menu-item-left">
                      <span className="menu-item-icon" aria-hidden="true">
                        <Download size={14} />
                      </span>
                      <span>{t('menu:file.exportDocument')}</span>
                    </div>
                    <ChevronRight size={13} />
                  </button>

                  {showExportSubmenu && (
                    <div
                      className="menu-submenu"
                      role="menu"
                      onKeyDown={(e) => handleSubmenuKeyDown(e, setShowExportSubmenu)}
                    >
                      <button
                        type="button"
                        className="menu-dropdown-item"
                        disabled={!resolvedHasPdf}
                        title={
                          resolvedHasPdf
                            ? t('menu:file.exportPdfTooltipReady')
                            : t('menu:file.exportPdfTooltipDisabled')
                        }
                        onClick={() => { onExportPdf(); closeMenu(); }}
                      >
                        <div className="menu-item-left">
                          <span className="menu-item-icon" aria-hidden="true">
                            <FileText size={14} className="icon-latex" />
                          </span>
                          <span>{t('menu:file.exportPdf')}</span>
                        </div>
                      </button>

                      {pandoc?.status?.available && onExportDocx && (
                        <div className="export-docx-menu-item-wrap is-menubar">
                          <div id="menubar-docx-beta-hint" className="export-docx-hint-popover" role="tooltip">
                            <div className="export-docx-hint-header">
                              <span className="export-beta-badge">{t('menu:file.exportDocxBadge')}</span>
                              <strong>{t('menu:file.exportDocxComparisonTitle')}</strong>
                            </div>
                            <p className="export-docx-hint-body">{t('menu:file.exportDocxComparisonBody')}</p>
                            {!resolvedHasPdf && (
                              <p className="export-docx-hint-req">{t('menu:file.exportDocxTooltipDisabled')}</p>
                            )}
                          </div>
                          <button
                            type="button"
                            className="menu-dropdown-item"
                            disabled={!resolvedHasPdf}
                            aria-describedby="menubar-docx-beta-hint"
                            onClick={() => { if (resolvedHasPdf) { onExportDocx(); closeMenu(); } }}
                          >
                            <div className="menu-item-left">
                              <span className="menu-item-icon" aria-hidden="true">
                                <FileOutput size={14} className="icon-docx" />
                              </span>
                              <span>{t('menu:file.exportDocx')}</span>
                            </div>
                            <span className="export-beta-badge">{t('menu:file.exportDocxBadge')}</span>
                          </button>
                        </div>
                      )}

                      <button type="button" className="menu-dropdown-item" onClick={() => { onExportZip(); closeMenu(); }}>
                        <div className="menu-item-left">
                          <span className="menu-item-icon" aria-hidden="true">
                            <Archive size={14} className="icon-archive" />
                          </span>
                          <span>{t('menu:file.exportZip')}</span>
                        </div>
                      </button>

                      {pandoc && !pandoc.status?.available ? (
                        <>
                          <div className="menu-divider" />
                          <button
                            type="button"
                            className="menu-dropdown-item"
                            title={
                              pandoc.status?.detectedUnsupportedVersion
                                ? t('menu:file.enableWordExportUnsupportedTooltip', {
                                    version: pandoc.status.detectedUnsupportedVersion,
                                    minimum: pandoc.status.minimumVersion,
                                  })
                                : t('menu:file.enableWordExportTooltip')
                            }
                            onClick={() => { onOpenWordExportSetup?.(); closeMenu(); }}
                          >
                            <div className="menu-item-left">
                              <span className="menu-item-icon" aria-hidden="true">
                                <Wrench size={14} />
                              </span>
                              <span>{t('menu:file.enableWordExport')}</span>
                            </div>
                          </button>
                        </>
                      ) : null}
                    </div>
                  )}
                </div>

                <div className="menu-divider" />

                <button
                  type="button"
                  className="menu-dropdown-item"
                  disabled={!onCloseTab}
                  onClick={() => { onCloseTab?.(); closeMenu(); }}
                >
                  <div className="menu-item-left">
                    <span className="menu-item-icon" aria-hidden="true">
                      <X size={14} />
                    </span>
                    <span>{t('menu:file.closeTab')}</span>
                  </div>
                  {renderShortcut(keymaps['file.closeTab'])}
                </button>

                <button
                  type="button"
                  className="menu-dropdown-item"
                  disabled={!onCloseUnpinnedTabs}
                  onClick={() => { onCloseUnpinnedTabs?.(); closeMenu(); }}
                >
                  <div className="menu-item-left">
                    <span className="menu-item-icon" aria-hidden="true">
                      <XSquare size={14} />
                    </span>
                    <span>{t('menu:file.closeAllUnpinned')}</span>
                  </div>
                  {renderShortcut(keymaps['file.closeAllUnpinned'])}
                </button>

                <button type="button" className="menu-dropdown-item" onClick={() => { onCloseProject(); closeMenu(); }}>
                  <div className="menu-item-left">
                    <span className="menu-item-icon" aria-hidden="true">
                      <XSquare size={14} />
                    </span>
                    <span>{t('menu:file.closeProject')}</span>
                  </div>
                </button>
              </>
            )}
          </div>
        )}
      </div>

      {/* Edit Menu */}
      <div className="menu-item-wrapper">
        <button
          type="button"
          data-menu-id="edit"
          className={`menu-button ${activeMenu === 'edit' ? 'menu-button-active' : ''}`}
          onClick={() => handleMenuToggle('edit')}
          onMouseEnter={() => handleMenuHover('edit')}
        >
          {t('menu:topLevel.edit')}
        </button>

        {activeMenu === 'edit' && (
          <div className="menu-dropdown" role="menu">
            <button
              type="button"
              className="menu-dropdown-item"
              aria-label={t('menu:edit.undo')}
              disabled={!resolvedHasActiveSourceEditor}
              onClick={() => { onUndo?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <Undo2 size={14} />
                </span>
                <span>{t('menu:edit.undo')}</span>
              </div>
              {renderShortcut('Ctrl+Z')}
            </button>
            <button
              type="button"
              className="menu-dropdown-item"
              aria-label={t('menu:edit.redo')}
              disabled={!resolvedHasActiveSourceEditor}
              onClick={() => { onRedo?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <Redo2 size={14} />
                </span>
                <span>{t('menu:edit.redo')}</span>
              </div>
              {renderShortcut('Ctrl+Y')}
            </button>
            <div className="menu-divider" />
            <button
              type="button"
              className="menu-dropdown-item"
              disabled={!resolvedHasActiveSourceEditor}
              onClick={() => { onEditorAction?.('cut'); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <Scissors size={14} />
                </span>
                <span>{t('menu:edit.cut')}</span>
              </div>
              {renderShortcut('Ctrl+X')}
            </button>
            <button
              type="button"
              className="menu-dropdown-item"
              disabled={!resolvedHasActiveSourceEditor}
              onClick={() => { onEditorAction?.('copy'); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <Copy size={14} />
                </span>
                <span>{t('menu:edit.copy')}</span>
              </div>
              {renderShortcut('Ctrl+C')}
            </button>
            <button
              type="button"
              className="menu-dropdown-item"
              disabled={!resolvedHasActiveSourceEditor}
              onClick={() => { onEditorAction?.('paste'); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <ClipboardPaste size={14} />
                </span>
                <span>{t('menu:edit.paste')}</span>
              </div>
              {renderShortcut('Ctrl+V')}
            </button>
            <div className="menu-divider" />
            <button
              type="button"
              className="menu-dropdown-item"
              disabled={!resolvedHasActiveSourceEditor}
              onClick={() => { onFindReplace?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <Search size={14} />
                </span>
                <span>{t('menu:edit.findReplace')}</span>
              </div>
              {renderShortcut('Ctrl+F')}
            </button>
            <button
              type="button"
              className="menu-dropdown-item"
              disabled={!resolvedHasProjectFolder}
              onClick={() => { onToggleSearch?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <FolderSearch size={14} />
                </span>
                <span>{t('menu:edit.findInFiles')}</span>
              </div>
              {renderShortcut(keymaps['view.searchInFiles'])}
            </button>
            <button
              type="button"
              className="menu-dropdown-item"
              disabled={!resolvedHasActiveSourceEditor}
              onClick={() => { onEditorAction?.('comment'); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <MessageSquareCode size={14} />
                </span>
                <span>{t('menu:edit.toggleLineComment')}</span>
              </div>
              {renderShortcut('Ctrl+/')}
            </button>
          </div>
        )}
      </div>

      {/* View Menu */}
      <div className="menu-item-wrapper">
        <button
          type="button"
          data-menu-id="view"
          className={`menu-button ${activeMenu === 'view' ? 'menu-button-active' : ''}`}
          onClick={() => handleMenuToggle('view')}
          onMouseEnter={() => handleMenuHover('view')}
        >
          {t('menu:topLevel.view')}
        </button>

        {activeMenu === 'view' && (
          <div className="menu-dropdown" role="menu">
            <button
              type="button"
              className={`menu-dropdown-item ${resolvedHasProjectFolder && sidebarOpen ? 'menu-dropdown-item-checked' : ''}`}
              disabled={!resolvedHasProjectFolder}
              onClick={() => { onToggleSidebar(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <Sidebar size={14} />
                </span>
                <span>{t('menu:view.toggleSidebar')}</span>
              </div>
              <div className="menu-item-right">
                {renderShortcut(keymaps['view.toggleSidebar'])}
                {resolvedHasProjectFolder && sidebarOpen && <Check size={14} className="menu-check-icon" />}
              </div>
            </button>

            <button
              type="button"
              className={`menu-dropdown-item ${hasOpenProject && terminalOpen ? 'menu-dropdown-item-checked' : ''}`}
              disabled={!hasOpenProject || !onToggleTerminal}
              onClick={() => { onToggleTerminal?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <Terminal size={14} />
                </span>
                <span>{t('menu:view.toggleTerminal')}</span>
              </div>
              <div className="menu-item-right">
                {renderShortcut(keymaps['view.toggleTerminal'])}
                {hasOpenProject && terminalOpen && <Check size={14} className="menu-check-icon" />}
              </div>
            </button>

            <button
              type="button"
              className="menu-dropdown-item"
              disabled={!resolvedHasProjectFolder}
              onClick={() => { onToggleSearch?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <FolderSearch size={14} />
                </span>
                <span>{t('menu:view.searchInFiles')}</span>
              </div>
              {renderShortcut(keymaps['view.searchInFiles'])}
            </button>

            <button
              type="button"
              className="menu-dropdown-item"
              disabled={!resolvedHasProjectFolder}
              onClick={() => { onToggleOutline?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <ListTree size={14} />
                </span>
                <span>{t('menu:view.outline')}</span>
              </div>
              {renderShortcut(keymaps['view.focusOutline'])}
            </button>

            <button
              type="button"
              className="menu-dropdown-item"
              disabled={!resolvedHasProjectFolder}
              onClick={() => { onToggleComments?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <MessageSquareText size={14} />
                </span>
                <span>{t('menu:view.comments')}</span>
              </div>
            </button>

            <button
              type="button"
              className="menu-dropdown-item"
              disabled={!resolvedHasProjectFolder || !resolvedHasActiveSourceEditor}
              onClick={() => { onAddComment?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <MessageSquarePlus size={14} />
                </span>
                <span>{t('menu:view.addComment')}</span>
              </div>
              {renderShortcut(keymaps['review.addComment'])}
            </button>

            <div className="menu-divider" />

            <button
              type="button"
              className={`menu-dropdown-item ${hasOpenProject && activeTab === 'preview' ? 'menu-dropdown-item-checked' : ''}`}
              disabled={!hasOpenProject}
              onClick={() => { onTabChange('preview'); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <Eye size={14} />
                </span>
                <span>{t('menu:view.pdfPreview')}</span>
              </div>
              {hasOpenProject && activeTab === 'preview' && <Check size={14} className="menu-check-icon" />}
            </button>

            <button
              type="button"
              className={`menu-dropdown-item ${hasOpenProject && activeTab === 'diagnostics' ? 'menu-dropdown-item-checked' : ''}`}
              disabled={!hasOpenProject}
              onClick={() => { onTabChange('diagnostics'); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <AlertTriangle size={14} />
                </span>
                <span>{t('menu:view.logsDiagnostics')}</span>
              </div>
              {hasOpenProject && activeTab === 'diagnostics' && <Check size={14} className="menu-check-icon" />}
            </button>

            <div className="menu-divider" />

            {/* PDF Zoom Submenu */}
            <div
              className="menu-submenu-wrapper"
              onMouseEnter={() => setShowPdfZoomSubmenu(true)}
              onMouseLeave={() => setShowPdfZoomSubmenu(false)}
            >
              <button
                type="button"
                className={`menu-dropdown-item menu-dropdown-submenu-parent${showPdfZoomSubmenu ? ' is-submenu-open' : ''}`}
                aria-haspopup="menu"
                aria-expanded={showPdfZoomSubmenu}
                onClick={() => setShowPdfZoomSubmenu((prev) => !prev)}
                onKeyDown={(e) => handleSubmenuParentKeyDown(e, showPdfZoomSubmenu, setShowPdfZoomSubmenu)}
              >
                <div className="menu-item-left">
                  <span className="menu-item-icon" aria-hidden="true">
                    <ZoomIn size={14} />
                  </span>
                  <span>{t('menu:view.pdfZoom')}</span>
                </div>
                <ChevronRight size={13} />
              </button>

              {showPdfZoomSubmenu && (
                <div
                  className="menu-submenu"
                  role="menu"
                  onKeyDown={(e) => handleSubmenuKeyDown(e, setShowPdfZoomSubmenu)}
                >
                  <button
                    type="button"
                    className="menu-dropdown-item"
                    disabled={!hasOpenProject || !resolvedHasPdf}
                    onClick={() => { onZoomIn(); closeMenu(); }}
                  >
                    <div className="menu-item-left">
                      <span className="menu-item-icon" aria-hidden="true">
                        <ZoomIn size={14} />
                      </span>
                      <span>{t('menu:view.pdfZoomIn')}</span>
                    </div>
                    {renderShortcut(keymaps['pdf.zoomIn'])}
                  </button>
                  <button
                    type="button"
                    className="menu-dropdown-item"
                    disabled={!hasOpenProject || !resolvedHasPdf}
                    onClick={() => { onZoomOut(); closeMenu(); }}
                  >
                    <div className="menu-item-left">
                      <span className="menu-item-icon" aria-hidden="true">
                        <ZoomOut size={14} />
                      </span>
                      <span>{t('menu:view.pdfZoomOut')}</span>
                    </div>
                    {renderShortcut(keymaps['pdf.zoomOut'])}
                  </button>
                  <button
                    type="button"
                    className="menu-dropdown-item"
                    disabled={!hasOpenProject || !resolvedHasPdf}
                    onClick={() => { onFitWidth?.(); closeMenu(); }}
                  >
                    <div className="menu-item-left">
                      <span className="menu-item-icon" aria-hidden="true">
                        <Maximize2 size={14} />
                      </span>
                      <span>{t('menu:view.fitPdfWidth')}</span>
                    </div>
                  </button>
                  <button
                    type="button"
                    className="menu-dropdown-item"
                    disabled={!hasOpenProject || !resolvedHasPdf}
                    onClick={() => { onZoomReset(); closeMenu(); }}
                  >
                    <div className="menu-item-left">
                      <span className="menu-item-icon" aria-hidden="true">
                        <RotateCcw size={14} />
                      </span>
                      <span>{t('menu:view.resetPdfZoom')}</span>
                    </div>
                    {renderShortcut(keymaps['pdf.zoomReset'])}
                  </button>
                </div>
              )}
            </div>

            <div className="menu-divider" />

            <div className="menu-section-label">{t('menu:view.uiZoom', { percent: uiZoomPercent })}</div>
            <button
              type="button"
              className="menu-dropdown-item"
              onClick={() => { onUiZoomIn?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <ZoomIn size={14} />
                </span>
                <span>{t('menu:view.uiZoomIn')}</span>
              </div>
              {renderShortcut(keymaps['view.uiZoomIn'])}
            </button>
            <button
              type="button"
              className="menu-dropdown-item"
              onClick={() => { onUiZoomOut?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <ZoomOut size={14} />
                </span>
                <span>{t('menu:view.uiZoomOut')}</span>
              </div>
              {renderShortcut(keymaps['view.uiZoomOut'])}
            </button>
            <button
              type="button"
              className="menu-dropdown-item"
              onClick={() => { onUiZoomReset?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <RotateCcw size={14} />
                </span>
                <span>{t('menu:view.uiZoomReset')}</span>
              </div>
              {renderShortcut(keymaps['view.uiZoomReset'])}
            </button>

            <div className="menu-divider" />

            <button
              type="button"
              className={`menu-dropdown-item ${wordWrap ? 'menu-dropdown-item-checked' : ''}`}
              onClick={() => { onToggleWordWrap?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <WrapText size={14} />
                </span>
                <span>{t('menu:view.toggleWordWrap')}</span>
              </div>
              {wordWrap && <Check size={14} className="menu-check-icon" />}
            </button>

            <button
              type="button"
              className="menu-dropdown-item"
              onClick={() => { onOpenSettings?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <SlidersHorizontal size={14} />
                </span>
                <span>{t('menu:view.settings')}</span>
              </div>
              {renderShortcut(keymaps['view.openSettings'])}
            </button>

            <button
              type="button"
              className="menu-dropdown-item"
              disabled={!resolvedHasActiveSourceEditor}
              onClick={() => { onEditorAction?.('commandPalette'); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <Terminal size={14} />
                </span>
                <span>{t('menu:view.commandPalette')}</span>
              </div>
              {renderShortcut('F1')}
            </button>
          </div>
        )}
      </div>

      {/* Tools Menu */}
      <div className="menu-item-wrapper">
        <button
          type="button"
          data-menu-id="tools"
          className={`menu-button ${activeMenu === 'tools' ? 'menu-button-active' : ''}`}
          onClick={() => handleMenuToggle('tools')}
          onMouseEnter={() => handleMenuHover('tools')}
        >
          {t('menu:topLevel.tools')}
        </button>

        {activeMenu === 'tools' && (
          <div className="menu-dropdown" role="menu">
            {isCompiling ? (
              <button
                type="button"
                className="menu-dropdown-item menu-dropdown-item-danger"
                onClick={() => { onCancelCompile?.(); closeMenu(); }}
              >
                <div className="menu-item-left">
                  <span className="menu-item-icon" aria-hidden="true">
                    <Square size={14} fill="currentColor" />
                  </span>
                  <span>{t('menu:tools.stopCompilation')}</span>
                </div>
              </button>
            ) : (
              <button
                type="button"
                className="menu-dropdown-item"
                disabled={!hasOpenProject}
                onClick={() => { onCompile(); closeMenu(); }}
              >
                <div className="menu-item-left">
                  <span className="menu-item-icon" aria-hidden="true">
                    <Play size={14} fill="currentColor" />
                  </span>
                  <span>{t('menu:tools.compileDocument')}</span>
                </div>
                {renderShortcut(keymaps['file.compile'])}
              </button>
            )}

            {hasOpenProject && (
              <button type="button" className="menu-dropdown-item" onClick={() => { onOpenProjectResources(); closeMenu(); }}>
                <div className="menu-item-left">
                  <span className="menu-item-icon" aria-hidden="true">
                    <Package size={14} />
                  </span>
                  <span>{t('menu:tools.projectResources')}</span>
                </div>
              </button>
            )}

            <button
              type="button"
              className="menu-dropdown-item"
              disabled={!hasOpenProject || !onOpenAssistantWizard}
              onClick={() => { onOpenAssistantWizard?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <Sparkles size={14} />
                </span>
                <span>{t('menu:tools.configureAssistants')}</span>
              </div>
            </button>

            <div className="menu-divider" />

            <div className="menu-section-label">{t('menu:tools.activeEngineSection')}</div>
            <button
              type="button"
              className={`menu-dropdown-item ${engine === 'latex' ? 'menu-dropdown-item-checked' : ''}`}
              disabled={!hasOpenProject}
              onClick={() => { onSwitchEngine('latex'); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <FileText size={14} className="icon-latex" />
                </span>
                <span>{t('menu:tools.engineLatex')}</span>
              </div>
              {engine === 'latex' && <Check size={14} className="menu-check-icon" />}
            </button>
            <button
              type="button"
              className={`menu-dropdown-item ${engine === 'typst' ? 'menu-dropdown-item-checked' : ''}`}
              disabled={!hasOpenProject}
              onClick={() => { onSwitchEngine('typst'); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <FileCode size={14} className="icon-typst" />
                </span>
                <span>{t('menu:tools.engineTypst')}</span>
              </div>
              {engine === 'typst' && <Check size={14} className="menu-check-icon" />}
            </button>
          </div>
        )}
      </div>

      {/* Help Menu */}
      <div className="menu-item-wrapper">
        <button
          type="button"
          data-menu-id="help"
          className={`menu-button ${activeMenu === 'help' ? 'menu-button-active' : ''}`}
          onClick={() => handleMenuToggle('help')}
          onMouseEnter={() => handleMenuHover('help')}
        >
          {t('menu:topLevel.help')}
        </button>

        {activeMenu === 'help' && (
          <div className="menu-dropdown" role="menu">
            <button
              type="button"
              className="menu-dropdown-item"
              onClick={() => { void openExternalUrl('https://www.latex-project.org/help/documentation/'); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <ExternalLink size={14} />
                </span>
                <span>{t('menu:help.latexDocs')}</span>
              </div>
            </button>
            <button
              type="button"
              className="menu-dropdown-item"
              onClick={() => { void openExternalUrl('https://typst.app/docs'); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <ExternalLink size={14} />
                </span>
                <span>{t('menu:help.typstDocs')}</span>
              </div>
            </button>
            <div className="menu-divider" />
            <button
              type="button"
              className="menu-dropdown-item"
              disabled={!onCheckForUpdates}
              onClick={() => { onCheckForUpdates?.(); closeMenu(); }}
            >
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true">
                  <RefreshCw size={14} className={isCheckingForUpdates ? 'spin' : undefined} />
                </span>
                <span>{t('menu:help.checkUpdates')}</span>
              </div>
            </button>
            <div className="menu-divider" />
            <div className="menu-dropdown-item menu-item-disabled">
              <div className="menu-item-left">
                <span className="menu-item-icon" aria-hidden="true" />
                <span>{t('common:appVersion')}</span>
              </div>
            </div>
          </div>
        )}
      </div>

      <div className="menu-bar-spacer" />
      <button
        type="button"
        className="menu-button menu-bar-settings-btn"
        onClick={() => { closeMenu(); onOpenSettings?.(); }}
        title={t('menu:topLevel.settingsTooltip', { shortcut: formatBindingForDisplay(keymaps['view.openSettings']) })}
        aria-label={t('menu:topLevel.settingsAria')}
      >
        <Settings size={14} aria-hidden="true" />
      </button>
    </div>
  );
};
