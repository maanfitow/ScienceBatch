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
import { DEFAULT_KEYMAPS, formatBindingForDisplay } from '../settings/keymaps';
import type { KeymapSettings } from '../types/settings';
import {
  createPdfLinkService,
  createVirtualizedPdfRenderer,
  ensurePdfPageWrappers,
  getCappedPixelRatio,
  getPdfModifierLabel,
  handlePdfAnnotationLinkClickCapture,
  trackTextLayerSelection,
  type PdfPageDimensions,
  type VirtualizedPdfRenderer,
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

const DEFAULT_PAGE_DIMENSIONS: PdfPageDimensions = {
  widthPt: 595.28,
  heightPt: 841.89,
};

function parsePdfPageNumber(element: Element): number | null {
  const attr = element.getAttribute('data-page-number');
  if (attr) {
    const parsed = Number(attr);
    if (Number.isInteger(parsed) && parsed >= 1) return parsed;
  }
  const match = element.id.match(/^pdf-page-(\d+)$/);
  if (match) {
    const parsed = Number(match[1]);
    if (Number.isInteger(parsed) && parsed >= 1) return parsed;
  }
  return null;
}

function collectVisiblePageNumbers(
  container: HTMLElement,
  pagesContainer: HTMLElement,
): number[] {
  const containerRect = container.getBoundingClientRect();
  const wrappers = pagesContainer.querySelectorAll<HTMLElement>('.pdf-page-wrapper');
  const visible: number[] = [];

  wrappers.forEach((wrapper) => {
    const pageNum = parsePdfPageNumber(wrapper);
    if (!pageNum) return;
    const rect = wrapper.getBoundingClientRect();
    if (rect.bottom >= containerRect.top && rect.top <= containerRect.bottom) {
      visible.push(pageNum);
    }
  });

  return visible;
}

function wrapperHasActiveSelection(wrapper: HTMLElement): boolean {
  if (typeof window === 'undefined') return false;
  const selection = window.getSelection();
  if (!selection || selection.isCollapsed || selection.rangeCount === 0) {
    return false;
  }
  if (selection.toString().length === 0) {
    return false;
  }
  const anchor = selection.anchorNode;
  const focus = selection.focusNode;
  return Boolean(
    (anchor && wrapper.contains(anchor)) ||
    (focus && wrapper.contains(focus)),
  );
}

interface PdfViewProps {
  pdfBytes: Uint8Array | null;
  sourceMap?: PdfSourceMap | null;
  zoom: number;
  onZoomChange?: (newZoom: number) => void;
  onZoomIn?: () => void;
  onZoomOut?: () => void;
  onZoomReset?: () => void;
  onFitWidth?: () => void;
  onAutoFitZoom?: (zoom: number) => boolean;
  isCompiling: boolean;
  compilationStatus?: 'idle' | 'compiling' | 'success' | 'error';
  errors: DiagnosticItem[];
  warnings: DiagnosticItem[];
  rawLog: string;
  activeTab: 'preview' | 'diagnostics';
  onTabChange: (tab: 'preview' | 'diagnostics') => void;
  onRetryCompile: () => void;
  onDownloadAndCompile?: () => void;
  hasMissingResources?: boolean;
  onSelectLine?: (line: number, file?: string | null, column?: number) => void;
  engine?: 'latex' | 'typst';
  keymaps?: KeymapSettings;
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
  onAutoFitZoom,
  isCompiling,
  compilationStatus = 'idle',
  errors,
  warnings,
  rawLog,
  activeTab,
  onTabChange,
  onRetryCompile,
  onDownloadAndCompile,
  hasMissingResources = false,
  onSelectLine,
  engine = 'latex',
  keymaps = DEFAULT_KEYMAPS,
}) => {
  const { t } = useTranslation(['editor', 'errors', 'common']);
  const compileShortcut = formatBindingForDisplay(keymaps['file.compile']);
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
  const docTokenRef = useRef<number>(0);
  const dimensionHydrationSeqRef = useRef<number>(0);
  const pageDimensionsRef = useRef<Map<number, PdfPageDimensions>>(new Map());
  const defaultPageDimsRef = useRef<PdfPageDimensions>(DEFAULT_PAGE_DIMENSIONS);
  const visiblePagesRef = useRef<Set<number>>(new Set());
  const intersectionObserverRef = useRef<IntersectionObserver | null>(null);
  const virtualRendererRef = useRef<VirtualizedPdfRenderer | null>(null);
  const virtualRendererContainerRef = useRef<HTMLElement | null>(null);
  const contextMenuSeqRef = useRef<number>(0);
  const bypassLinkModifierRef = useRef<boolean>(false);
  const textSelectionCleanupRef = useRef<(() => void) | null>(null);
  const scrollPositionRef = useRef<number>(0);
  const scrollLeftRef = useRef<number>(0);
  const scrollRafRef = useRef<number | null>(null);
  const currentPageRef = useRef<number>(1);
  currentPageRef.current = currentPage;
  const activeTabRef = useRef<'preview' | 'diagnostics'>(activeTab);
  activeTabRef.current = activeTab;

  // Zoom ergonomics, focal tracking & HUD state
  const firstPageWidthRef = useRef<number>(595.28);
  const renderedZoomRef = useRef<number>(zoom);
  const zoomRef = useRef<number>(zoom);
  zoomRef.current = zoom;
  const hasAutoFittedRef = useRef<boolean>(false);
  const onAutoFitZoomRef = useRef(onAutoFitZoom);
  onAutoFitZoomRef.current = onAutoFitZoom;
  const computeFitWidthZoom = useCallback((): number | null => {
    if (!containerRef.current) return null;
    const containerWidth = containerRef.current.clientWidth;
    const pageWidth = firstPageWidthRef.current || 595.28;
    const availableWidth = containerWidth - 48;
    if (availableWidth <= 0 || pageWidth <= 0) return null;
    const calculated = availableWidth / pageWidth;
    return Math.min(Math.max(Number(calculated.toFixed(2)), 0.25), 5.0);
  }, []);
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
      scrollLeftRef.current = containerRef.current.scrollLeft;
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

  const openExternalUrlRef = useRef(openExternalUrl);
  openExternalUrlRef.current = openExternalUrl;
  const navigateToPageRef = useRef(navigateToPage);
  navigateToPageRef.current = navigateToPage;
  const updateCurrentPageRef = useRef(updateCurrentPage);
  updateCurrentPageRef.current = updateCurrentPage;
  const linkTitlePrefixRef = useRef('');
  linkTitlePrefixRef.current = t('editor:pdf.linkTitlePrefix', { modifier: getPdfModifierLabel() });

  const getOrCreateVirtualRenderer = useCallback((pagesContainer: HTMLElement): VirtualizedPdfRenderer => {
    if (virtualRendererRef.current && virtualRendererContainerRef.current === pagesContainer) {
      return virtualRendererRef.current;
    }

    if (virtualRendererRef.current) {
      virtualRendererRef.current.clearAll(false);
    }

    const renderer = createVirtualizedPdfRenderer({
      pagesContainer,
      canEvictPage: (_pageNum, wrapper) => !wrapperHasActiveSelection(wrapper),
      onPageDimensions: (pageNum, widthPt, heightPt) => {
        pageDimensionsRef.current.set(pageNum, { widthPt, heightPt });
        if (pageNum === 1) {
          firstPageWidthRef.current = widthPt;
          defaultPageDimsRef.current = { widthPt, heightPt };
        }
      },
      onFirstPageDimensions: (widthPt) => {
        firstPageWidthRef.current = widthPt;
      },
      onPageRendered: () => {
        setRenderError(null);
      },
      onError: (pageNum, error) => {
        const msg = error instanceof Error ? error.message : String(error);
        console.error(`Failed to render PDF page ${pageNum}:`, error);
        setRenderError(msg);
      },
    });

    virtualRendererRef.current = renderer;
    virtualRendererContainerRef.current = pagesContainer;
    return renderer;
  }, []);

  const setupIntersectionObserver = useCallback((container: HTMLElement, pagesContainer: HTMLElement) => {
    intersectionObserverRef.current?.disconnect();
    intersectionObserverRef.current = null;

    if (typeof IntersectionObserver === 'undefined') {
      return;
    }

    const observer = new IntersectionObserver(
      (entries) => {
        let changed = false;
        for (const entry of entries) {
          const pageNum = parsePdfPageNumber(entry.target);
          if (!pageNum) continue;
          if (entry.isIntersecting) {
            if (!visiblePagesRef.current.has(pageNum)) {
              visiblePagesRef.current.add(pageNum);
              changed = true;
            }
          } else if (visiblePagesRef.current.has(pageNum)) {
            visiblePagesRef.current.delete(pageNum);
            changed = true;
          }
        }
        if (changed) {
          virtualRendererRef.current?.setVisiblePages(visiblePagesRef.current, currentPageRef.current);
        }
      },
      {
        root: container,
        rootMargin: '0px',
        threshold: [0, 0.01],
      },
    );

    const wrappers = pagesContainer.querySelectorAll<HTMLElement>('.pdf-page-wrapper');
    wrappers.forEach((wrapper) => observer.observe(wrapper));
    intersectionObserverRef.current = observer;
  }, []);

  // Synchronize page placeholders, preserve scroll/zoom continuity, and schedule virtualized rendering
  const syncAndScheduleVirtualRender = useCallback((
    pdfDoc: pdfjsLib.PDFDocumentProxy,
    scale: number,
    options?: { isNewDocument?: boolean },
  ) => {
    const container = containerRef.current;
    const pagesContainer = pagesContainerRef.current;
    if (!container || !pagesContainer) return;

    const pixelRatio = getCappedPixelRatio();
    pagesContainer.style.transform = 'none';

    ensurePdfPageWrappers({
      pagesContainer,
      numPages: pdfDoc.numPages,
      scale,
      pageDimensions: pageDimensionsRef.current,
      defaultDimensions: defaultPageDimsRef.current,
    });

    // Apply targeted focal scroll, proportional zoom anchoring, or preserved scroll offset
    if (targetScrollRef.current) {
      const maxTop = Math.max(0, container.scrollHeight - container.clientHeight);
      const maxLeft = Math.max(0, container.scrollWidth - container.clientWidth);
      container.scrollLeft = Math.min(Math.max(0, targetScrollRef.current.left), maxLeft);
      container.scrollTop = Math.min(Math.max(0, targetScrollRef.current.top), maxTop);
      scrollPositionRef.current = container.scrollTop;
      scrollLeftRef.current = container.scrollLeft;
      targetScrollRef.current = null;
    } else if (
      !options?.isNewDocument &&
      renderedZoomRef.current > 0 &&
      renderedZoomRef.current !== scale &&
      container.scrollTop > 0
    ) {
      const scaleRatio = scale / renderedZoomRef.current;
      const centerY = container.clientHeight / 2;
      const nextTop = Math.max(0, (container.scrollTop + centerY) * scaleRatio - centerY);
      const maxTop = Math.max(0, container.scrollHeight - container.clientHeight);
      container.scrollTop = Math.min(nextTop, maxTop);
      scrollPositionRef.current = container.scrollTop;
      if (container.scrollWidth > container.clientWidth && scrollLeftRef.current > 0) {
        const centerX = container.clientWidth / 2;
        const nextLeft = Math.max(0, (scrollLeftRef.current + centerX) * scaleRatio - centerX);
        const maxLeft = Math.max(0, container.scrollWidth - container.clientWidth);
        container.scrollLeft = Math.min(nextLeft, maxLeft);
        scrollLeftRef.current = container.scrollLeft;
      }
    } else {
      if (scrollPositionRef.current > 0) {
        const maxTop = Math.max(0, container.scrollHeight - container.clientHeight);
        container.scrollTop = Math.min(scrollPositionRef.current, maxTop);
        scrollPositionRef.current = container.scrollTop;
      }
      if (scrollLeftRef.current > 0) {
        const maxLeft = Math.max(0, container.scrollWidth - container.clientWidth);
        container.scrollLeft = Math.min(scrollLeftRef.current, maxLeft);
        scrollLeftRef.current = container.scrollLeft;
      }
    }

    renderedZoomRef.current = scale;

    const renderer = getOrCreateVirtualRenderer(pagesContainer);
    setupIntersectionObserver(container, pagesContainer);

    const initialVisible = collectVisiblePageNumbers(container, pagesContainer);
    visiblePagesRef.current = new Set(initialVisible);

    const linkTitlePrefix = linkTitlePrefixRef.current;
    const linkService = createPdfLinkService(pdfDoc, {
      onExternalLink: (url) => openExternalUrlRef.current(url),
      onInternalDestination: (pageNum) => navigateToPageRef.current(pageNum),
      linkTitlePrefix,
    });

    renderer.configure({
      pdfDoc,
      docToken: docTokenRef.current,
      scale,
      pixelRatio,
      enableTextLayer: true,
      enableAnnotationLayer: true,
      linkService,
      linkTitlePrefix,
    });
    renderer.setVisiblePages(visiblePagesRef.current, currentPageRef.current);
    updateCurrentPageRef.current();
  }, [getOrCreateVirtualRenderer, setupIntersectionObserver]);

  const hydrateRemainingPageDimensions = useCallback(async (
    pdfDoc: pdfjsLib.PDFDocumentProxy,
    seq: number,
  ) => {
    for (let pageNum = 2; pageNum <= pdfDoc.numPages; pageNum++) {
      if (dimensionHydrationSeqRef.current !== seq || pdfDocRef.current !== pdfDoc) {
        return;
      }
      if (pageDimensionsRef.current.has(pageNum)) {
        continue;
      }
      try {
        const page = await pdfDoc.getPage(pageNum);
        if (dimensionHydrationSeqRef.current !== seq || pdfDocRef.current !== pdfDoc) {
          return;
        }
        const unscaled = page.getViewport({ scale: 1.0 });
        pageDimensionsRef.current.set(pageNum, {
          widthPt: unscaled.width,
          heightPt: unscaled.height,
        });

        const wrapper = pagesContainerRef.current?.querySelector<HTMLDivElement>(`#pdf-page-${pageNum}`);
        if (wrapper) {
          const currentScale = zoomRef.current;
          const targetWidth = unscaled.width * currentScale;
          const targetHeight = unscaled.height * currentScale;
          const currentWidth = Number.parseFloat(wrapper.style.width || '0');
          const currentHeight = Number.parseFloat(wrapper.style.height || '0');
          if (Math.abs(currentWidth - targetWidth) > 0.5 || Math.abs(currentHeight - targetHeight) > 0.5) {
            wrapper.style.width = `${targetWidth}px`;
            wrapper.style.height = `${targetHeight}px`;
            const existingCanvas = wrapper.querySelector('canvas');
            if (existingCanvas && existingCanvas.style.position !== 'absolute') {
              existingCanvas.style.width = `${targetWidth}px`;
              existingCanvas.style.height = `${targetHeight}px`;
            }
          }
        }
      } catch {
        // Non-fatal metadata hydration failure; page renders still populate exact sizes
      }
    }
  }, []);

  // Load PDF document ONLY when pdfBytes change
  useEffect(() => {
    docTokenRef.current++;
    dimensionHydrationSeqRef.current++;
    const hydrationSeq = dimensionHydrationSeqRef.current;

    virtualRendererRef.current?.cancelActive();

    // Destroy previous loading task if one was in-flight
    if (loadingTaskRef.current) {
      void loadingTaskRef.current.destroy().catch(() => {});
      loadingTaskRef.current = null;
    }

    // Clear pdfDocRef immediately while replacing so pending timers cannot render destroyed prior doc
    pdfDocRef.current = null;

    if (!pdfBytes || pdfBytes.length === 0) {
      hasAutoFittedRef.current = false;
      setNumPages(0);
      setCurrentPage(1);
      setIsLoadingPdf(false);
      setRenderError(null);
      pageDimensionsRef.current.clear();
      intersectionObserverRef.current?.disconnect();
      intersectionObserverRef.current = null;
      virtualRendererRef.current?.clearAll(true);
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
      scrollLeftRef.current = containerRef.current.scrollLeft;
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
        pageDimensionsRef.current.clear();

        if (pdfDoc.numPages > 0) {
          const firstPage = await pdfDoc.getPage(1);
          if (!isSubscribed) return;
          const unscaledFirst = firstPage.getViewport({ scale: 1.0 });
          const firstDims = { widthPt: unscaledFirst.width, heightPt: unscaledFirst.height };
          pageDimensionsRef.current.set(1, firstDims);
          firstPageWidthRef.current = firstDims.widthPt;
          defaultPageDimsRef.current = firstDims;
        }

        setNumPages(pdfDoc.numPages);

        if (activeTabRef.current === 'preview' && pagesContainerRef.current) {
          let initialZoom = zoomRef.current;
          if (!hasAutoFittedRef.current) {
            const fitZoom = computeFitWidthZoom();
            if (fitZoom !== null) {
              hasAutoFittedRef.current = true;
              if (onAutoFitZoomRef.current?.(fitZoom)) {
                initialZoom = fitZoom;
                zoomRef.current = fitZoom;
              }
            }
          }
          renderedZoomRef.current = initialZoom;
          syncAndScheduleVirtualRender(pdfDoc, initialZoom, { isNewDocument: true });
          void hydrateRemainingPageDimensions(pdfDoc, hydrationSeq);
          await virtualRendererRef.current?.waitForIdle();
        }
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

    void loadPdf();

    return () => {
      isSubscribed = false;
      dimensionHydrationSeqRef.current++;
      virtualRendererRef.current?.cancelActive();
      if (loadingTaskRef.current) {
        void loadingTaskRef.current.destroy().catch(() => {});
        loadingTaskRef.current = null;
      }
      pdfDocRef.current = null;
    };
  }, [pdfBytes, syncAndScheduleVirtualRender, hydrateRemainingPageDimensions]);

  // Re-render visible window smoothly when zoom or tab changes WITHOUT reloading the document
  useEffect(() => {
    virtualRendererRef.current?.cancelActive();

    if (activeTab !== 'preview') {
      intersectionObserverRef.current?.disconnect();
      intersectionObserverRef.current = null;
      virtualRendererRef.current?.clearAll(false);
      return;
    }

    if (!pdfDocRef.current || !pdfBytes) return;

    // If switching to preview tab and pagesContainer is unpopulated, render immediately
    const needsImmediateRender =
      pagesContainerRef.current &&
      pagesContainerRef.current.children.length === 0;

    if (needsImmediateRender) {
      let renderZoom = zoomRef.current;
      if (!hasAutoFittedRef.current) {
        const fitZoom = computeFitWidthZoom();
        if (fitZoom !== null) {
          hasAutoFittedRef.current = true;
          if (onAutoFitZoomRef.current?.(fitZoom)) {
            renderZoom = fitZoom;
            zoomRef.current = fitZoom;
          }
        }
      }
      renderedZoomRef.current = renderZoom;
      syncAndScheduleVirtualRender(pdfDocRef.current, renderZoom);
      return;
    }

    if (renderedZoomRef.current === zoomRef.current) {
      return;
    }

    const timer = setTimeout(() => {
      if (pdfDocRef.current) {
        renderedZoomRef.current = zoomRef.current;
        syncAndScheduleVirtualRender(pdfDocRef.current, zoomRef.current);
      }
    }, 180);

    return () => {
      clearTimeout(timer);
    };
  }, [zoom, activeTab, pdfBytes, syncAndScheduleVirtualRender]);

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
      dimensionHydrationSeqRef.current++;
      intersectionObserverRef.current?.disconnect();
      intersectionObserverRef.current = null;
      virtualRendererRef.current?.clearAll(true);
      virtualRendererRef.current = null;
      virtualRendererContainerRef.current = null;
      if (loadingTaskRef.current) {
        void loadingTaskRef.current.destroy().catch(() => {});
        loadingTaskRef.current = null;
      }
      pdfDocRef.current = null;
    };
  }, []);

  // Update current page and visible render window on window or panel resize
  useEffect(() => {
    const handleResize = () => {
      updateCurrentPage();
      if (containerRef.current && pagesContainerRef.current && virtualRendererRef.current) {
        const visible = collectVisiblePageNumbers(containerRef.current, pagesContainerRef.current);
        visiblePagesRef.current = new Set(visible);
        virtualRendererRef.current.setVisiblePages(visiblePagesRef.current, currentPageRef.current);
      }
    };
    window.addEventListener('resize', handleResize);
    let resizeObserver: ResizeObserver | null = null;
    if (activeTab === 'preview' && containerRef.current && typeof ResizeObserver !== 'undefined') {
      resizeObserver = new ResizeObserver(handleResize);
      resizeObserver.observe(containerRef.current);
    }
    return () => {
      window.removeEventListener('resize', handleResize);
      resizeObserver?.disconnect();
    };
  }, [activeTab, updateCurrentPage]);

  // Listen for toolbar 'Fit to Width' requests
  useEffect(() => {
    const handleFitWidthEvent = () => {
      const clamped = computeFitWidthZoom();
      if (clamped !== null && onZoomChange) {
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
      scrollLeftRef.current = Math.max(0, newScrollLeft);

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
      scrollLeftRef.current = container.scrollLeft;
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
    const canvas =
      Array.from(wrapper?.querySelectorAll<HTMLCanvasElement>('canvas') ?? []).find(
        (candidate) => candidate.style.position !== 'absolute',
      ) ?? null;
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
            onDownloadAndCompile={onDownloadAndCompile}
            hasMissingResources={hasMissingResources}
            isCompiling={isCompiling}
            compilationStatus={compilationStatus}
            onSelectLine={onSelectLine}
            engine={engine}
            compileShortcut={compileShortcut}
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
                    values={{ shortcut: compileShortcut, action: t('common:actions.compile') }}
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
