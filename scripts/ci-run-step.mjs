#!/usr/bin/env node
// Cross-platform CI step runner (Linux, macOS, Windows, zero dependencies).
// Usage:
//   node scripts/ci-run-step.mjs --step <name> --out <dir> [--cwd <dir>] [--allow-fail] [--check-only] -- <cmd> [args...]
//
// Streams output live, writes a redacted log to <out>/<step>.log.txt,
// and appends step metadata to <out>/results.json.

import fs from 'node:fs';
import path from 'node:path';
import { spawn } from 'node:child_process';

const MAX_LOG_BYTES = 250 * 1024;

export function redactText(input) {
  if (!input) return '';
  return String(input)
    .replace(/(ticket=)[^&\s"'<>]+/gi, '$1<redacted>')
    .replace(/(hermes-gateway-ticket\.)[^\s,"'<>]+/gi, '$1<redacted>')
    .replace(/(x-hermes-gateway-ticket\s*:\s*)[^\r\n]+/gi, '$1<redacted>')
    .replace(/(authorization\s*:\s*bearer\s+)[^\r\n]+/gi, '$1<redacted>')
    .replace(/(token=)[^&\s"'<>]+/gi, '$1<redacted>')
    .replace(/\b(gh[pousr]_[A-Za-z0-9_]{16,})\b/g, '<redacted-gh-token>')
    .replace(/\b(github_pat_[A-Za-z0-9_]{16,})\b/g, '<redacted-gh-token>');
}

export function capLogText(text, maxBytes = MAX_LOG_BYTES) {
  const buf = Buffer.from(text, 'utf8');
  if (buf.length <= maxBytes) return text;
  const headBytes = Math.floor(maxBytes * 0.25);
  const tailBytes = maxBytes - headBytes;
  const head = buf.subarray(0, headBytes).toString('utf8');
  const tail = buf.subarray(buf.length - tailBytes).toString('utf8');
  const dropped = buf.length - maxBytes;
  return `${head}\n\n... [${dropped} bytes truncated to keep report compact] ...\n\n${tail}`;
}

function parseArgs(argv) {
  const sep = argv.indexOf('--');
  const flags = sep === -1 ? argv : argv.slice(0, sep);
  const cmdArgs = sep === -1 ? [] : argv.slice(sep + 1);
  const opts = {
    step: '',
    out: 'ci-logs/local',
    cwd: process.cwd(),
    allowFail: false,
    checkOnly: false,
    cmd: cmdArgs[0] || '',
    args: cmdArgs.slice(1),
  };
  for (let i = 0; i < flags.length; i += 1) {
    const f = flags[i];
    if (f === '--step') opts.step = flags[++i] || '';
    else if (f === '--out') opts.out = flags[++i] || opts.out;
    else if (f === '--cwd') opts.cwd = flags[++i] || opts.cwd;
    else if (f === '--allow-fail') opts.allowFail = true;
    else if (f === '--check-only') opts.checkOnly = true;
    else throw new Error(`Unknown flag: ${f}`);
  }
  return opts;
}

function readResults(resultsPath) {
  try {
    return JSON.parse(fs.readFileSync(resultsPath, 'utf8'));
  } catch {
    return [];
  }
}

function verifyResults(outDir) {
  const resultsPath = path.join(outDir, 'results.json');
  const results = readResults(resultsPath);
  if (!results.length) {
    console.error(`ERROR: no step results found in ${resultsPath}`);
    process.exit(1);
  }
  const failed = results.filter((r) => !r.ok && !r.allowFail);
  if (failed.length) {
    console.error(
      `CI REQUIRED STEPS FAILED: ${failed.map((r) => `${r.step} (exit ${r.exitCode})`).join(', ')}`,
    );
    process.exit(1);
  }
  console.log(`All ${results.filter((r) => !r.allowFail).length} required CI steps passed.`);
}

async function runStep(opts) {
  if (!opts.step) throw new Error('--step is required');
  if (!opts.cmd) throw new Error('command after -- is required');

  fs.mkdirSync(opts.out, { recursive: true });
  const logPath = path.join(opts.out, `${opts.step}.log.txt`);
  const resultsPath = path.join(opts.out, 'results.json');

  const start = Date.now();
  let combined = '';
  let spawnErr = null;

  const exitCode = await new Promise((resolve) => {
    const child = spawn(opts.cmd, opts.args, {
      cwd: opts.cwd,
      env: process.env,
      stdio: ['ignore', 'pipe', 'pipe'],
      shell: process.platform === 'win32',
    });

    child.stdout.on('data', (chunk) => {
      process.stdout.write(chunk);
      combined += chunk.toString('utf8');
    });
    child.stderr.on('data', (chunk) => {
      process.stderr.write(chunk);
      combined += chunk.toString('utf8');
    });
    child.on('error', (err) => {
      spawnErr = err;
      const msg = `\n[spawn error] ${err.message}\n`;
      process.stderr.write(msg);
      combined += msg;
      resolve(127);
    });
    child.on('close', (code) => {
      if (spawnErr) return;
      resolve(code == null ? 1 : code);
    });
  });

  const durationMs = Date.now() - start;
  const safeLog = capLogText(redactText(combined));
  const commandStr = [opts.cmd, ...opts.args].join(' ');
  const header = [
    `# step: ${opts.step}`,
    `# command: ${commandStr}`,
    `# cwd: ${path.basename(opts.cwd) || '.'}`,
    `# exit_code: ${exitCode}`,
    `# allow_fail: ${opts.allowFail}`,
    `# duration_ms: ${durationMs}`,
    '',
  ].join('\n');
  fs.writeFileSync(logPath, header + safeLog, 'utf8');

  const results = readResults(resultsPath).filter((r) => r.step !== opts.step);
  results.push({
    step: opts.step,
    command: commandStr,
    exitCode,
    durationMs,
    allowFail: opts.allowFail,
    ok: exitCode === 0,
    logFile: path.basename(logPath),
  });
  fs.writeFileSync(resultsPath, JSON.stringify(results, null, 2) + '\n', 'utf8');

  if (exitCode !== 0 && !opts.allowFail) {
    process.exit(exitCode);
  }
}

const isMain = process.argv[1] && path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname);
if (isMain || (process.platform === 'win32' && process.argv[1]?.endsWith('ci-run-step.mjs'))) {
  const opts = parseArgs(process.argv.slice(2));
  if (opts.checkOnly) {
    verifyResults(opts.out);
  } else {
    runStep(opts).catch((err) => {
      console.error(err);
      process.exit(1);
    });
  }
}
