# PDF Preview Rendering

## Current behavior

The desktop preview uses PDF.js to parse the PDF in its worker (`isOffscreenCanvasSupported: false`) and paints pages to HTML canvases capped at `devicePixelRatio <= 2.0`. `getCappedPixelRatio` in `src/components/pdfRenderingHelpers.ts` enforces `MAX_PDF_DEVICE_PIXEL_RATIO = 2.0` (falling back to `1` for non-positive or non-finite values) across `PdfView.tsx` (`syncAndScheduleVirtualRender`), `pdfRenderingHelpers.ts` (`renderSinglePdfPage` and `createVirtualizedPdfRenderer`), and `ImageViewerModal.tsx` (single-page PDF figure preview).

### Lazy Virtualization & Bounded Canvas Memory

- **Persistent page wrapper geometry:** On document load and zoom changes (debounced by 180 ms when wrappers are already mounted), `ensurePdfPageWrappers` creates or resizes `#pdf-page-1`..`#pdf-page-N` `.pdf-page-wrapper` placeholders with scaled CSS dimensions (`widthPt * scale`, `heightPt * scale`), and `hydrateRemainingPageDimensions` progressively updates unrendered page dimensions. Keeping `.pdf-page-wrapper` geometry intact in the DOM preserves total scroll height, focal/proportional scroll anchoring across zoom and recompilation, and bounding boxes for `pdfSourceMapHelpers.ts` (`clientPointToPdfPoint` and `findSourceLocation`) click-to-source mapping.
- **Viewport tracking & hysteresis window:** `PdfView.tsx` observes `.pdf-page-wrapper` elements with an `IntersectionObserver` (`root: container`, `rootMargin: '0px'`, `threshold: [0, 0.01]`) and `collectVisiblePageNumbers` on initial sync and container resize. `computeVirtualPageWindow` keeps a `±2` render buffer (`DEFAULT_VIRTUAL_RENDER_BUFFER = 2`) and a `±3` eviction hysteresis buffer (`DEFAULT_VIRTUAL_EVICT_BUFFER = 3`) around the visible page range (falling back to `fallbackPage` when no wrappers intersect).
- **Center-outward priority & single-flight staging:** `computeVirtualPageWindow` orders directly visible pages first, then buffered neighbors from the viewport center `(minVisible + maxVisible) / 2` outward. `createVirtualizedPdfRenderer` renders one page at a time via `renderSinglePdfPage`, aborting an off-window in-flight render immediately if scrolling shifts the active window. For each page, one attached staging canvas is drawn underneath the last complete canvas and replaces it atomically once PDF.js finishes, followed by logical-scale `.textLayer` and `.annotationLayer` updates.
- **Explicit backing-store zeroing & teardown:** `releaseCanvasBackingStore` sets `canvas.width = 0` and `canvas.height = 0` and detaches the canvas from the DOM, and `releasePdfPageContent` additionally removes `.textLayer` and `.annotationLayer` children while clearing `dataset.pdfRenderedKey` and leaving the `.pdf-page-wrapper` geometry in place. Backing stores are explicitly zeroed on off-window eviction, atomic canvas replacement, render cancellation or failure, tab switches away from `preview` (`clearAll(false)`), and document clear or unmount (`clearAll(true)`). `ImageViewerModal.tsx` likewise cancels in-flight render/loading tasks and zeros `canvasRef.current` dimensions on close or unmount.
- **Active-selection eviction guard:** `PdfView.tsx` provides `canEvictPage` (`!wrapperHasActiveSelection(wrapper)`) to `createVirtualizedPdfRenderer` so pages containing an active non-collapsed DOM text selection are not evicted while the user is selecting text.

Each render configuration receives a monotonically increasing sequence/token (`docToken` and `configSeq`). A newer zoom, document replacement, or component teardown invalidates stale work and cancels active render and text-layer tasks, and the viewer destroys obsolete PDF.js document-loading tasks while preserving scroll position and zoom across recompilation.

## Missing-content investigation

Some PDFs intermittently show blank or missing regions in the Tauri preview after using Fit to width/screen or changing zoom. The same compiled PDF bytes render correctly when exported and in independent PDF renderers, so the defect is currently isolated to the in-app preview path. Reports have occurred at multiple zoom levels, including 82%, 97%, 112%, 115%, and 120%; there is no confirmed fixed zoom interval or root cause.

`PdfView.tsx` currently sets `isOffscreenCanvasSupported: false` when loading the document. This tests PDF.js's standard image-conversion path in place of worker-side `OffscreenCanvas` conversion as a WebKitGTK compatibility measure. It is an experiment and may trade image-processing performance for compatibility; it is not considered a confirmed fix until the affected document is checked in the desktop app.

## Verification

Run the focused helper tests with:

```bash
node scripts/test-pdf-rendering-helpers.mjs
```

The expanded automated unit test suite in `scripts/test-pdf-rendering-helpers.mjs` targets fractional canvas sizing, the one-page staging bound, cancellation, failed renders, sequential page commits, logical-scale `TextLayer`/`AnnotationLayer` updates, link service validation, `getCappedPixelRatio` (`<= 2.0`), and virtualized windowing, eviction hysteresis, selection guarding, and backing-store release (`computeVirtualPageWindow`, `createVirtualizedPdfRenderer`, `releasePdfPageContent`, and `ensurePdfPageWrappers`). Automated unit tests do not validate native WebView visual output. For visual verification, open a multi-page document with embedded PDF figures, use Fit to width/screen, scroll through pages, and inspect affected pages at several zoom levels to confirm content remains visible, backing memory stays bounded, and scroll tracking plus click-to-source mapping remain accurate.

### Native Linux validation — 2026-11-25

On Linux (`WebKitGTK 2.52.6-0ubuntu0.24.04.2`), a 2-page LaTeX document embedding a PDF figure (`figure_embedded.pdf` containing text, vector lines/circle, and raster `sample.png`) was compiled in the native Tauri window and visually inspected via window captures at `100%`, `74%` (`Fit to width`), `70%`, and `130%` ([native-linux-qa-2026-11-25.json](qa/native-linux-qa-2026-11-25.json)). All text, vector paths, and raster pixels rendered intact without blank regions. Windows WebView2 and macOS native visual validation (including Phase 6A multi-page virtualization checks) remain pending.

## Future source navigation

Page wrappers and canvas-relative hit testing can remain the preview surface for future click-to-source navigation. The canvas does not contain LaTeX or Typst source locations by itself; accurate navigation will need source-position metadata, such as SyncTeX data for LaTeX or an equivalent mapping produced by the Typst pipeline. Keep that mapping separate from the PDF rasterization path so source navigation does not require replacing the lightweight canvas viewer.
