// Copies the freshly built app to the repo root as the one current build (Tallyo.exe on Windows, Tallyo elsewhere).
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const ext = process.platform === 'win32' ? '.exe' : '';
const from = path.join(root, process.env.CARGO_TARGET_DIR || 'src-tauri/target', 'release', 'tallyo' + ext);
const to = path.join(root, 'Tallyo' + ext);

if (!fs.existsSync(from)) {
  console.error(`No build at ${from}. Run "npm run build:exe" first.`);
  process.exit(1);
}
try {
  fs.copyFileSync(from, to);
} catch (e) {
  if (e.code === 'EBUSY' || e.code === 'EPERM') {
    console.error(`${to} is in use: close Tallyo and run "npm run copy-build" again.`);
    process.exit(1);
  }
  throw e;
}
console.log(`Copied ${path.relative(root, from)} -> ${path.relative(root, to)}`);
