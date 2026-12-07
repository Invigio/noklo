// Copies the freshly built app to the repo root as the one current build (Tallyo.exe on Windows, Tallyo elsewhere).
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const ext = process.platform === 'win32' ? '.exe' : '';
const built = path.join(root, process.env.CARGO_TARGET_DIR || 'src-tauri/target', 'release');
let failed = false;
// the app, and the terminal companion next to it (it finds the portable data folder from there)
for (const [src, dst, needed] of [['tallyo', 'Tallyo', true], ['tallyo-cli', 'tallyo-cli', false]]) {
  const from = path.join(built, src + ext), to = path.join(root, dst + ext);
  if (!fs.existsSync(from)) {
    if (needed) { console.error(`No build at ${from}. Run "npm run build:exe" first.`); process.exit(1); }
    continue;
  }
  try {
    fs.copyFileSync(from, to);
    console.log(`Copied ${path.relative(root, from)} -> ${path.relative(root, to)}`);
  } catch (e) {
    if (e.code !== 'EBUSY' && e.code !== 'EPERM') throw e;
    console.error(`${to} is in use: close it and run "npm run copy-build" again.`);
    failed = true;
  }
}
if (failed) process.exit(1);
