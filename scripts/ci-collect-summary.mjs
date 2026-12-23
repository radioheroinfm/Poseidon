#!/usr/bin/env node
// Combine per-OS ci-logs directories into SUMMARY.md, status.json, and flat log copies.
// Usage: node scripts/ci-collect-summary.mjs --in <logsRootDir> --out <reportOutDir>

import fs from 'node:fs';
import path from 'node:path';
import { redactText } from './ci-run-step.mjs';

const TAIL_LINES = 45;

function parseArgs(argv) {
  const opts = { inDir: 'ci-logs', outDir: 'ci-report-out' };
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === '--in') opts.inDir = argv[++i] || opts.inDir;
    else if (argv[i] === '--out') opts.outDir = argv[++i] || opts.outDir;
  }
  return opts;
}

function findOsDirs(root) {
  if (!fs.existsSync(root)) return [];
  const entries = fs.readdirSync(root, { withFileTypes: true });
  return entries
    .filter((e) => e.isDirectory())
    .map((e) => e.name)
    .sort();
}

function readJsonSafe(filePath, fallback) {
  try {
    return JSON.parse(fs.readFileSync(filePath, 'utf8'));
  } catch {
    return fallback;
  }
}

function readTextSafe(filePath) {
  try {
    return fs.readFileSync(filePath, 'utf8');
  } catch {
    return '';
  }
}

function tailLines(text, n = TAIL_LINES) {
  const lines = text.split(/\r?\n/);
  if (lines.length <= n) return text.trim();
  return `... (${lines.length - n} earlier lines in full log) ...\n` + lines.slice(-n).join('\n').trim();
}

export function buildSummary(inDir, outDir) {
  fs.mkdirSync(outDir, { recursive: true });
  const osDirs = findOsDirs(inDir);

  const summary = {
    generatedAt: new Date().toISOString(),
    sha: process.env.GITHUB_SHA || 'local',
    ref: process.env.GITHUB_REF_NAME || 'local',
    runNumber: process.env.GITHUB_RUN_NUMBER || 'local',
    runId: process.env.GITHUB_RUN_ID || 'local',
    overallOk: true,
    os: {},
  };

  const md = [];
  md.push('# Poseidon CI Report');
  md.push('');
  md.push(`- **Generated:** ${summary.generatedAt}`);
  md.push(`- **Commit:** \`${summary.sha}\``);
  md.push(`- **Ref:** \`${summary.ref}\``);
  md.push(`- **Run:** #${summary.runNumber} (id: \`${summary.runId}\`)`);
  md.push('');

  if (!osDirs.length) {
    summary.overallOk = false;
    md.push('> No OS log directories found.');
  }

  for (const osName of osDirs) {
    const srcDir = path.join(inDir, osName);
    const dstDir = path.join(outDir, osName);
    fs.mkdirSync(dstDir, { recursive: true });

    const envText = redactText(readTextSafe(path.join(srcDir, 'env.txt')));
    const results = readJsonSafe(path.join(srcDir, 'results.json'), []);
    const osOk =
      results.length > 0 && results.every((r) => r.ok || r.allowFail);
    if (!osOk) summary.overallOk = false;

    summary.os[osName] = { ok: osOk, steps: results };

    // Copy redacted text files into report folder
    for (const file of fs.readdirSync(srcDir)) {
      if (file.endsWith('.log.txt') || file === 'env.txt' || file === 'results.json') {
        const content = redactText(readTextSafe(path.join(srcDir, file)));
        fs.writeFileSync(path.join(dstDir, file), content, 'utf8');
      }
    }

    md.push(`## ${osOk ? 'PASS' : 'FAIL'} — \`${osName}\``);
    md.push('');
    if (envText.trim()) {
      md.push('<details><summary>Environment</summary>');
      md.push('');
      md.push('```text');
      md.push(envText.trim());
      md.push('```');
      md.push('</details>');
      md.push('');
    }
    if (!results.length) {
      md.push('_No step results recorded._');
      md.push('');
      continue;
    }

    md.push('| Step | Status | Exit | Duration | Log |');
    md.push('|---|---|---:|---:|---|');
    for (const r of results) {
      const badge = r.ok ? 'PASS' : r.allowFail ? 'WARN' : 'FAIL';
      const sec = (r.durationMs / 1000).toFixed(2) + 's';
      md.push(`| \`${r.step}\` | ${badge} | ${r.exitCode} | ${sec} | \`${osName}/${r.logFile}\` |`);
    }
    md.push('');

    const failures = results.filter((r) => !r.ok);
    for (const r of failures) {
      const logContent = redactText(readTextSafe(path.join(srcDir, r.logFile)));
      const label = r.allowFail ? 'Warning (informational)' : 'Failure';
      md.push(`### ${label}: \`${osName}\` / \`${r.step}\` (exit ${r.exitCode})`);
      md.push('');
      md.push('```text');
      md.push(tailLines(logContent));
      md.push('```');
      md.push('');
    }
  }

  md.splice(
    6,
    0,
    `- **Overall:** ${summary.overallOk ? 'GREEN (all required steps passed)' : 'RED (one or more required steps failed)'}`,
    '',
  );

  fs.writeFileSync(path.join(outDir, 'SUMMARY.md'), md.join('\n') + '\n', 'utf8');
  fs.writeFileSync(path.join(outDir, 'status.json'), JSON.stringify(summary, null, 2) + '\n', 'utf8');
  return summary;
}

const isMain = process.argv[1] && path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname);
if (isMain || (process.platform === 'win32' && process.argv[1]?.endsWith('ci-collect-summary.mjs'))) {
  const opts = parseArgs(process.argv.slice(2));
  const summary = buildSummary(opts.inDir, opts.outDir);
  console.log(`Generated ${path.join(opts.outDir, 'SUMMARY.md')} (overallOk=${summary.overallOk})`);
}
