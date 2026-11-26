// Lit des controles faits par control.ps1 et les pose cote a cote.
// Usage : node control-report.js <repertoire> [<repertoire> ...]
const fs = require('fs');
const path = require('path');

const ESC = String.fromCharCode(27);
const ansi = new RegExp(ESC + '[[\\]()][0-9;]*[A-Za-z]', 'g');
const strip = function (s) { return s.replace(ansi, ''); };

const median = function (xs) {
  const v = xs.filter(function (x) { return Number.isFinite(x); }).sort(function (a, b) { return a - b; });
  return v.length ? v[Math.floor(v.length / 2)] : NaN;
};

const FIELDS = [
  ['fps', '([0-9.]+) fps'],
  ['ms', '([0-9.]+) ms/frame'],
  ['preparing', '[(]([0-9.]+) preparing'],
  ['copiesMs', 'copies ([0-9.]+) ms'],
  ['copiesMB', 'copies [0-9.]+ ms ([0-9.]+) MB'],
  ['texturesMs', 'textures ([0-9.]+) ms'],
  ['texturesMB', 'textures [0-9.]+ ms ([0-9.]+) MB'],
  ['gpuMs', '; ([0-9.]+) on the'],
  ['backMs', 'GPU; ([0-9.]+) copying back'],
  ['draws', '([0-9]+) draws/frame'],
  ['dropped', 'dropped (\\d+)']
];

const parse = function (line) {
  const head = line.match(new RegExp('([0-9.]+) fps, ([0-9.]+) ms/frame'));
  if (!head) return null;
  const out = { fps: parseFloat(head[1]), ms: parseFloat(head[2]) };
  for (const entry of FIELDS) {
    if (entry[0] === 'fps' || entry[0] === 'ms') continue;
    const m = line.match(new RegExp(entry[1]));
    out[entry[0]] = m ? parseFloat(m[1]) : NaN;
  }
  return out;
};

const frames = function (dir) {
  const f = path.join(dir, 'stderr.log');
  if (!fs.existsSync(f)) return [];
  const text = strip(fs.readFileSync(f, 'utf8'));
  return text.split('\n')
    .filter(function (l) { return l.indexOf('ms/frame') >= 0; })
    .map(parse)
    .filter(function (r) { return r !== null; });
};

const fmt = function (v, d) {
  if (!Number.isFinite(v)) return '-';
  return v.toFixed(d === undefined ? 1 : d);
};

for (const dir of process.argv.slice(2)) {
  const metaPath = path.join(dir, 'control.json');
  const meta = fs.existsSync(metaPath)
    ? JSON.parse(fs.readFileSync(metaPath, 'utf8').replace(new RegExp('^' + String.fromCharCode(65279)), ''))
    : {};
  const rows = frames(dir);
  const half = Math.floor(rows.length * 0.55);
  const pick = rows.length - half >= 4 ? rows.slice(half) : rows;
  const f = function (k) { return median(pick.map(function (r) { return r[k]; })); };
  const disk = meta.diskAndFaults || {};
  const win = meta.window240to350 || {};
  const env = meta.environment || {};
  console.log('== ' + path.basename(dir));
  console.log('   binaire ' + String(meta.engineSha256 || 'sans control.json').slice(0, 12) +
    '  reglages ' + String(meta.settingsSha256 || '?').slice(0, 12) +
    '  RT_SCALE ' + (env.GTA6_RT_SCALE === undefined ? '1' : env.GTA6_RT_SCALE) +
    '  detile ' + (env.GTA6_GPU_DETILE === undefined ? 'off' : env.GTA6_GPU_DETILE));
  console.log('   n=' + pick.length +
    '  fps ' + fmt(f('fps')) +
    '  ms/frame ' + fmt(f('ms')) +
    '  preparant ' + fmt(f('preparing')) +
    '  copies ' + fmt(f('copiesMs')) + ' ms / ' + fmt(f('copiesMB')) + ' MB' +
    '  textures ' + fmt(f('texturesMs')) + ' ms / ' + fmt(f('texturesMB')) + ' MB');
  console.log('   carte ' + fmt(f('gpuMs')) +
    ' ms  copy-back ' + fmt(f('backMs')) +
    '  draws ' + fmt(f('draws'), 0) +
    '  jetes ' + fmt(f('dropped'), 0) +
    '  pipelines hotes 240-350s: ' + (win.hostPipelinesMade === undefined ? '?' : win.hostPipelinesMade) +
    '  apres 120s: ' + ((meta.after120s || {}).hostPipelinesMade === undefined ? '?' : meta.after120s.hostPipelinesMade));
  console.log('   disque ' + fmt(median((disk.ioReadMBpsLate || []).map(Number))) + ' MB/s' +
    '  defauts de page ' + fmt(median((disk.faultsPerSecLate || []).map(Number)), 0) + '/s' +
    '  working set ' + fmt(Number((disk.workingSetMBLate || []).slice(-1)[0]), 0) + ' MB');
}
