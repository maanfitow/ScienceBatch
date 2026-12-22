import React, { useState, useEffect, useLayoutEffect, useRef } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { 
  Play, 
  Square,
  Loader2, 
  Download, 
  ZoomIn, 
  ZoomOut, 
  Maximize2, 
  FileText, 
  FileCode,
  CheckCircle2, 
  AlertCircle,
  Sidebar,
  RefreshCw,
  Archive,
  ChevronDown,
  FileOutput,
} from 'lucide-react';
import { DEFAULT_KEYMAPS, formatBindingForDisplay } from '../settings/keymaps';
import type { KeymapSettings } from '../types/settings';
import type { PandocModel } from '../hooks/usePandoc';
import { formatBytes } from './resourceUtils';

interface ToolbarProps {
  onCompile: () => void;
  onCancelCompile?: () => void;
  isCompiling: boolean;
  compilationStatus: 'idle' | 'compiling' | 'success' | 'error';
  statusMessage: string;
  zoom: number;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onZoomReset: () => void;
  onFitWidth: () => void;
  onDownloadPdf: () => void;
  onExportZip: () => void;
  hasPdf: boolean;
  engine: 'latex' | 'typst';
  onSwitchEngine: (engine: 'latex' | 'typst') => void;
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  hasOpenProject: boolean;
  compileOnSave?: boolean;
  onToggleCompileOnSave?: (enabled: boolean) => void;
  keymaps?: KeymapSettings;
  pandoc?: PandocModel;
  onExportDocx?: () => void;
  onOpenWordExportSetup?: () => void;
}

export const Toolbar: React.FC<ToolbarProps> = ({
  onCompile,
  onCancelCompile,
  isCompiling,
  compilationStatus,
  statusMessage,
  zoom,
  onZoomIn,
  onZoomOut,
  onZoomReset,
  onFitWidth,
  onDownloadPdf,
  onExportZip,
  hasPdf,
  engine,
  onSwitchEngine,
  sidebarOpen,
  onToggleSidebar,
  hasOpenProject,
  compileOnSave = false,
  onToggleCompileOnSave,
  keymaps = DEFAULT_KEYMAPS,
  pandoc,
  onExportDocx,
  onOpenWordExportSetup,
}) => {
  const { t } = useTranslation(['menu', 'common']);
  const [isExportOpen, setIsExportOpen] = useState(false);
  const [isCompileMenuOpen, setIsCompileMenuOpen] = useState(false);
  const [compileMenuPos, setCompileMenuPos] = useState<{ top: number; left: number } | null>(null);
  const exportDropdownRef = useRef<HTMLDivElement>(null);
  const compileDropdownRef = useRef<HTMLDivElement>(null);
  const compileMenuPortalRef = useRef<HTMLDivElement>(null);
  const compileMenuTriggerRef = useRef<HTMLButtonElement>(null);
  const compileShortcut = formatBindingForDisplay(keymaps['file.compile']);
  const saveShortcut = formatBindingForDisplay(keymaps['file.save']);
  const toggleSidebarShortcut = formatBindingForDisplay(keymaps['view.toggleSidebar']);

  useLayoutEffect(() => {
    if (!isCompileMenuOpen) {
      setCompileMenuPos(null);
      return;
    }
    const updatePosition = () => {
      const anchor = compileDropdownRef.current;
      if (!anchor) return;
      const rect = anchor.getBoundingClientRect();
      const menuWidth = 280;
      const maxLeft = Math.max(8, window.innerWidth - menuWidth - 8);
      setCompileMenuPos({
        top: Math.round(rect.bottom + 6),
        left: Math.round(Math.min(Math.max(rect.left, 8), maxLeft)),
      });
    };
    updatePosition();
    window.addEventListener('resize', updatePosition);
    window.addEventListener('scroll', updatePosition, true);
    return () => {
      window.removeEventListener('resize', updatePosition);
      window.removeEventListener('scroll', updatePosition, true);
    };
  }, [isCompileMenuOpen]);

  useEffect(() => {
    const handleClickOutside = (e: MouseEvent) => {
      const target = e.target as Node;
      if (exportDropdownRef.current && !exportDropdownRef.current.contains(target)) {
        setIsExportOpen(false);
      }
      const inCompileAnchor = compileDropdownRef.current?.contains(target) ?? false;
      const inCompilePortal = compileMenuPortalRef.current?.contains(target) ?? false;
      if (!inCompileAnchor && !inCompilePortal) {
        setIsCompileMenuOpen(false);
      }
    };
    const handleEscape = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        if (isCompileMenuOpen) {
          setIsCompileMenuOpen(false);
          compileMenuTriggerRef.current?.focus();
        }
        if (isExportOpen) {
          setIsExportOpen(false);
        }
      }
    };
    document.addEventListener('mousedown', handleClickOutside);
    document.addEventListener('keydown', handleEscape);
    return () => {
      document.removeEventListener('mousedown', handleClickOutside);
      document.removeEventListener('keydown', handleEscape);
    };
  }, [isCompileMenuOpen, isExportOpen]);

  const engineLabel = t(engine === 'latex' ? 'common:engines.latex' : 'common:engines.typst');
  const zoomPercent = Math.round(zoom * 100);

  return (
    <header className="toolbar">
      <div className="toolbar-left">
        {/* Toggle Sidebar Button when project is open */}
        {hasOpenProject && (
          <button
            type="button"
            className={`btn btn-icon ${sidebarOpen ? 'btn-sidebar-active' : ''}`}
            onClick={onToggleSidebar}
            title={t('menu:toolbar.toggleExplorerTooltip', { shortcut: toggleSidebarShortcut })}
            aria-label={t('menu:toolbar.toggleExplorerAria')}
            aria-pressed={sidebarOpen}
          >
            <Sidebar size={16} />
          </button>
        )}

        {/* Brand Logo & Subtitle Badge */}
        <div className="app-logo">
          {engine === 'typst' ? (
            <FileCode className="logo-icon icon-typst" size={20} />
          ) : (
            <FileText className="logo-icon icon-latex" size={20} />
          )}
          <span className="logo-text">ScienceBatch</span>
          <span className="logo-badge">Studio</span>
        </div>

        {/* Primary Compile / Stop Split Button & Options Dropdown */}
        <div className="compile-split-wrapper" ref={compileDropdownRef}>
          <div
            className={`compile-split-group${isCompiling ? ' is-compiling' : ''}${onToggleCompileOnSave ? ' has-menu' : ''}`}
          >
            {isCompiling ? (
              <button
                type="button"
                className="btn btn-compile btn-stop compile-split-primary"
                onClick={onCancelCompile}
                title={t('menu:toolbar.stopTooltip')}
                aria-label={t('menu:toolbar.stopAria')}
              >
                <Square size={13} fill="currentColor" className="icon-stop" />
                <span>{t('common:actions.stop')}</span>
              </button>
            ) : (
              <button
                type="button"
                className="btn btn-compile compile-split-primary"
                onClick={onCompile}
                title={t('menu:toolbar.compileTooltip', { shortcut: compileShortcut })}
              >
                <Play size={16} fill="currentColor" />
                <span>{t('common:actions.compile')}</span>
                {compileShortcut && <kbd className="shortcut-badge">{compileShortcut}</kbd>}
              </button>
            )}

            {onToggleCompileOnSave && (
              <button
                ref={compileMenuTriggerRef}
                type="button"
                className={`btn btn-compile compile-split-caret${isCompiling ? ' btn-stop' : ''}${isCompileMenuOpen ? ' is-open' : ''}${compileOnSave ? ' is-auto-save-on' : ''}`}
                onClick={() => {
                  const nextOpen = !isCompileMenuOpen;
                  setIsCompileMenuOpen(nextOpen);
                  if (nextOpen) {
                    setIsExportOpen(false);
                  }
                }}
                title={
                  compileOnSave
                    ? t('menu:toolbar.compileOptionsTooltipActive', { shortcut: saveShortcut })
                    : t('menu:toolbar.compileOptionsTooltip')
                }
                aria-label={t('menu:toolbar.compileOptionsAria')}
                aria-haspopup="menu"
                aria-expanded={isCompileMenuOpen}
                aria-controls="toolbar-compile-options-menu"
              >
                {compileOnSave && <span className="compile-split-status-dot" aria-hidden="true" />}
                <ChevronDown
                  size={13}
                  className={`compile-split-caret-icon${isCompileMenuOpen ? ' is-open' : ''}`}
                />
              </button>
            )}
          </div>

          {onToggleCompileOnSave && isCompileMenuOpen && compileMenuPos && createPortal(
            <div
              ref={compileMenuPortalRef}
              id="toolbar-compile-options-menu"
              className="toolbar-dropdown-menu compile-dropdown-menu"
              role="menu"
              aria-label={t('menu:toolbar.compileOptionsAria')}
              style={{
                top: `${compileMenuPos.top}px`,
                left: `${compileMenuPos.left}px`,
              }}
            >
              <div className="compile-dropdown-section-label">
                {t('menu:toolbar.compileOptionsSection')}
              </div>
              <button
                type="button"
                role="menuitemcheckbox"
                aria-checked={compileOnSave}
                className={`toolbar-dropdown-item compile-switch-item${compileOnSave ? ' is-active' : ''}`}
                onClick={() => onToggleCompileOnSave(!compileOnSave)}
              >
                <div className="toolbar-item-text">
                  <span className="toolbar-item-title-row">
                    <span className="toolbar-item-title">{t('menu:toolbar.compileOnSaveMenuTitle')}</span>
                    {saveShortcut && <kbd className="toolbar-mini-kbd compile-menu-kbd">{saveShortcut}</kbd>}
                  </span>
                  <span className="toolbar-item-desc">
                    {t('menu:toolbar.compileOnSaveTooltip', { shortcut: saveShortcut })}
                  </span>
                </div>
                <span className="toolbar-switch-track" aria-hidden="true">
                  <span className="toolbar-switch-thumb" />
                </span>
              </button>
            </div>,
            document.body,
          )}
        </div>

        {/* Compilation Status Indicator */}
        <div className="status-indicator">
          {compilationStatus === 'compiling' && (
            <span
              className="status-badge status-compiling"
              title={statusMessage || t('menu:toolbar.processingDocument')}
            >
              <Loader2 className="animate-spin" size={13} />
              <span className="status-badge-text">
                {statusMessage || t('menu:toolbar.processingDocument')}
              </span>
            </span>
          )}
          {compilationStatus === 'success' && (
            <span
              className="status-badge status-success"
              title={statusMessage || t('menu:toolbar.ready')}
            >
              <CheckCircle2 size={13} />
              <span className="status-badge-text">
                {statusMessage || t('menu:toolbar.ready')}
              </span>
            </span>
          )}
          {compilationStatus === 'error' && (
            <span
              className="status-badge status-error"
              title={statusMessage || t('menu:toolbar.compilationError')}
            >
              <AlertCircle size={13} />
              <span className="status-badge-text">
                {t('menu:toolbar.compilationError')}
              </span>
            </span>
          )}
        </div>
      </div>

      <div className="toolbar-right">
        {/* Engine Switcher Pill Button */}
        <button
          type="button"
          className="btn btn-secondary btn-sm engine-toggle-btn"
          onClick={() => onSwitchEngine(engine === 'latex' ? 'typst' : 'latex')}
          title={t('menu:toolbar.switchEngineTooltip', { engine: engineLabel })}
        >
          {engine === 'typst' ? (
            <>
              <FileCode size={13} className="icon-typst" />
              <span>{t('menu:toolbar.engineLabel', { engine: engineLabel })}</span>
            </>
          ) : (
            <>
              <FileText size={13} className="icon-latex" />
              <span>{t('menu:toolbar.engineLabel', { engine: engineLabel })}</span>
            </>
          )}
          <RefreshCw size={11} className="text-muted ml-1" />
        </button>

        {/* PDF Zoom Controls */}
        <div className="zoom-controls">
          <button
            type="button"
            className="btn btn-icon"
            onClick={onZoomOut}
            title={t('menu:toolbar.zoomOut')}
            aria-label={t('menu:toolbar.zoomOut')}
            disabled={!hasPdf}
          >
            <ZoomOut size={16} />
          </button>
          <button
            type="button"
            className="btn btn-zoom-level"
            onClick={onZoomReset}
            title={t('menu:toolbar.zoomResetTooltip')}
            aria-label={t('menu:toolbar.zoomLevelAria', { percent: zoomPercent })}
            disabled={!hasPdf}
          >
            {zoomPercent}%
          </button>
          <button
            type="button"
            className="btn btn-icon"
            onClick={onZoomIn}
            title={t('menu:toolbar.zoomIn')}
            aria-label={t('menu:toolbar.zoomIn')}
            disabled={!hasPdf}
          >
            <ZoomIn size={16} />
          </button>
          <button
            type="button"
            className="btn btn-icon"
            onClick={onFitWidth}
            title={t('menu:toolbar.fitWidth')}
            aria-label={t('menu:toolbar.fitWidth')}
            disabled={!hasPdf}
          >
            <Maximize2 size={16} />
          </button>
        </div>

        {/* Multi-Format Export Dropdown */}
        <div className="export-dropdown-wrapper" ref={exportDropdownRef}>
          <button
            type="button"
            className={`btn btn-secondary export-btn ${isExportOpen ? 'btn-active' : ''}`}
            onClick={() => {
              const nextOpen = !isExportOpen;
              setIsExportOpen(nextOpen);
              if (nextOpen) {
                setIsCompileMenuOpen(false);
                void pandoc?.ensureChecked();
              }
            }}
            title={t('menu:toolbar.exportTooltip')}
            aria-haspopup="menu"
            aria-expanded={isExportOpen}
          >
            <Download size={15} />
            <span>{t('common:actions.export')}</span>
            <ChevronDown size={13} className={`export-caret ${isExportOpen ? 'export-caret-open' : ''}`} />
          </button>

          {isExportOpen && (
            <div className="toolbar-dropdown-menu">
              <button
                className={`toolbar-dropdown-item ${!hasPdf ? 'item-disabled' : ''}`}
                onClick={() => {
                  if (hasPdf) {
                    onDownloadPdf();
                    setIsExportOpen(false);
                  }
                }}
                disabled={!hasPdf}
                title={
                  hasPdf
                    ? t('menu:file.exportPdfTooltipReady')
                    : t('menu:file.exportPdfTooltipDisabled')
                }
              >
                <div className="toolbar-item-left">
                  <FileText size={15} className="icon-latex shrink-0" />
                  <div className="toolbar-item-text">
                    <span className="toolbar-item-title">{t('menu:toolbar.downloadPdfTitle')}</span>
                    <span className="toolbar-item-desc">{t('menu:toolbar.downloadPdfDesc')}</span>
                  </div>
                </div>
              </button>

              {pandoc?.status?.available && onExportDocx && (
                <div className="export-docx-menu-item-wrap">
                  <div id="toolbar-docx-beta-hint" className="export-docx-hint-popover" role="tooltip">
                    <div className="export-docx-hint-header">
                      <span className="export-beta-badge">{t('menu:file.exportDocxBadge')}</span>
                      <strong>{t('menu:file.exportDocxComparisonTitle')}</strong>
                    </div>
                    <p className="export-docx-hint-body">{t('menu:file.exportDocxComparisonBody')}</p>
                    {!hasPdf && (
                      <p className="export-docx-hint-req">{t('menu:toolbar.downloadDocxTooltipDisabled')}</p>
                    )}
                  </div>
                  <button
                    type="button"
                    className={`toolbar-dropdown-item ${!hasPdf ? 'item-disabled' : ''}`}
                    disabled={!hasPdf}
                    aria-describedby="toolbar-docx-beta-hint"
                    onClick={() => {
                      if (hasPdf) {
                        onExportDocx();
                        setIsExportOpen(false);
                      }
                    }}
                  >
                    <div className="toolbar-item-left">
                      <FileOutput size={15} className="icon-docx shrink-0" />
                      <div className="toolbar-item-text">
                        <span className="toolbar-item-title-row">
                          <span className="toolbar-item-title">{t('menu:toolbar.downloadDocxTitle')}</span>
                          <span className="export-beta-badge">{t('menu:file.exportDocxBadge')}</span>
                        </span>
                        <span className="toolbar-item-desc">{t('menu:toolbar.downloadDocxDesc')}</span>
                      </div>
                    </div>
                  </button>
                </div>
              )}

              <button
                className="toolbar-dropdown-item"
                onClick={() => {
                  onExportZip();
                  setIsExportOpen(false);
                }}
                title={t('menu:toolbar.downloadZipTooltip')}
              >
                <div className="toolbar-item-left">
                  <Archive size={15} className="icon-archive shrink-0" />
                  <div className="toolbar-item-text">
                    <span className="toolbar-item-title">{t('menu:toolbar.downloadZipTitle')}</span>
                    <span className="toolbar-item-desc">{t('menu:toolbar.downloadZipDesc')}</span>
                  </div>
                </div>
              </button>

              {pandoc && !pandoc.status?.available && (
                <>
                  <div className="dropdown-divider" />
                  <div className="toolbar-export-footer-hint">
                    <p className="toolbar-export-footer-copy">
                      {pandoc.status?.detectedUnsupportedVersion
                        ? t('menu:toolbar.wordExportUnsupportedHint', {
                            version: pandoc.status.detectedUnsupportedVersion,
                            minimum: pandoc.status.minimumVersion,
                          })
                        : pandoc.status?.downloadSizeBytes != null
                          ? t('menu:toolbar.wordExportRequiresPandocWithSize', {
                              size: formatBytes(pandoc.status.downloadSizeBytes),
                            })
                          : t('menu:toolbar.wordExportRequiresPandoc')}
                    </p>
                    <div className="toolbar-export-footer-actions">
                      <button
                        type="button"
                        className="toolbar-export-setup-btn"
                        onClick={() => {
                          onOpenWordExportSetup?.();
                          setIsExportOpen(false);
                        }}
                      >
                        {t('menu:toolbar.enableWordExportButton')}
                      </button>
                      <button
                        type="button"
                        className="toolbar-export-recheck-btn"
                        disabled={pandoc.isChecking}
                        onClick={() => {
                          void pandoc.recheck();
                        }}
                      >
                        {pandoc.isChecking
                          ? t('menu:toolbar.recheckingPathButton')
                          : t('menu:toolbar.recheckPathButton')}
                      </button>
                    </div>
                  </div>
                </>
              )}
            </div>
          )}
        </div>
      </div>
    </header>
  );
};
