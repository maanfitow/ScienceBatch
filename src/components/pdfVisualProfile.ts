import * as pdfjsLib from 'pdfjs-dist';
import pdfWorker from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
import { getPageImageRects } from './pdfImageHelpers';

if (typeof window !== 'undefined' && !pdfjsLib.GlobalWorkerOptions.workerSrc) {
  pdfjsLib.GlobalWorkerOptions.workerSrc = pdfWorker;
}

export interface PdfMarginsPt {
  top: number;
  right: number;
  bottom: number;
  left: number;
}

export interface PdfFontProfile {
  family: string;
  sizePt: number;
  bold: boolean;
  serif: boolean;
  colorHex?: string | null;
}

export interface PdfImageRectPt {
  xPt: number;
  yPt: number;
  widthPt: number;
  heightPt: number;
}

export interface PdfVisualProfile {
  pageWidthPt: number;
  pageHeightPt: number;
  marginsPt: PdfMarginsPt;
  bodyFont: PdfFontProfile | null;
  headingFont: PdfFontProfile | null;
  titleFont: PdfFontProfile | null;
  isJustifiedBody: boolean;
  columnCount: number;
  headerImageRectPt: PdfImageRectPt | null;
  lineSpacingMultiple?: number | null;
  firstLineIndentPt?: number | null;
  paragraphSpacingPt?: number | null;
}

interface SpanMetrics {
  page: number;
  x: number;
  y: number;
  width: number;
  height: number;
  sizePt: number;
  family: string;
  bold: boolean;
  serif: boolean;
  chars: number;
}

const MAX_INSPECTED_PAGES = 3;
const DEFAULT_MARGIN_PT = 54;

function cleanPdfFontFamily(rawFamily: string): string {
  // Strip PDF subset prefix like "ABCDEF+Cochineal-Roman" -> "Cochineal-Roman"
  const withoutSubset = rawFamily.replace(/^[A-Z]{6}\+/, '').trim();
  const base = withoutSubset.split(/[-,_]/)[0]?.trim() || withoutSubset;
  return base || 'sans-serif';
}

function isBoldFontName(rawName: string): boolean {
  return /bold|black|heavy|semibold|demi|bx\d*/i.test(rawName);
}

function isSerifFontName(rawName: string): boolean {
  if (/sans|cabin|helvetica|arial|inter|calibri|carlito|roboto|noto\s*sans|cmss|lmss/i.test(rawName)) {
    return false;
  }
  return /serif|cochineal|cmr|lmr|times|garamond|palatino|libertin|georgia|cambria|minion|charter/i.test(rawName);
}

function clampMargin(value: number): number {
  if (!Number.isFinite(value)) return DEFAULT_MARGIN_PT;
  return Math.max(24, Math.min(120, Math.round(value * 10) / 10));
}

function summarizeDominantFont(spans: SpanMetrics[]): PdfFontProfile | null {
  if (spans.length === 0) return null;
  const buckets = new Map<string, { chars: number; family: string; sizePt: number; bold: boolean; serif: boolean }>();
  for (const span of spans) {
    const roundedSize = Math.round(span.sizePt * 2) / 2;
    const key = `${span.family.toLowerCase()}|${roundedSize}|${span.bold ? 'b' : 'r'}`;
    const existing = buckets.get(key);
    if (existing) {
      existing.chars += span.chars;
    } else {
      buckets.set(key, {
        chars: span.chars,
        family: span.family,
        sizePt: roundedSize,
        bold: span.bold,
        serif: span.serif,
      });
    }
  }
  let best: { chars: number; family: string; sizePt: number; bold: boolean; serif: boolean } | null = null;
  for (const bucket of buckets.values()) {
    if (!best || bucket.chars > best.chars) {
      best = bucket;
    }
  }
  if (!best) return null;
  return {
    family: best.family,
    sizePt: best.sizePt,
    bold: best.bold,
    serif: best.serif,
    colorHex: null,
  };
}

function detectJustifiedBody(spans: SpanMetrics[], bodySizePt: number, maxRightX: number): boolean {
  const bodySpans = spans.filter((s) => Math.abs(s.sizePt - bodySizePt) <= 1.2 && s.width > 12);
  if (bodySpans.length < 4) return false;

  const lines = new Map<string, { minX: number; maxX: number; chars: number }>();
  for (const span of bodySpans) {
    const lineKey = `${span.page}:${Math.round(span.y / 2) * 2}`;
    const existing = lines.get(lineKey);
    const right = span.x + span.width;
    if (existing) {
      existing.minX = Math.min(existing.minX, span.x);
      existing.maxX = Math.max(existing.maxX, right);
      existing.chars += span.chars;
    } else {
      lines.set(lineKey, { minX: span.x, maxX: right, chars: span.chars });
    }
  }

  let rightAlignedLines = 0;
  for (const line of lines.values()) {
    if (line.chars >= 40 && Math.abs(maxRightX - line.maxX) <= 4.5) {
      rightAlignedLines += 1;
    }
  }
  return rightAlignedLines >= 3;
}

function detectColumnCount(spans: SpanMetrics[], bodySizePt: number, pageWidthPt: number): number {
  const bodySpans = spans.filter((s) => Math.abs(s.sizePt - bodySizePt) <= 1.5 && s.chars >= 4);
  if (bodySpans.length < 16) return 1;

  const leftEdge = pageWidthPt * 0.49;
  const rightEdge = pageWidthPt * 0.51;
  let leftLines = 0;
  let rightLines = 0;
  let crossingLines = 0;

  const lineBounds = new Map<string, { minX: number; maxX: number }>();
  for (const span of bodySpans) {
    const key = `${span.page}:${Math.round(span.y / 2) * 2}`;
    const right = span.x + span.width;
    const entry = lineBounds.get(key);
    if (entry) {
      entry.minX = Math.min(entry.minX, span.x);
      entry.maxX = Math.max(entry.maxX, right);
    } else {
      lineBounds.set(key, { minX: span.x, maxX: right });
    }
  }

  for (const line of lineBounds.values()) {
    if (line.maxX < leftEdge) leftLines += 1;
    else if (line.minX > rightEdge) rightLines += 1;
    else if (line.maxX - line.minX > pageWidthPt * 0.35) crossingLines += 1;
  }

  return leftLines >= 6 && rightLines >= 6 && crossingLines <= 3 ? 2 : 1;
}

function median(values: number[]): number | null {
  if (values.length === 0) return null;
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1
    ? sorted[mid]
    : (sorted[mid - 1] + sorted[mid]) / 2;
}

interface ParagraphMetrics {
  lineSpacingMultiple: number | null;
  firstLineIndentPt: number | null;
  paragraphSpacingPt: number | null;
}

function detectParagraphMetrics(spans: SpanMetrics[], bodySizePt: number): ParagraphMetrics {
  const bodySpans = spans.filter((s) => Math.abs(s.sizePt - bodySizePt) <= 1.2 && s.width > 8);
  if (bodySpans.length < 2) {
    return { lineSpacingMultiple: null, firstLineIndentPt: null, paragraphSpacingPt: null };
  }

  interface LineMetrics {
    page: number;
    y: number;
    minX: number;
    maxX: number;
    chars: number;
  }

  const lineMap = new Map<string, LineMetrics>();
  for (const span of bodySpans) {
    const bucketY = Math.round(span.y / 2) * 2;
    const key = `${span.page}:${bucketY}`;
    const right = span.x + span.width;
    const existing = lineMap.get(key);
    if (existing) {
      existing.minX = Math.min(existing.minX, span.x);
      existing.maxX = Math.max(existing.maxX, right);
      existing.chars += span.chars;
    } else {
      lineMap.set(key, {
        page: span.page,
        y: bucketY,
        minX: span.x,
        maxX: right,
        chars: span.chars,
      });
    }
  }

  const lines = Array.from(lineMap.values()).sort((a, b) =>
    a.page !== b.page ? a.page - b.page : a.y - b.y,
  );
  if (lines.length < 2) {
    return { lineSpacingMultiple: null, firstLineIndentPt: null, paragraphSpacingPt: null };
  }

  const dys: number[] = [];
  for (let i = 1; i < lines.length; i++) {
    const prev = lines[i - 1];
    const cur = lines[i];
    if (cur.page === prev.page) {
      const dy = cur.y - prev.y;
      if (dy > 0) {
        dys.push(dy);
      }
    }
  }

  const normalSteps = dys.filter((dy) => dy >= bodySizePt * 0.9 && dy <= bodySizePt * 2.1);
  const medianStep = median(normalSteps);
  if (medianStep === null) {
    return { lineSpacingMultiple: null, firstLineIndentPt: null, paragraphSpacingPt: null };
  }

  const lineSpacingMultiple = Math.max(
    1.0,
    Math.min(2.2, Math.round((medianStep / bodySizePt) * 100) / 100),
  );

  const extraGaps = dys
    .filter((dy) => dy >= medianStep * 1.28 && dy <= medianStep * 2.8)
    .map((dy) => dy - medianStep);
  const medianGap = extraGaps.length >= 2 ? median(extraGaps) : null;
  const paragraphSpacingPt =
    medianGap !== null
      ? Math.max(0, Math.min(18, Math.round(medianGap * 10) / 10))
      : null;

  const longLines = lines.filter((l) => l.chars >= 20);
  let firstLineIndentPt = 0;
  if (longLines.length > 0) {
    const sortedLefts = longLines.map((l) => l.minX).sort((a, b) => a - b);
    const p15Index = Math.min(sortedLefts.length - 1, Math.floor(sortedLefts.length * 0.15));
    const bodyLeftX = sortedLefts[p15Index];
    const typicalLineWidth = median(longLines.map((l) => l.maxX - l.minX)) ?? 0;

    const indentStarts: number[] = [];
    for (let i = 1; i < lines.length; i++) {
      const prev = lines[i - 1];
      const cur = lines[i];
      if (cur.page !== prev.page) continue;
      const dy = cur.y - prev.y;
      const prevWidth = prev.maxX - prev.minX;
      const afterGap = dy >= medianStep * 1.28;
      const afterShortPrevLine = typicalLineWidth > 0 && prevWidth < typicalLineWidth * 0.85;
      if (!afterGap && !afterShortPrevLine) continue;

      const indent = cur.minX - bodyLeftX;
      if (indent >= 8 && indent <= 36) {
        indentStarts.push(indent);
      }
    }

    if (indentStarts.length >= 2) {
      const medianIndent = median(indentStarts);
      if (medianIndent !== null) {
        firstLineIndentPt = Math.round(medianIndent * 2) / 2;
      }
    }
  }

  return {
    lineSpacingMultiple,
    firstLineIndentPt,
    paragraphSpacingPt,
  };
}

/**
 * Extracts layout margins, font profiles, alignment, column count, and header photo geometry
 * from an already-compiled in-memory PDF without modifying the document.
 */
export async function extractPdfVisualProfile(pdfBytes: Uint8Array): Promise<PdfVisualProfile | null> {
  if (!pdfBytes || pdfBytes.length === 0) return null;

  let pdfDoc: pdfjsLib.PDFDocumentProxy | null = null;
  try {
    const loadingTask = pdfjsLib.getDocument({
      data: pdfBytes.slice(),
      cMapUrl: '/cmaps/',
      cMapPacked: true,
    });
    pdfDoc = await loadingTask.promise;
    const pageCount = Math.min(pdfDoc.numPages, MAX_INSPECTED_PAGES);
    if (pageCount === 0) return null;

    let pageWidthPt = 595.28;
    let pageHeightPt = 841.89;
    let minX = Infinity;
    let maxX = -Infinity;
    let minY = Infinity;
    let maxY = -Infinity;
    const allSpans: SpanMetrics[] = [];
    let headerImageRectPt: PdfImageRectPt | null = null;

    for (let pageNumber = 1; pageNumber <= pageCount; pageNumber++) {
      const page = await pdfDoc.getPage(pageNumber);
      const viewport = page.getViewport({ scale: 1.0 });
      if (pageNumber === 1) {
        pageWidthPt = viewport.width;
        pageHeightPt = viewport.height;
        try {
          const imageRects = await getPageImageRects(page);
          const candidate = imageRects.find(
            (r) => r.wPt >= 36 && r.hPt >= 36 && r.yPt < pageHeightPt * 0.45,
          );
          if (candidate) {
            headerImageRectPt = {
              xPt: Math.round(candidate.xPt * 10) / 10,
              yPt: Math.round(candidate.yPt * 10) / 10,
              widthPt: Math.round(candidate.wPt * 10) / 10,
              heightPt: Math.round(candidate.hPt * 10) / 10,
            };
            minX = Math.min(minX, candidate.xPt);
            maxX = Math.max(maxX, candidate.xPt + candidate.wPt);
            minY = Math.min(minY, candidate.yPt);
            maxY = Math.max(maxY, candidate.yPt + candidate.hPt);
          }
        } catch {
          // Ignore image op parsing failures on malformed pages.
        }
      }

      const textContent = await page.getTextContent();
      const styles = textContent.styles ?? {};

      for (const rawItem of textContent.items) {
        if (!('str' in rawItem) || !rawItem.str || !rawItem.str.trim()) continue;
        const item = rawItem;
        const tx = item.transform;
        const x = tx[4];
        const yFromBottom = tx[5];
        const sizePt = Math.hypot(tx[0], tx[1]) || item.height || 10;
        const width = Math.max(item.width || 0, 1);
        const height = Math.max(item.height || sizePt, 1);
        const topY = viewport.height - yFromBottom - height;

        // Ignore tiny footer page numbers near the very bottom edge when computing margins
        if (topY < viewport.height * 0.94) {
          minX = Math.min(minX, x);
          maxX = Math.max(maxX, x + width);
          minY = Math.min(minY, topY);
          maxY = Math.max(maxY, topY + height);
        }

        const styleEntry = styles[item.fontName];
        const rawFontDesc = `${styleEntry?.fontFamily ?? ''} ${item.fontName ?? ''}`;
        const family = cleanPdfFontFamily(styleEntry?.fontFamily || item.fontName || 'sans-serif');
        allSpans.push({
          page: pageNumber,
          x,
          y: topY,
          width,
          height,
          sizePt,
          family,
          bold: isBoldFontName(rawFontDesc),
          serif: isSerifFontName(rawFontDesc),
          chars: item.str.trim().length,
        });
      }
    }

    const marginsPt: PdfMarginsPt = Number.isFinite(minX) && Number.isFinite(maxX)
      ? {
          top: clampMargin(minY),
          right: clampMargin(pageWidthPt - maxX),
          bottom: clampMargin(pageHeightPt - maxY),
          left: clampMargin(minX),
        }
      : { top: DEFAULT_MARGIN_PT, right: DEFAULT_MARGIN_PT, bottom: DEFAULT_MARGIN_PT, left: DEFAULT_MARGIN_PT };

    const bodyFont = summarizeDominantFont(allSpans);
    const bodySize = bodyFont?.sizePt ?? 10.5;

    const page1Spans = allSpans.filter((s) => s.page === 1);
    const maxSizePage1 = page1Spans.reduce((acc, s) => Math.max(acc, s.sizePt), 0);
    const titleSpans = page1Spans.filter((s) => maxSizePage1 >= bodySize * 1.25 && Math.abs(s.sizePt - maxSizePage1) <= 1.0);
    const titleFont = summarizeDominantFont(titleSpans);

    const headingSpans = allSpans.filter(
      (s) => s.sizePt >= bodySize * 1.15 && (!titleFont || s.sizePt < titleFont.sizePt - 0.8),
    );
    const headingFont = summarizeDominantFont(headingSpans);

    const isJustifiedBody = bodyFont && Number.isFinite(maxX)
      ? detectJustifiedBody(allSpans, bodyFont.sizePt, maxX)
      : false;
    const columnCount = bodyFont ? detectColumnCount(allSpans, bodyFont.sizePt, pageWidthPt) : 1;
    const paragraphMetrics = bodyFont
      ? detectParagraphMetrics(allSpans, bodyFont.sizePt)
      : { lineSpacingMultiple: null, firstLineIndentPt: null, paragraphSpacingPt: null };

    return {
      pageWidthPt: Math.round(pageWidthPt * 10) / 10,
      pageHeightPt: Math.round(pageHeightPt * 10) / 10,
      marginsPt,
      bodyFont,
      headingFont,
      titleFont,
      isJustifiedBody,
      columnCount,
      headerImageRectPt,
      lineSpacingMultiple: paragraphMetrics.lineSpacingMultiple,
      firstLineIndentPt: paragraphMetrics.firstLineIndentPt,
      paragraphSpacingPt: paragraphMetrics.paragraphSpacingPt,
    };
  } catch {
    return null;
  } finally {
    if (pdfDoc) {
      await pdfDoc.destroy().catch(() => undefined);
    }
  }
}
