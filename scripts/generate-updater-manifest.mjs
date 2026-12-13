#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';

function parseArgs(argv) {
  const args = {
    dir: '',
    tag: '',
    repo: 'maanfitow/ScienceBatch',
    output: '',
    notesFile: '',
    requireSignatures: false,
  };

  for (let i = 0; i < argv.length; i += 1) {
    const token = argv[i];
    if (token === '--dir' && i + 1 < argv.length) {
      args.dir = argv[++i];
    } else if (token === '--tag' && i + 1 < argv.length) {
      args.tag = argv[++i];
    } else if (token === '--repo' && i + 1 < argv.length) {
      args.repo = argv[++i];
    } else if (token === '--output' && i + 1 < argv.length) {
      args.output = argv[++i];
    } else if (token === '--notes-file' && i + 1 < argv.length) {
      args.notesFile = argv[++i];
    } else if (token === '--require-signatures') {
      args.requireSignatures = true;
    } else {
      throw new Error(`Unknown or incomplete argument: ${token}`);
    }
  }

  if (!args.dir || !args.tag) {
    throw new Error('Usage: generate-updater-manifest.mjs --dir <dir> --tag <vX.Y.Z> [--repo <owner/repo>] [--output <path>] [--notes-file <path>] [--require-signatures]');
  }

  if (!args.output) {
    args.output = path.join(args.dir, 'latest.json');
  }

  return args;
}

function normalizeVersion(tag) {
  return tag.trim().replace(/^v/i, '');
}

function buildAssetUrl(repo, tag, fileName) {
  const cleanRepo = repo.replace(/^\/+|\/+$/g, '');
  return `https://github.com/${cleanRepo}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(fileName)}`;
}

function main() {
  const args = parseArgs(process.argv.slice(2));
  const artifactsDir = path.resolve(args.dir);
  const files = fs.readdirSync(artifactsDir);
  const fileSet = new Set(files);

  const platforms = {};

  for (const fileName of files) {
    if (fileName.endsWith('.sig')) continue;
    const sigName = `${fileName}.sig`;
    if (!fileSet.has(sigName)) continue;

    const signature = fs.readFileSync(path.join(artifactsDir, sigName), 'utf8').trim();
    if (!signature) continue;

    const url = buildAssetUrl(args.repo, args.tag, fileName);
    const entry = { signature, url };
    const lower = fileName.toLowerCase();

    if (lower.endsWith('-setup.exe') || lower.endsWith('.nsis.zip')) {
      platforms['windows-x86_64-nsis'] = entry;
      platforms['windows-x86_64'] = entry;
    } else if (lower.endsWith('.msi') || lower.endsWith('.msi.zip')) {
      platforms['windows-x86_64-msi'] = entry;
      if (!platforms['windows-x86_64']) {
        platforms['windows-x86_64'] = entry;
      }
    } else if (lower.endsWith('.appimage') || lower.endsWith('.appimage.tar.gz')) {
      platforms['linux-x86_64'] = entry;
    } else if (lower.endsWith('.app.tar.gz')) {
      if (lower.includes('aarch64') || lower.includes('arm64')) {
        platforms['darwin-aarch64'] = entry;
      } else if (lower.includes('universal')) {
        platforms['darwin-aarch64'] = entry;
        platforms['darwin-x86_64'] = entry;
      } else {
        platforms['darwin-x86_64'] = entry;
      }
    }
  }

  const platformKeys = Object.keys(platforms);
  if (args.requireSignatures && platformKeys.length === 0) {
    throw new Error(`No signed updater artifacts (.sig pairs) found in ${artifactsDir}`);
  }

  let notes = '';
  if (args.notesFile && fs.existsSync(args.notesFile)) {
    notes = fs.readFileSync(args.notesFile, 'utf8').trim();
  } else if (typeof process.env.RELEASE_NOTES === 'string' && process.env.RELEASE_NOTES.trim()) {
    notes = process.env.RELEASE_NOTES.trim();
  } else {
    notes = `ScienceBatch ${args.tag} release. View full release notes on GitHub Releases.`;
  }

  const manifest = {
    version: normalizeVersion(args.tag),
    notes,
    pub_date: new Date().toISOString(),
    platforms,
  };

  const outputPath = path.resolve(args.output);
  fs.mkdirSync(path.dirname(outputPath), { recursive: true });
  fs.writeFileSync(outputPath, `${JSON.stringify(manifest, null, 2)}\n`, 'utf8');
  console.log(`Generated ${outputPath} for version ${manifest.version} with targets: ${platformKeys.join(', ') || '(none)'}`);
}

main();
