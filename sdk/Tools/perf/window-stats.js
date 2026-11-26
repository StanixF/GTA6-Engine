// Window statistics for a perf-test run, measured from the process start recorded in
// summary.json — not from the first frame line. `analyze-ab.js` windows from the first
// frame line, which silently returns "no frame lines" for a 360 s run whose window was
// written as launch-relative seconds (26/11). Read-only over the run directory.
// Usage: node window-stats.js <runDir> [runDir...] [--from 240 --to 360]
"use strict";
const fs = require("fs");
const path = require("path");

const ANSI = /\x1b\[[0-9;]*[A-Za-z]/g;
const FRAME = new RegExp(
  "([0-9]+\\.?[0-9]*) fps, ([0-9]+\\.?[0-9]*) ms/frame \\(([0-9]+\\.?[0-9]*) preparing: " +
  "copies ([0-9]+\\.?[0-9]*) ms ([0-9]+\\.?[0-9]*) MB, textures ([0-9]+\\.?[0-9]*) ms ([0-9]+\\.?[0-9]*) MB; " +
  "([0-9]+\\.?[0-9]*) on the GPU; ([0-9]+\\.?[0-9]*) copying back ([0-9]+\\.?[0-9]*) MB\\), " +
  "([0-9]+) draws/frame, dropped ([0-9]+)"
);
const STAMP = /(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d+Z)/;
const KEYS = ["fps", "ms", "preparing", "copiesMs", "copiesMB", "texturesMs", "texturesMB",
  "gpuMs", "backMs", "backMB", "draws", "dropped"];

function stats(values) {
  const sorted = [...values].sort((a, b) => a - b);
  const at = (q) => (sorted.length ? sorted[Math.min(sorted.length - 1, Math.floor(q * (sorted.length - 1)))] : NaN);
  return {
    n: sorted.length,
    median: at(0.5),
    mean: sorted.reduce((x, y) => x + y, 0) / (sorted.length || 1),
    min: at(0),
    p90: at(0.9),
  };
}

function readRun(dir) {
  // PowerShell writes summary.json as UTF-8 with a BOM; JSON.parse rejects it.
  const raw = fs.readFileSync(path.join(dir, "summary.json"), "utf8");
  const summary = JSON.parse(raw.charCodeAt(0) === 0xFEFF ? raw.slice(1) : raw);
  const start = Date.parse(summary.startedUtc);
  const rows = [];
  for (const name of ["stderr.log", "stdout.log"]) {
    const file = path.join(dir, name);
    if (!fs.existsSync(file)) continue;
    for (const raw of fs.readFileSync(file, "utf8").split(/\r?\n/)) {
      const line = raw.replace(ANSI, "");
      const match = FRAME.exec(line);
      if (!match) continue;
      const stamp = STAMP.exec(line);
      if (!stamp) continue;
      const row = { at: (Date.parse(stamp[1]) - start) / 1000 };
      KEYS.forEach((key, i) => (row[key] = parseFloat(match[i + 1])));
      rows.push(row);
    }
  }
  rows.sort((a, b) => a.at - b.at);
  return { summary, rows };
}

const args = process.argv.slice(2);
let from = 0;
let to = Number.MAX_SAFE_INTEGER;
const dirs = [];
for (let i = 0; i < args.length; i += 1) {
  if (args[i] === "--from") from = Number(args[++i]);
  else if (args[i] === "--to") to = Number(args[++i]);
  else dirs.push(args[i]);
}

for (const dir of dirs) {
  const { summary, rows } = readRun(dir);
  const scoped = rows.filter((r) => r.at >= from && r.at <= to);
  console.log(`${path.basename(dir)} — engine ${String(summary.engineSha256).slice(0, 16)} ` +
    `exit=${summary.exitCode} — fenetre t=${from}-${to} s depuis le lancement (${scoped.length}/${rows.length} lignes)`);
  if (!scoped.length) continue;
  for (const key of KEYS) {
    const s = stats(scoped.map((r) => r[key]));
    console.log(`  ${key.padEnd(10)} median ${s.median.toFixed(1).padStart(8)}  ` +
      `mean ${s.mean.toFixed(1).padStart(8)}  min ${s.min.toFixed(1).padStart(8)}  ` +
      `p90 ${s.p90.toFixed(1).padStart(8)}`);
  }
}
