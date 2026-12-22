import assert from 'node:assert/strict';
import test from 'node:test';

type TooltipUtilsModule = typeof import('./tooltipUtils');

let utilsPromise: Promise<TooltipUtilsModule> | null = null;

function loadTooltipUtils(): Promise<TooltipUtilsModule> {
  if (!utilsPromise) {
    const url = new URL('./tooltipUtils.ts', import.meta.url).href;
    utilsPromise = import(url) as Promise<TooltipUtilsModule>;
  }
  return utilsPromise;
}

test('parseTooltipText extracts genuine keyboard shortcuts', async () => {
  const { parseTooltipText } = await loadTooltipUtils();

  assert.deepEqual(parseTooltipText('Compile Document (Ctrl+Enter)'), {
    label: 'Compile Document',
    shortcut: 'Ctrl+Enter',
  });

  assert.deepEqual(parseTooltipText('Toggle Sidebar (Ctrl+B)'), {
    label: 'Toggle Sidebar',
    shortcut: 'Ctrl+B',
  });

  assert.deepEqual(parseTooltipText('Open Settings (Ctrl+,)'), {
    label: 'Open Settings',
    shortcut: 'Ctrl+,',
  });

  assert.deepEqual(parseTooltipText('Save (Cmd+S)'), {
    label: 'Save',
    shortcut: 'Cmd+S',
  });

  assert.deepEqual(parseTooltipText('Toggle Fullscreen (F11)'), {
    label: 'Toggle Fullscreen',
    shortcut: 'F11',
  });

  assert.deepEqual(parseTooltipText('Command Palette (Ctrl+Shift+P)'), {
    label: 'Command Palette',
    shortcut: 'Ctrl+Shift+P',
  });

  assert.deepEqual(parseTooltipText('Zoom In (Ctrl++)'), {
    label: 'Zoom In',
    shortcut: 'Ctrl++',
  });

  assert.deepEqual(parseTooltipText('Save', 'Ctrl+S'), {
    label: 'Save',
    shortcut: 'Ctrl+S',
  });
});

test('parseTooltipText preserves non-shortcut parenthetical text', async () => {
  const { parseTooltipText } = await loadTooltipUtils();

  assert.deepEqual(parseTooltipText('Cancel compilation (Stop)'), {
    label: 'Cancel compilation (Stop)',
  });

  assert.deepEqual(parseTooltipText('Compile document first to export Word (.docx)'), {
    label: 'Compile document first to export Word (.docx)',
  });

  assert.deepEqual(parseTooltipText('Click to switch typesetting engine (Currently: LaTeX)'), {
    label: 'Click to switch typesetting engine (Currently: LaTeX)',
  });

  assert.deepEqual(parseTooltipText('Dependencies - Drag to move'), {
    label: 'Dependencies - Drag to move',
  });

  assert.deepEqual(parseTooltipText('Export archive (ZIP)'), {
    label: 'Export archive (ZIP)',
  });

  assert.deepEqual(parseTooltipText('Reset zoom (100%)'), {
    label: 'Reset zoom (100%)',
  });

  assert.deepEqual(parseTooltipText('Compile options (On save active: Ctrl+S)'), {
    label: 'Compile options (On save active: Ctrl+S)',
  });

  assert.deepEqual(parseTooltipText('(Ctrl+S)'), {
    label: '(Ctrl+S)',
  });
});

test('computeTooltipPosition centers below anchor and clamps within viewport', async () => {
  const { computeTooltipPosition } = await loadTooltipUtils();
  const viewport = { width: 800, height: 600 };
  const tooltipSize = { width: 160, height: 32 };

  // Centered bottom placement
  assert.deepEqual(
    computeTooltipPosition(
      { top: 10, left: 360, right: 440, bottom: 38, width: 80, height: 28 },
      tooltipSize,
      viewport,
      'bottom',
    ),
    { top: 46, left: 320, placement: 'bottom' },
  );

  // Clamped near left edge
  assert.deepEqual(
    computeTooltipPosition(
      { top: 10, left: 4, right: 32, bottom: 38, width: 28, height: 28 },
      tooltipSize,
      viewport,
      'bottom',
    ),
    { top: 46, left: 8, placement: 'bottom' },
  );

  // Clamped near right edge
  assert.deepEqual(
    computeTooltipPosition(
      { top: 10, left: 768, right: 796, bottom: 38, width: 28, height: 28 },
      tooltipSize,
      viewport,
      'bottom',
    ),
    { top: 46, left: 632, placement: 'bottom' },
  );
});

test('computeTooltipPosition flips bottom to top and right to left near viewport edges', async () => {
  const { computeTooltipPosition } = await loadTooltipUtils();
  const viewport = { width: 800, height: 600 };
  const tooltipSize = { width: 160, height: 32 };

  // Bottom flips to top near bottom edge
  assert.deepEqual(
    computeTooltipPosition(
      { top: 560, left: 360, right: 440, bottom: 588, width: 80, height: 28 },
      tooltipSize,
      viewport,
      'bottom',
    ),
    { top: 520, left: 320, placement: 'top' },
  );

  // Preferred right placement (e.g. Activity Bar)
  assert.deepEqual(
    computeTooltipPosition(
      { top: 120, left: 4, right: 44, bottom: 160, width: 40, height: 40 },
      tooltipSize,
      viewport,
      'right',
    ),
    { top: 124, left: 52, placement: 'right' },
  );

  // Right flips to left near right edge
  assert.deepEqual(
    computeTooltipPosition(
      { top: 120, left: 756, right: 796, bottom: 160, width: 40, height: 40 },
      tooltipSize,
      viewport,
      'right',
    ),
    { top: 124, left: 588, placement: 'left' },
  );
});

test('isExcludedTooltipContainer allows SVG/path icons and blocks iframes, Monaco, and xterm', async () => {
  const { isExcludedTooltipContainer } = await loadTooltipUtils();
  const makeEl = (tagName: string, inExcluded = false) =>
    ({
      tagName,
      closest: (selector: string) => (inExcluded && selector.includes('.monaco-editor') ? {} : null),
    }) as unknown as Element;

  assert.equal(isExcludedTooltipContainer(makeEl('svg')), false);
  assert.equal(isExcludedTooltipContainer(makeEl('path')), false);
  assert.equal(isExcludedTooltipContainer(makeEl('button')), false);
  assert.equal(isExcludedTooltipContainer(makeEl('iframe')), true);
  assert.equal(isExcludedTooltipContainer(makeEl('div', true)), true);
  assert.equal(isExcludedTooltipContainer(null), true);
});
