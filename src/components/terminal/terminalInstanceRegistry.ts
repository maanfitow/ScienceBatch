import { Terminal, type IDisposable, type ITheme } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import { WebLinksAddon } from '@xterm/addon-web-links';
import { WebglAddon } from '@xterm/addon-webgl';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import {
  readText as readClipboardTextPlugin,
  writeText as writeClipboardTextPlugin,
} from '@tauri-apps/plugin-clipboard-manager';
import { toast } from 'sonner';
import i18n from '../../i18n';
import { isMacPlatform, matchesKeymapEvent } from '../../settings/keymaps';
import type { KeymapSettings } from '../../types/settings';
import type { TerminalOutputPayload, TerminalProfileId } from '../../types';

const MAX_PENDING_CHUNKS_PER_SESSION = 256;
export const TERMINAL_LINE_HEIGHT = 1.0;

export interface ManagedTerminalInstance {
  sessionId: string;
  term: Terminal;
  fitAddon: FitAddon;
  webLinksAddon: WebLinksAddon;
  webglAddon: WebglAddon | null;
  webglContextLossDisposable: IDisposable | null;
  mountEl: HTMLDivElement;
  opened: boolean;
  lastCols: number;
  lastRows: number;
  pendingWrite: string;
  writeInFlight: boolean;
  onDataDisposable: IDisposable;
  onTitleDisposable: IDisposable;
  disposed: boolean;
  isExited: boolean;
  sessionProfile: TerminalProfileId;
  keymaps: KeymapSettings;
  onDetectedProfileChange?: (sessionId: string, detectedProfile: TerminalProfileId) => void;
}

export interface CreateTerminalInstanceOptions {
  fontFamily: string;
  fontSize: number;
  theme: ITheme;
  isExited: boolean;
  sessionProfile: TerminalProfileId;
  initialCols?: number;
  initialRows?: number;
  keymaps: KeymapSettings;
  onDetectedProfileChange?: (sessionId: string, detectedProfile: TerminalProfileId) => void;
}

const instanceRegistry = new Map<string, ManagedTerminalInstance>();
const pendingOutputMap = new Map<string, Uint8Array[]>();
let globalOutputUnlistenPromise: Promise<UnlistenFn> | null = null;
let scheduledAtlasClearRafId = 0;
let fontsReadySynced = false;

/**
 * Clears the shared xterm WebGL texture atlas and forces every open terminal
 * instance to clear its cell model and redraw synchronously so UV coordinates
 * never go stale across tabs.
 */
export function clearAllTerminalTextureAtlases(): void {
  for (const instance of instanceRegistry.values()) {
    if (instance.disposed || !instance.opened) continue;
    instance.webglAddon?.clearTextureAtlas();
    if (instance.term.rows > 0) {
      instance.term.refresh(0, instance.term.rows - 1);
    }
  }
}

/**
 * Coalesces multiple texture-atlas invalidation requests within a single frame
 * into one synchronized clear across all live terminal instances.
 */
export function scheduleClearAllTerminalTextureAtlases(): void {
  if (typeof window === 'undefined') {
    clearAllTerminalTextureAtlases();
    return;
  }
  if (scheduledAtlasClearRafId) return;
  scheduledAtlasClearRafId = window.requestAnimationFrame(() => {
    scheduledAtlasClearRafId = 0;
    clearAllTerminalTextureAtlases();
  });
}

/**
 * Performs a single global texture-atlas refresh after web fonts finish loading
 * so mounting additional tabs later never wipes the shared WebGL atlas.
 */
export function ensureFontsReadyAtlasSync(): void {
  if (fontsReadySynced) return;
  if (typeof document === 'undefined' || !document.fonts?.ready) {
    fontsReadySynced = true;
    return;
  }
  if (document.fonts.status === 'loaded') {
    fontsReadySynced = true;
    return;
  }
  fontsReadySynced = true;
  void document.fonts.ready.then(() => {
    scheduleClearAllTerminalTextureAtlases();
  });
}

function decodeBase64ToBytes(dataB64: string): Uint8Array {
  const binary = atob(dataB64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  return bytes;
}

function bufferPendingChunk(sessionId: string, bytes: Uint8Array): void {
  let queue = pendingOutputMap.get(sessionId);
  if (!queue) {
    queue = [];
    pendingOutputMap.set(sessionId, queue);
  }
  if (queue.length >= MAX_PENDING_CHUNKS_PER_SESSION) {
    queue.shift();
  }
  queue.push(bytes);
}

/**
 * Ensures a single global `terminal-output` listener is active so chunks emitted
 * immediately after `terminal_spawn` (before `TerminalView` mounts) are buffered
 * and never dropped.
 */
export function ensureTerminalOutputListener(): void {
  if (!isTauri() || globalOutputUnlistenPromise) return;

  globalOutputUnlistenPromise = listen<TerminalOutputPayload>('terminal-output', (event) => {
    const { sessionId, dataB64 } = event.payload;
    let bytes: Uint8Array;
    try {
      bytes = decodeBase64ToBytes(dataB64);
    } catch {
      return;
    }

    const instance = instanceRegistry.get(sessionId);
    if (instance && !instance.disposed && instance.opened) {
      instance.term.write(bytes);
      return;
    }

    bufferPendingChunk(sessionId, bytes);
  }).catch((err) => {
    globalOutputUnlistenPromise = null;
    throw err;
  });
}

function flushWriteQueue(instance: ManagedTerminalInstance): void {
  if (instance.writeInFlight || instance.disposed || instance.isExited || !isTauri()) {
    return;
  }
  if (!instance.pendingWrite) {
    return;
  }

  const chunk = instance.pendingWrite;
  instance.pendingWrite = '';
  instance.writeInFlight = true;

  void invoke('terminal_write', { sessionId: instance.sessionId, data: chunk })
    .catch(() => undefined)
    .finally(() => {
      instance.writeInFlight = false;
      if (!instance.disposed && !instance.isExited && instance.pendingWrite) {
        flushWriteQueue(instance);
      }
    });
}

function enqueueTerminalWrite(instance: ManagedTerminalInstance, data: string): void {
  if (!data || instance.disposed || instance.isExited || !isTauri()) return;
  instance.pendingWrite += data;
  flushWriteQueue(instance);
}

async function copyTextToClipboard(text: string): Promise<void> {
  if (isTauri()) {
    await writeClipboardTextPlugin(text);
    return;
  }
  if (!navigator.clipboard?.writeText) {
    throw new Error(i18n.t('errors:clipboard.textUnavailable'));
  }
  await navigator.clipboard.writeText(text);
}

async function readTextFromClipboard(): Promise<string> {
  if (isTauri()) {
    return readClipboardTextPlugin();
  }
  if (!navigator.clipboard?.readText) {
    return '';
  }
  return navigator.clipboard.readText();
}

/**
 * Classifies an OSC terminal title into a known AI assistant or shell profile.
 */
export function classifyTerminalTitle(title: string): TerminalProfileId | null {
  const trimmed = title.trim();
  if (!trimmed) return null;
  const lower = trimmed.toLowerCase();

  if (/\b(agy|antigravity)\b/.test(lower)) return 'agy';
  if (/\bclaude\b/.test(lower)) return 'claude';
  if (/\bcodex\b/.test(lower)) return 'codex';
  if (/\bopencode\b/.test(lower)) return 'opencode';
  if (/(^|\s|[/:-])pi(\s|$|[-:/])|\bpi-coding-agent\b/.test(lower)) return 'pi';
  if (/\bgrok\b/.test(lower)) return 'grok';
  if (/^(bash|zsh|fish|sh|dash|ash|nu|nushell|pwsh|powershell|cmd)(\s|$|[:/])/.test(lower)) {
    return 'shell';
  }
  return null;
}

export function getOrCreateTerminalInstance(
  sessionId: string,
  options: CreateTerminalInstanceOptions,
): ManagedTerminalInstance {
  ensureTerminalOutputListener();

  const existing = instanceRegistry.get(sessionId);
  if (existing && !existing.disposed) {
    existing.isExited = options.isExited;
    existing.sessionProfile = options.sessionProfile;
    existing.keymaps = options.keymaps;
    existing.onDetectedProfileChange = options.onDetectedProfileChange;
    return existing;
  }

  const mountEl = document.createElement('div');
  mountEl.className = 'terminal-xterm-mount';

  const term = new Terminal({
    cursorBlink: true,
    allowProposedApi: false,
    scrollback: 5000,
    cols: options.initialCols && options.initialCols >= 20 ? options.initialCols : 80,
    rows: options.initialRows && options.initialRows >= 5 ? options.initialRows : 24,
    fontFamily: options.fontFamily,
    fontSize: options.fontSize,
    lineHeight: TERMINAL_LINE_HEIGHT,
    letterSpacing: 0,
    customGlyphs: true,
    theme: options.theme,
    convertEol: false,
    disableStdin: options.isExited,
  });

  const fitAddon = new FitAddon();
  const webLinksAddon = new WebLinksAddon((_event, uri) => {
    if (isTauri()) {
      void invoke('open_external_url', { url: uri }).catch(() => undefined);
    }
  });

  term.loadAddon(fitAddon);
  term.loadAddon(webLinksAddon);

  const instance: ManagedTerminalInstance = {
    sessionId,
    term,
    fitAddon,
    webLinksAddon,
    webglAddon: null,
    webglContextLossDisposable: null,
    mountEl,
    opened: false,
    lastCols: options.initialCols && options.initialCols >= 20 ? options.initialCols : 80,
    lastRows: options.initialRows && options.initialRows >= 5 ? options.initialRows : 24,
    pendingWrite: '',
    writeInFlight: false,
    onDataDisposable: { dispose: () => undefined },
    onTitleDisposable: { dispose: () => undefined },
    disposed: false,
    isExited: options.isExited,
    sessionProfile: options.sessionProfile,
    keymaps: options.keymaps,
    onDetectedProfileChange: options.onDetectedProfileChange,
  };

  term.attachCustomKeyEventHandler((event: KeyboardEvent) => {
    if (event.type !== 'keydown') return true;

    if (matchesKeymapEvent(event, instance.keymaps['view.toggleTerminal'])) {
      return false;
    }

    const isMac = isMacPlatform();
    const lowerKey = event.key.toLowerCase();
    const isCtrlShiftCopy =
      event.ctrlKey && event.shiftKey && !event.altKey && !event.metaKey && lowerKey === 'c';
    const isMacSelectionCopy =
      isMac &&
      event.metaKey &&
      !event.ctrlKey &&
      !event.altKey &&
      !event.shiftKey &&
      lowerKey === 'c' &&
      term.hasSelection();

    if (isCtrlShiftCopy || isMacSelectionCopy) {
      event.preventDefault();
      if (term.hasSelection()) {
        const selection = term.getSelection();
        void copyTextToClipboard(selection).catch((err: unknown) => {
          const detail = err instanceof Error ? err.message : String(err);
          toast.error(i18n.t('terminal:errors.copyFailedTitle'), { description: detail });
        });
      }
      return false;
    }

    const isCtrlShiftPaste =
      event.ctrlKey && event.shiftKey && !event.altKey && !event.metaKey && lowerKey === 'v';
    const isMacPaste =
      isMac && event.metaKey && !event.ctrlKey && !event.altKey && !event.shiftKey && lowerKey === 'v';

    if (isCtrlShiftPaste || isMacPaste) {
      event.preventDefault();
      if (!instance.isExited) {
        void readTextFromClipboard()
          .then((text) => {
            if (!instance.disposed && text && !instance.isExited) {
              term.paste(text);
            }
          })
          .catch(() => undefined);
      }
      return false;
    }

    return true;
  });

  instance.onDataDisposable = term.onData((data) => {
    enqueueTerminalWrite(instance, data);
  });

  instance.onTitleDisposable = term.onTitleChange((title) => {
    if (instance.disposed || instance.isExited || instance.sessionProfile !== 'shell') return;
    const detected = classifyTerminalTitle(title);
    if (detected) {
      instance.onDetectedProfileChange?.(sessionId, detected);
    }
  });

  instanceRegistry.set(sessionId, instance);
  return instance;
}

function activateWebglRenderer(instance: ManagedTerminalInstance): void {
  if (instance.disposed || !instance.opened || instance.webglAddon) return;

  let webglAddon: WebglAddon | null = null;
  let contextLossDisposable: IDisposable | null = null;

  try {
    webglAddon = new WebglAddon();
    contextLossDisposable = webglAddon.onContextLoss(() => {
      contextLossDisposable?.dispose();
      if (instance.webglContextLossDisposable === contextLossDisposable) {
        instance.webglContextLossDisposable = null;
      }
      try {
        webglAddon?.dispose();
      } catch {
        // Ignore disposal errors during context loss fallback
      }
      if (instance.webglAddon === webglAddon) {
        instance.webglAddon = null;
      }
    });

    instance.term.loadAddon(webglAddon);
    instance.webglAddon = webglAddon;
    instance.webglContextLossDisposable = contextLossDisposable;
  } catch {
    contextLossDisposable?.dispose();
    try {
      webglAddon?.dispose();
    } catch {
      // Ignore partial WebGL initialization cleanup errors
    }
    instance.webglContextLossDisposable = null;
    instance.webglAddon = null;
  }
}

/**
 * Mounts an existing terminal instance into a live DOM container, deferring
 * `term.open()` until the element is attached so xterm measures real font/layout
 * dimensions, then flushes any early buffered PTY chunks in order.
 */
export function attachTerminalInstance(
  instance: ManagedTerminalInstance,
  hostEl: HTMLElement,
): void {
  if (instance.disposed) return;

  if (instance.mountEl.parentElement !== hostEl) {
    hostEl.replaceChildren(instance.mountEl);
  }

  if (!instance.opened) {
    instance.term.open(instance.mountEl);
    instance.opened = true;
    activateWebglRenderer(instance);

    const buffered = pendingOutputMap.get(instance.sessionId);
    if (buffered && buffered.length > 0) {
      pendingOutputMap.delete(instance.sessionId);
      for (const chunk of buffered) {
        instance.term.write(chunk);
      }
    }
  } else if (instance.term.rows > 0) {
    instance.term.refresh(0, instance.term.rows - 1);
  }
}

export function disposeTerminalInstance(sessionId: string): void {
  pendingOutputMap.delete(sessionId);

  const instance = instanceRegistry.get(sessionId);
  if (!instance) return;
  instanceRegistry.delete(sessionId);

  instance.disposed = true;
  instance.pendingWrite = '';
  instance.onDataDisposable.dispose();
  instance.onTitleDisposable.dispose();
  instance.webglContextLossDisposable?.dispose();
  instance.webglContextLossDisposable = null;
  try {
    instance.webglAddon?.dispose();
  } catch {
    // Ignore WebGL addon disposal errors on teardown
  }
  instance.webglAddon = null;
  instance.fitAddon.dispose();
  instance.webLinksAddon.dispose();
  instance.term.dispose();
  instance.mountEl.remove();
}
