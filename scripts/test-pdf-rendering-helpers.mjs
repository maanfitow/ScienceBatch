import assert from 'node:assert';
import {
  MAX_PDF_DEVICE_PIXEL_RATIO,
  computeVirtualPageWindow,
  createPdfLinkService,
  createVirtualizedPdfRenderer,
  ensurePdfPageWrappers,
  getCappedPixelRatio,
  renderPageAnnotationLayer,
  renderPdfPagesSequentially,
} from '../src/components/pdfRenderingHelpers.ts';

class MockCanvas {
  width = 0;
  height = 0;
  style = { width: '', height: '', position: '', left: '', top: '', visibility: '', zIndex: '' };
  parent = null;
  _scale = 0;
  fillStyle = '';

  getContext(type) {
    if (type !== '2d') return null;
    return {
      canvas: this,
      set fillStyle(value) { this.canvas.fillStyle = value; },
      get fillStyle() { return this.canvas.fillStyle; },
      fillRect() {},
    };
  }

  remove() {
    if (!this.parent) return;
    const index = this.parent.children.indexOf(this);
    if (index >= 0) this.parent.children.splice(index, 1);
    this.parent = null;
  }
}

class MockStyle {
  transform = '';
  width = '';
  height = '';
  position = '';
  zIndex = '';
  props = {};

  setProperty(name, value) {
    this.props[name] = value;
  }
}

class MockElement {
  id = '';
  className = '';
  tagName = 'div';
  href = '';
  rel = '';
  title = '';
  dataset = {};
  children = [];
  parent = null;
  style = new MockStyle();

  constructor(tagName = 'div') {
    this.tagName = tagName.toLowerCase();
  }

  get childNodes() {
    return this.children;
  }

  get ownerDocument() {
    return mockDocument;
  }

  removeAttribute(name) {
    if (name === 'href') this.href = '';
  }

  getAttribute(name) {
    if (name === 'href') return this.href || null;
    if (name === 'id') return this.id || null;
    if (name === 'class') return this.className || null;
    if (name.startsWith('data-')) {
      const key = name.slice(5).replace(/-([a-z])/g, (_, ch) => ch.toUpperCase());
      return key in this.dataset ? String(this.dataset[key]) : null;
    }
    return null;
  }

  querySelector(selector) {
    if (selector === 'canvas') return this.children.find((item) => item instanceof MockCanvas) ?? null;
    if (selector === '.textLayer') return this.children.find((item) => item.className === 'textLayer') ?? null;
    if (selector === '.annotationLayer') return this.children.find((item) => item.className === 'annotationLayer') ?? null;
    if (selector.startsWith('#')) return this.children.find((item) => item.id === selector.slice(1)) ?? null;
    return null;
  }

  querySelectorAll(selector) {
    if (selector === 'canvas') {
      return this.children.filter((item) => item instanceof MockCanvas);
    }
    if (selector === '.pdf-page-wrapper') {
      return this.children.filter((item) => item.className === 'pdf-page-wrapper');
    }
    if (selector === 'a[href^="#"]') {
      const results = [];
      const visit = (node) => {
        for (const child of node.children ?? []) {
          if (child.tagName === 'a' && typeof child.href === 'string' && child.href.startsWith('#')) {
            results.push(child);
          }
          visit(child);
        }
      };
      visit(this);
      return results;
    }
    return [];
  }

  appendChild(child) {
    if (child.parent) child.remove();
    child.parent = this;
    this.children.push(child);
    return child;
  }

  replaceChild(next, previous) {
    if (next.parent) next.remove();
    const index = this.children.indexOf(previous);
    if (index < 0) throw new Error('Cannot replace a child that is not attached');
    next.parent = this;
    previous.parent = null;
    this.children[index] = next;
    return previous;
  }

  replaceChildren(...nodes) {
    for (const child of this.children) child.parent = null;
    this.children = [];
    for (const node of nodes) this.appendChild(node);
  }

  remove() {
    if (!this.parent) return;
    const index = this.parent.children.indexOf(this);
    if (index >= 0) this.parent.children.splice(index, 1);
    this.parent = null;
  }
}

const mockDocument = {
  createElement(tag) {
    return tag === 'canvas' ? new MockCanvas() : new MockElement(tag);
  },
};

globalThis.document = mockDocument;

function createMockPdfDocument({
  numPages = 3,
  baseWidth = 595.28,
  baseHeight = 841.89,
  renderDelayMs = 10,
  failPageNum = null,
  annotations = null,
  onRenderStart = () => {},
  onRenderCancel = () => {},
} = {}) {
  return {
    numPages,
    async getPage(pageNum) {
      if (pageNum < 1 || pageNum > numPages) throw new Error(`Page ${pageNum} out of bounds`);
      const page = {
        getViewport({ scale }) {
          return { width: baseWidth * scale, height: baseHeight * scale, scale };
        },
        streamTextContent() {
          return { pageNum };
        },
        render({ canvasContext, viewport }) {
          const canvas = canvasContext.canvas;
          onRenderStart(pageNum, canvas);
          let cancelled = false;
          let rejectPromise;
          const promise = new Promise((resolve, reject) => {
            rejectPromise = reject;
            setTimeout(() => {
              if (cancelled) {
                const error = new Error('Rendering cancelled');
                error.name = 'RenderingCancelledException';
                reject(error);
              } else if (failPageNum === pageNum) {
                reject(new Error(`Simulated failure on page ${pageNum}`));
              } else {
                canvas._scale = viewport.scale;
                resolve();
              }
            }, renderDelayMs);
          });
          return {
            promise,
            cancel() {
              if (cancelled) return;
              cancelled = true;
              onRenderCancel(pageNum, canvas);
              const error = new Error('Rendering cancelled');
              error.name = 'RenderingCancelledException';
              rejectPromise(error);
            },
          };
        },
      };
      if (annotations !== null) {
        page.getAnnotations = async () => (typeof annotations === 'function' ? annotations(pageNum) : annotations);
      }
      return page;
    },
  };
}

async function render(container, pdfDoc, options = {}) {
  return renderPdfPagesSequentially({
    pdfDoc,
    pagesContainer: container,
    scale: options.scale ?? 1,
    pixelRatio: options.pixelRatio ?? 1,
    isCancelled: options.isCancelled ?? (() => false),
    registerRenderTask: options.registerRenderTask,
    unregisterRenderTask: options.unregisterRenderTask,
    createCanvas: options.createCanvas ?? (() => new MockCanvas()),
    enableTextLayer: options.enableTextLayer,
    registerTextLayerTask: options.registerTextLayerTask,
    unregisterTextLayerTask: options.unregisterTextLayerTask,
    createTextLayer: options.createTextLayer,
  });
}

function wrappers(container) {
  return container.querySelectorAll('.pdf-page-wrapper');
}

async function runAllTests() {
  console.log('=== Running PDF rendering helper tests ===');

  // Canvas dimensions round up, while CSS dimensions retain the logical fraction.
  {
    const container = new MockElement();
    const outcome = await render(container, createMockPdfDocument({ numPages: 1, baseWidth: 595.2755 }), {
      scale: 0.7,
      pixelRatio: 1.25,
    });
    assert(outcome.success);
    const canvas = wrappers(container)[0].querySelector('canvas');
    const expectedWidth = 595.2755 * 0.7;
    assert.strictEqual(canvas.width, Math.ceil(expectedWidth * 1.25));
    assert(Math.abs(parseFloat(canvas.style.width) - expectedWidth) < 1e-4);
    console.log('  [PASS] Backing dimensions round up and CSS dimensions remain fractional.');
  }

  // A prior canvas stays visible until its replacement finishes; only one new canvas is staged at a time.
  {
    const container = new MockElement();
    let peakStagingCanvases = 0;
    const doc = createMockPdfDocument({
      numPages: 4,
      onRenderStart(_pageNum, canvas) {
        assert.strictEqual(canvas.style.visibility, 'visible');
        assert(canvas.parent, 'Staging canvas must be attached while PDF.js renders it');
        const stagingCount = wrappers(container).flatMap((wrapper) => wrapper.children)
          .filter((child) => child instanceof MockCanvas && child.style.position === 'absolute').length;
        peakStagingCanvases = Math.max(peakStagingCanvases, stagingCount);
      },
    });
    const outcome = await render(container, doc);
    assert(outcome.success);
    assert.strictEqual(peakStagingCanvases, 1);
    assert.strictEqual(wrappers(container).length, 4);
    assert(wrappers(container).every((wrapper) => wrapper.querySelector('canvas')?.style.position === 'static'));
    console.log('  [PASS] Visible attached staging is layered under the old page and bounded to one extra canvas.');
  }

  // On zoom cancellation, the old page stays intact and unfinished staging canvas is discarded.
  {
    const container = new MockElement();
    const doc = createMockPdfDocument({ numPages: 1, renderDelayMs: 5 });
    assert((await render(container, doc, { scale: 1 })).success);
    const oldCanvas = wrappers(container)[0].querySelector('canvas');
    let activeTask;
    let staged;
    let taskRegisteredResolve;
    const taskRegistered = new Promise((resolve) => {
      taskRegisteredResolve = resolve;
    });
    let cancelled = false;
    const nextRender = render(container, doc, {
      scale: 1.5,
      registerRenderTask(task) {
        activeTask = task;
        taskRegisteredResolve();
      },
      createCanvas() {
        staged = new MockCanvas();
        return staged;
      },
      isCancelled: () => cancelled,
    });
    await taskRegistered;
    cancelled = true;
    activeTask?.cancel();
    const outcome = await nextRender;
    assert.strictEqual(outcome.cancelled, true);
    assert.strictEqual(wrappers(container)[0].querySelector('canvas'), oldCanvas);
    assert.strictEqual(staged.parent, null);
    assert.strictEqual(oldCanvas.style.position, 'static');
    assert.strictEqual(oldCanvas.style.zIndex, '');
    console.log('  [PASS] Cancelled zoom preserves the last complete canvas and removes its staging canvas.');
  }

  // A render error keeps the old page and reports the error instead of replacing it with a blank canvas.
  {
    const container = new MockElement();
    const doc = createMockPdfDocument({ numPages: 1 });
    assert((await render(container, doc, { scale: 1 })).success);
    const oldCanvas = wrappers(container)[0].querySelector('canvas');
    const failed = await render(container, createMockPdfDocument({ numPages: 1, failPageNum: 1 }), { scale: 2 });
    assert.strictEqual(failed.success, false);
    assert.match(String(failed.error), /Simulated failure/);
    assert.strictEqual(wrappers(container)[0].querySelector('canvas'), oldCanvas);
    assert.strictEqual(wrappers(container)[0].children.length, 1);
    assert.strictEqual(oldCanvas.style.position, 'static');
    assert.strictEqual(oldCanvas.style.zIndex, '');
    console.log('  [PASS] Failed zoom render reports the error and leaves the existing page visible.');
  }

  // Completed pages are committed before the next page starts, preventing full-document staging.
  {
    const container = new MockElement();
    const starts = [];
    const doc = createMockPdfDocument({
      numPages: 3,
      onRenderStart(pageNum) {
        starts.push(pageNum);
        if (pageNum > 1) {
          assert(wrappers(container)[pageNum - 2].querySelector('canvas'), `Page ${pageNum - 1} should already be committed`);
        }
      },
    });
    const outcome = await render(container, doc);
    assert(outcome.success);
    assert.deepStrictEqual(starts, [1, 2, 3]);
    assert.strictEqual(outcome.renderedPages, 3);
    console.log('  [PASS] Pages commit sequentially before rendering proceeds.');
  }

  // enableTextLayer builds a staging .textLayer at logical scale, replaces prior layers, and preserves prior layers on cancel.
  {
    const container = new MockElement();
    const doc = createMockPdfDocument({ numPages: 1, renderDelayMs: 2 });
    const createMockTextLayer = ({ delayMs = 5, onStart = () => {} } = {}) => {
      return ({ container: textContainer, viewport }) => {
        onStart(textContainer, viewport);
        let aborted = false;
        let rejectFn;
        return {
          render() {
            return new Promise((resolve, reject) => {
              rejectFn = reject;
              setTimeout(() => {
                if (aborted) {
                  const err = new Error('TextLayer task cancelled.');
                  err.name = 'AbortException';
                  reject(err);
                } else {
                  const span = mockDocument.createElement('span');
                  span.id = `scale-${viewport.scale}`;
                  textContainer.appendChild(span);
                  resolve();
                }
              }, delayMs);
            });
          },
          cancel() {
            if (aborted) return;
            aborted = true;
            const err = new Error('TextLayer task cancelled.');
            err.name = 'AbortException';
            rejectFn?.(err);
          },
        };
      };
    };

    const first = await render(container, doc, {
      scale: 1,
      pixelRatio: 2,
      enableTextLayer: true,
      createTextLayer: createMockTextLayer({
        onStart(_textContainer, viewport) {
          assert.strictEqual(viewport.scale, 1, 'TextLayer must use logical CSS scale, not pixelRatio');
        },
      }),
    });
    assert(first.success);
    const wrapper = wrappers(container)[0];
    assert.strictEqual(wrapper.style.props['--scale-factor'], '1');
    const initialTextLayer = wrapper.querySelector('.textLayer');
    assert(initialTextLayer, 'Initial textLayer should be attached');
    assert.strictEqual(initialTextLayer.style.zIndex, '2');
    assert.strictEqual(initialTextLayer.children[0].id, 'scale-1');

    // Re-render at zoom 1.5 and cancel mid-textLayer: prior .textLayer must remain intact
    let activeTextTask = null;
    let textRegisteredResolve;
    const textRegistered = new Promise((resolve) => {
      textRegisteredResolve = resolve;
    });
    let cancelled = false;
    const cancelledZoom = render(container, doc, {
      scale: 1.5,
      pixelRatio: 2,
      enableTextLayer: true,
      isCancelled: () => cancelled,
      registerTextLayerTask(task) {
        activeTextTask = task;
        textRegisteredResolve();
      },
      createTextLayer: createMockTextLayer({ delayMs: 25 }),
    });
    await textRegistered;
    cancelled = true;
    activeTextTask.cancel();
    const cancelledOutcome = await cancelledZoom;
    assert.strictEqual(cancelledOutcome.cancelled, true);
    assert.strictEqual(wrapper.querySelector('.textLayer'), initialTextLayer);

    // Complete zoom 2.0: replaces prior .textLayer and keeps exactly one committed canvas
    const canvasBefore = wrapper.querySelector('canvas');
    const second = await render(container, doc, {
      scale: 2,
      pixelRatio: 2,
      enableTextLayer: true,
      createTextLayer: createMockTextLayer(),
    });
    assert(second.success);
    const updatedTextLayer = wrapper.querySelector('.textLayer');
    const updatedCanvas = wrapper.querySelector('canvas');
    assert.notStrictEqual(updatedTextLayer, initialTextLayer);
    assert.strictEqual(updatedTextLayer.children[0].id, 'scale-2');
    assert.strictEqual(wrapper.style.props['--scale-factor'], '2');
    assert(updatedCanvas && updatedCanvas !== canvasBefore);
    assert.strictEqual(updatedCanvas._scale, 4);
    assert.strictEqual(wrapper.children.length, 2);
    console.log('  [PASS] TextLayer renders at logical scale, replaces cleanly, and keeps single committed canvas.');
  }

  // createPdfLinkService validates external URLs and resolves internal destinations.
  {
    const jumpedPages = [];
    const mockPdfDoc = {
      numPages: 5,
      async getDestination(name) {
        return name === 'sec:intro' ? [{ num: 42 }, { name: 'XYZ' }] : null;
      },
      async getPageIndex(ref) {
        return ref.num === 42 ? 2 : 0;
      },
    };
    const linkService = createPdfLinkService(mockPdfDoc, {
      onInternalDestination: (pageNum) => jumpedPages.push(pageNum),
      linkTitlePrefix: 'Ctrl+Click to follow link',
    });

    const validAnchor = mockDocument.createElement('a');
    linkService.addLinkAttributes(validAnchor, 'https://example.org/paper');
    assert.strictEqual(validAnchor.href, 'https://example.org/paper');
    assert.strictEqual(validAnchor.rel, 'noopener noreferrer');
    assert.strictEqual(validAnchor.dataset.pdfExternalUrl, 'https://example.org/paper');
    assert.strictEqual(validAnchor.title, 'Ctrl+Click to follow link (https://example.org/paper)');

    const blockedAnchor = mockDocument.createElement('a');
    linkService.addLinkAttributes(blockedAnchor, 'javascript:alert(1)');
    assert.strictEqual(blockedAnchor.href, '');
    assert.strictEqual(blockedAnchor.dataset.pdfExternalUrl, undefined);

    await linkService.goToDestination('sec:intro');
    await linkService.goToDestination([3, { name: 'Fit' }]);
    linkService.goToPage(5);
    assert.deepStrictEqual(jumpedPages, [3, 4, 5]);
    console.log('  [PASS] createPdfLinkService filters unsafe URLs and resolves internal destinations.');
  }

  // renderPageAnnotationLayer renders links at logical scale, sets internal titles, replaces and cleans up.
  {
    const wrapper = new MockElement('div');
    wrapper.className = 'pdf-page-wrapper';
    let currentAnnotations = [{ id: '1R', subtype: 'Link' }];
    const page = {
      getViewport({ scale }) {
        return { width: 500 * scale, height: 700 * scale, scale };
      },
      async getAnnotations() {
        return currentAnnotations;
      },
    };
    const linkService = createPdfLinkService({ numPages: 2 }, {
      onInternalDestination: () => {},
      linkTitlePrefix: 'Ctrl+Click to follow link',
    });

    const createMockAnnotationLayer = () => ({
      async render({ div }) {
        const section = mockDocument.createElement('section');
        const internalLink = mockDocument.createElement('a');
        internalLink.href = '#sec1';
        section.appendChild(internalLink);
        div.appendChild(section);
      },
    });

    const first = await renderPageAnnotationLayer({
      page,
      wrapper,
      scale: 1.5,
      isCancelled: () => false,
      linkService,
      linkTitlePrefix: 'Ctrl+Click to follow link',
      createAnnotationLayer: createMockAnnotationLayer,
    });
    assert.strictEqual(first.cancelled, false);
    const layer1 = wrapper.querySelector('.annotationLayer');
    assert(layer1, 'AnnotationLayer should be attached');
    assert.strictEqual(layer1.style.zIndex, '3');
    assert.strictEqual(layer1.style.props['--scale-factor'], '1.5');
    assert.strictEqual(layer1.querySelectorAll('a[href^="#"]')[0].title, 'Ctrl+Click to follow link');

    // Empty annotations removes stale .annotationLayer
    currentAnnotations = [];
    const second = await renderPageAnnotationLayer({
      page,
      wrapper,
      scale: 1.5,
      isCancelled: () => false,
      linkService,
      createAnnotationLayer: createMockAnnotationLayer,
    });
    assert.strictEqual(second.cancelled, false);
    assert.strictEqual(wrapper.querySelector('.annotationLayer'), null);
    console.log('  [PASS] renderPageAnnotationLayer attaches z-index 3 layer, sets internal link titles, and removes stale layers.');
  }

  // getCappedPixelRatio clamps DPR and renderPdfPagesSequentially caps backing canvas dimensions to 2.0 * scale.
  {
    assert.strictEqual(MAX_PDF_DEVICE_PIXEL_RATIO, 2);
    assert.strictEqual(getCappedPixelRatio(0), 1);
    assert.strictEqual(getCappedPixelRatio(-2), 1);
    assert.strictEqual(getCappedPixelRatio(Number.NaN), 1);
    assert.strictEqual(getCappedPixelRatio(undefined), 1);
    assert.strictEqual(getCappedPixelRatio(1), 1);
    assert.strictEqual(getCappedPixelRatio(1.5), 1.5);
    assert.strictEqual(getCappedPixelRatio(2), 2);
    assert.strictEqual(getCappedPixelRatio(2.5), 2);
    assert.strictEqual(getCappedPixelRatio(3), 2);
    assert.strictEqual(getCappedPixelRatio(4), 2);

    const container = new MockElement();
    const outcome = await render(
      container,
      createMockPdfDocument({ numPages: 1, baseWidth: 500, baseHeight: 700, renderDelayMs: 2 }),
      { scale: 1.5, pixelRatio: 3 },
    );
    assert(outcome.success);
    const canvas = wrappers(container)[0].querySelector('canvas');
    assert.strictEqual(canvas._scale, 3);
    assert.strictEqual(canvas.width, Math.ceil(500 * 1.5 * 2));
    assert.strictEqual(canvas.height, Math.ceil(700 * 1.5 * 2));
    assert.strictEqual(parseFloat(canvas.style.width), 500 * 1.5);
    assert.strictEqual(parseFloat(canvas.style.height), 700 * 1.5);
    console.log('  [PASS] getCappedPixelRatio and sequential rendering cap DPR at 2.0 while preserving logical CSS size.');
  }

  // computeVirtualPageWindow computes priority ordering, keepSet, eviction list, clamping, and fallbackPage.
  {
    const mid = computeVirtualPageWindow({
      visiblePages: [10],
      numPages: 20,
      renderBuffer: 2,
      evictBuffer: 3,
    });
    assert.deepStrictEqual(mid.renderPages, [10, 9, 11, 8, 12]);
    assert.deepStrictEqual(mid.keepSet, new Set([7, 8, 9, 10, 11, 12, 13]));
    assert.deepStrictEqual(mid.evictPages, [1, 2, 3, 4, 5, 6, 14, 15, 16, 17, 18, 19, 20]);

    const start = computeVirtualPageWindow({
      visiblePages: [1],
      numPages: 20,
      renderBuffer: 2,
      evictBuffer: 3,
    });
    assert.deepStrictEqual(start.renderPages, [1, 2, 3]);
    assert.deepStrictEqual(start.keepSet, new Set([1, 2, 3, 4]));
    assert.deepStrictEqual(start.evictPages, [5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20]);

    const end = computeVirtualPageWindow({
      visiblePages: [20],
      numPages: 20,
      renderBuffer: 2,
      evictBuffer: 3,
    });
    assert.deepStrictEqual(end.renderPages, [20, 19, 18]);
    assert.deepStrictEqual(end.keepSet, new Set([17, 18, 19, 20]));
    assert.deepStrictEqual(end.evictPages, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]);

    const fallback = computeVirtualPageWindow({
      visiblePages: [],
      numPages: 20,
      renderBuffer: 2,
      evictBuffer: 3,
      fallbackPage: 7,
    });
    assert.deepStrictEqual(fallback.renderPages, [7, 6, 8, 5, 9]);
    assert.deepStrictEqual(fallback.keepSet, new Set([4, 5, 6, 7, 8, 9, 10]));
    assert.deepStrictEqual(fallback.evictPages, [1, 2, 3, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20]);
    console.log('  [PASS] computeVirtualPageWindow enforces priority ordering, boundary clamping, and fallbackPage.');
  }

  const createVirtualTextLayerFactory = ({ delayMs = 2 } = {}) => {
    return ({ container: textContainer, viewport }) => {
      let aborted = false;
      let rejectFn;
      return {
        render() {
          return new Promise((resolve, reject) => {
            rejectFn = reject;
            setTimeout(() => {
              if (aborted) {
                const err = new Error('TextLayer task cancelled.');
                err.name = 'AbortException';
                reject(err);
              } else {
                const span = mockDocument.createElement('span');
                span.id = `scale-${viewport.scale}`;
                textContainer.appendChild(span);
                resolve();
              }
            }, delayMs);
          });
        },
        cancel() {
          if (aborted) return;
          aborted = true;
          const err = new Error('TextLayer task cancelled.');
          err.name = 'AbortException';
          rejectFn?.(err);
        },
      };
    };
  };

  const createVirtualAnnotationLayerFactory = () => () => ({
    async render({ div, viewport }) {
      const section = mockDocument.createElement('section');
      section.id = `anno-scale-${viewport.scale}`;
      const internalLink = mockDocument.createElement('a');
      internalLink.href = '#sec1';
      section.appendChild(internalLink);
      div.appendChild(section);
    },
  });

  // Virtualized renderer: initial window, scroll priority, backing-store/layer eviction, and evictBuffer hysteresis.
  {
    const container = new MockElement();
    const renderStarts = [];
    let peakStagingCanvases = 0;

    const pdfDoc = createMockPdfDocument({
      numPages: 20,
      baseWidth: 500,
      baseHeight: 700,
      renderDelayMs: 3,
      annotations: [{ id: '1R', subtype: 'Link' }],
      onRenderStart(pageNum) {
        renderStarts.push(pageNum);
        const stagingCount = wrappers(container)
          .flatMap((wrapper) => wrapper.children)
          .filter((child) => child instanceof MockCanvas && child.style.position === 'absolute').length;
        peakStagingCanvases = Math.max(peakStagingCanvases, stagingCount);
      },
    });

    ensurePdfPageWrappers({
      pagesContainer: container,
      numPages: 20,
      scale: 1,
      defaultDimensions: { widthPt: 500, heightPt: 700 },
    });
    const initialWrappers = wrappers(container);
    assert.strictEqual(initialWrappers.length, 20);
    assert(initialWrappers.every((w) => w.style.width === '500px' && w.style.height === '700px'));

    const linkService = createPdfLinkService(pdfDoc, { onInternalDestination: () => {} });
    const renderer = createVirtualizedPdfRenderer({
      pagesContainer: container,
      renderBuffer: 2,
      evictBuffer: 3,
      createCanvas: () => new MockCanvas(),
      createTextLayer: createVirtualTextLayerFactory(),
      createAnnotationLayer: createVirtualAnnotationLayerFactory(),
    });

    renderer.configure({
      pdfDoc,
      docToken: 1,
      scale: 1,
      pixelRatio: 1,
      enableTextLayer: true,
      enableAnnotationLayer: true,
      linkService,
    });
    renderer.setVisiblePages([1]);
    await renderer.waitForIdle();

    assert.strictEqual(peakStagingCanvases, 1);
    assert.deepStrictEqual(renderer.getRenderedPages(), [1, 2, 3]);
    assert.deepStrictEqual(renderStarts, [1, 2, 3]);
    for (let p = 1; p <= 20; p++) {
      const w = initialWrappers[p - 1];
      if (p <= 3) {
        assert(w.querySelector('canvas'), `Page ${p} should have a canvas`);
        assert(w.querySelector('.textLayer'), `Page ${p} should have a textLayer`);
        assert(w.querySelector('.annotationLayer'), `Page ${p} should have an annotationLayer`);
      } else {
        assert.strictEqual(w.querySelector('canvas'), null);
      }
    }

    const oldCanvases1to3 = [1, 2, 3].map((p) => initialWrappers[p - 1].querySelector('canvas'));
    renderStarts.length = 0;

    renderer.setVisiblePages([10]);
    await renderer.waitForIdle();

    assert.deepStrictEqual(renderStarts, [10, 9, 11, 8, 12]);
    assert.deepStrictEqual(renderer.getRenderedPages(), [8, 9, 10, 11, 12]);
    for (const oldCanvas of oldCanvases1to3) {
      assert.strictEqual(oldCanvas.width, 0);
      assert.strictEqual(oldCanvas.height, 0);
      assert.strictEqual(oldCanvas.parent, null);
    }
    for (let p = 1; p <= 6; p++) {
      const w = initialWrappers[p - 1];
      assert.strictEqual(w.querySelectorAll('canvas').length, 0);
      assert.strictEqual(w.querySelector('.textLayer'), null);
      assert.strictEqual(w.querySelector('.annotationLayer'), null);
      assert.strictEqual(w.style.width, '500px');
      assert.strictEqual(w.style.height, '700px');
    }
    assert.strictEqual(wrappers(container).length, 20);

    // Slight scroll to [11] retains page 8 due to evictBuffer = 3 hysteresis.
    renderStarts.length = 0;
    renderer.setVisiblePages([11]);
    await renderer.waitForIdle();

    assert.deepStrictEqual(renderStarts, [13]);
    assert.deepStrictEqual(renderer.getRenderedPages(), [8, 9, 10, 11, 12, 13]);
    const canvas8 = initialWrappers[7].querySelector('canvas');
    assert(canvas8 && canvas8.width > 0 && canvas8.height > 0);
    console.log('  [PASS] Virtualized renderer manages window priority, eviction backing-store release, and hysteresis.');
  }

  // Selection guard (canEvictPage) prevents evicting a page with active selection during scroll.
  {
    const container = new MockElement();
    const pdfDoc = createMockPdfDocument({
      numPages: 20,
      baseWidth: 500,
      baseHeight: 700,
      renderDelayMs: 2,
      annotations: [{ id: '1R', subtype: 'Link' }],
    });
    ensurePdfPageWrappers({
      pagesContainer: container,
      numPages: 20,
      scale: 1,
      defaultDimensions: { widthPt: 500, heightPt: 700 },
    });

    const linkService = createPdfLinkService(pdfDoc, { onInternalDestination: () => {} });
    const renderer = createVirtualizedPdfRenderer({
      pagesContainer: container,
      renderBuffer: 2,
      evictBuffer: 3,
      createCanvas: () => new MockCanvas(),
      createTextLayer: createVirtualTextLayerFactory(),
      createAnnotationLayer: createVirtualAnnotationLayerFactory(),
      canEvictPage: (pageNum) => pageNum !== 2,
    });
    renderer.configure({
      pdfDoc,
      docToken: 1,
      scale: 1,
      pixelRatio: 1,
      enableTextLayer: true,
      enableAnnotationLayer: true,
      linkService,
    });

    renderer.setVisiblePages([1]);
    await renderer.waitForIdle();

    const wrapper2 = container.querySelector('#pdf-page-2');
    const protectedCanvas = wrapper2.querySelector('canvas');
    const protectedTextLayer = wrapper2.querySelector('.textLayer');
    const protectedAnnotationLayer = wrapper2.querySelector('.annotationLayer');

    renderer.setVisiblePages([10]);
    await renderer.waitForIdle();

    assert.strictEqual(container.querySelector('#pdf-page-1').querySelector('canvas'), null);
    assert.strictEqual(container.querySelector('#pdf-page-3').querySelector('canvas'), null);
    assert.strictEqual(wrapper2.querySelector('canvas'), protectedCanvas);
    assert(protectedCanvas.width > 0 && protectedCanvas.height > 0);
    assert.strictEqual(wrapper2.querySelector('.textLayer'), protectedTextLayer);
    assert.strictEqual(wrapper2.querySelector('.annotationLayer'), protectedAnnotationLayer);
    assert.deepStrictEqual(renderer.getRenderedPages(), [2, 8, 9, 10, 11, 12]);
    console.log('  [PASS] Selection guard (canEvictPage) prevents eviction of protected page during scroll.');
  }

  // Fast scroll jump from [1] to [15] mid-render cancels the off-screen in-flight task immediately and renders 15 first.
  {
    const container = new MockElement();
    const renderStarts = [];
    const cancelledPages = [];
    let resolvePage1Started;
    const page1Started = new Promise((resolve) => {
      resolvePage1Started = resolve;
    });

    const pdfDoc = createMockPdfDocument({
      numPages: 20,
      baseWidth: 500,
      baseHeight: 700,
      renderDelayMs: 30,
      onRenderStart(pageNum) {
        renderStarts.push(pageNum);
        if (pageNum === 1) {
          queueMicrotask(() => resolvePage1Started());
        }
      },
      onRenderCancel(pageNum) {
        cancelledPages.push(pageNum);
      },
    });
    ensurePdfPageWrappers({
      pagesContainer: container,
      numPages: 20,
      scale: 1,
      defaultDimensions: { widthPt: 500, heightPt: 700 },
    });

    const renderer = createVirtualizedPdfRenderer({
      pagesContainer: container,
      renderBuffer: 2,
      evictBuffer: 3,
      createCanvas: () => new MockCanvas(),
    });
    renderer.configure({
      pdfDoc,
      docToken: 1,
      scale: 1,
      pixelRatio: 1,
    });

    renderer.setVisiblePages([1]);
    await page1Started;

    renderer.setVisiblePages([15]);
    assert(cancelledPages.includes(1), 'Off-screen page 1 render task should be cancelled immediately');
    await renderer.waitForIdle();

    assert.strictEqual(container.querySelector('#pdf-page-1').querySelector('canvas'), null);
    assert.deepStrictEqual(renderStarts, [1, 15, 14, 16, 13, 17]);
    assert.deepStrictEqual(renderer.getRenderedPages(), [13, 14, 15, 16, 17]);
    console.log('  [PASS] Fast scroll jump cancels off-screen in-flight task immediately and prioritizes target page.');
  }

  // Zoom change (1.0 -> 1.5) updates wrappers immediately, swaps atomically, releases old backing store, and caps DPR.
  {
    const container = new MockElement();
    const pdfDoc = createMockPdfDocument({
      numPages: 20,
      baseWidth: 500,
      baseHeight: 700,
      renderDelayMs: 5,
      annotations: [{ id: '1R', subtype: 'Link' }],
      onRenderStart(pageNum, canvas) {
        if (pageNum === 10 && onZoom15Start) {
          onZoom15Start(canvas);
        }
      },
    });
    let onZoom15Start = null;

    ensurePdfPageWrappers({
      pagesContainer: container,
      numPages: 20,
      scale: 1,
      defaultDimensions: { widthPt: 500, heightPt: 700 },
    });

    const linkService = createPdfLinkService(pdfDoc, { onInternalDestination: () => {} });
    const renderer = createVirtualizedPdfRenderer({
      pagesContainer: container,
      renderBuffer: 2,
      evictBuffer: 3,
      createCanvas: () => new MockCanvas(),
      createTextLayer: createVirtualTextLayerFactory(),
      createAnnotationLayer: createVirtualAnnotationLayerFactory(),
    });
    renderer.configure({
      pdfDoc,
      docToken: 1,
      scale: 1,
      pixelRatio: 3,
      enableTextLayer: true,
      enableAnnotationLayer: true,
      linkService,
    });
    renderer.setVisiblePages([10]);
    await renderer.waitForIdle();

    const wrapper10 = container.querySelector('#pdf-page-10');
    const oldCanvas10 = wrapper10.querySelector('canvas');
    const oldText10 = wrapper10.querySelector('.textLayer');
    const oldAnno10 = wrapper10.querySelector('.annotationLayer');
    assert.strictEqual(oldCanvas10._scale, 2);

    ensurePdfPageWrappers({
      pagesContainer: container,
      numPages: 20,
      scale: 1.5,
      defaultDimensions: { widthPt: 500, heightPt: 700 },
    });
    for (const w of wrappers(container)) {
      assert.strictEqual(w.style.width, '750px');
      assert.strictEqual(w.style.height, '1050px');
    }
    assert.strictEqual(oldCanvas10.style.width, '750px');
    assert.strictEqual(oldCanvas10.style.height, '1050px');

    let observedStagingDuringSwap = false;
    onZoom15Start = (stagingCanvas) => {
      assert.strictEqual(oldCanvas10.parent, wrapper10);
      assert.strictEqual(oldCanvas10.style.position, 'relative');
      assert.strictEqual(oldCanvas10.style.zIndex, '1');
      assert.strictEqual(stagingCanvas.style.position, 'absolute');
      assert.strictEqual(stagingCanvas.style.zIndex, '0');
      observedStagingDuringSwap = true;
    };

    renderer.configure({
      pdfDoc,
      docToken: 1,
      scale: 1.5,
      pixelRatio: 3,
      enableTextLayer: true,
      enableAnnotationLayer: true,
      linkService,
    });
    renderer.setVisiblePages([10]);
    await renderer.waitForIdle();

    assert(observedStagingDuringSwap);
    assert.strictEqual(oldCanvas10.width, 0);
    assert.strictEqual(oldCanvas10.height, 0);
    assert.strictEqual(oldCanvas10.parent, null);

    const newCanvas10 = wrapper10.querySelector('canvas');
    assert(newCanvas10 && newCanvas10 !== oldCanvas10);
    assert.strictEqual(newCanvas10._scale, 3);
    assert.strictEqual(newCanvas10.width, Math.ceil(500 * 1.5 * 2));
    assert.strictEqual(newCanvas10.height, Math.ceil(700 * 1.5 * 2));
    assert.strictEqual(newCanvas10.style.width, '750px');
    assert.strictEqual(newCanvas10.style.height, '1050px');
    assert.strictEqual(wrapper10.style.props['--scale-factor'], '1.5');

    const newText10 = wrapper10.querySelector('.textLayer');
    assert(newText10 && newText10 !== oldText10);
    assert.strictEqual(newText10.style.props['--scale-factor'], '1.5');
    assert.strictEqual(newText10.children[0].id, 'scale-1.5');

    const newAnno10 = wrapper10.querySelector('.annotationLayer');
    assert(newAnno10 && newAnno10 !== oldAnno10);
    assert.strictEqual(newAnno10.style.props['--scale-factor'], '1.5');
    assert.strictEqual(newAnno10.children[0].id, 'anno-scale-1.5');
    console.log('  [PASS] Zoom change preserves staging canvas, releases old backing store, and updates layers at DPR <= 2.0.');
  }

  // Recompilation (new docToken, shrunk from 20 pages to 12) prunes 13..20, preserves visible canvases during redraw, and updates.
  {
    const container = new MockElement();
    const doc1 = createMockPdfDocument({
      numPages: 20,
      baseWidth: 500,
      baseHeight: 700,
      renderDelayMs: 3,
      annotations: [{ id: '1R', subtype: 'Link' }],
    });
    let observedOldCanvasDuringRecompile = false;
    const doc2 = createMockPdfDocument({
      numPages: 12,
      baseWidth: 520,
      baseHeight: 720,
      renderDelayMs: 3,
      annotations: [{ id: '2R', subtype: 'Link' }],
      onRenderStart(pageNum) {
        if (pageNum === 11) {
          assert.strictEqual(doc1Canvas11.parent, wrapper11);
          assert.strictEqual(doc1Canvas11.style.position, 'relative');
          observedOldCanvasDuringRecompile = true;
        }
      },
    });

    ensurePdfPageWrappers({
      pagesContainer: container,
      numPages: 20,
      scale: 1,
      defaultDimensions: { widthPt: 500, heightPt: 700 },
    });

    const linkService1 = createPdfLinkService(doc1, { onInternalDestination: () => {} });
    const renderer = createVirtualizedPdfRenderer({
      pagesContainer: container,
      renderBuffer: 2,
      evictBuffer: 3,
      createCanvas: () => new MockCanvas(),
      createTextLayer: createVirtualTextLayerFactory(),
      createAnnotationLayer: createVirtualAnnotationLayerFactory(),
    });
    renderer.configure({
      pdfDoc: doc1,
      docToken: 1,
      scale: 1,
      pixelRatio: 1,
      enableTextLayer: true,
      enableAnnotationLayer: true,
      linkService: linkService1,
    });
    renderer.setVisiblePages([11]);
    await renderer.waitForIdle();

    const wrapper11 = container.querySelector('#pdf-page-11');
    const doc1Canvas11 = wrapper11.querySelector('canvas');
    const doc1Canvas13 = container.querySelector('#pdf-page-13').querySelector('canvas');
    assert(doc1Canvas11 && doc1Canvas13);

    ensurePdfPageWrappers({
      pagesContainer: container,
      numPages: 12,
      scale: 1,
      defaultDimensions: { widthPt: 520, heightPt: 720 },
    });

    assert.strictEqual(wrappers(container).length, 12);
    assert.strictEqual(container.querySelector('#pdf-page-13'), null);
    assert.strictEqual(doc1Canvas13.width, 0);
    assert.strictEqual(doc1Canvas13.height, 0);
    assert.strictEqual(doc1Canvas13.parent, null);
    assert.strictEqual(doc1Canvas11.parent, wrapper11);

    const linkService2 = createPdfLinkService(doc2, { onInternalDestination: () => {} });
    renderer.configure({
      pdfDoc: doc2,
      docToken: 2,
      scale: 1,
      pixelRatio: 1,
      enableTextLayer: true,
      enableAnnotationLayer: true,
      linkService: linkService2,
    });
    renderer.setVisiblePages([11]);
    await renderer.waitForIdle();

    assert(observedOldCanvasDuringRecompile);
    assert.strictEqual(doc1Canvas11.width, 0);
    assert.strictEqual(doc1Canvas11.height, 0);
    assert.strictEqual(doc1Canvas11.parent, null);

    const doc2Canvas11 = wrapper11.querySelector('canvas');
    assert(doc2Canvas11 && doc2Canvas11 !== doc1Canvas11);
    assert.strictEqual(doc2Canvas11.width, 520);
    assert.strictEqual(doc2Canvas11.height, 720);
    assert.strictEqual(doc2Canvas11.style.width, '520px');
    for (const p of [9, 10, 11, 12]) {
      const w = container.querySelector(`#pdf-page-${p}`);
      assert.strictEqual(w.dataset.pdfRenderedKey, '2:1:1');
      assert.strictEqual(w.querySelector('canvas')?.width, 520);
    }
    for (let p = 13; p <= 20; p++) {
      assert.strictEqual(container.querySelector(`#pdf-page-${p}`), null);
    }
    assert.deepStrictEqual(renderer.getRenderedPages(), [9, 10, 11, 12]);
    console.log('  [PASS] Recompilation to fewer pages prunes stale wrappers, preserves visible canvases during redraw, and updates.');
  }

  // clearAll cancels active tasks and zeroes all remaining canvases.
  {
    const container = new MockElement();
    const cancelledPages = [];
    let inFlightCanvas9 = null;
    let resolvePage9Started;
    const page9Started = new Promise((resolve) => {
      resolvePage9Started = resolve;
    });

    const pdfDoc = createMockPdfDocument({
      numPages: 20,
      baseWidth: 500,
      baseHeight: 700,
      renderDelayMs: 25,
      onRenderStart(pageNum, canvas) {
        if (pageNum === 9) {
          inFlightCanvas9 = canvas;
          queueMicrotask(() => resolvePage9Started());
        }
      },
      onRenderCancel(pageNum) {
        cancelledPages.push(pageNum);
      },
    });
    ensurePdfPageWrappers({
      pagesContainer: container,
      numPages: 20,
      scale: 1,
      defaultDimensions: { widthPt: 500, heightPt: 700 },
    });

    const renderer = createVirtualizedPdfRenderer({
      pagesContainer: container,
      renderBuffer: 2,
      evictBuffer: 3,
      createCanvas: () => new MockCanvas(),
    });
    renderer.configure({
      pdfDoc,
      docToken: 1,
      scale: 1,
      pixelRatio: 1,
    });
    renderer.setVisiblePages([10]);
    await page9Started;

    const committedCanvas10 = container.querySelector('#pdf-page-10').querySelector('canvas');
    assert(committedCanvas10 && committedCanvas10.width > 0);
    assert(inFlightCanvas9 && inFlightCanvas9.width > 0);

    renderer.clearAll();
    assert(cancelledPages.includes(9), 'clearAll should cancel active render task immediately');
    await renderer.waitForIdle();

    assert.strictEqual(committedCanvas10.width, 0);
    assert.strictEqual(committedCanvas10.height, 0);
    assert.strictEqual(committedCanvas10.parent, null);
    assert.strictEqual(inFlightCanvas9.width, 0);
    assert.strictEqual(inFlightCanvas9.height, 0);
    assert.strictEqual(inFlightCanvas9.parent, null);
    assert.deepStrictEqual(renderer.getRenderedPages(), []);
    assert.strictEqual(wrappers(container).length, 20);
    assert(wrappers(container).every((w) => w.querySelectorAll('canvas').length === 0));

    renderer.clearAll(true);
    assert.strictEqual(wrappers(container).length, 0);
    console.log('  [PASS] clearAll cancels active tasks, zeroes all remaining canvases, and supports DOM clearing.');
  }

  console.log('=== All PDF rendering helper tests passed ===');
}

runAllTests().catch((error) => {
  console.error('[FAIL] PDF rendering helper tests failed:', error);
  process.exit(1);
});
