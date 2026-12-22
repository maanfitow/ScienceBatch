#!/usr/bin/env node
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const pruneScript = path.join(__dirname, 'prune-rust-target.mjs');

function makeTempRoot() {
  return fs.mkdtempSync(path.join(os.tmpdir(), 'sb-prune-test-'));
}

function writeFileWithMtime(filePath, content, mtimeMs) {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  fs.writeFileSync(filePath, content);
  const date = new Date(mtimeMs);
  fs.utimesSync(filePath, date, date);
}

function setMtimeRecursive(targetPath, mtimeMs) {
  const date = new Date(mtimeMs);
  const stat = fs.lstatSync(targetPath);
  if (stat.isDirectory()) {
    for (const entry of fs.readdirSync(targetPath)) {
      setMtimeRecursive(path.join(targetPath, entry), mtimeMs);
    }
  }
  fs.utimesSync(targetPath, date, date);
}

function runPrune(args) {
  const result = spawnSync(process.execPath, [pruneScript, ...args], {
    encoding: 'utf8',
  });
  assert.equal(result.status, 0, `prune script failed: ${result.stderr || result.stdout}`);
  return result;
}

function testBase36IncrementalAndLockCleanup() {
  const root = makeTempRoot();
  try {
    const incDir = path.join(root, 'target', 'debug', 'incremental');
    const now = Date.now();
    const crates = [
      { name: 'sciencebatch_lib-218joarbpefyu', age: 4000 },
      { name: 'sciencebatch_lib-2jm055ft463kd', age: 3000 },
      { name: 'sciencebatch_lib-3vva01erq54ft', age: 2000 },
      { name: 'sciencebatch_lib-0501ko1qs992h', age: 1000 },
    ];

    for (const crate of crates) {
      const crateDir = path.join(incDir, crate.name);
      const oldSession = path.join(crateDir, 's-hp3old0001-0aaa111-111111111111111111111111111');
      const newSession = path.join(crateDir, 's-hp3new0002-0bbb222-222222222222222222222222222');
      const oldLock = path.join(crateDir, 's-hp3old0001-0aaa111.lock');
      const newLock = path.join(crateDir, 's-hp3new0002-0bbb222.lock');
      const orphanLock = path.join(crateDir, 's-hp3orph003-0ccc333.lock');

      writeFileWithMtime(path.join(oldSession, 'dep-graph.bin'), 'old', now - crate.age - 500);
      writeFileWithMtime(path.join(newSession, 'dep-graph.bin'), 'new', now - crate.age);
      writeFileWithMtime(oldLock, '', now - crate.age - 500);
      writeFileWithMtime(newLock, '', now - crate.age);
      writeFileWithMtime(orphanLock, '', now - crate.age - 900);

      setMtimeRecursive(oldSession, now - crate.age - 500);
      setMtimeRecursive(newSession, now - crate.age);
      setMtimeRecursive(crateDir, now - crate.age);
    }

    runPrune(['--root', root]);

    const remaining = fs.readdirSync(incDir).sort();
    assert.deepEqual(remaining, [
      'sciencebatch_lib-0501ko1qs992h',
      'sciencebatch_lib-3vva01erq54ft',
    ]);

    for (const keptCrate of remaining) {
      const keptEntries = fs.readdirSync(path.join(incDir, keptCrate)).sort();
      assert.deepEqual(keptEntries, [
        's-hp3new0002-0bbb222-222222222222222222222222222',
        's-hp3new0002-0bbb222.lock',
      ]);
    }
    console.log('  [PASS] Base-36 incremental deduplication and session/lock cleanup.');
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
}

function testLegacyTargetRemovalInWorkspaceMode() {
  const root = makeTempRoot();
  try {
    fs.writeFileSync(
      path.join(root, 'Cargo.toml'),
      '[workspace]\nmembers = ["crates/sciencebatch-core", "src-tauri"]\n',
    );
    writeFileWithMtime(path.join(root, 'src-tauri', 'target', 'debug', 'foo'), 'legacy-data', Date.now());
    writeFileWithMtime(path.join(root, 'target', 'debug', 'bar'), 'active-data', Date.now());

    runPrune(['--root', root, '--max-gb', '10']);

    assert.equal(fs.existsSync(path.join(root, 'src-tauri', 'target')), false);
    assert.equal(fs.existsSync(path.join(root, 'target', 'debug', 'bar')), true);
    console.log('  [PASS] Orphaned legacy src-tauri/target removed even under --max-gb.');
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
}

function testDynamicIntegrationTestStemDepsDeduplication() {
  const root = makeTempRoot();
  try {
    writeFileWithMtime(path.join(root, 'src-tauri', 'tests', 'automation_mcp.rs'), 'fn main() {}', Date.now());
    const depsDir = path.join(root, 'target', 'debug', 'deps');
    const now = Date.now();
    const binaries = [
      { name: 'automation_mcp-0000000000000001', mtime: now - 4000 },
      { name: 'automation_mcp-0000000000000002', mtime: now - 3000 },
      { name: 'automation_mcp-0000000000000003', mtime: now - 2000 },
      { name: 'automation_mcp-0000000000000004', mtime: now - 1000 },
    ];

    for (const bin of binaries) {
      writeFileWithMtime(path.join(depsDir, bin.name), 'bin', bin.mtime);
    }

    runPrune(['--root', root]);

    const remaining = fs.readdirSync(depsDir).sort();
    assert.deepEqual(remaining, [
      'automation_mcp-0000000000000003',
      'automation_mcp-0000000000000004',
    ]);
    console.log('  [PASS] Dynamic integration test stem detection and deps deduplication.');
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
}

function testPass2AggressiveBudgetEnforcement() {
  const root = makeTempRoot();
  try {
    const incDir = path.join(root, 'target', 'debug', 'incremental');
    const examplesDir = path.join(root, 'target', 'debug', 'examples');
    const now = Date.now();
    const bigPayload = Buffer.alloc(256 * 1024, 0x41);

    const oldWs = path.join(incDir, 'sciencebatch_lib-1111111111111', 's-old1111111-0aaa111-111111111111111111111111111');
    const newWs = path.join(incDir, 'sciencebatch_lib-2222222222222', 's-new2222222-0bbb222-222222222222222222222222222');
    const extCrate = path.join(incDir, 'tectonic-2480iqkuzvox1', 's-ext3333333-0ccc333-333333333333333333333333333');

    writeFileWithMtime(path.join(oldWs, 'dep-graph.bin'), bigPayload, now - 2000);
    writeFileWithMtime(path.join(newWs, 'dep-graph.bin'), bigPayload, now - 1000);
    writeFileWithMtime(path.join(extCrate, 'dep-graph.bin'), bigPayload, now - 1000);
    writeFileWithMtime(path.join(examplesDir, 'demo'), bigPayload, now - 1000);
    setMtimeRecursive(path.join(incDir, 'sciencebatch_lib-1111111111111'), now - 2000);
    setMtimeRecursive(path.join(incDir, 'sciencebatch_lib-2222222222222'), now - 1000);
    setMtimeRecursive(path.join(incDir, 'tectonic-2480iqkuzvox1'), now - 1000);

    // 0.0001 GiB ~= 104.8 KiB, forcing Pass 2 budget tightening.
    runPrune(['--root', root, '--max-gb', '0.0001']);

    assert.equal(fs.existsSync(examplesDir), false);
    assert.deepEqual(fs.readdirSync(incDir).sort(), ['sciencebatch_lib-2222222222222']);
    console.log('  [PASS] Pass 2 tightens incremental to 1 workspace dir and drops non-workspace dirs.');
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
}

async function testActiveCargoLockSafety() {
  const flockCheck = spawnSync('which', ['flock'], { stdio: 'ignore' });
  if (flockCheck.status !== 0) {
    console.log('  [SKIP] flock not available; skipping active Cargo lock test.');
    return;
  }

  const root = makeTempRoot();
  let lockHolder = null;
  try {
    const lockPath = path.join(root, 'target', '.cargo-lock');
    const depsFile = path.join(root, 'target', 'debug', 'deps', 'libsciencebatch_lib.a');
    writeFileWithMtime(lockPath, '', Date.now());
    writeFileWithMtime(depsFile, 'dead-file', Date.now());

    lockHolder = spawn('flock', [lockPath, 'sh', '-c', 'echo locked; sleep 5'], {
      stdio: ['ignore', 'pipe', 'ignore'],
    });
    await new Promise((resolve, reject) => {
      lockHolder.stdout.once('data', resolve);
      lockHolder.once('error', reject);
      lockHolder.once('exit', (code) => reject(new Error(`flock exited early with ${code}`)));
    });

    runPrune(['--root', root]);
    assert.equal(fs.existsSync(depsFile), true);
    console.log('  [PASS] Active .cargo-lock prevents pruning.');
  } finally {
    if (lockHolder && lockHolder.exitCode === null) {
      lockHolder.kill('SIGKILL');
    }
    fs.rmSync(root, { recursive: true, force: true });
  }
}

function testReleaseDebPreservation() {
  const root = makeTempRoot();
  try {
    const now = Date.now();
    const releaseDir = path.join(root, 'target', 'release');
    const oldDeb = path.join(releaseDir, 'bundle', 'deb', 'ScienceBatch_0.7.0_amd64.deb');
    const newDeb = path.join(releaseDir, 'bundle', 'deb', 'ScienceBatch_0.8.0_amd64.deb');
    const releaseDep = path.join(releaseDir, 'deps', 'libfoo.rlib');

    writeFileWithMtime(oldDeb, 'old-deb', now - 2000);
    writeFileWithMtime(newDeb, 'new-deb', now - 1000);
    writeFileWithMtime(releaseDep, 'rlib', now - 1000);

    runPrune(['--root', root, '--include-release']);

    assert.equal(fs.existsSync(oldDeb), false);
    assert.equal(fs.existsSync(newDeb), true);
    assert.equal(fs.existsSync(path.join(releaseDir, 'deps')), false);
    console.log('  [PASS] --include-release preserves newest .deb and removes stale release artifacts.');
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
}

function testPass2PreservesExternalDepsAndBuild() {
  const root = makeTempRoot();
  try {
    const depsDir = path.join(root, 'target', 'debug', 'deps');
    const buildDir = path.join(root, 'target', 'debug', 'build');
    const now = Date.now();
    const bigPayload = Buffer.alloc(64 * 1024, 0x42);

    for (let i = 1; i <= 5; i += 1) {
      writeFileWithMtime(path.join(depsDir, `libsyn-000000000000000${i}.rlib`), bigPayload, now - (6 - i) * 1000);
    }
    for (let i = 1; i <= 3; i += 1) {
      writeFileWithMtime(path.join(depsDir, `libsciencebatch_lib-000000000000000${i}.rlib`), bigPayload, now - (4 - i) * 1000);
      writeFileWithMtime(path.join(buildDir, `glib-sys-000000000000000${i}`, 'output'), 'ok', now - (4 - i) * 1000);
      setMtimeRecursive(path.join(buildDir, `glib-sys-000000000000000${i}`), now - (4 - i) * 1000);
    }

    // 0.0001 GiB ~= 104.8 KiB, forcing Pass 2 budget tightening.
    runPrune(['--root', root, '--max-gb', '0.0001']);

    const remainingSyn = fs.readdirSync(depsDir).filter((name) => name.startsWith('libsyn-')).sort();
    assert.deepEqual(remainingSyn, [
      'libsyn-0000000000000001.rlib',
      'libsyn-0000000000000002.rlib',
      'libsyn-0000000000000003.rlib',
      'libsyn-0000000000000004.rlib',
      'libsyn-0000000000000005.rlib',
    ]);

    const remainingBuild = fs.readdirSync(buildDir).sort();
    assert.deepEqual(remainingBuild, [
      'glib-sys-0000000000000001',
      'glib-sys-0000000000000002',
      'glib-sys-0000000000000003',
    ]);

    const remainingWs = fs.readdirSync(depsDir).filter((name) => name.startsWith('libsciencebatch_lib-')).sort();
    assert.deepEqual(remainingWs, ['libsciencebatch_lib-0000000000000003.rlib']);
    console.log('  [PASS] Pass 2 preserves external deps and build dirs while tightening workspace deps.');
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
}

async function main() {
  console.log('=== Running prune-rust-target tests ===');
  testBase36IncrementalAndLockCleanup();
  testLegacyTargetRemovalInWorkspaceMode();
  testDynamicIntegrationTestStemDepsDeduplication();
  testPass2AggressiveBudgetEnforcement();
  await testActiveCargoLockSafety();
  testReleaseDebPreservation();
  testPass2PreservesExternalDepsAndBuild();
  console.log('=== All prune-rust-target tests passed ===');
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
