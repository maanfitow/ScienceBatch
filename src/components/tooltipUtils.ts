export type TooltipPlacement = 'top' | 'bottom' | 'left' | 'right';

export interface ParsedTooltipContent {
  label: string;
  shortcut?: string;
}

export interface TooltipRect {
  top: number;
  left: number;
  right: number;
  bottom: number;
  width: number;
  height: number;
}

export interface TooltipSize {
  width: number;
  height: number;
}

export interface TooltipViewport {
  width: number;
  height: number;
}

export interface ComputedTooltipPosition {
  top: number;
  left: number;
  placement: TooltipPlacement;
}

const MODIFIER_COMBO_RE =
  /^(?:(?:Ctrl|Control|Cmd|Command|Alt|Option|Opt|Shift|Meta|Super|Win)\s*\+\s*)+(?:F(?:[1-9]|1[0-2])|Enter|Return|Esc|Escape|Tab|Space|Backspace|Delete|Del|Insert|Home|End|PageUp|PageDown|ArrowUp|ArrowDown|ArrowLeft|ArrowRight|Up|Down|Left|Right|Plus|Minus|[A-Za-z0-9]|[,.\/\\;'"\[\]`\-=+])$/i;

const SYMBOL_MODIFIER_COMBO_RE =
  /^[⌘⌃⌥⇧]+(?:\s*\+\s*)?(?:F(?:[1-9]|1[0-2])|Enter|Return|Esc|Escape|Tab|Space|Backspace|Delete|Del|[A-Za-z0-9]|[,.\/\\;'"\[\]`\-=+])$/i;

const FUNCTION_KEY_RE = /^F(?:[1-9]|1[0-2])$/;

const TRAILING_PAREN_RE = /^(.*?)\s*\(([^()]+)\)$/;

const EXCLUDED_TAG_NAMES = new Set(['IFRAME']);

function isKeyboardShortcutSpec(candidate: string): boolean {
  const value = candidate.trim();
  if (!value) return false;
  return (
    MODIFIER_COMBO_RE.test(value) ||
    SYMBOL_MODIFIER_COMBO_RE.test(value) ||
    FUNCTION_KEY_RE.test(value)
  );
}

/**
 * Splits a tooltip string into its display label and an optional keyboard shortcut.
 * Only genuine shortcut specs (modifier combos or F1-F12) are extracted so normal
 * parenthetical copy such as "(Stop)" or "(.docx)" stays inline.
 */
export function parseTooltipText(
  rawText: string,
  explicitShortcut?: string | null,
): ParsedTooltipContent {
  const trimmed = rawText.trim();
  if (!trimmed) {
    return { label: '' };
  }

  const trimmedExplicit = explicitShortcut?.trim();
  if (trimmedExplicit) {
    return { label: trimmed, shortcut: trimmedExplicit };
  }

  const match = TRAILING_PAREN_RE.exec(trimmed);
  if (!match) {
    return { label: trimmed };
  }

  const label = match[1].trim();
  const candidate = match[2].trim();

  if (label.length > 0 && isKeyboardShortcutSpec(candidate)) {
    return { label, shortcut: candidate };
  }

  return { label: trimmed };
}

/**
 * Computes a viewport-clamped fixed position for a tooltip, flipping along its
 * primary axis when the opposite side offers more room.
 */
export function computeTooltipPosition(
  anchorRect: TooltipRect,
  tooltipSize: TooltipSize,
  viewport: TooltipViewport,
  preferredPlacement: TooltipPlacement = 'bottom',
  gap = 8,
  margin = 8,
): ComputedTooltipPosition {
  const spaceTop = anchorRect.top - margin - gap;
  const spaceBottom = viewport.height - anchorRect.bottom - margin - gap;
  const spaceLeft = anchorRect.left - margin - gap;
  const spaceRight = viewport.width - anchorRect.right - margin - gap;

  let placement: TooltipPlacement = preferredPlacement;

  if (placement === 'bottom' && tooltipSize.height > spaceBottom && spaceTop > spaceBottom) {
    placement = 'top';
  } else if (placement === 'top' && tooltipSize.height > spaceTop && spaceBottom > spaceTop) {
    placement = 'bottom';
  } else if (placement === 'right' && tooltipSize.width > spaceRight && spaceLeft > spaceRight) {
    placement = 'left';
  } else if (placement === 'left' && tooltipSize.width > spaceLeft && spaceRight > spaceLeft) {
    placement = 'right';
  }

  const anchorCenterX = anchorRect.left + anchorRect.width / 2;
  const anchorCenterY = anchorRect.top + anchorRect.height / 2;

  let top = 0;
  let left = 0;

  switch (placement) {
    case 'top':
      top = anchorRect.top - gap - tooltipSize.height;
      left = anchorCenterX - tooltipSize.width / 2;
      break;
    case 'bottom':
      top = anchorRect.bottom + gap;
      left = anchorCenterX - tooltipSize.width / 2;
      break;
    case 'left':
      left = anchorRect.left - gap - tooltipSize.width;
      top = anchorCenterY - tooltipSize.height / 2;
      break;
    case 'right':
      left = anchorRect.right + gap;
      top = anchorCenterY - tooltipSize.height / 2;
      break;
  }

  const maxLeft = Math.max(margin, viewport.width - tooltipSize.width - margin);
  const maxTop = Math.max(margin, viewport.height - tooltipSize.height - margin);

  left = Math.min(Math.max(left, margin), maxLeft);
  top = Math.min(Math.max(top, margin), maxTop);

  return {
    top: Math.round(top),
    left: Math.round(left),
    placement,
  };
}

/**
 * Returns true when an element should never trigger the global tooltip layer
 * (e.g. Monaco editor widgets, xterm surfaces, and iframes). SVG/path nodes
 * are intentionally allowed so pointer events bubble up to parent buttons.
 */
export function isExcludedTooltipContainer(el: Element | null): boolean {
  if (!el) return true;
  if (EXCLUDED_TAG_NAMES.has(el.tagName.toUpperCase())) return true;
  return Boolean(el.closest('.monaco-editor, .xterm'));
}
