import * as pdfjsLib from 'pdfjs-dist';

export interface TextLayerTask {
  cancel: () => void;
}

export type TextLayerConstructorParams = ConstructorParameters<typeof pdfjsLib.TextLayer>[0];

export interface TextLayerInstance {
  render: () => Promise<unknown>;
  cancel: () => void;
}

export type AnnotationLayerConstructorParams = ConstructorParameters<typeof pdfjsLib.AnnotationLayer>[0];
export type AnnotationLayerRenderParams = Parameters<pdfjsLib.AnnotationLayer['render']>[0];
export type PdfLinkService = AnnotationLayerRenderParams['linkService'];

export interface AnnotationLayerInstance {
  render: (params: AnnotationLayerRenderParams) => Promise<void>;
}

export interface CreatePdfLinkServiceOptions {
  onExternalLink?: (url: string) => void;
  onInternalDestination: (pageNum: number) => void;
  linkTitlePrefix?: string;
}

export interface PdfLinkServiceAdapter extends PdfLinkService {
  readonly externalLinkEnabled: boolean;
}

export interface RenderPageTextLayerOptions {
  page: pdfjsLib.PDFPageProxy;
  wrapper: HTMLElement;
  scale: number;
  isCancelled: () => boolean;
  targetContainer?: HTMLElement | null;
  registerTextLayerTask?: (task: TextLayerTask) => void;
  unregisterTextLayerTask?: (task: TextLayerTask) => void;
  createTextLayer?: (params: TextLayerConstructorParams) => TextLayerInstance;
}

export interface RenderPageAnnotationLayerOptions {
  page: pdfjsLib.PDFPageProxy;
  wrapper: HTMLElement;
  scale: number;
  isCancelled: () => boolean;
  linkService: PdfLinkService;
  linkTitlePrefix?: string;
  targetContainer?: HTMLElement | null;
  createAnnotationLayer?: (params: AnnotationLayerConstructorParams) => AnnotationLayerInstance;
}

export interface RenderPagesOptions {
  pdfDoc: pdfjsLib.PDFDocumentProxy;
  pagesContainer: HTMLElement;
  scale: number;
  pixelRatio: number;
  isCancelled: () => boolean;
  onFirstPageDimensions?: (width: number, height: number) => void;
  registerRenderTask?: (task: pdfjsLib.RenderTask) => void;
  unregisterRenderTask?: (task: pdfjsLib.RenderTask) => void;
  createCanvas?: () => HTMLCanvasElement;
  enableTextLayer?: boolean;
  registerTextLayerTask?: (task: TextLayerTask) => void;
  unregisterTextLayerTask?: (task: TextLayerTask) => void;
  createTextLayer?: (params: TextLayerConstructorParams) => TextLayerInstance;
  enableAnnotationLayer?: boolean;
  linkService?: PdfLinkService;
  linkTitlePrefix?: string;
  createAnnotationLayer?: (params: AnnotationLayerConstructorParams) => AnnotationLayerInstance;
}

export const MAX_PDF_DEVICE_PIXEL_RATIO = 2.0;
export const DEFAULT_VIRTUAL_RENDER_BUFFER = 2;
export const DEFAULT_VIRTUAL_EVICT_BUFFER = 3;

export interface PdfPageDimensions {
  widthPt: number;
  heightPt: number;
}

export interface EnsurePdfPageWrappersOptions {
  pagesContainer: HTMLElement;
  numPages: number;
  scale: number;
  pageDimensions?: ReadonlyMap<number, PdfPageDimensions>;
  defaultDimensions: PdfPageDimensions;
}

export interface VirtualPageWindowOptions {
  visiblePages: Iterable<number>;
  numPages: number;
  renderBuffer?: number;
  evictBuffer?: number;
  fallbackPage?: number;
}

export interface VirtualPageWindow {
  renderPages: number[];
  keepSet: Set<number>;
  evictPages: number[];
}

export interface RenderSinglePageOptions {
  pdfDoc: pdfjsLib.PDFDocumentProxy;
  pagesContainer: HTMLElement;
  pageNum: number;
  scale: number;
  pixelRatio: number;
  isCancelled: () => boolean;
  onPageDimensions?: (pageNum: number, widthPt: number, heightPt: number) => void;
  onFirstPageDimensions?: (width: number, height: number) => void;
  registerRenderTask?: (task: pdfjsLib.RenderTask) => void;
  unregisterRenderTask?: (task: pdfjsLib.RenderTask) => void;
  createCanvas?: () => HTMLCanvasElement;
  enableTextLayer?: boolean;
  registerTextLayerTask?: (task: TextLayerTask) => void;
  unregisterTextLayerTask?: (task: TextLayerTask) => void;
  createTextLayer?: (params: TextLayerConstructorParams) => TextLayerInstance;
  enableAnnotationLayer?: boolean;
  linkService?: PdfLinkService;
  linkTitlePrefix?: string;
  createAnnotationLayer?: (params: AnnotationLayerConstructorParams) => AnnotationLayerInstance;
}

export interface RenderSinglePageOutcome {
  success: boolean;
  cancelled: boolean;
  error?: unknown;
  widthPt?: number;
  heightPt?: number;
}

export interface RenderPagesOutcome {
  success: boolean;
  cancelled: boolean;
  error?: unknown;
  renderedPages: number;
}

export interface VirtualizedPdfRendererOptions {
  pagesContainer: HTMLElement;
  renderBuffer?: number;
  evictBuffer?: number;
  createCanvas?: () => HTMLCanvasElement;
  createTextLayer?: (params: TextLayerConstructorParams) => TextLayerInstance;
  createAnnotationLayer?: (params: AnnotationLayerConstructorParams) => AnnotationLayerInstance;
  canEvictPage?: (pageNum: number, wrapper: HTMLElement) => boolean;
  onPageDimensions?: (pageNum: number, widthPt: number, heightPt: number) => void;
  onFirstPageDimensions?: (widthPt: number, heightPt: number) => void;
  onPageRendered?: (pageNum: number) => void;
  onError?: (pageNum: number, error: unknown) => void;
  onWindowSettled?: () => void;
}

export interface VirtualizedPdfRenderConfig {
  pdfDoc: pdfjsLib.PDFDocumentProxy;
  docToken: number;
  scale: number;
  pixelRatio?: number;
  enableTextLayer?: boolean;
  enableAnnotationLayer?: boolean;
  linkService?: PdfLinkService;
  linkTitlePrefix?: string;
}

export interface VirtualizedPdfRenderer {
  configure: (config: VirtualizedPdfRenderConfig) => void;
  setVisiblePages: (pages: Iterable<number>, fallbackPage?: number) => void;
  cancelActive: () => void;
  clearAll: (clearDom?: boolean) => void;
  waitForIdle: () => Promise<void>;
  getRenderedPages: () => number[];
}

/**
 * Caps the effective device pixel ratio at `MAX_PDF_DEVICE_PIXEL_RATIO` (`2.0`)
 * to prevent unbounded canvas backing-store allocation on ultra-high-DPI displays.
 */
export function getCappedPixelRatio(devicePixelRatio?: number): number {
  const raw =
    typeof devicePixelRatio === 'number'
      ? devicePixelRatio
      : typeof window !== 'undefined'
        ? window.devicePixelRatio
        : 1;
  if (!Number.isFinite(raw) || raw <= 0) {
    return 1;
  }
  return Math.min(raw, MAX_PDF_DEVICE_PIXEL_RATIO);
}

/**
 * Explicitly zeros a canvas backing store and detaches it from the DOM so
 * WebKitGTK / WebView2 release GPU/bitmap memory promptly.
 */
export function releaseCanvasBackingStore(canvas: HTMLCanvasElement | null | undefined): void {
  if (!canvas) return;
  canvas.width = 0;
  canvas.height = 0;
  canvas.remove?.();
}

/**
 * Releases a page wrapper's rendered canvas backing store and removes its
 * `.textLayer` and `.annotationLayer` children while keeping the `.pdf-page-wrapper`
 * geometry placeholder intact.
 */
export function releasePdfPageContent(wrapper: HTMLElement): boolean {
  let released = false;

  if (typeof wrapper.querySelectorAll === 'function') {
    const canvases = Array.from(wrapper.querySelectorAll('canvas'));
    for (const canvas of canvases) {
      releaseCanvasBackingStore(canvas);
      released = true;
    }
  }

  let safety = 0;
  while (safety < 16) {
    const remainingCanvas = wrapper.querySelector('canvas');
    if (!remainingCanvas) break;
    releaseCanvasBackingStore(remainingCanvas);
    released = true;
    if (wrapper.querySelector('canvas') === remainingCanvas) break;
    safety++;
  }

  const textLayer = wrapper.querySelector('.textLayer');
  if (textLayer) {
    textLayer.remove();
    released = true;
  }

  const annotationLayer = wrapper.querySelector('.annotationLayer');
  if (annotationLayer) {
    annotationLayer.remove();
    released = true;
  }

  if (wrapper.dataset && 'pdfRenderedKey' in wrapper.dataset) {
    delete wrapper.dataset.pdfRenderedKey;
  }

  return released;
}

/**
 * Computes the virtualized render and eviction windows for a continuous PDF stack.
 * `renderPages` is ordered with directly visible pages first, then buffered
 * neighbors outward from the viewport center.
 */
export function computeVirtualPageWindow(options: VirtualPageWindowOptions): VirtualPageWindow {
  const { numPages } = options;
  if (!Number.isInteger(numPages) || numPages <= 0) {
    return { renderPages: [], keepSet: new Set<number>(), evictPages: [] };
  }

  const renderBuffer = Math.max(0, Math.floor(options.renderBuffer ?? DEFAULT_VIRTUAL_RENDER_BUFFER));
  const evictBuffer = Math.max(renderBuffer, Math.floor(options.evictBuffer ?? DEFAULT_VIRTUAL_EVICT_BUFFER));

  const visibleSet = new Set<number>();
  for (const pageNum of options.visiblePages) {
    if (Number.isInteger(pageNum) && pageNum >= 1 && pageNum <= numPages) {
      visibleSet.add(pageNum);
    }
  }

  if (visibleSet.size === 0) {
    const fallback = Math.min(Math.max(Math.floor(options.fallbackPage ?? 1), 1), numPages);
    visibleSet.add(fallback);
  }

  let minVisible = numPages;
  let maxVisible = 1;
  for (const pageNum of visibleSet) {
    if (pageNum < minVisible) minVisible = pageNum;
    if (pageNum > maxVisible) maxVisible = pageNum;
  }

  const center = (minVisible + maxVisible) / 2;
  const renderStart = Math.max(1, minVisible - renderBuffer);
  const renderEnd = Math.min(numPages, maxVisible + renderBuffer);

  const renderPages: number[] = [];
  for (let pageNum = renderStart; pageNum <= renderEnd; pageNum++) {
    renderPages.push(pageNum);
  }
  renderPages.sort((a, b) => {
    const aVisible = visibleSet.has(a) ? 0 : 1;
    const bVisible = visibleSet.has(b) ? 0 : 1;
    if (aVisible !== bVisible) return aVisible - bVisible;
    const distDiff = Math.abs(a - center) - Math.abs(b - center);
    if (Math.abs(distDiff) > 1e-6) return distDiff;
    return a - b;
  });

  const keepStart = Math.max(1, minVisible - evictBuffer);
  const keepEnd = Math.min(numPages, maxVisible + evictBuffer);
  const keepSet = new Set<number>();
  for (let pageNum = keepStart; pageNum <= keepEnd; pageNum++) {
    keepSet.add(pageNum);
  }

  const evictPages: number[] = [];
  for (let pageNum = 1; pageNum <= numPages; pageNum++) {
    if (!keepSet.has(pageNum)) {
      evictPages.push(pageNum);
    }
  }

  return { renderPages, keepSet, evictPages };
}

/**
 * Ensures `#pdf-page-1`..`#pdf-page-N` placeholders exist with accurate scaled
 * CSS dimensions while reusing existing wrappers and scaling committed canvases
 * smoothly in place until replacements render.
 */
export function ensurePdfPageWrappers(options: EnsurePdfPageWrappersOptions): HTMLDivElement[] {
  const { pagesContainer, numPages, scale, pageDimensions, defaultDimensions } = options;

  const existingWrappers = Array.from(
    pagesContainer.querySelectorAll<HTMLDivElement>('.pdf-page-wrapper'),
  );
  for (const staleWrapper of existingWrappers) {
    const match = staleWrapper.id.match(/^pdf-page-(\d+)$/);
    const pageNum = match ? Number(match[1]) : 0;
    if (!match || pageNum < 1 || pageNum > numPages) {
      releasePdfPageContent(staleWrapper);
      staleWrapper.remove();
    }
  }

  if (numPages <= 0) {
    return [];
  }

  const orderedWrappers: HTMLDivElement[] = [];
  for (let pageNum = 1; pageNum <= numPages; pageNum++) {
    let wrapper = pagesContainer.querySelector<HTMLDivElement>(`#pdf-page-${pageNum}`);
    if (!wrapper) {
      wrapper = pagesContainer.ownerDocument.createElement('div');
      wrapper.id = `pdf-page-${pageNum}`;
      wrapper.className = 'pdf-page-wrapper';
      pagesContainer.appendChild(wrapper);
    }

    if (wrapper.dataset) {
      wrapper.dataset.pageNumber = String(pageNum);
    }
    wrapper.style.position = 'relative';

    const dims = pageDimensions?.get(pageNum) ?? defaultDimensions;
    const logicalWidth = dims.widthPt * scale;
    const logicalHeight = dims.heightPt * scale;
    wrapper.style.width = `${logicalWidth}px`;
    wrapper.style.height = `${logicalHeight}px`;

    const existingCanvas = wrapper.querySelector('canvas');
    if (existingCanvas && existingCanvas.style.position !== 'absolute') {
      existingCanvas.style.width = `${logicalWidth}px`;
      existingCanvas.style.height = `${logicalHeight}px`;
    }

    orderedWrappers.push(wrapper);
  }

  return orderedWrappers;
}

function isCancellationError(error: unknown): boolean {
  if (!error || typeof error !== 'object' || !('name' in error)) {
    return false;
  }
  const name = (error as { name: string }).name;
  return name === 'AbortException' || name === 'RenderingCancelledException';
}

/**
 * Returns the platform-appropriate primary modifier key label (`Cmd` or `Ctrl`).
 */
export function getPdfModifierLabel(): 'Cmd' | 'Ctrl' {
  if (typeof navigator !== 'undefined' && /Mac|iPhone|iPad|iPod/i.test(navigator.platform || navigator.userAgent)) {
    return 'Cmd';
  }
  return 'Ctrl';
}

function isAllowedExternalUrl(url: string): boolean {
  try {
    const parsed = new URL(url);
    return parsed.protocol === 'http:' || parsed.protocol === 'https:' || parsed.protocol === 'mailto:';
  } catch {
    return false;
  }
}

/**
 * Creates a PDF.js `IPDFLinkService` adapter that validates external URLs and
 * resolves internal named/explicit destinations via `pdfDoc`.
 */
export function createPdfLinkService(
  pdfDoc: pdfjsLib.PDFDocumentProxy,
  options: CreatePdfLinkServiceOptions,
): PdfLinkServiceAdapter {
  const { onInternalDestination, linkTitlePrefix = `${getPdfModifierLabel()}+Click to follow link` } = options;
  let currentPage = 1;
  let currentRotation = 0;

  return {
    get pagesCount() {
      return pdfDoc.numPages;
    },
    get page() {
      return currentPage;
    },
    set page(value: number) {
      currentPage = value;
    },
    get rotation() {
      return currentRotation;
    },
    set rotation(value: number) {
      currentRotation = value;
    },
    get isInPresentationMode() {
      return false;
    },
    get externalLinkEnabled() {
      return true;
    },
    set externalLinkEnabled(_value: boolean) {
      // External links are always enabled and mediated by click handlers
    },
    addLinkAttributes(link: HTMLAnchorElement, url: string, _newWindow?: boolean) {
      if (!isAllowedExternalUrl(url)) {
        link.removeAttribute('href');
        delete link.dataset.pdfExternalUrl;
        return;
      }
      link.href = url;
      link.rel = 'noopener noreferrer';
      link.draggable = false;
      link.dataset.pdfExternalUrl = url;
      link.title = `${linkTitlePrefix} (${url})`;
    },
    getDestinationHash(dest: unknown): string {
      if (!dest) return '#';
      if (typeof dest === 'string') {
        return `#${encodeURIComponent(dest)}`;
      }
      return '#dest';
    },
    getAnchorUrl(hash: unknown): string {
      if (typeof hash === 'string' && hash.startsWith('#')) {
        return hash;
      }
      return hash ? `#${String(hash)}` : '#';
    },
    async goToDestination(dest: string | unknown[]): Promise<void> {
      try {
        const explicitDest =
          typeof dest === 'string'
            ? await pdfDoc.getDestination(dest)
            : Array.isArray(dest)
              ? dest
              : null;
        if (!explicitDest || explicitDest.length === 0) return;

        const targetRef = explicitDest[0];
        let pageIndex: number | null = null;
        if (typeof targetRef === 'object' && targetRef !== null) {
          pageIndex = await pdfDoc.getPageIndex(
            targetRef as Parameters<pdfjsLib.PDFDocumentProxy['getPageIndex']>[0],
          );
        } else if (typeof targetRef === 'number' && Number.isInteger(targetRef)) {
          pageIndex = targetRef;
        }

        if (pageIndex !== null && pageIndex >= 0 && pageIndex < pdfDoc.numPages) {
          onInternalDestination(pageIndex + 1);
        }
      } catch (err: unknown) {
        console.warn('Failed to navigate to PDF destination:', err);
      }
    },
    goToPage(val: number | string): void {
      const pageNum = typeof val === 'number' ? val : Number.parseInt(val, 10);
      if (Number.isInteger(pageNum) && pageNum >= 1 && pageNum <= pdfDoc.numPages) {
        onInternalDestination(pageNum);
      }
    },
    executeNamedAction(action: string): void {
      if (action === 'FirstPage') {
        onInternalDestination(1);
      } else if (action === 'LastPage') {
        onInternalDestination(pdfDoc.numPages);
      } else if (action === 'PrevPage') {
        onInternalDestination(Math.max(1, currentPage - 1));
      } else if (action === 'NextPage') {
        onInternalDestination(Math.min(pdfDoc.numPages, currentPage + 1));
      }
    },
    executeSetOCGState(_action: object): void {},
    setHash(_hash: string): void {},
  };
}

export interface PdfLinkClickMessages {
  followExternalLink?: string;
  openLabel?: string;
  jumpInternalDestination?: string;
  jumpLabel?: string;
}

export interface PdfLinkClickCoordinationOptions {
  event: {
    target: EventTarget | null;
    ctrlKey: boolean;
    metaKey: boolean;
    altKey: boolean;
    shiftKey: boolean;
    clientX: number;
    clientY: number;
    preventDefault: () => void;
    stopPropagation: () => void;
  };
  pointerDownPos: { x: number; y: number } | null;
  isPanning?: boolean;
  isSpaceDown?: boolean;
  bypassModifierRef: { current: boolean };
  onOpenExternalUrl: (url: string) => void;
  showInfoToast: (
    message: string,
    options: {
      description?: string;
      duration: number;
      action: { label: string; onClick: () => void };
    },
  ) => void;
  messages?: PdfLinkClickMessages;
}

/**
 * Coordinates clicks on PDF.js `.annotationLayer a` elements so plain clicks
 * prompt with a toast action while `Ctrl/Cmd + Click` follows the link.
 */
export function handlePdfAnnotationLinkClickCapture(options: PdfLinkClickCoordinationOptions): boolean {
  const {
    event,
    pointerDownPos,
    isPanning = false,
    isSpaceDown = false,
    bypassModifierRef,
    onOpenExternalUrl,
    showInfoToast,
    messages,
  } = options;

  const targetEl = event.target as HTMLElement | null;
  const anchor = targetEl?.closest<HTMLAnchorElement>('.annotationLayer a') ?? null;
  if (!anchor) {
    return false;
  }

  if (bypassModifierRef.current) {
    bypassModifierRef.current = false;
    return true;
  }

  if (isPanning || isSpaceDown) {
    event.preventDefault();
    event.stopPropagation();
    return true;
  }

  if (pointerDownPos && Math.hypot(event.clientX - pointerDownPos.x, event.clientY - pointerDownPos.y) > 4) {
    event.preventDefault();
    event.stopPropagation();
    return true;
  }

  const externalUrl = anchor.dataset.pdfExternalUrl;
  const href = anchor.getAttribute('href');
  const isInternal = Boolean(!externalUrl && href && href.startsWith('#'));

  if (!externalUrl && !isInternal) {
    return false;
  }

  const hasModifier = (event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey;
  if (hasModifier) {
    if (externalUrl) {
      event.preventDefault();
      event.stopPropagation();
      onOpenExternalUrl(externalUrl);
    }
    return true;
  }

  event.preventDefault();
  event.stopPropagation();
  const modLabel = getPdfModifierLabel();

  if (externalUrl) {
    showInfoToast(messages?.followExternalLink ?? `Hold ${modLabel} + Click to follow link`, {
      description: externalUrl,
      duration: 2500,
      action: {
        label: messages?.openLabel ?? 'Open',
        onClick: () => {
          onOpenExternalUrl(externalUrl);
        },
      },
    });
  } else {
    showInfoToast(messages?.jumpInternalDestination ?? `Hold ${modLabel} + Click to jump to destination`, {
      duration: 2200,
      action: {
        label: messages?.jumpLabel ?? 'Jump',
        onClick: () => {
          bypassModifierRef.current = true;
          anchor.click();
        },
      },
    });
  }

  return true;
}

/**
 * Adds `.selecting` to the active `.textLayer` during drag selection so
 * `.annotationLayer` links do not intercept pointer drag events.
 */
export function trackTextLayerSelection(target: EventTarget | null): () => void {
  const textLayer = (target as HTMLElement | null)?.closest<HTMLElement>('.textLayer') ?? null;
  if (!textLayer || typeof window === 'undefined') {
    return () => {};
  }

  textLayer.classList.add('selecting');
  const clear = () => {
    textLayer.classList.remove('selecting');
    window.removeEventListener('mouseup', clear);
    window.removeEventListener('blur', clear);
  };

  window.addEventListener('mouseup', clear);
  window.addEventListener('blur', clear);
  return clear;
}

/**
 * Renders a PDF page's selectable text layer into a staging container and
 * commits it atomically once complete so prior layers remain intact on cancel.
 */
export async function renderPageTextLayer(
  options: RenderPageTextLayerOptions
): Promise<{ cancelled: boolean }> {
  const {
    page,
    wrapper,
    scale,
    isCancelled,
    targetContainer,
    registerTextLayerTask,
    unregisterTextLayerTask,
    createTextLayer = (params) => new pdfjsLib.TextLayer(params),
  } = options;

  if (isCancelled()) {
    return { cancelled: true };
  }

  if (typeof page.streamTextContent !== 'function') {
    return { cancelled: false };
  }

  const textViewport = page.getViewport({ scale });
  wrapper.style.setProperty?.('--scale-factor', String(scale));

  const stagingTextLayer = wrapper.ownerDocument.createElement('div');
  stagingTextLayer.className = 'textLayer';
  stagingTextLayer.style.setProperty?.('--scale-factor', String(scale));
  stagingTextLayer.style.zIndex = '2';

  let task: TextLayerTask | null = null;

  try {
    const textLayer = createTextLayer({
      textContentSource: page.streamTextContent(),
      container: stagingTextLayer,
      viewport: textViewport,
    });
    task = { cancel: () => textLayer.cancel() };
    registerTextLayerTask?.(task);

    await textLayer.render();

    if (isCancelled()) {
      stagingTextLayer.remove();
      return { cancelled: true };
    }

    if (targetContainer) {
      targetContainer.style.setProperty?.('--scale-factor', String(scale));
      targetContainer.style.zIndex = '2';
      targetContainer.style.width = stagingTextLayer.style.width;
      targetContainer.style.height = stagingTextLayer.style.height;
      targetContainer.replaceChildren(...Array.from(stagingTextLayer.childNodes));
    } else {
      const existingTextLayer = wrapper.querySelector('.textLayer');
      if (existingTextLayer) {
        wrapper.replaceChild(stagingTextLayer, existingTextLayer);
      } else {
        wrapper.appendChild(stagingTextLayer);
      }
    }

    return { cancelled: false };
  } catch (error: unknown) {
    stagingTextLayer.remove();
    if (isCancelled() || isCancellationError(error)) {
      return { cancelled: true };
    }
    throw error;
  } finally {
    if (task) {
      unregisterTextLayerTask?.(task);
    }
  }
}

/**
 * Renders a PDF page's interactive link/annotation layer into a staging container
 * and commits it atomically once complete.
 */
export async function renderPageAnnotationLayer(
  options: RenderPageAnnotationLayerOptions
): Promise<{ cancelled: boolean }> {
  const {
    page,
    wrapper,
    scale,
    isCancelled,
    linkService,
    linkTitlePrefix = `${getPdfModifierLabel()}+Click to follow link`,
    targetContainer,
    createAnnotationLayer = (params) => new pdfjsLib.AnnotationLayer(params),
  } = options;

  if (isCancelled()) {
    return { cancelled: true };
  }

  if (typeof page.getAnnotations !== 'function') {
    return { cancelled: false };
  }

  const annotations = await page.getAnnotations({ intent: 'display' });
  if (isCancelled()) {
    return { cancelled: true };
  }

  if (annotations.length === 0) {
    if (targetContainer) {
      targetContainer.replaceChildren();
    } else {
      wrapper.querySelector('.annotationLayer')?.remove();
    }
    return { cancelled: false };
  }

  const textViewport = page.getViewport({ scale });
  wrapper.style.setProperty?.('--scale-factor', String(scale));

  const stagingAnnotationLayer = wrapper.ownerDocument.createElement('div') as HTMLDivElement;
  stagingAnnotationLayer.className = 'annotationLayer';
  stagingAnnotationLayer.style.setProperty?.('--scale-factor', String(scale));
  stagingAnnotationLayer.style.zIndex = '3';

  try {
    const annotationLayer = createAnnotationLayer({
      div: stagingAnnotationLayer,
      page,
      viewport: textViewport,
      accessibilityManager: null,
      annotationCanvasMap: null,
      annotationEditorUIManager: null,
      structTreeLayer: null,
    });

    await annotationLayer.render({
      viewport: textViewport,
      div: stagingAnnotationLayer,
      annotations,
      page,
      linkService,
      renderForms: false,
    });

    if (isCancelled()) {
      stagingAnnotationLayer.remove();
      return { cancelled: true };
    }

    if (typeof stagingAnnotationLayer.querySelectorAll === 'function') {
      const internalLinks = stagingAnnotationLayer.querySelectorAll<HTMLAnchorElement>('a[href^="#"]');
      internalLinks.forEach((anchor) => {
        anchor.draggable = false;
        if (!anchor.title) {
          anchor.title = linkTitlePrefix;
        }
      });
    }

    if (targetContainer) {
      targetContainer.style.setProperty?.('--scale-factor', String(scale));
      targetContainer.style.zIndex = '3';
      targetContainer.style.width = stagingAnnotationLayer.style.width;
      targetContainer.style.height = stagingAnnotationLayer.style.height;
      targetContainer.replaceChildren(...Array.from(stagingAnnotationLayer.childNodes));
    } else {
      const existingAnnotationLayer = wrapper.querySelector('.annotationLayer');
      if (existingAnnotationLayer) {
        wrapper.replaceChild(stagingAnnotationLayer, existingAnnotationLayer);
      } else {
        wrapper.appendChild(stagingAnnotationLayer);
      }
    }

    return { cancelled: false };
  } catch (error: unknown) {
    stagingAnnotationLayer.remove();
    if (isCancelled() || isCancellationError(error)) {
      return { cancelled: true };
    }
    throw error;
  }
}

/**
 * Renders a single PDF page into an attached staging canvas underneath any
 * existing canvas, swaps atomically, releases the replaced canvas backing store,
 * and updates optional TextLayer / AnnotationLayer overlays.
 */
export async function renderSinglePdfPage(
  options: RenderSinglePageOptions
): Promise<RenderSinglePageOutcome> {
  const {
    pdfDoc,
    pagesContainer,
    pageNum,
    scale,
    pixelRatio,
    isCancelled,
    onPageDimensions,
    onFirstPageDimensions,
    registerRenderTask,
    unregisterRenderTask,
    createCanvas = () => document.createElement('canvas'),
    enableTextLayer = false,
    registerTextLayerTask,
    unregisterTextLayerTask,
    createTextLayer,
    enableAnnotationLayer = false,
    linkService,
    linkTitlePrefix,
    createAnnotationLayer,
  } = options;

  if (isCancelled()) {
    return { success: false, cancelled: true };
  }

  const effectivePixelRatio = getCappedPixelRatio(pixelRatio);
  let stagingCanvas: HTMLCanvasElement | null = null;
  let renderTask: pdfjsLib.RenderTask | null = null;
  let wrapper: HTMLDivElement | null = null;
  let currentCanvas: HTMLCanvasElement | null = null;
  let previousCurrentCanvasPosition = '';
  let previousCurrentCanvasZIndex = '';

  try {
    const page = await pdfDoc.getPage(pageNum);
    if (isCancelled()) {
      return { success: false, cancelled: true };
    }

    const unscaledViewport = page.getViewport({ scale: 1.0 });
    onPageDimensions?.(pageNum, unscaledViewport.width, unscaledViewport.height);
    if (pageNum === 1 && onFirstPageDimensions) {
      onFirstPageDimensions(unscaledViewport.width, unscaledViewport.height);
    }

    const viewport = page.getViewport({ scale: scale * effectivePixelRatio });
    const logicalWidth = viewport.width / effectivePixelRatio;
    const logicalHeight = viewport.height / effectivePixelRatio;

    wrapper = pagesContainer.querySelector<HTMLDivElement>(`#pdf-page-${pageNum}`);
    if (!wrapper) {
      wrapper = pagesContainer.ownerDocument.createElement('div');
      wrapper.id = `pdf-page-${pageNum}`;
      wrapper.className = 'pdf-page-wrapper';
      if (wrapper.dataset) {
        wrapper.dataset.pageNumber = String(pageNum);
      }
      pagesContainer.appendChild(wrapper);
    }

    currentCanvas = wrapper.querySelector('canvas');
    if (!currentCanvas) {
      wrapper.style.width = `${logicalWidth}px`;
      wrapper.style.height = `${logicalHeight}px`;
    } else {
      previousCurrentCanvasPosition = currentCanvas.style.position;
      previousCurrentCanvasZIndex = currentCanvas.style.zIndex;
      currentCanvas.style.position = 'relative';
      currentCanvas.style.zIndex = '1';
    }
    wrapper.style.position = 'relative';

    stagingCanvas = createCanvas();
    stagingCanvas.width = Math.ceil(viewport.width);
    stagingCanvas.height = Math.ceil(viewport.height);
    stagingCanvas.style.width = `${logicalWidth}px`;
    stagingCanvas.style.height = `${logicalHeight}px`;
    stagingCanvas.style.position = 'absolute';
    stagingCanvas.style.left = '0';
    stagingCanvas.style.top = '0';
    stagingCanvas.style.zIndex = currentCanvas ? '0' : '';
    stagingCanvas.style.visibility = 'visible';
    wrapper.appendChild(stagingCanvas);

    const context = stagingCanvas.getContext('2d', { alpha: false });
    if (!context) {
      throw new Error(`Failed to obtain 2D context for page ${pageNum}`);
    }

    context.fillStyle = '#FFFFFF';
    context.fillRect(0, 0, stagingCanvas.width, stagingCanvas.height);

    renderTask = page.render({ canvasContext: context, viewport });
    registerRenderTask?.(renderTask);
    await renderTask.promise;

    if (isCancelled()) {
      releaseCanvasBackingStore(stagingCanvas);
      if (currentCanvas) {
        currentCanvas.style.position = previousCurrentCanvasPosition;
        currentCanvas.style.zIndex = previousCurrentCanvasZIndex;
      }
      return { success: false, cancelled: true };
    }

    stagingCanvas.style.position = 'static';
    stagingCanvas.style.left = '';
    stagingCanvas.style.top = '';
    stagingCanvas.style.zIndex = '';
    stagingCanvas.style.visibility = 'visible';
    wrapper.style.width = `${logicalWidth}px`;
    wrapper.style.height = `${logicalHeight}px`;

    if (currentCanvas) {
      wrapper.replaceChild(stagingCanvas, currentCanvas);
      currentCanvas.width = 0;
      currentCanvas.height = 0;
    }

    if (enableTextLayer) {
      try {
        const textOutcome = await renderPageTextLayer({
          page,
          wrapper,
          scale,
          isCancelled,
          registerTextLayerTask,
          unregisterTextLayerTask,
          createTextLayer,
        });
        if (textOutcome.cancelled || isCancelled()) {
          return { success: false, cancelled: true };
        }
      } catch (textError: unknown) {
        if (isCancelled() || isCancellationError(textError)) {
          return { success: false, cancelled: true };
        }
        console.warn(`Failed to render text layer for page ${pageNum}:`, textError);
      }
    }

    if (enableAnnotationLayer && linkService) {
      try {
        const annotationOutcome = await renderPageAnnotationLayer({
          page,
          wrapper,
          scale,
          isCancelled,
          linkService,
          linkTitlePrefix,
          createAnnotationLayer,
        });
        if (annotationOutcome.cancelled || isCancelled()) {
          return { success: false, cancelled: true };
        }
      } catch (annotationError: unknown) {
        if (isCancelled() || isCancellationError(annotationError)) {
          return { success: false, cancelled: true };
        }
        console.warn(`Failed to render annotation layer for page ${pageNum}:`, annotationError);
      }
    }

    return {
      success: true,
      cancelled: false,
      widthPt: unscaledViewport.width,
      heightPt: unscaledViewport.height,
    };
  } catch (error: unknown) {
    releaseCanvasBackingStore(stagingCanvas);
    if (currentCanvas) {
      currentCanvas.style.position = previousCurrentCanvasPosition;
      currentCanvas.style.zIndex = previousCurrentCanvasZIndex;
    }
    const isRenderCancellation = isCancelled() || isCancellationError(error);
    if (isRenderCancellation) {
      return { success: false, cancelled: true };
    }
    return { success: false, cancelled: false, error };
  } finally {
    if (renderTask) {
      unregisterRenderTask?.(renderTask);
    }
  }
}

/**
 * Renders pages in order and commits each finished page before starting the next.
 * An attached staging canvas renders underneath the current page until it is
 * complete, while bounding extra canvas memory to one page.
 */
export async function renderPdfPagesSequentially(
  options: RenderPagesOptions
): Promise<RenderPagesOutcome> {
  const {
    pdfDoc,
    pagesContainer,
    scale,
    pixelRatio,
    isCancelled,
    onFirstPageDimensions,
    registerRenderTask,
    unregisterRenderTask,
    createCanvas,
    enableTextLayer = false,
    registerTextLayerTask,
    unregisterTextLayerTask,
    createTextLayer,
    enableAnnotationLayer = false,
    linkService,
    linkTitlePrefix,
    createAnnotationLayer,
  } = options;

  let renderedPages = 0;

  for (let pageNum = 1; pageNum <= pdfDoc.numPages; pageNum++) {
    const outcome = await renderSinglePdfPage({
      pdfDoc,
      pagesContainer,
      pageNum,
      scale,
      pixelRatio,
      isCancelled,
      onFirstPageDimensions,
      registerRenderTask,
      unregisterRenderTask,
      createCanvas,
      enableTextLayer,
      registerTextLayerTask,
      unregisterTextLayerTask,
      createTextLayer,
      enableAnnotationLayer,
      linkService,
      linkTitlePrefix,
      createAnnotationLayer,
    });

    if (outcome.cancelled) {
      return { success: false, cancelled: true, renderedPages };
    }
    if (!outcome.success) {
      return { success: false, cancelled: false, error: outcome.error, renderedPages };
    }

    renderedPages++;
  }

  if (isCancelled()) {
    return { success: false, cancelled: true, renderedPages };
  }

  const wrappers = pagesContainer.querySelectorAll<HTMLDivElement>('.pdf-page-wrapper');
  wrappers.forEach((pageWrapper) => {
    const match = pageWrapper.id.match(/^pdf-page-(\d+)$/);
    if (match && Number(match[1]) > pdfDoc.numPages) {
      releasePdfPageContent(pageWrapper);
      pageWrapper.remove();
    }
  });

  pagesContainer.style.transform = 'none';
  return { success: true, cancelled: false, renderedPages };
}

/**
 * Creates a single-flight virtualized page scheduler that renders visible pages
 * and a bounded neighbor buffer in priority order while evicting off-window
 * canvas backing stores and layers.
 */
export function createVirtualizedPdfRenderer(
  options: VirtualizedPdfRendererOptions
): VirtualizedPdfRenderer {
  const {
    pagesContainer,
    renderBuffer = DEFAULT_VIRTUAL_RENDER_BUFFER,
    evictBuffer = DEFAULT_VIRTUAL_EVICT_BUFFER,
    createCanvas,
    createTextLayer,
    createAnnotationLayer,
    canEvictPage,
    onPageDimensions,
    onFirstPageDimensions,
    onPageRendered,
    onError,
    onWindowSettled,
  } = options;

  let activeConfig: (VirtualizedPdfRenderConfig & { pixelRatio: number }) | null = null;
  let configSeq = 0;
  let visiblePages = new Set<number>();
  let fallbackPage = 1;
  const renderedKeys = new Map<number, string>();
  const activeTasks = new Set<{ cancel: () => void }>();
  let activePageNum: number | null = null;
  let activePageCancel: (() => void) | null = null;
  let loopPromise: Promise<void> | null = null;
  let pendingReconcile = false;
  let settledForSeq = -1;

  const buildTargetKey = (config: VirtualizedPdfRenderConfig & { pixelRatio: number }): string =>
    `${config.docToken}:${config.scale}:${config.pixelRatio}`;

  const cancelInFlight = () => {
    configSeq++;
    activePageCancel?.();
    activePageCancel = null;
    for (const task of Array.from(activeTasks)) {
      try {
        task.cancel();
      } catch {
        // Task may already be finished
      }
    }
    activeTasks.clear();
    activePageNum = null;
  };

  const evictOffWindowPages = (config: VirtualizedPdfRenderConfig & { pixelRatio: number }) => {
    const targetKey = buildTargetKey(config);
    const windowState = computeVirtualPageWindow({
      visiblePages,
      numPages: config.pdfDoc.numPages,
      renderBuffer,
      evictBuffer,
      fallbackPage,
    });

    for (const pageNum of windowState.evictPages) {
      const wrapper = pagesContainer.querySelector<HTMLDivElement>(`#pdf-page-${pageNum}`);
      if (!wrapper) {
        renderedKeys.delete(pageNum);
        continue;
      }

      if (canEvictPage && !canEvictPage(pageNum, wrapper)) {
        continue;
      }

      const hadRendered = renderedKeys.has(pageNum);
      const released = releasePdfPageContent(wrapper);
      if (hadRendered || released) {
        renderedKeys.delete(pageNum);
      }
    }

    for (const pageNum of Array.from(renderedKeys.keys())) {
      if (pageNum > config.pdfDoc.numPages) {
        renderedKeys.delete(pageNum);
      }
    }

    // Abort an off-window render immediately so newly visible pages take priority.
    if (activePageNum !== null && !windowState.renderPages.includes(activePageNum)) {
      activePageCancel?.();
      activePageCancel = null;
      for (const task of Array.from(activeTasks)) {
        try {
          task.cancel();
        } catch {
          // Task may already be finished
        }
      }
      activeTasks.clear();
      activePageNum = null;
    }

    return { windowState, targetKey };
  };

  const runLoop = async () => {
    while (activeConfig) {
      pendingReconcile = false;
      const config = activeConfig;
      const runSeq = configSeq;
      const { windowState, targetKey } = evictOffWindowPages(config);

      const nextPage = windowState.renderPages.find(
        (pageNum) => renderedKeys.get(pageNum) !== targetKey,
      );

      if (nextPage === undefined) {
        if (settledForSeq !== runSeq) {
          settledForSeq = runSeq;
          onWindowSettled?.();
        }
        if (pendingReconcile && activeConfig) {
          continue;
        }
        break;
      }

      let pageAborted = false;
      activePageNum = nextPage;
      activePageCancel = () => {
        pageAborted = true;
      };

      const isPageCancelled = () => pageAborted || configSeq !== runSeq || activeConfig !== config;

      const outcome = await renderSinglePdfPage({
        pdfDoc: config.pdfDoc,
        pagesContainer,
        pageNum: nextPage,
        scale: config.scale,
        pixelRatio: config.pixelRatio,
        isCancelled: isPageCancelled,
        onPageDimensions,
        onFirstPageDimensions,
        registerRenderTask: (task) => {
          activeTasks.add(task);
        },
        unregisterRenderTask: (task) => {
          activeTasks.delete(task);
        },
        createCanvas,
        enableTextLayer: config.enableTextLayer ?? false,
        registerTextLayerTask: (task) => {
          activeTasks.add(task);
        },
        unregisterTextLayerTask: (task) => {
          activeTasks.delete(task);
        },
        createTextLayer,
        enableAnnotationLayer: config.enableAnnotationLayer ?? false,
        linkService: config.linkService,
        linkTitlePrefix: config.linkTitlePrefix,
        createAnnotationLayer,
      });

      activePageNum = null;
      activePageCancel = null;

      if (outcome.cancelled || configSeq !== runSeq || activeConfig !== config) {
        continue;
      }

      if (!outcome.success) {
        onError?.(nextPage, outcome.error);
        break;
      }

      renderedKeys.set(nextPage, targetKey);
      const wrapper = pagesContainer.querySelector<HTMLDivElement>(`#pdf-page-${nextPage}`);
      if (wrapper?.dataset) {
        wrapper.dataset.pdfRenderedKey = targetKey;
      }
      onPageRendered?.(nextPage);
    }
  };

  const ensureLoop = () => {
    if (!activeConfig) return;
    pendingReconcile = true;
    evictOffWindowPages(activeConfig);
    if (loopPromise) return;

    const currentPromise = runLoop().finally(() => {
      if (loopPromise === currentPromise) {
        loopPromise = null;
      }
      if (pendingReconcile && activeConfig) {
        ensureLoop();
      }
    });
    loopPromise = currentPromise;
  };

  return {
    configure(config: VirtualizedPdfRenderConfig) {
      cancelInFlight();
      activeConfig = {
        ...config,
        pixelRatio: getCappedPixelRatio(config.pixelRatio),
      };
    },
    setVisiblePages(pages: Iterable<number>, nextFallbackPage?: number) {
      visiblePages = new Set(pages);
      if (typeof nextFallbackPage === 'number' && Number.isFinite(nextFallbackPage)) {
        fallbackPage = Math.max(1, Math.floor(nextFallbackPage));
      }
      ensureLoop();
    },
    cancelActive() {
      cancelInFlight();
    },
    clearAll(clearDom = false) {
      activeConfig = null;
      cancelInFlight();
      renderedKeys.clear();
      visiblePages.clear();
      const wrappers = Array.from(
        pagesContainer.querySelectorAll<HTMLDivElement>('.pdf-page-wrapper'),
      );
      for (const wrapper of wrappers) {
        releasePdfPageContent(wrapper);
        if (clearDom) {
          wrapper.remove();
        }
      }
      if (clearDom && 'innerHTML' in pagesContainer) {
        pagesContainer.innerHTML = '';
      }
    },
    async waitForIdle() {
      while (loopPromise) {
        await loopPromise;
      }
    },
    getRenderedPages() {
      return Array.from(renderedKeys.keys()).sort((a, b) => a - b);
    },
  };
}
