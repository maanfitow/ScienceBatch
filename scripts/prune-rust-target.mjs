#!/usr/bin/env node
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const defaultRepoRoot = path.resolve(__dirname, '..');

const HASHED_ARTIFACT_RE = /^(.+)-([0-9a-f]{16})(\.[^.]+)?$/;
const HASHED_DIR_RE = /^(.+)-([0-9a-f]{16})$/;
const INCREMENTAL_DIR_RE = /^(.+)-([0-9a-z]{10,16})$/;
const SESSION_DIR_RE = /^(s-[^-]+-[^-]+)-.+$/;
const SESSION_LOCK_RE = /^(s-[^-]+-[^-]+)\.lock$/;
const WORKSPACE_STEM_RE = /^(lib)?sciencebatch(_core|_lib|_cli)?$/;
const LEGACY_DEAD_FILES = ['libsciencebatch_lib.a', 'libsciencebatch_lib.so'];

function parseArgs(argv) {
  const options = {
    dryRun: false,
    days: 30,
    includeRelease: false,
    maxGb: null,
    quiet: false,
    root: defaultRepoRoot,
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--dry-run') {
      options.dryRun = true;
    } else if (arg === '--include-release') {
      options.includeRelease = true;
    } else if (arg === '--quiet') {
      options.quiet = true;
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
    } else if (arg === '--root') {
      const value = argv[i + 1];
      if (!value) {
        throw new Error('Invalid --root value: (missing)');
      }
      options.root = path.resolve(value);
      i += 1;
    } else if (arg === '--help' || arg === '-h') {
      console.log(
        'Usage: node scripts/prune-rust-target.mjs [--dry-run] [--days N] [--include-release] [--max-gb N] [--quiet] [--root DIR]',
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

/**
 * Returns the newest mtime/atime under `entryPath` up to `maxDepth` directory levels.
 */
function getLatestTimestamps(entryPath, maxDepth = 2) {
  const stat = safeLstat(entryPath);
  if (!stat) return { mtimeMs: 0, atimeMs: 0 };
  if (!stat.isDirectory() || maxDepth <= 0) {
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
    const childTs = getLatestTimestamps(path.join(entryPath, entry.name), maxDepth - 1);
    if (childTs.mtimeMs > mtimeMs) mtimeMs = childTs.mtimeMs;
    if (childTs.atimeMs > atimeMs) atimeMs = childTs.atimeMs;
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
 * Returns true if `<targetDir>/.cargo-lock` is actively held by another process.
 */
function isCargoLockBusy(targetDir) {
  const lockPath = path.join(targetDir, '.cargo-lock');
  if (!fs.existsSync(lockPath)) return false;

  const result = spawnSync('flock', ['-n', lockPath, 'true'], { stdio: 'ignore' });
  if (result.error && result.error.code === 'ENOENT') {
    return false;
  }
  return result.status !== 0;
}

/**
 * Detects whether `root` uses a root Cargo workspace that includes `src-tauri`.
 */
function isWorkspaceRoot(root) {
  const cargoTomlPath = path.join(root, 'Cargo.toml');
  if (!fs.existsSync(cargoTomlPath)) return false;
  try {
    const content = fs.readFileSync(cargoTomlPath, 'utf8');
    return content.includes('[workspace]') && content.includes('src-tauri');
  } catch {
    return false;
  }
}

/**
 * Collects workspace crate and integration-test stems dynamically so Cargo test binaries
 * and workspace incremental artifacts are deduplicated properly.
 */
function collectWorkspaceStems(root) {
  const stems = new Set();
  const testDirs = [path.join(root, 'src-tauri', 'tests')];

  const cratesDir = path.join(root, 'crates');
  if (fs.existsSync(cratesDir)) {
    try {
      for (const entry of fs.readdirSync(cratesDir, { withFileTypes: true })) {
        if (entry.isDirectory()) {
          testDirs.push(path.join(cratesDir, entry.name, 'tests'));
        }
      }
    } catch {
      // Ignore unreadable directories.
    }
  }

  for (const testDir of testDirs) {
    if (!fs.existsSync(testDir)) continue;
    try {
      for (const entry of fs.readdirSync(testDir, { withFileTypes: true })) {
        if (!entry.isFile() || !entry.name.endsWith('.rs')) continue;
        stems.add(entry.name.slice(0, -3));
      }
    } catch {
      // Ignore unreadable directories.
    }
  }

  return stems;
}

function isWorkspaceStem(stem, workspaceStems) {
  return WORKSPACE_STEM_RE.test(stem) || workspaceStems.has(stem);
}

/**
 * Deduplicates workspace artifacts in `debug/deps` while keeping
 * `cargo check` and `cargo test` hashes warm for external crates.
 */
function pruneDebugDeps(
  depsDir,
  { days = 30, keepWorkspaceHashes = 2, keepExternalHashes = 4, pruneExternal = true, workspaceStems = new Set() },
  dryRun,
  stats,
) {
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
    const isWorkspace = isWorkspaceStem(stem, workspaceStems);
    if (!isWorkspace && !pruneExternal) continue;

    const keepCount = isWorkspace ? keepWorkspaceHashes : keepExternalHashes;
    if (items.length <= keepCount) continue;
    items.sort((a, b) => b.mtimeMs - a.mtimeMs);

    const keptHashes = new Set();
    for (const item of items) {
      if (keptHashes.has(item.hash)) continue;
      if (keptHashes.size < keepCount) {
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
 * Prunes stale build-script directories in `debug/build`.
 */
function pruneDebugBuild(buildDir, { days = 30, keep = 4 }, dryRun, stats) {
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
    const ts = getLatestTimestamps(fullPath, 2);
    if (!groups.has(stem)) groups.set(stem, []);
    groups.get(stem).push({ fullPath, mtimeMs: ts.mtimeMs, atimeMs: ts.atimeMs });
  }

  for (const items of groups.values()) {
    if (items.length <= keep) continue;
    items.sort((a, b) => b.mtimeMs - a.mtimeMs);
    for (let i = keep; i < items.length; i += 1) {
      if (items[i].mtimeMs < cutoffMs && items[i].atimeMs < cutoffMs) {
        removeTargetPath(items[i].fullPath, dryRun, stats);
      }
    }
  }
}

/**
 * Prunes stale base-36 Cargo incremental compilation directories and session caches,
 * including companion and orphan `s-*.lock` files.
 */
function pruneDebugIncremental(
  incDir,
  { keepCrateDirs = 2, keepSessions = 1, pruneNonWorkspace = false, workspaceStems = new Set() },
  dryRun,
  stats,
) {
  if (!fs.existsSync(incDir)) return;

  const crateGroups = new Map();
  const crateEntries = fs.readdirSync(incDir, { withFileTypes: true });

  for (const entry of crateEntries) {
    if (!entry.isDirectory()) continue;
    const fullPath = path.join(incDir, entry.name);
    const match = INCREMENTAL_DIR_RE.exec(entry.name);
    const stem = match ? match[1] : entry.name;
    const ts = getLatestTimestamps(fullPath, 2);
    if (!crateGroups.has(stem)) crateGroups.set(stem, []);
    crateGroups.get(stem).push({ fullPath, mtimeMs: ts.mtimeMs });
  }

  for (const [stem, crateDirs] of crateGroups.entries()) {
    const isWorkspace = isWorkspaceStem(stem, workspaceStems);
    if (pruneNonWorkspace && !isWorkspace) {
      for (const crateDir of crateDirs) {
        removeTargetPath(crateDir.fullPath, dryRun, stats);
      }
      continue;
    }

    crateDirs.sort((a, b) => b.mtimeMs - a.mtimeMs);
    for (let i = keepCrateDirs; i < crateDirs.length; i += 1) {
      removeTargetPath(crateDirs[i].fullPath, dryRun, stats);
    }

    const retainedCrateDirs = crateDirs.slice(0, keepCrateDirs);
    for (const crateDir of retainedCrateDirs) {
      let entries = [];
      try {
        entries = fs.readdirSync(crateDir.fullPath, { withFileTypes: true });
      } catch {
        continue;
      }

      const sessionDirs = [];
      const lockFiles = [];
      for (const entry of entries) {
        const entryPath = path.join(crateDir.fullPath, entry.name);
        if (entry.isDirectory()) {
          const ts = getLatestTimestamps(entryPath, 2);
          sessionDirs.push({ name: entry.name, fullPath: entryPath, mtimeMs: ts.mtimeMs });
        } else if (entry.isFile()) {
          const lockMatch = SESSION_LOCK_RE.exec(entry.name);
          if (lockMatch) {
            lockFiles.push({ prefix: lockMatch[1], fullPath: entryPath });
          }
        }
      }

      sessionDirs.sort((a, b) => b.mtimeMs - a.mtimeMs);
      const retainedSessionPrefixes = new Set();
      for (let i = 0; i < sessionDirs.length; i += 1) {
        const session = sessionDirs[i];
        const sessionMatch = SESSION_DIR_RE.exec(session.name);
        const prefix = sessionMatch ? sessionMatch[1] : null;
        if (i < keepSessions) {
          if (prefix) retainedSessionPrefixes.add(prefix);
          continue;
        }
        removeTargetPath(session.fullPath, dryRun, stats);
        if (prefix) {
          const companionLock = path.join(crateDir.fullPath, `${prefix}.lock`);
          if (fs.existsSync(companionLock)) {
            removeTargetPath(companionLock, dryRun, stats);
          }
        }
      }

      for (const lock of lockFiles) {
        if (!retainedSessionPrefixes.has(lock.prefix) && fs.existsSync(lock.fullPath)) {
          removeTargetPath(lock.fullPath, dryRun, stats);
        }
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

function pruneRustTarget(rawOptions = {}) {
  const options = {
    dryRun: false,
    days: 30,
    includeRelease: false,
    maxGb: null,
    quiet: false,
    root: defaultRepoRoot,
    ...rawOptions,
  };

  const root = path.resolve(options.root);
  const targetDir = path.join(root, 'target');
  const legacyTargetDir = path.join(root, 'src-tauri', 'target');
  const workspaceMode = isWorkspaceRoot(root);

  const hasTarget = fs.existsSync(targetDir);
  const hasLegacyTarget = workspaceMode && fs.existsSync(legacyTargetDir);

  if (!hasTarget && !hasLegacyTarget) {
    if (!options.quiet) {
      console.log(`[clean:rust] Target directory not found: ${targetDir}`);
    }
    return { skipped: true, reason: 'missing', removedCount: 0, estimatedFreedBytes: 0, beforeBytes: 0, afterBytes: 0 };
  }

  const targetBytes = hasTarget ? getPathSize(targetDir) : 0;
  const legacyBytes = hasLegacyTarget ? getPathSize(legacyTargetDir) : 0;
  const beforeBytes = targetBytes + legacyBytes;
  const thresholdBytes = options.maxGb !== null ? options.maxGb * 1024 * 1024 * 1024 : null;

  if (!hasLegacyTarget && thresholdBytes !== null && beforeBytes < thresholdBytes) {
    if (!options.quiet) {
      console.log(
        `[clean:rust] Target size is ${formatBytes(beforeBytes)} (under ${options.maxGb} GiB threshold). Skipping prune.`,
      );
    }
    return { skipped: true, reason: 'under-threshold', removedCount: 0, estimatedFreedBytes: 0, beforeBytes, afterBytes: beforeBytes };
  }

  const stats = { removedCount: 0, estimatedFreedBytes: 0 };
  const workspaceStems = collectWorkspaceStems(root);
  let preservedDebPath = null;
  let prunedAny = false;

  // Always remove orphaned legacy src-tauri/target in workspace mode when unlocked.
  if (hasLegacyTarget) {
    if (isCargoLockBusy(legacyTargetDir)) {
      if (!options.quiet) {
        console.log(
          `[clean:rust] Active Cargo build detected (${path.relative(root, path.join(legacyTargetDir, '.cargo-lock'))} is locked). Skipping prune.`,
        );
      }
    } else {
      removeTargetPath(legacyTargetDir, options.dryRun, stats);
      prunedAny = true;
    }
  }

  const shouldPruneTarget =
    hasTarget && (thresholdBytes === null || targetBytes >= thresholdBytes);

  if (shouldPruneTarget) {
    if (isCargoLockBusy(targetDir)) {
      if (!options.quiet) {
        console.log(
          `[clean:rust] Active Cargo build detected (${path.relative(root, path.join(targetDir, '.cargo-lock'))} is locked). Skipping prune.`,
        );
      }
    } else {
      prunedAny = true;
      const debugDir = path.join(targetDir, 'debug');

      // Pass 1: gentle prune preserving fast incremental check/test workflows.
      if (fs.existsSync(debugDir)) {
        const debugBundleDir = path.join(debugDir, 'bundle');
        if (fs.existsSync(debugBundleDir)) {
          removeTargetPath(debugBundleDir, options.dryRun, stats);
        }
        pruneDebugDeps(
          path.join(debugDir, 'deps'),
          { days: options.days, keepWorkspaceHashes: 2, keepExternalHashes: 4, pruneExternal: true, workspaceStems },
          options.dryRun,
          stats,
        );
        pruneDebugBuild(
          path.join(debugDir, 'build'),
          { days: options.days, keep: 4 },
          options.dryRun,
          stats,
        );
        pruneDebugIncremental(
          path.join(debugDir, 'incremental'),
          { keepCrateDirs: 2, keepSessions: 1, pruneNonWorkspace: false, workspaceStems },
          options.dryRun,
          stats,
        );
      }

      if (options.includeRelease) {
        preservedDebPath = pruneRelease(path.join(targetDir, 'release'), options.dryRun, stats);
      }

      // Pass 2: tighten budget only if still exceeding --max-gb after Pass 1.
      if (thresholdBytes !== null && fs.existsSync(debugDir)) {
        const currentBytes = options.dryRun
          ? Math.max(0, beforeBytes - stats.estimatedFreedBytes)
          : getPathSize(targetDir) + (fs.existsSync(legacyTargetDir) && workspaceMode ? getPathSize(legacyTargetDir) : 0);

        if (currentBytes > thresholdBytes) {
          const debugExamplesDir = path.join(debugDir, 'examples');
          if (fs.existsSync(debugExamplesDir)) {
            removeTargetPath(debugExamplesDir, options.dryRun, stats);
          }
          pruneDebugIncremental(
            path.join(debugDir, 'incremental'),
            { keepCrateDirs: 1, keepSessions: 1, pruneNonWorkspace: true, workspaceStems },
            options.dryRun,
            stats,
          );
          pruneDebugDeps(
            path.join(debugDir, 'deps'),
            { days: options.days, keepWorkspaceHashes: 1, pruneExternal: false, workspaceStems },
            options.dryRun,
            stats,
          );
        }
      }
    }
  }

  const afterBytes = options.dryRun
    ? Math.max(0, beforeBytes - stats.estimatedFreedBytes)
    : (fs.existsSync(targetDir) ? getPathSize(targetDir) : 0)
      + (workspaceMode && fs.existsSync(legacyTargetDir) ? getPathSize(legacyTargetDir) : 0);

  if (!options.quiet || stats.removedCount > 0) {
    const modeLabel = options.dryRun ? ' [DRY RUN]' : '';
    console.log(`[clean:rust]${modeLabel} Before: ${formatBytes(beforeBytes)}`);
    console.log(
      `[clean:rust]${modeLabel} Removed ${stats.removedCount} stale entries (~${formatBytes(stats.estimatedFreedBytes)}).`,
    );
    console.log(`[clean:rust]${modeLabel} After:  ${formatBytes(afterBytes)}`);
    if (preservedDebPath) {
      console.log(
        `[clean:rust] Preserved latest .deb: ${path.relative(root, preservedDebPath)}`,
      );
    }
  }

  return {
    skipped: !prunedAny,
    removedCount: stats.removedCount,
    estimatedFreedBytes: stats.estimatedFreedBytes,
    beforeBytes,
    afterBytes,
    preservedDebPath,
  };
}

function main() {
  const options = parseArgs(process.argv.slice(2));
  pruneRustTarget(options);
}

if (process.argv[1] && path.resolve(process.argv[1]) === __filename) {
  main();
}

export {
  collectWorkspaceStems,
  isCargoLockBusy,
  isWorkspaceRoot,
  parseArgs,
  pruneDebugBuild,
  pruneDebugDeps,
  pruneDebugIncremental,
  pruneRelease,
  pruneRustTarget,
};
