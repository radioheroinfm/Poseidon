#!/usr/bin/env node
// Unit tests for CI helper scripts (zero dependencies).
// Run: node --test scripts/test-ci-scripts.mjs

import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { redactText, capLogText } from './ci-run-step.mjs';
import { buildSummary } from './ci-collect-summary.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const RUN_STEP = path.join(here, 'ci-run-step.mjs');
const ENV_SCRIPT = path.join(here, 'ci-env.mjs');

test('redactText strips tickets, auth headers, and GitHub tokens', () => {
  const raw = [
    'url=ws://127.0.0.1:55057/api/ws?ticket=SECRET123&x=1',
    'proto=hermes-gateway-v1, hermes-gateway-ticket.TKT456',
    'X-Hermes-Gateway-Ticket: HDR789',
    'Authorization: Bearer BEARER_SECRET',
    'api?token=TOK999',
    'gh=ghp_1234567890abcdefghijklmnop',
    'pat=github_pat_1234567890abcdefghijklmnop',
    'safe=hello world',
  ].join('\n');
  const out = redactText(raw);
  for (const secret of [
    'SECRET123',
    'TKT456',
    'HDR789',
    'BEARER_SECRET',
    'TOK999',
    'ghp_1234567890abcdefghijklmnop',
    'github_pat_1234567890abcdefghijklmnop',
  ]) {
    assert.ok(!out.includes(secret), `leaked secret: ${secret}`);
  }
  assert.ok(out.includes('safe=hello world'));
});

test('capLogText preserves head and tail when truncating', () => {
  const big = 'HEAD_MARKER\n' + 'x'.repeat(2000) + '\nTAIL_MARKER';
  const capped = capLogText(big, 500);
  assert.ok(capped.includes('HEAD_MARKER'));
  assert.ok(capped.includes('TAIL_MARKER'));
  assert.ok(capped.includes('bytes truncated'));
});

test('ci-run-step, ci-env, and ci-collect-summary work end-to-end', () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'poseidon-ci-test-'));
  try {
    const osDir = path.join(tmp, 'logs', 'ubuntu-latest');
    const outDir = path.join(tmp, 'report');

    const envRes = spawnSync('node', [ENV_SCRIPT, '--out', osDir, '--os-label', 'ubuntu-latest'], {
      encoding: 'utf8',
    });
    assert.equal(envRes.status, 0);
    assert.ok(fs.existsSync(path.join(osDir, 'env.txt')));

    const okStep = spawnSync(
      'node',
      [RUN_STEP, '--step', 'ok-step', '--out', osDir, '--', 'node', '-e', 'console.log("hi ticket=HIDE_ME")'],
      { encoding: 'utf8' },
    );
    assert.equal(okStep.status, 0);

    const warnStep = spawnSync(
      'node',
      [RUN_STEP, '--step', 'warn-step', '--out', osDir, '--allow-fail', '--', 'node', '-e', 'console.error("warn"); process.exit(2)'],
      { encoding: 'utf8' },
    );
    assert.equal(warnStep.status, 0);

    const checkOk = spawnSync('node', [RUN_STEP, '--check-only', '--out', osDir], { encoding: 'utf8' });
    assert.equal(checkOk.status, 0);

    const summary = buildSummary(path.join(tmp, 'logs'), outDir);
    assert.equal(summary.overallOk, true);
    const md = fs.readFileSync(path.join(outDir, 'SUMMARY.md'), 'utf8');
    assert.ok(md.includes('GREEN'));
    assert.ok(md.includes('`ok-step`'));
    assert.ok(md.includes('WARN'));
    assert.ok(!md.includes('HIDE_ME'));
    const okLog = fs.readFileSync(path.join(outDir, 'ubuntu-latest', 'ok-step.log.txt'), 'utf8');
    assert.ok(!okLog.includes('HIDE_ME'));
    assert.ok(okLog.includes('<redacted>'));
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test('buildSummary marks overallOk false on required failure and includes tail', () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'poseidon-ci-fail-'));
  try {
    const osDir = path.join(tmp, 'logs', 'windows-latest');
    const outDir = path.join(tmp, 'report');
    fs.mkdirSync(osDir, { recursive: true });
    fs.writeFileSync(path.join(osDir, 'tauri-build.log.txt'), 'error: boom\nexit 1\n', 'utf8');
    fs.writeFileSync(
      path.join(osDir, 'results.json'),
      JSON.stringify([
        {
          step: 'tauri-build',
          command: 'npm run tauri build -- --debug',
          exitCode: 1,
          durationMs: 1234,
          allowFail: false,
          ok: false,
          logFile: 'tauri-build.log.txt',
        },
      ]),
      'utf8',
    );
    const summary = buildSummary(path.join(tmp, 'logs'), outDir);
    assert.equal(summary.overallOk, false);
    const md = fs.readFileSync(path.join(outDir, 'SUMMARY.md'), 'utf8');
    assert.ok(md.includes('RED'));
    assert.ok(md.includes('error: boom'));
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});
