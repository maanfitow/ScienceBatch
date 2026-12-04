import React, { useEffect, useRef, useState, useCallback } from 'react';
import { Trans, useTranslation } from 'react-i18next';
import { invoke } from '@tauri-apps/api/core';
import * as pdfjsLib from 'pdfjs-dist';
import pdfWorker from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
import {
  FileQuestion,
  RefreshCw,
  Eye,
  AlertCircle,
  Copy,
  Image as ImageIcon,
  Code2,
  TextSelect,
  ZoomIn,
  ZoomOut,
  Maximize2,
  RotateCcw,
} from 'lucide-react';
import { toast } from 'sonner';
import { DiagnosticsView } from './DiagnosticsView';
import { ContextMenu, ContextMenuAction } from './ContextMenu';
import { DiagnosticItem, PdfSourceMap } from '../types';
import {
  createPdfLinkService,
  getPdfModifierLabel,
  handlePdfAnnotationLinkClickCapture,
  renderPdfPagesSequentially,
  trackTextLayerSelection,
} from './pdfRenderingHelpers';
import {
  copySelectionInside,
  hasSelectionInside,
  selectAllInside,
  shouldIgnorePdfShortcut,
} from './pdfClipboard';
import {
  copyPdfImageRegionFromCanvas,
  findPdfImageAtPoint,
  getPageImageRects,
  type PdfImageRect,
} from './pdfImageHelpers';
import { clientPointToPdfPoint, findSourceLocation, type SourceHit } from './pdfSourceMapHelpers';

// Configure pdfjs worker via Vite asset URL loader
pdfjsLib.GlobalWorkerOptions.workerSrc = pdfWorker;

interface PdfViewProps {
  pdfBytes: Uint8Array | null;
  sourceMap?: PdfSourceMap | null;
  zoom: number;
  onZoomChange?: (newZoom: number) => void;
  onZoomIn?: () => void;
  onZoomOut?: () => void;
  onZoomReset?: () => void;
  onFitWidth?: () => void;
  isCompiling: boolean;
  errors: DiagnosticItem[];
  warnings: DiagnosticItem[];
  rawLog: string;
  activeTab: 'preview' | 'diagnostics';
  onTabChange: (tab: 'preview' | 'diagnostics') => void;
  onRetryCompile: () => void;
  onSelectLine?: (line: number, file?: string | null, column?: number) => void;
  engine?: 'latex' | 'typst';
}

export const PdfView: React.FC<PdfViewProps> = ({
  pdfBytes,
  sourceMap,
  zoom,
  onZoomChange,
  onZoomIn,
  onZoomOut,
  onZoomReset,
  onFitWidth,
  isCompiling,
  errors,
  warnings,
  rawLog,
  activeTab,
  onTabChange,
  onRetryCompile,
  onSelectLine,
  engine = 'latex',
}) => {
  const { t } = useTranslation(['editor', 'errors', 'common']);
  const containerRef = useRef<HTMLDivElement>(null);
  const pagesContainerRef = useRef<HTMLDivElement>(null);
  const [numPages, setNumPages] = useState<number>(0);
  const [currentPage, setCurrentPage] = useState<number>(1);
  const [isLoadingPdf, setIsLoadingPdf] = useState<boolean>(false);
  const [renderError, setRenderError] = useState<string | null>(null);
  const [contextMenu, setContextMenu] = useState<{
    x: number;
    y: number;
    hasSelection: boolean;
    hit: SourceHit | null;
    imageHit: {
      rect: PdfImageRect;
      pageWidthPt: number;
      pageHeightPt: number;
      canvas: HTMLCanvasElement;
    } | null;
  } | null>(null);

  const pdfDocRef = useRef<pdfjsLib.PDFDocumentProxy | null>(null);
  const loadingTaskRef = useRef<pdfjsLib.PDFDocumentLoadingTask | null>(null);
  const renderTasksRef = useRef<Array<{ cancel: () => void }>>([]);
  const renderSeqRef = useRef<number>(0);
  const contextMenuSeqRef = useRef<number>(0);
  const bypassLinkModifierRef = useRef<boolean>(false);
  const textSelectionCleanupRef = useRef<(() => void) | null>(null);
  const scrollPositionRef = useRef<number>(0);
  const scrollRafRef = useRef<number | null>(null);

  // Zoom ergonomics, focal tracking & HUD state
  const firstPageWidthRef = useRef<number>(595.28);
  const renderedZoomRef = useRef<number>(zoom);
  const zoomRef = useRef<number>(zoom);
  zoomRef.current = zoom;
  const targetScrollRef = useRef<{ left: number; top: number } | null>(null);
  const [isHudVisible, setIsHudVisible] = useState<boolean>(false);
  const hudTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  // Active section focus tracking (requires click before gesture zoom)
  const [isViewerActive, setIsViewerActive] = useState<boolean>(false);
  const isViewerActiveRef = useRef<boolean>(false);
  isViewerActiveRef.current = isViewerActive;

  // Multi-modal panning state (Space + Drag or Middle-click Drag)
  const isMouseOverViewerRef = useRef<boolean>(false);
  const isSpaceDownRef = useRef<boolean>(false);
  const [isSpaceDown, setIsSpaceDown] = useState<boolean>(false);
  const [isPanning, setIsPanning] = useState<boolean>(false);
  const panStartRef = useRef<{ x: number; y: number; scrollLeft: number; scrollTop: number } | null>(null);
  const pointerDownPosRef = useRef<{ x: number; y: number } | null>(null);

  // Calculate which PDF page is currently most prominent in the viewport
  const updateCurrentPage = useCallback(() => {
    const container = containerRef.current;
    if (!container) return;

    const pageElements = container.querySelectorAll<HTMLDivElement>('.pdf-page-wrapper');
    if (pageElements.length === 0) return;

    // Handle container scroll boundaries
    if (container.scrollTop <= 10) {
      setCurrentPage(1);
      return;
    }
    if (container.scrollHeight - (container.scrollTop + container.clientHeight) <= 15) {
      setCurrentPage(pageElements.length);
      return;
    }

    const containerRect = container.getBoundingClientRect();
    let bestPage = 1;
    let maxVisibleHeight = -1;

    pageElements.forEach((el, index) => {
      const rect = el.getBoundingClientRect();
      const visibleTop = Math.max(rect.top, containerRect.top);
      const visibleBottom = Math.min(rect.bottom, containerRect.bottom);
      const visibleHeight = Math.max(0, visibleBottom - visibleTop);

      if (visibleHeight > maxVisibleHeight) {
        maxVisibleHeight = visibleHeight;
        bestPage = index + 1;
      }
    });

    setCurrentPage((prev) => (prev !== bestPage ? bestPage : prev));
  }, []);

  // Save scroll position and update visible page index when user scrolls
  const handleScroll = () => {
    if (containerRef.current) {
      scrollPositionRef.current = containerRef.current.scrollTop;
      if (scrollRafRef.current === null) {
        scrollRafRef.current = requestAnimationFrame(() => {
          scrollRafRef.current = null;
          updateCurrentPage();
        });
      }
    }
  };

  const openExternalUrl = useCallback((url: string) => {
    void invoke('open_external_url', { url }).catch((err: unknown) => {
      const details = err instanceof Error ? err.message : String(err);
      toast.error(t('errors:pdf.openLinkFailed'), { description: details });
    });
  }, [t]);

  const navigateToPage = useCallback((pageNum: number) => {
    const container = containerRef.current;
    if (!container) return;
    const pageEl = container.querySelector<HTMLElement>(`#pdf-page-${pageNum}`);
    if (!pageEl) return;
    pageEl.scrollIntoView({ behavior: 'smooth', block: 'start' });
  }, []);

  // Render all pages with current zoom scale
  const renderPages = useCallback(async (pdfDoc: pdfjsLib.PDFDocumentProxy, scale: number) => {
    if (!pagesContainerRef.current) return;

    // Assign a monotonically increasing sequence token for this render request
    const currentSeq = ++renderSeqRef.current;

    // Invalidate stale jobs immediately: cancel all currently in-flight PDF.js render tasks
    renderTasksRef.current.forEach((task) => {
      try {
        task.cancel();
      } catch {
        // Task might already be finished
      }
    });
    renderTasksRef.current = [];

    const pixelRatio = window.devicePixelRatio || 1;

    const pagesContainer = pagesContainerRef.current;
    if (!pagesContainer) return;

    const linkTitlePrefix = t('editor:pdf.linkTitlePrefix', { modifier: getPdfModifierLabel() });
    const linkService = createPdfLinkService(pdfDoc, {
      onExternalLink: openExternalUrl,
      onInternalDestination: navigateToPage,
      linkTitlePrefix,
    });

    const outcome = await renderPdfPagesSequentially({
      pdfDoc,
      pagesContainer,
      scale,
      pixelRatio,
      isCancelled: () => renderSeqRef.current !== currentSeq,
      onFirstPageDimensions: (width) => {
        firstPageWidthRef.current = width;
      },
      registerRenderTask: (task) => {
        renderTasksRef.current.push(task);
      },
      unregisterRenderTask: (task) => {
        renderTasksRef.current = renderTasksRef.current.filter((activeTask) => activeTask !== task);
      },
      enableTextLayer: true,
      registerTextLayerTask: (task) => {
        renderTasksRef.current.push(task);
      },
      unregisterTextLayerTask: (task) => {
        renderTasksRef.current = renderTasksRef.current.filter((activeTask) => activeTask !== task);
      },
      enableAnnotationLayer: true,
      linkService,
      linkTitlePrefix,
    });

    // Check if cancelled, superseded, document changed, or zoom drifted
    if (
      renderSeqRef.current !== currentSeq ||
      outcome.cancelled ||
      pdfDocRef.current !== pdfDoc ||
      zoomRef.current !== scale
    ) {
      return;
    }

    if (!outcome.success) {
      const msg = outcome.error instanceof Error ? outcome.error.message : String(outcome.error);
      console.error(`Failed to render PDF pages after ${outcome.renderedPages} completed pages:`, outcome.error);
      setRenderError(msg);
      return;
    }

    // Clear renderError after a successful full-document render
    setRenderError(null);

    // Mark the scale that has now been fully drawn to the canvases
    renderedZoomRef.current = scale;

    // Restore preserved scroll position or apply targeted focal scroll position
    if (renderSeqRef.current === currentSeq && containerRef.current) {
      if (targetScrollRef.current) {
        containerRef.current.scrollLeft = targetScrollRef.current.left;
        containerRef.current.scrollTop = targetScrollRef.current.top;
        scrollPositionRef.current = targetScrollRef.current.top;
        targetScrollRef.current = null;
      } else if (scrollPositionRef.current > 0) {
        containerRef.current.scrollTop = scrollPositionRef.current;
      }
      updateCurrentPage();
    }
  }, [navigateToPage, openExternalUrl, t, updateCurrentPage]);

  // Load PDF document ONLY when pdfBytes change
  useEffect(() => {
    // Invalidate stale rendering sequences and cancel running tasks immediately
    renderSeqRef.current++;
    renderTasksRef.current.forEach((t) => {
      try { t.cancel(); } catch {}
    });
    renderTasksRef.current = [];

    // Destroy previous loading task if one was in-flight
    if (loadingTaskRef.current) {
      void loadingTaskRef.current.destroy().catch(() => {});
      loadingTaskRef.current = null;
    }

    // Clear pdfDocRef immediately while replacing so pending timers cannot render destroyed prior doc
    pdfDocRef.current = null;

    if (!pdfBytes || pdfBytes.length === 0) {
      setNumPages(0);
      setCurrentPage(1);
      setIsLoadingPdf(false);
      setRenderError(null);
      if (pagesContainerRef.current) {
        pagesContainerRef.current.innerHTML = '';
      }
      return;
    }

    let isSubscribed = true;
    setIsLoadingPdf(true);
    setRenderError(null);

    if (containerRef.current) {
      scrollPositionRef.current = containerRef.current.scrollTop;
    }

    const loadPdf = async () => {
      try {
        const dataCopy = new Uint8Array(pdfBytes);
        const loadingTask = pdfjsLib.getDocument({
          data: dataCopy,
          cMapUrl: '/cmaps/',
          cMapPacked: true,
          // WebKit's worker-side OffscreenCanvas path can leave embedded images
          // missing after a canvas is repainted at a new zoom level.
          isOffscreenCanvasSupported: false,
        });
        loadingTaskRef.current = loadingTask;

        const pdfDoc = await loadingTask.promise;
        if (!isSubscribed) {
          void loadingTask.destroy().catch(() => {});
          return;
        }

        pdfDocRef.current = pdfDoc;
        setNumPages(pdfDoc.numPages);

        // Render at latest zoom for loaded documents
        const targetZoom = zoomRef.current;
        await renderPages(pdfDoc, targetZoom);
      } catch (err: unknown) {
        if (!isSubscribed) return;
        const msg = err instanceof Error ? err.message : String(err);
        console.error('Error loading PDF document:', err);
        setRenderError(msg);
      } finally {
        if (isSubscribed) {
          setIsLoadingPdf(false);
        }
      }
    };

    loadPdf();

    return () => {
      isSubscribed = false;
      renderSeqRef.current++;
      renderTasksRef.current.forEach((t) => {
        try { t.cancel(); } catch {}
      });
      renderTasksRef.current = [];
      if (loadingTaskRef.current) {
        void loadingTaskRef.current.destroy().catch(() => {});
        loadingTaskRef.current = null;
      }
      pdfDocRef.current = null;
    };
  }, [pdfBytes, renderPages]);

  // Re-render pages smoothly when zoom or tab changes WITHOUT reloading the document
  useEffect(() => {
    // Invalidate stale jobs immediately on zoom/tab change before debounce timer
    renderSeqRef.current++;
    renderTasksRef.current.forEach((t) => {
      try { t.cancel(); } catch {}
    });
    renderTasksRef.current = [];

    if (!pdfDocRef.current || !pdfBytes || activeTab !== 'preview') return;

    // If switching to preview tab and pagesContainer is unpopulated, render immediately
    const needsImmediateRender =
      pagesContainerRef.current &&
      pagesContainerRef.current.children.length === 0;

    if (needsImmediateRender) {
      renderPages(pdfDocRef.current, zoomRef.current);
      return;
    }

    const timer = setTimeout(() => {
      if (pdfDocRef.current) {
        renderPages(pdfDocRef.current, zoomRef.current);
      }
    }, 180);

    return () => {
      clearTimeout(timer);
    };
  }, [zoom, activeTab, pdfBytes, renderPages]);

  // HUD badge visibility trigger
  const triggerHud = useCallback(() => {
    setIsHudVisible(true);
    if (hudTimerRef.current) {
      clearTimeout(hudTimerRef.current);
    }
    hudTimerRef.current = setTimeout(() => {
      setIsHudVisible(false);
    }, 1200);
  }, []);

  // Show HUD badge on zoom change
  useEffect(() => {
    triggerHud();
  }, [zoom, triggerHud]);

  // Clean up HUD timer, scroll animation frame, and resources on unmount
  useEffect(() => {
    return () => {
      textSelectionCleanupRef.current?.();
      textSelectionCleanupRef.current = null;
      contextMenuSeqRef.current++;
      if (hudTimerRef.current) {
        clearTimeout(hudTimerRef.current);
      }
      if (scrollRafRef.current !== null) {
        cancelAnimationFrame(scrollRafRef.current);
      }
      renderSeqRef.current++;
      renderTasksRef.current.forEach((t) => {
        try { t.cancel(); } catch {}
      });
      renderTasksRef.current = [];
      if (loadingTaskRef.current) {
        void loadingTaskRef.current.destroy().catch(() => {});
        loadingTaskRef.current = null;
      }
      pdfDocRef.current = null;
    };
  }, []);

  // Update current page on window or panel resize
  useEffect(() => {
    const handleResize = () => {
      updateCurrentPage();
    };
    window.addEventListener('resize', handleResize);
    return () => {
      window.removeEventListener('resize', handleResize);
    };
  }, [updateCurrentPage]);

  // Listen for toolbar 'Fit to Width' requests
  useEffect(() => {
    const handleFitWidthEvent = () => {
      if (!containerRef.current || !onZoomChange) return;
      const containerWidth = containerRef.current.clientWidth;
      const pageWidth = firstPageWidthRef.current || 595.28;
      const availableWidth = containerWidth - 48;
      if (availableWidth > 0 && pageWidth > 0) {
        const calculated = availableWidth / pageWidth;
        const clamped = Math.min(Math.max(Number(calculated.toFixed(2)), 0.25), 5.0);
        onZoomChange(clamped);
      }
    };

    window.addEventListener('sciencebatch:fit-width', handleFitWidthEvent);
    return () => {
      window.removeEventListener('sciencebatch:fit-width', handleFitWidthEvent);
    };
  }, [onZoomChange]);

  // Track active section focus on click
  useEffect(() => {
    const handleGlobalMouseDown = (e: MouseEvent) => {
      if (containerRef.current && containerRef.current.contains(e.target as Node)) {
        setIsViewerActive(true);
      } else {
        setIsViewerActive(false);
      }
    };

    window.addEventListener('mousedown', handleGlobalMouseDown);
    return () => {
      window.removeEventListener('mousedown', handleGlobalMouseDown);
    };
  }, []);

  // Wheel and pinch-to-zoom anchored on mouse cursor
  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    const handleWheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.metaKey) return;
      e.preventDefault();
      e.stopPropagation();

      // Require active click/focus in PDF preview before zooming
      if (!isViewerActiveRef.current) return;

      if (!onZoomChange) return;

      const centerX = container.clientWidth / 2;
      const centerY = container.clientHeight / 2;

      const delta = e.deltaMode === 1 ? e.deltaY * 20 : e.deltaY;
      // Inverted to match natural touchpad scroll ergonomics: forward/up (delta > 0) zooms in, backward/down (delta < 0) zooms out
      const zoomFactor = Math.exp(delta * 0.0015);
      const oldZoom = zoom;
      const newZoom = Math.min(Math.max(Number((oldZoom * zoomFactor).toFixed(2)), 0.25), 5.0);

      if (newZoom === oldZoom) return;

      const scaleRatio = newZoom / oldZoom;

      // Viewport center anchoring: keeps document centered horizontally and scales vertically from center of view
      let newScrollLeft = 0;
      if (container.scrollWidth > container.clientWidth) {
        newScrollLeft = (container.scrollLeft + centerX) * scaleRatio - centerX;
      }
      const newScrollTop = (container.scrollTop + centerY) * scaleRatio - centerY;

      targetScrollRef.current = {
        left: Math.max(0, newScrollLeft),
        top: Math.max(0, newScrollTop),
      };

      // Apply 60fps CSS transform preview during rapid gestures
      if (pagesContainerRef.current && renderedZoomRef.current > 0) {
        const interimScale = newZoom / renderedZoomRef.current;
        pagesContainerRef.current.style.transform = `scale(${interimScale})`;
        pagesContainerRef.current.style.transformOrigin = 'top center';
      }

      container.scrollLeft = Math.max(0, newScrollLeft);
      container.scrollTop = Math.max(0, newScrollTop);
      scrollPositionRef.current = Math.max(0, newScrollTop);

      onZoomChange(newZoom);
    };

    container.addEventListener('wheel', handleWheel, { passive: false });
    return () => {
      container.removeEventListener('wheel', handleWheel);
    };
  }, [zoom, onZoomChange]);

  // Spacebar key tracking for pan / hand tool
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (shouldIgnorePdfShortcut(document.activeElement)) {
        return;
      }

      if (e.code === 'Space' && !e.repeat) {
        if (isMouseOverViewerRef.current) {
          e.preventDefault();
          setIsSpaceDown(true);
          isSpaceDownRef.current = true;
        }
      }
    };

    const handleKeyUp = (e: KeyboardEvent) => {
      if (e.code === 'Space') {
        setIsSpaceDown(false);
        isSpaceDownRef.current = false;
        setIsPanning(false);
        panStartRef.current = null;
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    window.addEventListener('keyup', handleKeyUp);
    return () => {
      window.removeEventListener('keydown', handleKeyDown);
      window.removeEventListener('keyup', handleKeyUp);
    };
  }, []);

  // Mouse pan handlers (Space+Left Click or Middle-Click)
  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    const handleMouseDown = (e: MouseEvent) => {
      if (e.button === 1 || (e.button === 0 && isSpaceDownRef.current)) {
        e.preventDefault();
        setIsPanning(true);
        panStartRef.current = {
          x: e.clientX,
          y: e.clientY,
          scrollLeft: container.scrollLeft,
          scrollTop: container.scrollTop,
        };
      }
    };

    const handleMouseMove = (e: MouseEvent) => {
      if (!panStartRef.current) return;
      e.preventDefault();
      const dx = e.clientX - panStartRef.current.x;
      const dy = e.clientY - panStartRef.current.y;
      container.scrollLeft = panStartRef.current.scrollLeft - dx;
      container.scrollTop = panStartRef.current.scrollTop - dy;
      scrollPositionRef.current = container.scrollTop;
    };

    const handleMouseUp = () => {
      if (panStartRef.current) {
        setIsPanning(false);
        panStartRef.current = null;
      }
    };

    const handleMouseEnter = () => {
      isMouseOverViewerRef.current = true;
    };

    const handleMouseLeave = () => {
      isMouseOverViewerRef.current = false;
      if (!panStartRef.current) {
        setIsSpaceDown(false);
        isSpaceDownRef.current = false;
      }
    };

    const handleAuxClick = (e: MouseEvent) => {
      if (e.button === 1) {
        e.preventDefault();
      }
    };

    container.addEventListener('mousedown', handleMouseDown);
    window.addEventListener('mousemove', handleMouseMove);
    window.addEventListener('mouseup', handleMouseUp);
    container.addEventListener('mouseenter', handleMouseEnter);
    container.addEventListener('mouseleave', handleMouseLeave);
    container.addEventListener('auxclick', handleAuxClick);

    return () => {
      container.removeEventListener('mousedown', handleMouseDown);
      window.removeEventListener('mousemove', handleMouseMove);
      window.removeEventListener('mouseup', handleMouseUp);
      container.removeEventListener('mouseenter', handleMouseEnter);
      container.removeEventListener('mouseleave', handleMouseLeave);
      container.removeEventListener('auxclick', handleAuxClick);
    };
  }, []);

  const handleCopySelection = useCallback(async () => {
    try {
      await copySelectionInside(pagesContainerRef.current);
    } catch (err: unknown) {
      const details = err instanceof Error ? err.message : String(err);
      toast.error(t('errors:clipboard.copyFailed'), { description: details });
    }
  }, [t]);

  const resolveSourceAtPoint = useCallback((
    clientX: number,
    clientY: number,
    target: EventTarget | null,
  ): { insidePage: boolean; hit: SourceHit | null } => {
    const wrapper = (target as HTMLElement | null)?.closest<HTMLElement>('.pdf-page-wrapper') ?? null;
    if (!wrapper) {
      return { insidePage: false, hit: null };
    }
    const match = wrapper.id.match(/^pdf-page-(\d+)$/);
    if (!match) {
      return { insidePage: false, hit: null };
    }
    const pageNum = Number(match[1]);
    if (!sourceMap) {
      return { insidePage: true, hit: null };
    }
    const rect = wrapper.getBoundingClientRect();
    const pageData = sourceMap.pages.find((entry) => entry.page === pageNum);
    const effectiveScale =
      pageData && pageData.widthPt > 0 && rect.width > 0
        ? rect.width / pageData.widthPt
        : zoomRef.current || renderedZoomRef.current;
    const { xPt, yPt } = clientPointToPdfPoint(rect, clientX, clientY, effectiveScale);
    return {
      insidePage: true,
      hit: findSourceLocation(sourceMap, pageNum, xPt, yPt),
    };
  }, [sourceMap]);

  useEffect(() => {
    contextMenuSeqRef.current++;
    setContextMenu(null);
  }, [pdfBytes, activeTab]);

  // Keyboard Ctrl/Cmd+C copy and Ctrl/Cmd+A select-all support inside the PDF preview
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (activeTab !== 'preview') return;
      if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return;
      if (shouldIgnorePdfShortcut(document.activeElement)) return;

      const key = e.key.toLowerCase();
      if (key === 'c' && hasSelectionInside(pagesContainerRef.current)) {
        e.preventDefault();
        void handleCopySelection();
      } else if (
        key === 'a' &&
        (isViewerActiveRef.current || hasSelectionInside(pagesContainerRef.current))
      ) {
        e.preventDefault();
        selectAllInside(pagesContainerRef.current);
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [activeTab, handleCopySelection]);

  const handleViewerCopy = useCallback((e: React.ClipboardEvent<HTMLDivElement>) => {
    if (hasSelectionInside(pagesContainerRef.current)) {
      e.preventDefault();
      void handleCopySelection();
    }
  }, [handleCopySelection]);

  const handleViewerContextMenu = useCallback((e: React.MouseEvent<HTMLDivElement>) => {
    e.preventDefault();
    e.stopPropagation();
    const seq = ++contextMenuSeqRef.current;
    const hasSelection = hasSelectionInside(pagesContainerRef.current);
    const { hit } = resolveSourceAtPoint(e.clientX, e.clientY, e.target);
    const menuX = e.clientX;
    const menuY = e.clientY;
    setContextMenu({ x: menuX, y: menuY, hasSelection, hit, imageHit: null });

    const wrapper = (e.target as HTMLElement | null)?.closest<HTMLElement>('.pdf-page-wrapper') ?? null;
    const match = wrapper?.id.match(/^pdf-page-(\d+)$/);
    const canvas = wrapper?.querySelector<HTMLCanvasElement>('canvas') ?? null;
    const pdfDoc = pdfDocRef.current;
    if (!wrapper || !match || !canvas || !pdfDoc) return;

    const pageNum = Number(match[1]);
    void (async () => {
      try {
        const page = await pdfDoc.getPage(pageNum);
        const viewport = page.getViewport({ scale: 1 });
        const rects = await getPageImageRects(page);
        if (contextMenuSeqRef.current !== seq) return;
        const wrapperRect = wrapper.getBoundingClientRect();
        const effectiveScale =
          viewport.width > 0 && wrapperRect.width > 0
            ? wrapperRect.width / viewport.width
            : zoomRef.current || renderedZoomRef.current;
        const { xPt, yPt } = clientPointToPdfPoint(wrapperRect, menuX, menuY, effectiveScale);
        const rect = findPdfImageAtPoint(rects, xPt, yPt);
        if (!rect || contextMenuSeqRef.current !== seq) return;
        setContextMenu((prev) =>
          prev && prev.x === menuX && prev.y === menuY
            ? {
                ...prev,
                imageHit: {
                  rect,
                  pageWidthPt: viewport.width,
                  pageHeightPt: viewport.height,
                  canvas,
                },
              }
            : prev
        );
      } catch {
        // Ignore image hit inspection failures
      }
    })();
  }, [resolveSourceAtPoint]);

  const handleViewerDoubleClick = useCallback((e: React.MouseEvent<HTMLDivElement>) => {
    if (isSpaceDownRef.current || isPanning) return;
    const { insidePage, hit } = resolveSourceAtPoint(e.clientX, e.clientY, e.target);
    if (!insidePage) return;
    if (hit) {
      onSelectLine?.(hit.line, hit.file, hit.column);
    } else if (sourceMap) {
      toast.info(t('editor:pdf.noSourceMapping'));
    }
  }, [isPanning, onSelectLine, resolveSourceAtPoint, sourceMap, t]);

  const handleViewerClickCapture = useCallback((e: React.MouseEvent<HTMLDivElement>) => {
    const modifier = getPdfModifierLabel();
    handlePdfAnnotationLinkClickCapture({
      event: e,
      pointerDownPos: pointerDownPosRef.current,
      isPanning,
      isSpaceDown: isSpaceDownRef.current,
      bypassModifierRef: bypassLinkModifierRef,
      onOpenExternalUrl: openExternalUrl,
      showInfoToast: (message, options) => {
        toast.info(message, options);
      },
      messages: {
        followExternalLink: t('editor:pdf.holdToFollowLink', { modifier }),
        openLabel: t('common:actions.open'),
        jumpInternalDestination: t('editor:pdf.holdToJumpDestination', { modifier }),
        jumpLabel: t('editor:pdf.jumpAction'),
      },
    });
    pointerDownPosRef.current = null;
  }, [isPanning, openExternalUrl, t]);

  const contextMenuActions: ContextMenuAction[] = contextMenu ? [
    {
      label: t('common:actions.copy'),
      icon: <Copy size={14} />,
      shortcut: 'Ctrl+C',
      disabled: !contextMenu.hasSelection,
      onSelect: () => {
        void handleCopySelection();
      },
    },
    ...(contextMenu.imageHit ? [{
      label: t('editor:pdf.contextMenu.copyImage'),
      icon: <ImageIcon size={14} />,
      onSelect: () => {
        const imageHit = contextMenu.imageHit;
        if (!imageHit) return;
        void copyPdfImageRegionFromCanvas(
          imageHit.canvas,
          imageHit.rect,
          imageHit.pageWidthPt,
          imageHit.pageHeightPt,
        )
          .then(() => {
            toast.success(t('editor:pdf.imageCopied'));
          })
          .catch((err: unknown) => {
            const details = err instanceof Error ? err.message : String(err);
            toast.error(t('errors:pdf.copyImageFailed'), { description: details });
          });
      },
    }] : []),
    {
      label: t('editor:pdf.contextMenu.selectAll'),
      icon: <TextSelect size={14} />,
      shortcut: 'Ctrl+A',
      disabled: numPages === 0,
      onSelect: () => {
        selectAllInside(pagesContainerRef.current);
      },
    },
    {
      label: t('editor:pdf.contextMenu.goToSource'),
      icon: <Code2 size={14} />,
      shortcut: t('editor:pdf.contextMenu.doubleClickShortcut'),
      separatorBefore: true,
      disabled: !contextMenu.hit,
      onSelect: () => {
        if (contextMenu.hit) {
          onSelectLine?.(contextMenu.hit.line, contextMenu.hit.file, contextMenu.hit.column);
        }
      },
    },
    {
      label: t('editor:pdf.contextMenu.zoomIn'),
      icon: <ZoomIn size={14} />,
      shortcut: 'Ctrl++',
      separatorBefore: true,
      disabled: numPages === 0,
      onSelect: () => {
        if (onZoomIn) onZoomIn();
        else onZoomChange?.(Math.min(Number((zoom + 0.15).toFixed(2)), 5.0));
      },
    },
    {
      label: t('editor:pdf.contextMenu.zoomOut'),
      icon: <ZoomOut size={14} />,
      shortcut: 'Ctrl+-',
      disabled: numPages === 0,
      onSelect: () => {
        if (onZoomOut) onZoomOut();
        else onZoomChange?.(Math.max(Number((zoom - 0.15).toFixed(2)), 0.25));
      },
    },
    {
      label: t('editor:pdf.contextMenu.fitToWidth'),
      icon: <Maximize2 size={14} />,
      disabled: numPages === 0,
      onSelect: () => {
        if (onFitWidth) onFitWidth();
        else window.dispatchEvent(new CustomEvent('sciencebatch:fit-width'));
      },
    },
    {
      label: t('editor:pdf.contextMenu.resetZoom'),
      icon: <RotateCcw size={14} />,
      shortcut: 'Ctrl+0',
      disabled: numPages === 0,
      onSelect: () => {
        if (onZoomReset) onZoomReset();
        else onZoomChange?.(1.0);
      },
    },
  ] : [];

  const totalErrors = errors.length;
  const totalWarnings = warnings.length;

  const getContainerCursorClass = () => {
    if (isPanning) return 'cursor-grabbing';
    if (isSpaceDown) return 'cursor-grab';
    return '';
  };

  return (
    <div className="right-panel-wrapper">
      {/* Right Panel Top Tab Bar */}
      <div className="right-panel-tabs">
        <button
          className={`right-tab-btn ${activeTab === 'preview' ? 'right-tab-active' : ''}`}
          onClick={() => onTabChange('preview')}
        >
          <Eye size={15} />
          <span>{t('editor:pdf.tabs.preview')}</span>
        </button>

        <button
          className={`right-tab-btn ${activeTab === 'diagnostics' ? 'right-tab-active' : ''}`}
          onClick={() => onTabChange('diagnostics')}
        >
          <AlertCircle size={15} />
          <span>{t('editor:pdf.tabs.diagnostics')}</span>

          {(totalErrors > 0 || totalWarnings > 0) && (
            <div className="tab-badge-group">
              {totalErrors > 0 && (
                <span className="tab-badge tab-badge-error">
                  {totalErrors}
                </span>
              )}
              {totalWarnings > 0 && (
                <span className="tab-badge tab-badge-warning">
                  {totalWarnings}
                </span>
              )}
            </div>
          )}
        </button>
      </div>

      {/* Main Tab Content */}
      <div className="right-panel-content">
        {activeTab === 'diagnostics' ? (
          <DiagnosticsView
            errors={errors}
            warnings={warnings}
            rawLog={rawLog}
            onRetryCompile={onRetryCompile}
            isCompiling={isCompiling}
            onSelectLine={onSelectLine}
            engine={engine}
          />
        ) : (
          <div
            ref={containerRef}
            tabIndex={-1}
            className={`pdf-viewer-container ${getContainerCursorClass()}`}
            onScroll={handleScroll}
            onMouseDown={(e) => {
              pointerDownPosRef.current = e.button === 0 ? { x: e.clientX, y: e.clientY } : null;
              if (e.button === 0 && !isSpaceDownRef.current) {
                textSelectionCleanupRef.current?.();
                textSelectionCleanupRef.current = trackTextLayerSelection(e.target);
              }
            }}
            onCopy={handleViewerCopy}
            onContextMenu={handleViewerContextMenu}
            onDoubleClick={handleViewerDoubleClick}
            onClickCapture={handleViewerClickCapture}
          >
            {isLoadingPdf && (
              <div className="pdf-loading-overlay">
                <RefreshCw className="animate-spin" size={24} />
                <span>{t('editor:pdf.renderingPages')}</span>
              </div>
            )}

            {renderError && (
              <div className="pdf-error-container">
                <AlertCircle className="text-red-400" size={32} />
                <p>{renderError}</p>
                <button className="btn btn-secondary btn-sm mt-2" onClick={onRetryCompile}>
                  {t('editor:pdf.retryRendering')}
                </button>
              </div>
            )}

            {!pdfBytes && !isLoadingPdf && !renderError && (
              <div className="pdf-empty-state">
                <FileQuestion size={48} className="empty-icon" />
                <h3>{t('editor:pdf.emptyTitle')}</h3>
                <p>
                  <Trans
                    ns="editor"
                    i18nKey="pdf.emptyHint"
                    values={{ shortcut: 'Ctrl + S', action: t('common:actions.compile') }}
                    components={{ shortcutTag: <strong />, actionTag: <strong /> }}
                  />
                </p>
                {isCompiling && (
                  <div className="empty-loading">
                    <RefreshCw className="animate-spin" size={18} />
                    <span>
                      {t('editor:pdf.compilingInMemory', {
                        engine: engine === 'typst' ? t('common:engines.typst') : t('editor:pdf.tectonicEngine'),
                      })}
                    </span>
                  </div>
                )}
              </div>
            )}

            <div ref={pagesContainerRef} className="pdf-pages-wrapper" />

            {contextMenu && (
              <ContextMenu
                x={contextMenu.x}
                y={contextMenu.y}
                actions={contextMenuActions}
                onClose={() => {
                  contextMenuSeqRef.current++;
                  setContextMenu(null);
                }}
              />
            )}
          </div>
        )}

        {activeTab === 'preview' && (
          <>
            {/* Floating Zoom HUD Badge */}
            <div className={`pdf-zoom-hud ${isHudVisible ? 'pdf-zoom-hud-visible' : ''}`}>
              <span>{Math.round(zoom * 100)}%</span>
            </div>

            {numPages > 0 && (
              <div
                className="pdf-page-count-badge"
                aria-label={t('editor:pdf.pageOf', { current: currentPage, total: numPages })}
                title={t('editor:pdf.pageOf', { current: currentPage, total: numPages })}
              >
                {currentPage} / {numPages}
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
};
