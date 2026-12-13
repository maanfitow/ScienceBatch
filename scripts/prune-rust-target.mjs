#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const repoRoot = path.resolve(__dirname, '..');
const targetDir = path.join(repoRoot, 'src-tauri', 'target');

const HASHED_ARTIFACT_RE = /^(.+)-([0-9a-f]{16})(\.[^.]+)?$/;
const HASHED_DIR_RE = /^(.+)-([0-9a-f]{16})$/;
const WORKSPACE_STEM_RE = /^(lib)?sciencebatch(_lib|_cli)?$/;
const LEGACY_DEAD_FILES = ['libsciencebatch_lib.a', 'libsciencebatch_lib.so'];

function parseArgs(argv) {
  const options = {
    dryRun: false,
    days: 14,
    includeRelease: false,
    maxGb: null,
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--dry-run') {
      options.dryRun = true;
    } else if (arg === '--include-release') {
      options.includeRelease = true;
    } else if (arg === '--days') {
      const value = Number(argv[i + 1]);
      if (!Number.isFinite(value) || value < 0) {
        throw new Error(`Invalid --days value: ${argv[i + 1] ?? '(missing)'}`);
      }
      options.days = value;
      i += 1;
    } else if (arg === '--max-gb') {
      const value = Number(argv[i + 1]);
      if (!Number.isFinite(value) || value <= 0) {
        throw new Error(`Invalid --max-gb value: ${argv[i + 1] ?? '(missing)'}`);
      }
      options.maxGb = value;
      i += 1;
    } else if (arg === '--help' || arg === '-h') {
      console.log(
        'Usage: node scripts/prune-rust-target.mjs [--dry-run] [--days N] [--include-release] [--max-gb N]',
      );
      process.exit(0);
    } else {
      throw new Error(`Unknown argument: ${arg}`);
    }
  }

  return options;
}

function formatBytes(bytes) {
  if (bytes < 1024) return `${bytes} B`;
  const units = ['KiB', 'MiB', 'GiB', 'TiB'];
  let value = bytes;
  let unitIndex = -1;
  while (value >= 1024 && unitIndex < units.length - 1) {
    value /= 1024;
    unitIndex += 1;
  }
  return `${value.toFixed(2)} ${units[unitIndex]}`;
}

function safeLstat(entryPath) {
  try {
    return fs.lstatSync(entryPath);
  } catch {
    return null;
  }
}

/**
 * Computes deduplicated byte size (accounting for Cargo hardlinks) without following symlinks.
 */
function getPathSize(entryPath, seenInodes = new Set()) {
  const stat = safeLstat(entryPath);
  if (!stat) return 0;

  if (stat.isSymbolicLink() || stat.isFile()) {
    if (stat.ino && stat.ino !== 0) {
      const inodeKey = `${stat.dev}:${stat.ino}`;
      if (seenInodes.has(inodeKey)) return 0;
      seenInodes.add(inodeKey);
    }
    return stat.size;
  }
  if (!stat.isDirectory()) return 0;

  let total = 0;
  let entries = [];
  try {
    entries = fs.readdirSync(entryPath, { withFileTypes: true });
  } catch {
    return 0;
  }

  for (const entry of entries) {
    total += getPathSize(path.join(entryPath, entry.name), seenInodes);
  }
  return total;
}

function getLatestTimestamps(entryPath) {
  const stat = safeLstat(entryPath);
  if (!stat) return { mtimeMs: 0, atimeMs: 0 };
  if (!stat.isDirectory()) {
    return { mtimeMs: stat.mtimeMs, atimeMs: stat.atimeMs };
  }

  let mtimeMs = stat.mtimeMs;
  let atimeMs = stat.atimeMs;
  let entries = [];
  try {
    entries = fs.readdirSync(entryPath, { withFileTypes: true });
  } catch {
    return { mtimeMs, atimeMs };
  }

  for (const entry of entries) {
    const childStat = safeLstat(path.join(entryPath, entry.name));
    if (!childStat) continue;
    if (childStat.mtimeMs > mtimeMs) mtimeMs = childStat.mtimeMs;
    if (childStat.atimeMs > atimeMs) atimeMs = childStat.atimeMs;
  }
  return { mtimeMs, atimeMs };
}

function removeTargetPath(entryPath, dryRun, stats) {
  const bytes = getPathSize(entryPath);
  if (!dryRun) {
    fs.rmSync(entryPath, { recursive: true, force: true });
  }
  stats.removedCount += 1;
  stats.estimatedFreedBytes += bytes;
}

/**
 * Aggressively deduplicates workspace artifacts in `debug/deps` while keeping
 * `cargo check` and `cargo test` hashes warm for external crates.
 */
function pruneDebugDeps(depsDir, days, dryRun, stats) {
  if (!fs.existsSync(depsDir)) return;

  for (const deadName of LEGACY_DEAD_FILES) {
    const deadPath = path.join(depsDir, deadName);
    if (fs.existsSync(deadPath)) {
      removeTargetPath(deadPath, dryRun, stats);
    }
  }

  const cutoffMs = Date.now() - days * 24 * 60 * 60 * 1000;
  const groups = new Map();
  const entries = fs.readdirSync(depsDir, { withFileTypes: true });

  for (const entry of entries) {
    if (!entry.isFile() && !entry.isSymbolicLink()) continue;
    const match = HASHED_ARTIFACT_RE.exec(entry.name);
    if (!match) continue;

    const [, stem, hash, ext = ''] = match;
    const fullPath = path.join(depsDir, entry.name);
    const stat = safeLstat(fullPath);
    if (!stat) continue;

    const key = `${stem}::${ext}`;
    if (!groups.has(key)) groups.set(key, { stem, items: [] });
    groups.get(key).items.push({
      fullPath,
      hash,
      mtimeMs: stat.mtimeMs,
      atimeMs: stat.atimeMs,
    });
  }

  for (const { stem, items } of groups.values()) {
    if (items.length <= 2) continue;
    items.sort((a, b) => b.mtimeMs - a.mtimeMs);

    const isWorkspace = WORKSPACE_STEM_RE.test(stem);
    const keptHashes = new Set();
    for (const item of items) {
      if (keptHashes.has(item.hash)) continue;
      if (keptHashes.size < 2) {
        keptHashes.add(item.hash);
        continue;
      }

      if (isWorkspace) {
        removeTargetPath(item.fullPath, dryRun, stats);
      } else if (item.mtimeMs < cutoffMs && item.atimeMs < cutoffMs) {
        removeTargetPath(item.fullPath, dryRun, stats);
      }
    }
  }
}

/**
 * Prunes stale build-script directories in `debug/build` older than the retention window.
 */
function pruneDebugBuild(buildDir, days, dryRun, stats) {
  if (!fs.existsSync(buildDir)) return;

  const cutoffMs = Date.now() - days * 24 * 60 * 60 * 1000;
  const groups = new Map();
  const entries = fs.readdirSync(buildDir, { withFileTypes: true });
  for (const entry of entries) {
    if (!entry.isDirectory()) continue;
    const match = HASHED_DIR_RE.exec(entry.name);
    if (!match) continue;

    const [, stem] = match;
    const fullPath = path.join(buildDir, entry.name);
    const ts = getLatestTimestamps(fullPath);
    if (!groups.has(stem)) groups.set(stem, []);
    groups.get(stem).push({ fullPath, mtimeMs: ts.mtimeMs, atimeMs: ts.atimeMs });
  }

  for (const items of groups.values()) {
    if (items.length <= 2) continue;
    items.sort((a, b) => b.mtimeMs - a.mtimeMs);
    for (let i = 2; i < items.length; i += 1) {
      if (items[i].mtimeMs < cutoffMs && items[i].atimeMs < cutoffMs) {
        removeTargetPath(items[i].fullPath, dryRun, stats);
      }
    }
  }
}

/**
 * Prunes stale incremental compilation sessions while preserving at least the newest session per crate.
 */
function pruneDebugIncremental(incDir, days, dryRun, stats) {
  if (!fs.existsSync(incDir)) return;

  const cutoffMs = Date.now() - days * 24 * 60 * 60 * 1000;
  const crateGroups = new Map();
  const crateEntries = fs.readdirSync(incDir, { withFileTypes: true });

  for (const entry of crateEntries) {
    if (!entry.isDirectory()) continue;
    const fullPath = path.join(incDir, entry.name);
    const match = HASHED_DIR_RE.exec(entry.name);
    const stem = match ? match[1] : entry.name;
    const ts = getLatestTimestamps(fullPath);
    if (!crateGroups.has(stem)) crateGroups.set(stem, []);
    crateGroups.get(stem).push({ fullPath, mtimeMs: ts.mtimeMs });
  }

  for (const crateDirs of crateGroups.values()) {
    crateDirs.sort((a, b) => b.mtimeMs - a.mtimeMs);
    for (let i = 1; i < crateDirs.length; i += 1) {
      removeTargetPath(crateDirs[i].fullPath, dryRun, stats);
    }

    const activeCrateDir = crateDirs[0].fullPath;
    const sessionDirs = [];
    for (const entry of fs.readdirSync(activeCrateDir, { withFileTypes: true })) {
      if (!entry.isDirectory()) continue;
      const sessionPath = path.join(activeCrateDir, entry.name);
      const ts = getLatestTimestamps(sessionPath);
      sessionDirs.push({
        fullPath: sessionPath,
        mtimeMs: ts.mtimeMs,
      });
    }

    sessionDirs.sort((a, b) => b.mtimeMs - a.mtimeMs);
    for (let i = 0; i < sessionDirs.length; i += 1) {
      if (i === 0) continue;
      if (i >= 2 || sessionDirs[i].mtimeMs < cutoffMs) {
        removeTargetPath(sessionDirs[i].fullPath, dryRun, stats);
      }
    }
  }
}

/**
 * Finds the single newest `.deb` package under `target/release/bundle/deb`.
 */
function findNewestDeb(releaseDir) {
  const debDir = path.join(releaseDir, 'bundle', 'deb');
  if (!fs.existsSync(debDir)) return null;

  let newest = null;
  for (const entry of fs.readdirSync(debDir, { withFileTypes: true })) {
    if (!entry.isFile() || !entry.name.endsWith('.deb')) continue;
    const fullPath = path.resolve(debDir, entry.name);
    const stat = safeLstat(fullPath);
    if (!stat) continue;
    if (!newest || stat.mtimeMs > newest.mtimeMs) {
      newest = { fullPath, mtimeMs: stat.mtimeMs };
    }
  }
  return newest ? newest.fullPath : null;
}

/**
 * Prunes `target/release` artifacts while strictly preserving the newest `.deb` package.
 */
function pruneRelease(releaseDir, dryRun, stats) {
  if (!fs.existsSync(releaseDir)) return null;

  const preservedDebPath = findNewestDeb(releaseDir);
  const subdirsToRemove = ['deps', 'build', '.fingerprint', 'incremental', 'examples', 'tmp'];
  for (const sub of subdirsToRemove) {
    const subPath = path.join(releaseDir, sub);
    if (fs.existsSync(subPath)) {
      removeTargetPath(subPath, dryRun, stats);
    }
  }

  for (const entry of fs.readdirSync(releaseDir, { withFileTypes: true })) {
    if (!entry.isFile()) continue;
    if (entry.name === '.cargo-lock') continue;
    removeTargetPath(path.join(releaseDir, entry.name), dryRun, stats);
  }

  const bundleDir = path.join(releaseDir, 'bundle');
  if (fs.existsSync(bundleDir)) {
    for (const entry of fs.readdirSync(bundleDir, { withFileTypes: true })) {
      const childPath = path.join(bundleDir, entry.name);
      if (entry.name !== 'deb') {
        removeTargetPath(childPath, dryRun, stats);
        continue;
      }

      if (entry.isDirectory()) {
        for (const debEntry of fs.readdirSync(childPath, { withFileTypes: true })) {
          const debEntryPath = path.resolve(childPath, debEntry.name);
          if (preservedDebPath && debEntryPath === preservedDebPath) {
            continue;
          }
          removeTargetPath(debEntryPath, dryRun, stats);
        }
      }
    }
  }

  return preservedDebPath;
}

function main() {
  const options = parseArgs(process.argv.slice(2));
  if (!fs.existsSync(targetDir)) {
    console.log(`[clean:rust] Target directory not found: ${targetDir}`);
    return;
  }

  const beforeBytes = getPathSize(targetDir);
  if (options.maxGb !== null) {
    const thresholdBytes = options.maxGb * 1024 * 1024 * 1024;
    if (beforeBytes < thresholdBytes) {
      console.log(
        `[clean:rust] Target size is ${formatBytes(beforeBytes)} (under ${options.maxGb} GiB threshold). Skipping prune.`,
      );
      return;
    }
  }

  const stats = { removedCount: 0, estimatedFreedBytes: 0 };
  const debugDir = path.join(targetDir, 'debug');

  if (fs.existsSync(debugDir)) {
    const debugBundleDir = path.join(debugDir, 'bundle');
    if (fs.existsSync(debugBundleDir)) {
      removeTargetPath(debugBundleDir, options.dryRun, stats);
    }
    pruneDebugDeps(path.join(debugDir, 'deps'), options.days, options.dryRun, stats);
    pruneDebugBuild(path.join(debugDir, 'build'), options.days, options.dryRun, stats);
    pruneDebugIncremental(path.join(debugDir, 'incremental'), options.days, options.dryRun, stats);
  }

  let preservedDebPath = null;
  if (options.includeRelease) {
    preservedDebPath = pruneRelease(path.join(targetDir, 'release'), options.dryRun, stats);
  }

  const afterBytes = options.dryRun
    ? Math.max(0, beforeBytes - stats.estimatedFreedBytes)
    : getPathSize(targetDir);

  const modeLabel = options.dryRun ? ' [DRY RUN]' : '';
  console.log(`[clean:rust]${modeLabel} Before: ${formatBytes(beforeBytes)}`);
  console.log(
    `[clean:rust]${modeLabel} Removed ${stats.removedCount} stale entries (~${formatBytes(stats.estimatedFreedBytes)}).`,
  );
  console.log(`[clean:rust]${modeLabel} After:  ${formatBytes(afterBytes)}`);
  if (preservedDebPath) {
    console.log(
      `[clean:rust] Preserved latest .deb: ${path.relative(repoRoot, preservedDebPath)}`,
    );
  }
}

main();
