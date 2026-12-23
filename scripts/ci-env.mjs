#!/usr/bin/env node
// Collect environment diagnostics for CI reports (zero dependencies).
// Usage: node scripts/ci-env.mjs --out <dir> [--os-label <label>]

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';

function readOut(cmd, args) {
  const r = spawnSync(cmd, args, {
    encoding: 'utf8',
    shell: process.platform === 'win32',
    timeout: 10_000,
  });
  if (r.error) return `(unavailable: ${r.error.message})`;
  if (r.status !== 0) return `(exit ${r.status}: ${(r.stderr || r.stdout || '').trim()})`;
  return (r.stdout || r.stderr || '').trim().replace(/\r?\n/g, ' | ');
}

function readPkgVersion(relPath) {
  try {
    return JSON.parse(fs.readFileSync(relPath, 'utf8')).version || 'unknown';
  } catch {
    return '(not installed)';
  }
}

const argv = process.argv.slice(2);
let outDir = 'ci-logs/local';
let osLabel = `${process.platform}-${process.arch}`;
for (let i = 0; i < argv.length; i += 1) {
  if (argv[i] === '--out') outDir = argv[++i] || outDir;
  else if (argv[i] === '--os-label') osLabel = argv[++i] || osLabel;
}

fs.mkdirSync(outDir, { recursive: true });

const lines = [
  `label: ${osLabel}`,
  `timestamp: ${new Date().toISOString()}`,
  `platform: ${process.platform} (${os.release()})`,
  `arch: ${process.arch}`,
  `node: ${process.version}`,
  `npm: ${readOut('npm', ['-v'])}`,
  `rustc: ${readOut('rustc', ['-V'])}`,
  `cargo: ${readOut('cargo', ['-V'])}`,
  `git_sha: ${process.env.GITHUB_SHA || readOut('git', ['rev-parse', 'HEAD'])}`,
  `git_ref: ${process.env.GITHUB_REF_NAME || readOut('git', ['rev-parse', '--abbrev-ref', 'HEAD'])}`,
  `run_number: ${process.env.GITHUB_RUN_NUMBER || 'local'}`,
  `run_id: ${process.env.GITHUB_RUN_ID || 'local'}`,
  `@tauri-apps/api: ${readPkgVersion('node_modules/@tauri-apps/api/package.json')}`,
  `@tauri-apps/cli: ${readPkgVersion('node_modules/@tauri-apps/cli/package.json')}`,
  `typescript: ${readPkgVersion('node_modules/typescript/package.json')}`,
];

fs.writeFileSync(path.join(outDir, 'env.txt'), lines.join('\n') + '\n', 'utf8');
console.log(lines.join('\n'));
