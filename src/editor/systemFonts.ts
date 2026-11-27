import { invoke } from '@tauri-apps/api/core';
import type { SystemFontInfo } from '../types/editor';

let cachedSystemFonts: SystemFontInfo[] = [];
let hasLoadedSystemFonts = false;
let inFlightFontsRequest: Promise<SystemFontInfo[]> | null = null;
let requestGeneration = 0;

function normalizeSystemFonts(entries: unknown): SystemFontInfo[] {
  if (!Array.isArray(entries)) return [];
  const valid: SystemFontInfo[] = [];
  const seen = new Set<string>();

  for (const entry of entries) {
    if (!entry || typeof entry !== 'object') continue;
    const candidate = entry as { family?: unknown; monospaced?: unknown };
    if (typeof candidate.family !== 'string' || typeof candidate.monospaced !== 'boolean') {
      continue;
    }
    const family = candidate.family.trim();
    if (!family) continue;
    const dedupeKey = family.toLowerCase();
    if (seen.has(dedupeKey)) continue;
    seen.add(dedupeKey);
    valid.push({
      family,
      monospaced: candidate.monospaced,
    });
  }

  valid.sort((a, b) => a.family.localeCompare(b.family, undefined, { sensitivity: 'base' }));
  return valid;
}

/**
 * Returns the in-memory cached list of OS-installed fonts.
 */
export function getCachedSystemFonts(): SystemFontInfo[] {
  return cachedSystemFonts;
}

/**
 * Loads OS-installed font families from the Tauri backend and caches them in memory.
 * Gracefully returns `[]` when running outside Tauri or if enumeration fails.
 */
export async function loadSystemFonts(refresh = false): Promise<SystemFontInfo[]> {
  if (!refresh && hasLoadedSystemFonts) {
    return cachedSystemFonts;
  }

  if (!refresh && inFlightFontsRequest) {
    return inFlightFontsRequest;
  }

  const generation = ++requestGeneration;
  const request = (async () => {
    try {
      const response = await invoke<SystemFontInfo[]>('list_system_fonts', { refresh });
      const normalized = normalizeSystemFonts(response);
      if (generation === requestGeneration) {
        cachedSystemFonts = normalized;
        hasLoadedSystemFonts = true;
      }
      return normalized;
    } catch {
      if (generation === requestGeneration) {
        cachedSystemFonts = [];
        hasLoadedSystemFonts = true;
      }
      return [];
    } finally {
      if (generation === requestGeneration) {
        inFlightFontsRequest = null;
      }
    }
  })();

  inFlightFontsRequest = request;
  return request;
}
