// Validates renderer i18n packs: 20 languages, all keys used in index.html / app.js exist,
// and {placeholders} match en (allowing known intentional wording differences).
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const ctx = { window: {} };
ctx.globalThis = ctx.window;
vm.createContext(ctx);
for (const f of ['i18n.js', 'i18n-more.js', 'i18n-europe.js', 'i18n-asia.js']) {
  vm.runInContext(fs.readFileSync(path.join(root, 'renderer', f), 'utf8'), ctx, { filename: f });
}
const I18N = ctx.window.I18N;
const EXPECTED_LANGS = ['en', 'zh', 'zh-TW', 'es', 'hi', 'pt', 'ru', 'ja', 'de', 'fr', 'ko', 'it', 'tr', 'id', 'vi', 'pl', 'uk', 'nl', 'th', 'sv'];
const ALLOWED_PLACEHOLDER_DIFFS = new Set(['pl:group.bar']);

const errors = [];
const langs = Object.keys(I18N);
for (const l of EXPECTED_LANGS) {
  if (!I18N[l]) errors.push(`Missing language pack: ${l}`);
}
if (langs.length !== EXPECTED_LANGS.length) {
  errors.push(`Expected ${EXPECTED_LANGS.length} languages, found ${langs.length}: ${langs.join(', ')}`);
}

const ph = s => [...new Set((typeof s === 'string' ? s.match(/\{[a-zA-Z0-9_]+\}/g) || [] : []))].sort().join(',');
const en = I18N.en;
const enKeys = Object.keys(en);

const html = fs.readFileSync(path.join(root, 'renderer', 'index.html'), 'utf8');
const appJs = fs.readFileSync(path.join(root, 'renderer', 'app.js'), 'utf8');
const usedKeys = new Set();
for (const m of html.matchAll(/data-i18n(?:-[a-z]+)?="([^"]+)"/g)) usedKeys.add(m[1]);
for (const m of appJs.matchAll(/\bt\(\s*'([a-zA-Z0-9_.-]+)'\s*[,)]/g)) {
  if (!m[1].endsWith('.')) usedKeys.add(m[1]);
}

for (const k of usedKeys) {
  if (!(k in en)) errors.push(`[en] unknown used key: ${k}`);
}

for (const l of langs) {
  if (l === 'en') continue;
  const pack = I18N[l];
  for (const k of usedKeys) {
    if (k in en && !(k in pack)) {
      errors.push(`[${l}] missing used key: ${k}`);
    }
  }
  for (const k of enKeys) {
    if (k in pack && typeof en[k] === 'string' && typeof pack[k] === 'string') {
      if (!ALLOWED_PLACEHOLDER_DIFFS.has(`${l}:${k}`) && ph(en[k]) !== ph(pack[k])) {
        errors.push(`[${l}] placeholder mismatch for ${k}: expected {${ph(en[k])}}, got {${ph(pack[k])}}`);
      }
    }
  }
}

if (errors.length) {
  console.error(`i18n check failed (${errors.length} issue(s)):`);
  for (const e of errors.slice(0, 40)) console.error(`  - ${e}`);
  if (errors.length > 40) console.error(`  ... and ${errors.length - 40} more`);
  process.exit(1);
}
console.log(`i18n OK: ${langs.length} languages, ${enKeys.length} en keys`);
