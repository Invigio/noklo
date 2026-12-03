// Generates a large, synthetic Claude Code log tree for stress tests (no real data involved).
// usage: node tests/stress/gen-heavy-logs.mjs <outDir> [--projects 25] [--days 540]
// Point the app at it with CLAUDE_CONFIG_DIR=<outDir>; the engine then reads <outDir>/projects/**/*.jsonl.
import fs from 'node:fs';
import path from 'node:path';

const args = process.argv.slice(2);
const out = args.find(a => !a.startsWith('--'));
if (!out) { console.error('usage: gen-heavy-logs.mjs <outDir> [--projects N] [--days N]'); process.exit(2); }
const opt = (k, d) => { const i = args.indexOf('--' + k); return i >= 0 ? Number(args[i + 1]) : d; };
const PROJECTS = opt('projects', 25), DAYS = opt('days', 540);

// Deterministic PRNG so every run builds the same data set.
let seed = 0x9e3779b9;
const rnd = () => { seed ^= seed << 13; seed ^= seed >>> 17; seed ^= seed << 5; return ((seed >>> 0) % 1e9) / 1e9; };
const pick = a => a[Math.floor(rnd() * a.length)];
const MODELS = ['claude-opus-4-5-20251101', 'claude-sonnet-4-5-20250929', 'claude-haiku-4-5-20251001', 'claude-opus-4-1-20250805'];

const root = path.join(out, 'projects');
fs.rmSync(root, { recursive: true, force: true });
let lines = 0, files = 0;
const now = Date.now(), H = 3600e3;
for (let p = 0; p < PROJECTS; p++) {
  const name = `stress-project-${String(p).padStart(2, '0')}${p % 7 === 0 ? ' żółć & <b>"quoted"</b>' : ''}`;
  const dir = path.join(root, `C--stress-${p}`);
  fs.mkdirSync(dir, { recursive: true });
  const byMonth = new Map();
  for (let d = 0; d < DAYS; d++) {
    if (rnd() > 0.5) continue;
    const dayStart = now - d * 24 * H - (now % (24 * H));
    const hours = 3 + Math.floor(rnd() * 6);
    for (let h = 0; h < hours; h++) {
      const ts = dayStart + Math.floor(rnd() * 24) * H + Math.floor(rnd() * H);
      if (ts > now) continue;
      const models = rnd() < 0.5 ? [pick(MODELS)] : [pick(MODELS), pick(MODELS)];
      for (const model of models) {
        const id = `msg_${p}_${d}_${h}_${model.length}_${Math.floor(rnd() * 1e9)}`;
        const line = JSON.stringify({
          type: 'assistant', timestamp: new Date(ts).toISOString(), cwd: `C:\\stress\\${name}`, requestId: 'req_' + id,
          message: { id, model, usage: {
            input_tokens: Math.floor(rnd() * 20000), output_tokens: Math.floor(rnd() * 8000),
            cache_read_input_tokens: Math.floor(rnd() * 400000), cache_creation_input_tokens: Math.floor(rnd() * 30000),
          } },
        });
        const k = new Date(ts).toISOString().slice(0, 7);
        if (!byMonth.has(k)) byMonth.set(k, []);
        byMonth.get(k).push(line);
        lines++;
      }
    }
  }
  for (const [k, ls] of byMonth) {
    fs.writeFileSync(path.join(dir, `${k}.jsonl`), JSON.stringify({ type: 'ai-title', aiTitle: `Stress ${p} ${k}` }) + '\n' + ls.join('\n') + '\n');
    files++;
  }
}
console.log(JSON.stringify({ out: root, projects: PROJECTS, days: DAYS, files, lines }));
