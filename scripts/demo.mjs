// Starts the built app in demo mode: every supported tool with made-up usage, sessions and plan limits.
// Its data folder is separate (.demo-data in the repo root), so your real settings and history are not touched.
// usage: npm run demo            (the build in the repo root, from "npm run build:exe")
//        npm run demo -- --fresh (start from empty demo settings)
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const exe = path.join(root, process.platform === 'win32' ? 'Tallyo.exe' : 'Tallyo');
if (!fs.existsSync(exe)) { console.error(`No build at ${exe}. Run "npm run build:exe" first.`); process.exit(1); }
// its own web view folder too, so it can run next to the real Tallyo
const env = { ...process.env, TT_DEMO: '1', WEBVIEW2_USER_DATA_FOLDER: path.join(os.tmpdir(), 'tallyo-demo-webview') };
const dir = path.join(root, '.demo-data');
if (process.argv.includes('--fresh')) {
  fs.rmSync(dir, { recursive: true, force: true });
}
env.TT_DATA_DIR = dir;
spawn(exe, [], { env, detached: true, stdio: 'ignore' }).unref();
console.log('Tallyo demo started (it runs next to your real Tallyo; the tray icon says "Tallyo (demo)").');
