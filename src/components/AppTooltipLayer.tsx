import React, { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import {
  computeTooltipPosition,
  isExcludedTooltipContainer,
  parseTooltipText,
  type TooltipPlacement,
} from './tooltipUtils';

const TOOLTIP_ID = 'sb-app-tooltip';
const COLD_DELAY_MS = 380;
const WARM_DELAY_MS = 70;
const WARM_WINDOW_MS = 350;
const FOCUS_DELAY_MS = 120;

interface ActiveTooltipState {
  visible: boolean;
  text: string;
  shortcut?: string | null;
  preferredPlacement: TooltipPlacement;
  placement: TooltipPlacement;
  top: number;
  left: number;
  positioned: boolean;
}

const INITIAL_STATE: ActiveTooltipState = {
  visible: false,
  text: '',
  shortcut: null,
  preferredPlacement: 'bottom',
  placement: 'bottom',
  top: -9999,
  left: -9999,
  positioned: false,
};

function isValidPlacement(value: string | undefined): value is TooltipPlacement {
  return value === 'top' || value === 'bottom' || value === 'left' || value === 'right';
}

function getPreferredPlacement(el: HTMLElement): TooltipPlacement {
  const explicit = el.dataset.tooltipPlacement;
  if (isValidPlacement(explicit)) {
    return explicit;
  }
  if (el.closest('.sidebar-activity-bar')) {
    return 'right';
  }
  if (el.closest('.status-bar, .workspace-status-bar, .terminal-panel-footer')) {
    return 'top';
  }
  return 'bottom';
}

function hasDedicatedRichTooltip(el: HTMLElement): boolean {
  const describedBy = el.getAttribute('aria-describedby');
  if (!describedBy) return false;
  const ids = describedBy.split(/\s+/).filter((id) => id && id !== TOOLTIP_ID);
  return ids.some((id) => {
    const node = document.getElementById(id);
    return node?.getAttribute('role') === 'tooltip';
  });
}

function isDisabledElement(el: HTMLElement): boolean {
  return (
    el.matches(':disabled') ||
    el.getAttribute('aria-disabled') === 'true'
  );
}

function readTooltipText(el: HTMLElement): string {
  const explicit = el.getAttribute('data-tooltip');
  if (explicit && explicit.trim().length > 0) {
    return explicit.trim();
  }
  const stashed = el.dataset.sbStashedTitle;
  if (stashed && stashed.trim().length > 0) {
    return stashed.trim();
  }
  const native = el.getAttribute('title');
  if (native && native.trim().length > 0) {
    return native.trim();
  }
  return '';
}

function isExpandedMenuTrigger(el: HTMLElement): boolean {
  return el.getAttribute('aria-expanded') === 'true' && el.hasAttribute('aria-haspopup');
}

function getTooltipCandidateFromTarget(target: EventTarget | null): HTMLElement | null {
  if (!(target instanceof Element)) return null;
  if (isExcludedTooltipContainer(target)) return null;

  let current: Element | null = target;
  while (current) {
    if (isExcludedTooltipContainer(current)) return null;
    if (current instanceof HTMLElement) {
      const hasAttr =
        current.hasAttribute('data-tooltip') ||
        current.hasAttribute('title') ||
        current.dataset.sbStashedTitle !== undefined;
      if (hasAttr) {
        if (hasDedicatedRichTooltip(current) || isExpandedMenuTrigger(current)) {
          return null;
        }
        const text = readTooltipText(current);
        if (text.length > 0) {
          return current;
        }
      }
    }
    current = current.parentElement;
  }

  return null;
}

function findTooltipTarget(
  target: EventTarget | null,
  pointer?: { x: number; y: number },
): HTMLElement | null {
  const direct = getTooltipCandidateFromTarget(target);
  if (direct) return direct;

  if (!pointer || typeof document.elementsFromPoint !== 'function') {
    return null;
  }

  // Disabled controls do not emit pointerover events in WebKitGTK/Chromium;
  // probe the hit-test stack under the pointer so their hints remain styled.
  const stack = document.elementsFromPoint(pointer.x, pointer.y);
  for (const node of stack) {
    if (!(node instanceof HTMLElement)) continue;
    if (isExcludedTooltipContainer(node)) return null;
    const hasAttr =
      node.hasAttribute('data-tooltip') ||
      node.hasAttribute('title') ||
      node.dataset.sbStashedTitle !== undefined;
    if (hasAttr && isDisabledElement(node)) {
      if (hasDedicatedRichTooltip(node)) {
        return null;
      }
      if (readTooltipText(node).length > 0) {
        return node;
      }
    }
  }

  return null;
}

function syncAriaDescribedBy(el: HTMLElement | null, attach: boolean): void {
  if (!el || !el.isConnected) return;
  const current = el.getAttribute('aria-describedby') ?? '';
  const ids = current.split(/\s+/).filter(Boolean);
  const hasId = ids.includes(TOOLTIP_ID);

  if (attach && !hasId) {
    ids.push(TOOLTIP_ID);
    el.setAttribute('aria-describedby', ids.join(' '));
  } else if (!attach && hasId) {
    const next = ids.filter((id) => id !== TOOLTIP_ID);
    if (next.length > 0) {
      el.setAttribute('aria-describedby', next.join(' '));
    } else {
      el.removeAttribute('aria-describedby');
    }
  }
}

export const AppTooltipLayer: React.FC = () => {
  const [tooltip, setTooltip] = useState<ActiveTooltipState>(INITIAL_STATE);
  const tooltipRef = useRef<HTMLDivElement | null>(null);
  const anchorRef = useRef<HTMLElement | null>(null);
  const describedRef = useRef<HTMLElement | null>(null);
  const observerRef = useRef<MutationObserver | null>(null);
  const openTimerRef = useRef<number | null>(null);
  const lastHiddenAtRef = useRef<number>(0);

  useEffect(() => {
    const clearOpenTimer = () => {
      if (openTimerRef.current !== null) {
        window.clearTimeout(openTimerRef.current);
        openTimerRef.current = null;
      }
    };

    const disconnectObserver = () => {
      if (observerRef.current) {
        observerRef.current.disconnect();
        observerRef.current = null;
      }
    };

    const restoreNativeTitle = (el: HTMLElement | null) => {
      if (!el) return;
      if (el.isConnected && el.dataset.sbStashedTitle !== undefined) {
        if (!el.hasAttribute('title')) {
          el.setAttribute('title', el.dataset.sbStashedTitle);
        }
        delete el.dataset.sbStashedTitle;
      } else {
        delete el.dataset.sbStashedTitle;
      }
    };

    const detachDescribed = () => {
      if (describedRef.current) {
        syncAriaDescribedBy(describedRef.current, false);
        describedRef.current = null;
      }
    };

    const hideTooltip = (releaseAnchor: boolean) => {
      clearOpenTimer();
      const hadVisible = describedRef.current !== null;
      detachDescribed();

      if (releaseAnchor && anchorRef.current) {
        disconnectObserver();
        restoreNativeTitle(anchorRef.current);
        anchorRef.current = null;
      }

      if (hadVisible) {
        lastHiddenAtRef.current = Date.now();
      }

      setTooltip((prev) => (prev.visible ? { ...INITIAL_STATE } : prev));
    };

    const stashNativeTitle = (el: HTMLElement): string => {
      if (el.hasAttribute('title')) {
        const rawTitle = el.getAttribute('title') ?? '';
        el.dataset.sbStashedTitle = rawTitle;
        el.removeAttribute('title');
      }
      return readTooltipText(el);
    };

    const showForAnchor = (el: HTMLElement) => {
      if (!el.isConnected || hasDedicatedRichTooltip(el) || isExpandedMenuTrigger(el)) {
        hideTooltip(true);
        return;
      }
      const text = stashNativeTitle(el);
      if (!text) {
        hideTooltip(true);
        return;
      }
      const rect = el.getBoundingClientRect();
      if (rect.width === 0 && rect.height === 0) {
        hideTooltip(true);
        return;
      }

      detachDescribed();
      syncAriaDescribedBy(el, true);
      describedRef.current = el;

      const preferredPlacement = getPreferredPlacement(el);
      setTooltip({
        visible: true,
        text,
        shortcut: el.dataset.tooltipShortcut ?? null,
        preferredPlacement,
        placement: preferredPlacement,
        top: -9999,
        left: -9999,
        positioned: false,
      });
    };

    const activateAnchor = (el: HTMLElement, delayMs: number) => {
      if (anchorRef.current === el) {
        // Keep native title suppressed if React re-applied it.
        stashNativeTitle(el);
        return;
      }

      hideTooltip(true);
      anchorRef.current = el;
      const initialText = stashNativeTitle(el);
      if (!initialText) {
        restoreNativeTitle(el);
        anchorRef.current = null;
        return;
      }

      const observer = new MutationObserver(() => {
        if (anchorRef.current !== el || !el.isConnected || isExpandedMenuTrigger(el)) {
          hideTooltip(true);
          return;
        }
        const nextText = stashNativeTitle(el);
        if (!nextText) {
          hideTooltip(true);
          return;
        }
        setTooltip((prev) => {
          if (!prev.visible) return prev;
          return {
            ...prev,
            text: nextText,
            shortcut: el.dataset.tooltipShortcut ?? null,
            preferredPlacement: getPreferredPlacement(el),
          };
        });
      });
      observer.observe(el, {
        attributes: true,
        attributeFilter: [
          'title',
          'data-tooltip',
          'data-tooltip-shortcut',
          'data-tooltip-placement',
          'aria-expanded',
        ],
      });
      observerRef.current = observer;

      clearOpenTimer();
      openTimerRef.current = window.setTimeout(() => {
        openTimerRef.current = null;
        if (anchorRef.current === el) {
          showForAnchor(el);
        }
      }, delayMs);
    };

    const getHoverDelay = (): number => {
      const elapsed = Date.now() - lastHiddenAtRef.current;
      return elapsed <= WARM_WINDOW_MS ? WARM_DELAY_MS : COLD_DELAY_MS;
    };

    const handlePointerOver = (event: PointerEvent) => {
      if (event.pointerType === 'touch') return;
      const target = findTooltipTarget(event.target, { x: event.clientX, y: event.clientY });
      if (!target) {
        if (anchorRef.current && !isDisabledElement(anchorRef.current)) {
          hideTooltip(true);
        }
        return;
      }
      activateAnchor(target, getHoverDelay());
    };

    const handlePointerMove = (event: PointerEvent) => {
      if (event.pointerType === 'touch') return;
      const target = findTooltipTarget(event.target, { x: event.clientX, y: event.clientY });
      if (!target) {
        if (anchorRef.current) {
          hideTooltip(true);
        }
        return;
      }
      if (anchorRef.current !== target) {
        activateAnchor(target, getHoverDelay());
      }
    };

    const handlePointerOut = (event: PointerEvent) => {
      const current = anchorRef.current;
      if (!current) return;
      const next = event.relatedTarget;
      if (next instanceof Node && current.contains(next)) {
        return;
      }
      if (!next) {
        hideTooltip(true);
      }
    };

    const handleFocusIn = (event: FocusEvent) => {
      const target = event.target;
      if (!(target instanceof HTMLElement)) return;
      let isFocusVisible = true;
      try {
        isFocusVisible = target.matches(':focus-visible');
      } catch {
        isFocusVisible = true;
      }
      if (!isFocusVisible) return;

      const candidate = getTooltipCandidateFromTarget(target);
      if (!candidate) return;
      activateAnchor(candidate, FOCUS_DELAY_MS);
    };

    const handleFocusOut = (event: FocusEvent) => {
      const current = anchorRef.current;
      if (!current) return;
      if (event.target === current) {
        hideTooltip(true);
      }
    };

    const handleImmediateDismiss = () => {
      hideTooltip(false);
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' || event.key === 'Tab' || event.key === 'Enter' || event.key === ' ') {
        hideTooltip(false);
      }
    };

    const handleWindowBlur = () => {
      hideTooltip(true);
    };

    const handleScrollOrResize = () => {
      hideTooltip(false);
    };

    const handleDragStart = () => {
      hideTooltip(true);
    };

    document.addEventListener('pointerover', handlePointerOver, true);
    document.addEventListener('pointermove', handlePointerMove, true);
    document.addEventListener('pointerout', handlePointerOut, true);
    document.addEventListener('focusin', handleFocusIn, true);
    document.addEventListener('focusout', handleFocusOut, true);
    document.addEventListener('pointerdown', handleImmediateDismiss, true);
    document.addEventListener('dragstart', handleDragStart, true);
    document.addEventListener('wheel', handleScrollOrResize, { capture: true, passive: true });
    document.addEventListener('scroll', handleScrollOrResize, { capture: true, passive: true });
    document.addEventListener('keydown', handleKeyDown, true);
    window.addEventListener('blur', handleWindowBlur);
    window.addEventListener('resize', handleScrollOrResize);

    return () => {
      document.removeEventListener('pointerover', handlePointerOver, true);
      document.removeEventListener('pointermove', handlePointerMove, true);
      document.removeEventListener('pointerout', handlePointerOut, true);
      document.removeEventListener('focusin', handleFocusIn, true);
      document.removeEventListener('focusout', handleFocusOut, true);
      document.removeEventListener('pointerdown', handleImmediateDismiss, true);
      document.removeEventListener('dragstart', handleDragStart, true);
      document.removeEventListener('wheel', handleScrollOrResize, true);
      document.removeEventListener('scroll', handleScrollOrResize, true);
      document.removeEventListener('keydown', handleKeyDown, true);
      window.removeEventListener('blur', handleWindowBlur);
      window.removeEventListener('resize', handleScrollOrResize);
      clearOpenTimer();
      disconnectObserver();
      detachDescribed();
      restoreNativeTitle(anchorRef.current);
      anchorRef.current = null;
    };
  }, []);

  useLayoutEffect(() => {
    if (!tooltip.visible) return;
    const anchor = anchorRef.current;
    const node = tooltipRef.current;
    if (!anchor || !anchor.isConnected || !node) return;

    const anchorRect = anchor.getBoundingClientRect();
    const nodeRect = node.getBoundingClientRect();
    const nextPos = computeTooltipPosition(
      anchorRect,
      { width: nodeRect.width, height: nodeRect.height },
      { width: window.innerWidth, height: window.innerHeight },
      tooltip.preferredPlacement,
    );

    if (
      nextPos.top !== tooltip.top ||
      nextPos.left !== tooltip.left ||
      nextPos.placement !== tooltip.placement ||
      !tooltip.positioned
    ) {
      setTooltip((prev) =>
        prev.visible
          ? {
              ...prev,
              top: nextPos.top,
              left: nextPos.left,
              placement: nextPos.placement,
              positioned: true,
            }
          : prev,
      );
    }
  }, [tooltip.visible, tooltip.text, tooltip.shortcut, tooltip.preferredPlacement, tooltip.top, tooltip.left, tooltip.placement, tooltip.positioned]);

  if (typeof document === 'undefined') {
    return null;
  }

  const parsed = parseTooltipText(tooltip.text, tooltip.shortcut);
  const isShown = tooltip.visible && tooltip.positioned && parsed.label.length > 0;

  return createPortal(
    <div
      ref={tooltipRef}
      id={TOOLTIP_ID}
      className="sb-tooltip"
      role="tooltip"
      aria-hidden={!isShown}
      data-state={isShown ? 'open' : 'closed'}
      data-placement={tooltip.placement}
      style={{
        top: `${tooltip.top}px`,
        left: `${tooltip.left}px`,
      }}
    >
      {tooltip.visible && parsed.label && (
        <>
          <span className="sb-tooltip-label">{parsed.label}</span>
          {parsed.shortcut && <kbd className="sb-tooltip-kbd">{parsed.shortcut}</kbd>}
        </>
      )}
    </div>,
    document.body,
  );
};
