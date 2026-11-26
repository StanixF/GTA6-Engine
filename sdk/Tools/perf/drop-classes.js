// Classifies the engine's own drop reasons (dropped X/frame without a host
// pipeline: {why}) by shader stage, from a perf-test run directory. Phase 5 of
// the 30 FPS plan asks for the dropped draws classified by type before any
// translation is attempted, and the engine already records the reasons - this
// only reads them. Read-only over the logs.
// Usage: node drop-classes.js <runDir> [runDir...] [--last 30]
"use strict";
const fs = require("fs");
const path = require("path");

const ANSI = /\x1b\[[0-9;]*[A-Za-z]/g;
const DROP = /dropped ([0-9.,]+)\/frame without a host pipeline: ([^\r\n]+)/g;

function stageOf(why) {
  const bracket = /\[(mesh|pixel|compute|vertex)[^\]]*\]/.exec(why);
  if (bracket) return bracket[1];
  if (/ray-tracing structure builder/.test(why)) return "raytracing-builder";
  if (/ray-tracing structures/.test(why)) return "raytracing-walk";
  if (/being made/.test(why)) return "still-being-made";
  const bare = /\b(mesh|pixel|compute|vertex)\b/.exec(why);
  return bare ? bare[1] : "autre";
}

function hashOf(why) {
  const m = /([0-9a-f]{16})/.exec(why);
  return m ? m[1] : "";
}

function readRun(dir, last) {
  const rows = [];
  for (const name of ["stderr.log", "stdout.log"]) {
    const file = path.join(dir, name);
    if (!fs.existsSync(file)) continue;
    const log = fs.readFileSync(file, "utf8").replace(ANSI, "");
    for (const m of log.matchAll(DROP)) {
      rows.push({ perFrame: parseFloat(m[1].replace(",", ".")), why: m[2].trim() });
    }
  }
  return last > 0 ? rows.slice(-last * new Set(rows.map((r) => r.why)).size) : rows;
}

const args = process.argv.slice(2);
let last = 0;
const dirs = [];
for (let i = 0; i < args.length; i += 1) {
  if (args[i] === "--last") last = Number(args[++i]);
  else dirs.push(args[i]);
}

for (const dir of dirs) {
  const rows = readRun(dir, last);
  const byReason = new Map();
  for (const r of rows) {
    const a = byReason.get(r.why) || { n: 0, sum: 0 };
    a.n += 1;
    a.sum += r.perFrame;
    byReason.set(r.why, a);
  }
  const reasons = [...byReason.entries()]
    .map(([why, a]) => ({ why, lines: a.n, perFrame: a.sum / a.n, stage: stageOf(why), hash: hashOf(why) }))
    .sort((x, y) => y.perFrame - x.perFrame);
  const byStage = new Map();
  for (const r of reasons) {
    const a = byStage.get(r.stage) || { reasons: 0, perFrame: 0 };
    a.reasons += 1;
    a.perFrame += r.perFrame;
    byStage.set(r.stage, a);
  }
  const total = reasons.reduce((s, r) => s + r.perFrame, 0);
  console.log(`${path.basename(dir)} - ${rows.length} lignes de motif, ${reasons.length} motifs distincts, ${total.toFixed(1)} draws jetes/frame en somme`);
  for (const [stage, a] of [...byStage].sort((x, y) => y[1].perFrame - x[1].perFrame)) {
    console.log(`  ${stage.padEnd(20)} ${String(a.reasons).padStart(4)} motifs  ${a.perFrame.toFixed(1).padStart(8)}/frame  ${(100 * a.perFrame / (total || 1)).toFixed(1)} %`);
  }
  console.log("  dix motifs les plus lourds :");
  for (const r of reasons.slice(0, 10)) {
    console.log(`    ${r.perFrame.toFixed(1).padStart(7)}/frame  ${r.stage.padEnd(18)} ${r.hash}  ${r.why.slice(0, 64)}`);
  }
}
