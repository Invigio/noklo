// Extreme responsiveness test: launches the real app (WebView2 / Tauri), drives it through the Chrome DevTools
// Protocol with real mouse and keyboard input as fast as it accepts it, and fails on hangs, errors or a UI that
// ends up out of sync with what was clicked last.
//
// usage: node tests/stress/stress.mjs [--exe <path>] [--heavy] [--quick] [--keep]
//   --exe    app to test (default: src-tauri/target/release/tallyo.exe)
//   --heavy  also feed ~50k synthetic usage rows (tests/stress/gen-heavy-logs.mjs) through CLAUDE_CONFIG_DIR
//   --quick  fewer iterations per scenario
//   --keep   leave the app running at the end
//   --only   run only the scenarios whose name matches this regex, e.g. --only "period|chaos"
// Windows only (WebView2 remote debugging). The app runs with its own temporary data folder and WebView2
// profile and with notifications off, so a Tallyo you have open and your settings are not touched.
import { spawn, execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const args = process.argv.slice(2);
const flag = k => args.includes('--' + k);
const val = (k, d) => { const i = args.indexOf('--' + k); return i >= 0 ? args[i + 1] : d; };
const EXE = path.resolve(val('exe', path.join(ROOT, 'src-tauri/target/release/tallyo.exe')));
const QUICK = flag('quick'), N = n => QUICK ? Math.ceil(n / 4) : n;
const PORT = 9300 + Math.floor(Math.random() * 500);
const sleep = ms => new Promise(r => setTimeout(r, ms));

// Limits for a pass. "ack" = how long the app takes to accept one real click or key press (main thread busy = slow).
// "visible" = from the click to the first frame that shows its result (what you feel as lag).
const LIMITS = { ackP95: 60, ackMax: 250, ackOnce: 120, eventMax: 250, gapMax: 400, visP95: 100, visMax: 300 };

// ---------------------------------------------------------------- launch
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'tt-stress-'));
// Own data folder and own WebView2 profile: runs next to a Tallyo you have open, without touching it.
const env = { ...process.env, TT_DATA_DIR: path.join(tmp, 'data'), WEBVIEW2_USER_DATA_FOLDER: path.join(tmp, 'webview'), TT_NO_NOTIFY: '1', WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}` };
if (flag('heavy')) {
  const out = execFileSync(process.execPath, [path.join(ROOT, 'tests/stress/gen-heavy-logs.mjs'), path.join(tmp, 'claude')]).toString();
  console.log('heavy data:', out.trim());
  env.CLAUDE_CONFIG_DIR = path.join(tmp, 'claude');
}
if (!fs.existsSync(EXE)) { console.error('missing app: ' + EXE + ' (cargo build --release --manifest-path src-tauri/Cargo.toml)'); process.exit(2); }
const app = spawn(EXE, [], { env, stdio: 'ignore' });
let appExited = false;
app.on('exit', () => { appExited = true; });

async function pageWs() {
  for (let i = 0; i < 120; i++) {
    if (appExited) throw new Error('the app exited at start (a build from before 2026-12-02 hands over to a running Tallyo: close it)');
    try {
      const list = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json();
      const p = list.find(x => x.type === 'page' && /tauri\.localhost|localhost/.test(x.url));
      if (p) return p.webSocketDebuggerUrl;
    } catch { }
    await sleep(250);
  }
  throw new Error('no DevTools endpoint: the app did not start with remote debugging');
}

// ---------------------------------------------------------------- CDP
let ws, seq = 0;
const pending = new Map(), consoleErrors = [];
function cdp(method, params = {}) {
  const id = ++seq;
  ws.send(JSON.stringify({ id, method, params }));
  return new Promise((res, rej) => pending.set(id, { res, rej, method }));
}
async function js(expr) {
  const r = await cdp('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error('page: ' + (r.exceptionDetails.exception?.description || r.exceptionDetails.text));
  return r.result.value;
}
async function connect() {
  ws = new WebSocket(await pageWs());
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
  ws.onmessage = m => {
    const d = JSON.parse(m.data);
    if (d.id && pending.has(d.id)) { const p = pending.get(d.id); pending.delete(d.id); d.error ? p.rej(new Error(p.method + ': ' + d.error.message)) : p.res(d.result); }
    if (d.method === 'Runtime.exceptionThrown') consoleErrors.push(d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text);
    if (d.method === 'Runtime.consoleAPICalled' && d.params.type === 'error') consoleErrors.push(d.params.args.map(a => a.value ?? a.description).join(' '));
  };
  await cdp('Runtime.enable');
  await cdp('Page.enable');
}

// ---------------------------------------------------------------- input (real events, timed)
const acks = [];
async function timed(p) { const t = performance.now(); await p; acks.push(performance.now() - t); }
async function clickAt(x, y) {
  await timed(cdp('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 }));
  await timed(cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 }));
}
// A human click: the mouse moves a few pixels while the button is down (this used to start a link drag
// or a text selection, and the click was lost).
async function humanClickAt(x, y) {
  await timed(cdp('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', buttons: 1, clickCount: 1 }));
  for (const [dx, dy] of [[2, 1], [5, 3], [9, 5]]) await timed(cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: x + dx, y: y + dy, button: 'left', buttons: 1 }));
  await timed(cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x: x + 9, y: y + 5, button: 'left', buttons: 0, clickCount: 1 }));
}
// Drag with the mouse from one point to another in small steps, like a hand does.
async function dragFromTo(a, b, { release = true, steps = 12 } = {}) {
  await timed(cdp('Input.dispatchMouseEvent', { type: 'mousePressed', x: a.x, y: a.y, button: 'left', buttons: 1, clickCount: 1 }));
  for (let i = 1; i <= steps; i++) {
    const k = i / steps;
    await timed(cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: a.x + (b.x - a.x) * k, y: a.y + (b.y - a.y) * k, button: 'left', buttons: 1 }));
  }
  if (release) await timed(cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x: b.x, y: b.y, button: 'left', buttons: 0, clickCount: 1 }));
}
const rowAt = (filter, n = 0) => js(`(() => { const rows = [...document.querySelectorAll('#projList .proj-row')].filter(r => ${filter});
  const r = rows[${n} % Math.max(1, rows.length)]; if (!r) return null; r.scrollIntoView({ block: 'nearest' }); const b = r.querySelector('a.proj').getBoundingClientRect();
  return { x: b.x + b.width / 2, y: b.y + b.height / 2, name: r.dataset.name, n: rows.length }; })()`);
const groupsNow = () => js(`JSON.stringify(state.data.settings.projectGroups || [])`).then(JSON.parse);
// Centre of the first visible element matching `sel` (optionally the n-th), or null.
async function centre(sel, n = 0) {
  return js(`(() => { const els = [...document.querySelectorAll(${JSON.stringify(sel)})].filter(e => e.offsetParent !== null && !e.disabled);
    const e = els[${n} % Math.max(1, els.length)]; if (!e) return null; e.scrollIntoView({ block: 'nearest' });
    const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, n: els.length }; })()`);
}
// A selector with nothing to click is reported once per scenario with what the screen showed.
const misses = new Map();
async function click(sel, n = 0) {
  const c = await centre(sel, n);
  if (c) await clickAt(c.x, c.y);
  else if (!misses.has(sel)) misses.set(sel, await js(`JSON.stringify({ view: state.view, hash: location.hash, periodsHidden: $('periods').hidden, curHidden: $('curSwitch').hidden, w: innerWidth, h: innerHeight })`));
  return c;
}
const KEYCODES = { '1': 49, '2': 50, '3': 51, '4': 52, '5': 53, '6': 54 };
async function key(k, alt) {
  const base = { key: k, code: 'Digit' + k, windowsVirtualKeyCode: KEYCODES[k], modifiers: alt ? 1 : 0 };
  await timed(cdp('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...base }));
  await timed(cdp('Input.dispatchKeyEvent', { type: 'keyUp', ...base }));
}
const rand = n => Math.floor(Math.random() * n);
// Click, then time until `cond` (page expression) holds in a frame, counted from the moment the page got the click.
const visible = [], lost = [];
async function clickSee(sel, n, cond, human = false) {
  const c = await centre(sel, n); if (!c) return;
  // the watcher runs before the click, so the time it reports is the first frame showing the result,
  // counted from the button press (not from when this script got around to asking)
  await js(`(() => { const start = performance.now(); window.__w = new Promise(res => { const f = () => { let ok = false; try { ok = (${cond}); } catch {}
    const t0 = window.__m.lastDown; if (ok && t0 >= start) res(performance.now() - t0); else if (performance.now() - start > 2500) res(-1); else requestAnimationFrame(f); }; requestAnimationFrame(f); }); })()`);
  await (human ? humanClickAt(c.x - 9, c.y - 5) : clickAt(c.x, c.y));
  const ms = await js('window.__w');
  if (ms < 0) { lost.push(sel); return; }
  visible.push(ms);
}

// ---------------------------------------------------------------- in-page probes
const PROBE = `(() => {
  if (window.__m) return;
  const m = window.__m = { errors: [], longTasks: [], events: [], gaps: [], lastDown: 0 };
  for (const ev of ['pointerdown', 'keydown']) addEventListener(ev, () => { m.lastDown = performance.now(); }, true);
  addEventListener('error', e => m.errors.push(String(e.message)));
  addEventListener('unhandledrejection', e => m.errors.push('unhandled: ' + String(e.reason && (e.reason.message || e.reason))));
  try { new PerformanceObserver(l => { for (const e of l.getEntries()) m.longTasks.push(e.duration); }).observe({ type: 'longtask' }); } catch {}
  try { new PerformanceObserver(l => { for (const e of l.getEntries()) if (/click|pointer|mouse|key/.test(e.name)) m.events.push(e.duration); }).observe({ type: 'event', durationThreshold: 16 }); } catch {}
  let last = performance.now();
  const f = t => { const g = t - last; last = t; if (g > 50 && !document.hidden) m.gaps.push(g); requestAnimationFrame(f); };
  requestAnimationFrame(f);
})()`;
const takeProbe = () => js(`(() => { const m = window.__m;
  return { errors: m.errors.splice(0), longTasks: m.longTasks.splice(0), events: m.events.splice(0), gaps: m.gaps.splice(0) }; })()`);

// What the screen says vs. what the app state says.
const CONSISTENCY = `(async () => {
  const bad = [];
  await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
  const view = state.view;
  const shown = [...document.querySelectorAll('.view')].filter(v => !v.hidden).map(v => v.id);
  if (!document.querySelector('.view:not([hidden])')) bad.push('no view visible');
  if (shown.length !== 1) bad.push('visible views: ' + shown.join(','));
  if (shown[0] !== 'view-' + view) bad.push('state says ' + view + ' but showing ' + shown[0]);
  const cur = document.querySelector('.nav a[aria-current="page"]');
  if (VIEWS.includes(view) && cur?.dataset.view !== view) bad.push('nav highlight ' + cur?.dataset.view + ' != ' + view);
  const sel = [...document.querySelectorAll('#periods button[aria-selected="true"]')].map(b => b.dataset.p);
  if (sel.length !== 1 || sel[0] !== state.period) bad.push('period buttons ' + sel + ' != state ' + state.period);
  if (localStorage.period && localStorage.period !== state.period) bad.push('saved period ' + localStorage.period + ' != ' + state.period);
  if (!$('periods').hidden) {
    const on = document.querySelector('#periods [aria-selected="true"]'), th = $('thumb');
    if (on && Math.abs(parseFloat(th.style.width) - on.offsetWidth) > 1) bad.push('period thumb width out of sync');
  }
  const back = (await tt.getState()).settings, front = state.data.settings;
  for (const k of ['language', 'theme', 'currency', 'autoCurrency', 'closeAction', 'alerts', 'renewAlerts', 'dailyBudget', 'projectGroups', 'keepHistory', 'useItAlerts', 'spikeAlerts', 'weeklySummary', 'statusAlerts', 'trayRing', 'alertAt', 'plans', 'planCurrencies', 'limitsOff', 'notes', 'touchBar', 'touchBarItems', 'touchBarLeft', 'touchBarPeriod', 'touchBarHiddenTools', 'trayText', 'notchBar', 'notchItems', 'notchLeft', 'notchPeriod', 'notchHiddenTools', 'miniItems', 'miniHiddenTools', 'contextAlerts', 'contextAlertAt', 'profiles', 'tourDone', 'seenVersion'])
    if (JSON.stringify(back[k]) !== JSON.stringify(front[k])) bad.push('setting ' + k + ': screen ' + JSON.stringify(front[k]) + ' / saved ' + JSON.stringify(back[k]));
  for (const seg of document.querySelectorAll('.seg[data-setting]')) {
    const on = [...seg.querySelectorAll('button[aria-pressed="true"]')].map(b => b.dataset.v);
    if (state.view === 'settings' && (on.length !== 1 || on[0] !== String(front[seg.dataset.setting]))) bad.push('seg ' + seg.dataset.setting + ' shows ' + on + ' != ' + front[seg.dataset.setting]);
  }
  if (state.view === 'projects' && !$('projDetail').hidden) {
    const per = periodFor('pr'), on = [...document.querySelectorAll('#pr-ledger tr.on')].map(r => r.dataset.p);
    if (on.length !== 1 || on[0] !== per) bad.push('project ledger shows ' + on + ' != ' + per);
    if ($('pr-lead').textContent !== (per === 'custom' ? customText() : t('lead.' + per))) bad.push('project lead does not match period ' + per);
    if (!$('periods').hidden) bad.push('period switch shown in Projects');
    if (document.querySelectorAll('#projList .proj.on').length > 1) bad.push('more than one project highlighted');
    if (isGroup(state.project) && $('grpBar').hidden) bad.push('folder picked but folder bar hidden');
    const tops = [...document.querySelectorAll('#projList > .proj-row:not(.child) .pn')].map(e => e.textContent);
    if (new Set(tops).size !== tops.length) bad.push('a project or folder listed twice');
    for (const g of state.data.settings.projectGroups || []) for (const m of g.members)
      if ([...document.querySelectorAll('#projList > .proj-row:not(.child) .proj:not(.grp) .pn')].some(e => e.textContent === m)) bad.push('project ' + m + ' shown outside its folder');
  }
  // the bars add up to the period's total (no row counted twice or left out by the grouping)
  for (const p of ['ov', 'pr']) {
    const el = $(p + '-chart');
    if (!el._tot || el.offsetParent === null || !el.querySelector('svg')) continue;
    const g = range(periodFor(p), minTs), tot = summarize(g.from, g.to, p === 'pr' ? state.project : null).total;
    const want = state.metric === 'cost' ? tot.cost : tot.tokens, got = el._tot.reduce((a, v) => a + v, 0);
    if (Math.abs(got - want) > Math.max(1e-6, want * 1e-9)) bad.push(p + ' chart bars add up to ' + got + ' but the period total is ' + want);
    if ($(p + '-chartTitle').textContent !== t('chart.' + el._unit)) bad.push(p + ' chart title does not match its grouping');
  }
  const theme = document.documentElement.dataset.theme, want = front.theme === 'system' ? null : front.theme;
  if (want && theme !== want) bad.push('theme on screen ' + theme + ' != ' + want);
  return bad;
})()`;

// ---------------------------------------------------------------- scenarios
const results = [];
const pct = (a, p) => { if (!a.length) return 0; const s = [...a].sort((x, y) => x - y); return s[Math.min(s.length - 1, Math.floor(s.length * p))]; };
const ONLY = val('only') && new RegExp(val('only'), 'i');
async function scenario(name, fn, opts = {}) {
  if (ONLY && !ONLY.test(name)) return;
  acks.length = 0; visible.length = 0; lost.length = 0; consoleErrors.length = 0; misses.clear();
  await takeProbe();
  const t0 = performance.now();
  let failure = null;
  try { await fn(); } catch (e) { failure = String(e.message || e); }
  const ms = performance.now() - t0;
  await sleep(900); // let saves and redraws settle
  const pr = await takeProbe();
  let incons = [];
  try { incons = await js(CONSISTENCY); } catch (e) { incons = ['check failed: ' + e.message]; }
  const r = {
    name, inputs: acks.length, ms: Math.round(ms),
    ackP50: +pct(acks, .5).toFixed(1), ackP95: +pct(acks, .95).toFixed(1), ackMax: +Math.max(0, ...acks).toFixed(1),
    visP50: Math.round(pct(visible, .5)), visP95: Math.round(pct(visible, .95)), visMax: Math.round(Math.max(0, ...visible)),
    slowEvents: pr.events.length, eventMax: Math.max(0, ...pr.events),
    longTasks: pr.longTasks.length, longMax: Math.round(Math.max(0, ...pr.longTasks)), gapMax: Math.round(Math.max(0, ...pr.gaps)),
    errors: [...pr.errors, ...consoleErrors], incons, failure,
  };
  if (lost.length) r.failure = (r.failure ? r.failure + '; ' : '') + `${lost.length} clicks had no effect, e.g. ${lost[0]}`;
  if (!acks.length && !/final walk/.test(name)) r.failure = (failure ? failure + '; ' : '') + 'no input reached the app: ' + [...misses].map(([k, v]) => k + ' ' + v).join(' | ');
  // Few inputs (one-off actions like making a folder): each must still feel instant (<= 120 ms); many inputs: p95.
  const ackOk = acks.length >= 40 && !opts.once ? r.ackP95 <= (opts.ackP95 || LIMITS.ackP95) && r.ackMax <= LIMITS.ackMax : r.ackMax <= (opts.ackOnce || LIMITS.ackOnce);
  r.pass = !r.failure && !r.errors.length && !incons.length && ackOk && r.visP95 <= LIMITS.visP95 && r.visMax <= LIMITS.visMax && r.eventMax <= LIMITS.eventMax && r.gapMax <= LIMITS.gapMax;
  results.push(r);
  console.log(`${r.pass ? 'PASS' : 'FAIL'}  ${name.padEnd(26)} ${String(r.inputs).padStart(5)} inputs  ack p95 ${r.ackP95} / max ${r.ackMax} ms${visible.length ? `  visible p50 ${r.visP50} / p95 ${r.visP95} / max ${r.visMax} ms` : ''}  slow events ${r.slowEvents} (max ${r.eventMax})  long tasks ${r.longTasks} (max ${r.longMax})  worst frame ${r.gapMax} ms`);
  for (const x of [...r.errors, ...incons, ...(r.failure ? [r.failure] : [])].slice(0, 8)) console.log('      - ' + x);
}
const goto = async v => { await js(`typeof go === 'function' ? go('#${v}') : (location.hash = '#${v}')`); await sleep(150); };

async function main() {
  await connect();
  for (let i = 0; i < 200 && !(await js('!!(window.state && state.data)').catch(() => false)); i++) await sleep(100);
  await js(PROBE);
  const rows = await js('state.allRows.length');
  console.log(`app: ${EXE}\nrows on screen: ${rows}${flag('heavy') ? ' (heavy)' : ''}\n`);
  await goto('overview');

  // One click at a time, each waited for: how fast does a click show up on screen?
  await scenario('period click -> visible', async () => {
    for (let i = 0; i < N(60); i++) {
      const cur = await js('state.period'), p = ['today', 'yesterday', 'week', 'month', 'year', 'all'].filter(x => x !== cur)[rand(5)];
      await clickSee(`#periods button[data-p="${p}"]`, 0, `document.querySelector('#periods [aria-selected="true"]')?.dataset.p === '${p}' && $('ov-lead').textContent === t('lead.${p}')`);
    }
  });
  await scenario('view click -> visible', async () => {
    for (let i = 0; i < N(60); i++) {
      const cur = await js('state.view'), v = ['overview', 'limits', 'sessions', 'prices', 'settings'].filter(x => x !== cur)[rand(4)];
      await clickSee(`.nav a[data-view="${v}"]`, 0, `!$('view-${v}').hidden && $('pageTitle').textContent === t('nav.${v}')`);
    }
  });
  await scenario('human clicks (mouse moves) on the menu', async () => {
    for (let i = 0; i < N(60); i++) {
      const cur = await js('state.view'), v = ['overview', 'limits', 'sessions', 'prices', 'settings'].filter(x => x !== cur)[rand(4)];
      await clickSee(`.nav a[data-view="${v}"]`, 0, `!$('view-${v}').hidden && $('pageTitle').textContent === t('nav.${v}')`, true);
    }
  });
  await goto('overview');
  await scenario('human clicks (mouse moves) on periods', async () => {
    for (let i = 0; i < N(60); i++) {
      const cur = await js('state.period'), p = ['today', 'yesterday', 'week', 'month', 'year', 'all'].filter(x => x !== cur)[rand(5)];
      await clickSee(`#periods button[data-p="${p}"]`, 0, `state.period === '${p}' && document.querySelector('#periods [aria-selected="true"]')?.dataset.p === '${p}'`, true);
    }
    const sel = await js('getSelection().toString().length'); if (sel) throw new Error('text got selected by clicking: ' + sel + ' chars');
  });
  // Clicking a period row must not move the rows: the next click has to land where the user aims.
  const rowsStayPut = async (table, n) => {
    const shifts = [];
    for (let i = 0; i < n; i++) {
      const k = rand(6), sel = `${table} tr[data-p]`;
      const before = await js(`(() => { const r = document.querySelectorAll('${sel}')[${k}]; r.scrollIntoView({ block: 'nearest' }); const b = r.getBoundingClientRect(); return { top: b.top, x: b.x + b.width / 2, y: b.y + b.height / 2 }; })()`);
      await humanClickAt(before.x - 9, before.y - 5);
      await sleep(80);
      const after = await js(`document.querySelectorAll('${sel}')[${k}].getBoundingClientRect().top`);
      if (Math.abs(after - before.top) > 1) shifts.push(Math.round(after - before.top));
    }
    if (shifts.length) throw new Error(`period rows moved under the pointer ${shifts.length}x (by ${shifts.slice(0, 6).join(', ')} px)`);
  };
  await goto('projects');
  await scenario('project period rows stay in place', () => rowsStayPut('#pr-ledger', N(60)));
  await goto('overview');
  await scenario('overview period rows stay in place', () => rowsStayPut('#ov-ledger', N(60)));
  await goto('settings');
  await scenario('setting click -> visible', async () => {
    for (let i = 0; i < N(60); i++) {
      const seg = ['theme', 'closeAction'][rand(2)];
      const cur = await js(`String(state.data.settings.${seg})`), opts = await js(`[...document.querySelectorAll('.seg[data-setting="${seg}"] button')].map(b => b.dataset.v)`);
      const v = opts.filter(x => x !== cur)[rand(opts.length - 1)];
      await clickSee(`.seg[data-setting="${seg}"] button[data-v="${v}"]`, 0, `document.querySelector('.seg[data-setting="${seg}"] button[data-v="${v}"]').getAttribute('aria-pressed') === 'true'`);
    }
  });
  await goto('overview');

  await scenario('period spam (mouse)', async () => {
    for (let i = 0; i < N(300); i++) await click('#periods button', rand(6));
  });
  await scenario('period spam (keys 1-6)', async () => {
    for (let i = 0; i < N(300); i++) await key(String(1 + rand(6)));
  });
  await scenario('view spam (side menu)', async () => {
    for (let i = 0; i < N(300); i++) await click('.nav a:not([hidden])', rand(6));
  });
  await scenario('view spam (Alt+1..6)', async () => {
    for (let i = 0; i < N(300); i++) await key(String(1 + rand(6)), true);
  });
  await scenario('view + period interleaved', async () => {
    for (let i = 0; i < N(300); i++) await (i % 2 ? click('#periods button', rand(6)) : click('.nav a:not([hidden])', rand(6)));
  });
  await goto('overview');
  await scenario('currency spam (top bar list)', async () => {
    for (let i = 0; i < N(75); i++) { await click('#curSwitch'); await click('#picker [data-id]', rand(8)); }
  });
  await scenario('metric + sort spam', async () => {
    for (let i = 0; i < N(200); i++) await (i % 3 ? click('#ov-metric button', rand(2)) : click('#ov-models th[data-sort]', rand(8)));
  });
  await goto('settings');
  await scenario('settings spam (segments)', async () => {
    for (let i = 0; i < N(200); i++) await click('.seg[data-setting] button', rand(12));
  });
  await scenario('languages: every one, and back', async () => {
    const ids = await js(`LANGS.map(l => l[0])`);
    for (const id of [...ids, 'auto']) {
      await click('#langBtn'); await click(`#picker [data-id="${id}"]`); await sleep(120);
      const r = await js(`({ lang, html: document.documentElement.lang, title: $('pageTitle').textContent, want: (I18N[lang]['nav.settings'] || I18N.en['nav.settings']), saved: state.data.settings.language })`);
      const expect = id === 'auto' ? await js('systemLang()') : id;
      if (r.lang !== expect || r.html !== expect || r.title !== r.want || r.saved !== id) throw new Error(id + ': ' + JSON.stringify(r));
      const missing = await js(`[...document.querySelectorAll('[data-i18n]')].filter(e => !e.textContent.trim()).map(e => e.dataset.i18n).slice(0, 3)`);
      if (missing.length) throw new Error(id + ': empty texts ' + missing);
    }
  }, { once: true, ackOnce: 200 }); // a one-off action that redraws everything; the first switch to Chinese, Japanese
  // or Korean also makes the browser load the system fonts for those scripts (~80 ms, measured), once per run
  await scenario('currencies: list with favourites', async () => {
    for (let i = 0; i < N(30); i++) {
      if (i % 10 === 0) {
        await goto(i % 20 ? 'settings' : 'overview'); // the top-bar list lives on Overview, the other in Settings → General
        if (i % 20) await click('.set-tab[data-tab="general"]');
      }
      const btn = (await js('state.view')) === 'settings' ? '#curBtn' : '#curSwitch';
      await click(btn);
      if (await js(`$('picker').hidden`)) await click(btn);
      if (rand(3)) await click('#picker [data-star]', rand(30)); // star: the list stays open
      if (rand(2) && await js(`!$('picker').hidden`)) await click('#picker [data-id]', rand(30));
      else await js(`closePicker()`);
    }
    await sleep(200);
    await goto('overview');
    await click('#curSwitch');
    const r = await js(`({ cur: currency(), favs: favCurrencies(), open: !$('picker').hidden, top: [...$('picker').querySelectorAll('[data-star].on')].map(s => s.dataset.star),
      checked: $('picker').querySelector('[aria-checked="true"][data-id]')?.dataset.id, btn: $('curSwitch').textContent })`);
    await js(`closePicker()`);
    if (!r.open) throw new Error('top-bar currency list did not open');
    if (JSON.stringify(r.top) !== JSON.stringify(r.favs)) throw new Error('starred rows ' + r.top + ' != favourites ' + r.favs);
    if (r.checked !== r.cur) throw new Error('list marks ' + r.checked + ' but the currency is ' + r.cur);
    if (!r.btn.includes(r.cur) && !r.btn.includes(await js('curSymbol(currency())'))) throw new Error('top bar shows ' + r.btn);
  });
  await goto('settings');
  await scenario('settings tabs & currency regions', async () => {
    for (const tab of ['currency', 'tools', 'alerts', 'data', 'integrations', 'general']) {
      await click(`.set-tab[data-tab="${tab}"]`);
      const shown = await js(`!$('set-pane-${tab}').hidden`);
      if (!shown) throw new Error('settings tab did not open: ' + tab);
    }
    await js(`$('setSearch').value = 'MCP'; $('setSearch').dispatchEvent(new Event('input'));`);
    const found = await js(`!$('set-pane-integrations').hidden && $('set-pane-general').hidden`);
    await js(`$('setSearch').value = ''; $('setSearch').dispatchEvent(new Event('input'));`);
    const restored = await js(`!$('set-pane-general').hidden && $('set-pane-integrations').hidden`);
    if (!found || !restored) throw new Error('settings search failed: ' + JSON.stringify({ found, restored }));
    await click('.set-tab[data-tab="currency"]');
    for (const reg of ['lang', '150', '019', '142', '145', '002', '009', 'all']) {
      await click(`#curBrowserRegions [data-cb-reg="${reg}"]`);
      const cnt = await js(`document.querySelectorAll('#curBrowserGrid .cur-tile').length`);
      if (!cnt) throw new Error('empty currency region: ' + reg);
    }
  }, { once: true, ackOnce: 200 });
  await click('.set-tab[data-tab="alerts"]');
  await scenario('settings spam (switches)', async () => {
    for (let i = 0; i < N(120); i++) await click(i % 2 ? '#setAlerts' : '#setRenew');
  });
  await click('.set-tab[data-tab="currency"]');
  await scenario('budget typing', async () => {
    for (let i = 0; i < N(40); i++) {
      await click('#setDaily');
      await js(`(() => { const e = $('setDaily'); e.value = ${1 + rand(500)}; e.dispatchEvent(new Event('change')); })()`);
    }
  });
  await goto('projects');
  await scenario('projects: folders + own period', async () => {
    for (let i = 0; i < N(60); i++) {
      const a = await click('.proj-act', rand(30));
      if (a && !(await js(`$('projMenu').hidden`))) {
        if (rand(2) && await js(`!!document.querySelector('#projMenu button[data-g]')`)) await click('#projMenu button[data-g]', rand(5));
        else {
          await click('#projMenu input');
          await timed(cdp('Input.insertText', { text: 'Folder ' + rand(3) }));
          await timed(cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, text: '\r' }));
          await timed(cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13 }));
        }
      }
      await click('.proj-tg', rand(5));
      await click('#projList a.proj', rand(30));
      await click('#pr-ledger tr[data-p]', rand(6));
      if (i % 7 === 0) await click('#periods button', rand(6));
      if (i % 11 === 0 && await js(`!$('grpBar').hidden`)) await click('[data-gact="ungroup"]');
    }
  });
  await scenario('projects: rename folder', async () => {
    const g = await js(`(state.data.settings.projectGroups[0] || {}).name || null`);
    if (!g) { await click('.proj-act'); await click('#projMenu input'); await cdp('Input.insertText', { text: 'Rename me' }); await cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, text: '\r' }); await sleep(200); }
    await click('#projList a.proj.grp');
    await click('[data-gact="rename"]');
    await js(`$('grpBar').querySelector('input').select()`);
    await timed(cdp('Input.insertText', { text: 'Renamed ż' }));
    await timed(cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, text: '\r' }));
    await sleep(300);
    const ok = await js(`state.project === G + 'Renamed ż' && (state.data.settings.projectGroups || []).some(g => g.name === 'Renamed ż') && $('pageTitle').textContent === 'Renamed ż'`);
    if (!ok) throw new Error('rename did not apply: ' + await js(`JSON.stringify({ p: state.project, g: state.data.settings.projectGroups, title: $('pageTitle').textContent })`));
  });
  await goto('projects');
  await scenario('drag: project onto project makes a named folder', async () => {
    await js(`saveSettings({ projectGroups: [] }); setPeriod('all')`); await sleep(300);
    const a = await rowAt(`r.dataset.kind === 'p' && r.dataset.name`, 0), b = await rowAt(`r.dataset.kind === 'p' && r.dataset.name`, 1);
    if (!a || !b || a.name === b.name) throw new Error('need two projects');
    await dragFromTo(a, b); await sleep(300);
    const g = await groupsNow();
    if (g.length !== 1 || !g[0].members.includes(a.name) || !g[0].members.includes(b.name)) throw new Error('no folder with both: ' + JSON.stringify(g));
    if (!(await js(`document.activeElement?.matches('input.grp-name') || false`))) throw new Error('name field not open after the drop');
    await timed(cdp('Input.insertText', { text: 'Mój folder' }));
    await timed(cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, text: '\r' }));
    await sleep(300);
    const g2 = await groupsNow();
    if (g2[0]?.name !== 'Mój folder') throw new Error('folder not renamed: ' + JSON.stringify(g2));
    if (!(await js(`state.project === G + 'Mój folder'`))) throw new Error('new folder not selected');
  });
  await scenario('drag: project onto folder adds it, Undo removes it', async () => {
    const c = await rowAt(`r.dataset.kind === 'p' && !r.dataset.in && r.dataset.name`, 0), f = await rowAt(`r.dataset.kind === 'g'`, 0);
    if (!c || !f) throw new Error('need a project and a folder');
    await dragFromTo(c, f); await sleep(300);
    if (!(await groupsNow())[0].members.includes(c.name)) throw new Error('not added to the folder');
    await click('#toast button'); await sleep(300);
    if ((await groupsNow())[0].members.includes(c.name)) throw new Error('undo did not take it out');
  });
  await scenario('drag: out of the folder, Esc cancels', async () => {
    const k = await rowAt(`!!r.dataset.in`, 0); if (!k) throw new Error('folder not open');
    // Esc in the middle of a drag: nothing changes
    const before = JSON.stringify(await groupsNow());
    await dragFromTo(k, { x: k.x, y: k.y + 120 }, { release: false });
    await timed(cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 }));
    await timed(cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x: k.x, y: k.y + 120, button: 'left', buttons: 0, clickCount: 1 }));
    await sleep(200);
    if (JSON.stringify(await groupsNow()) !== before) throw new Error('Esc did not cancel');
    // drag it onto the "take out" area that shows up at the top of the list
    await timed(cdp('Input.dispatchMouseEvent', { type: 'mousePressed', x: k.x, y: k.y, button: 'left', buttons: 1, clickCount: 1 }));
    await timed(cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: k.x + 20, y: k.y + 10, button: 'left', buttons: 1 }));
    const out = await js(`(() => { const o = $('projOut'); if (o.hidden) return null; const b = o.getBoundingClientRect(); return { x: b.x + b.width / 2, y: b.y + b.height / 2 }; })()`);
    if (!out) throw new Error('take-out area not shown');
    const moved = await js(`Math.round(document.querySelector('#projList .proj-row.lifted a.proj').getBoundingClientRect().top)`);
    if (Math.abs(moved - (k.y - 0)) > 60) throw new Error('rows moved when the drag started');
    for (let i = 1; i <= 8; i++) await timed(cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: k.x + 20 + (out.x - k.x - 20) * i / 8, y: k.y + 10 + (out.y - k.y - 10) * i / 8, button: 'left', buttons: 1 }));
    await timed(cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x: out.x, y: out.y, button: 'left', buttons: 0, clickCount: 1 }));
    await sleep(300);
    if ((await groupsNow()).some(g => g.members.includes(k.name))) throw new Error('still in a folder');
  });
  await scenario('drag spam (random drops)', async () => {
    for (let i = 0; i < N(80); i++) {
      const a = await rowAt(`r.dataset.kind === 'p'`, rand(30)), b = await rowAt(`true`, rand(30));
      if (a && b) await dragFromTo(a, b, { steps: 4 });
      if (i % 9 === 0) await click('#toast button');
      if (i % 13 === 0) await timed(cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, text: '\r' }));
    }
    await js(`document.activeElement?.blur?.()`);
  });
  await goto('overview');
  await scenario('chart grouping + compare spam', async () => {
    for (let i = 0; i < N(120); i++) {
      if (i % 6 === 0) await click('#periods button', rand(6));
      await (rand(3) ? click('#ov-tools [data-unit]', rand(5)) : click('#ov-tools [data-cmp]'));
      if (i % 5 === 0) await click('#ov-metric button', rand(2));
    }
  });
  await scenario('compare: outlines and note', async () => {
    await click('#periods button[data-p="week"]');
    if (!(await js('state.compare'))) await click('#ov-tools [data-cmp]');
    await sleep(200);
    if (await js(`$('ov-chart').querySelector('svg') && !$('ov-chart').querySelector('rect.prev')`)) throw new Error('no outlines of the period before');
    if (await js(`$('ov-cmpNote').hidden`)) throw new Error('no comparison note');
    await click('#periods button[data-p="all"]'); await sleep(150);
    if (!(await js(`$('ov-tools').querySelector('[data-cmp]').disabled`))) throw new Error('compare should be off for all time');
  });
  await scenario('your own range (from-to)', async () => {
    await click('#periods button[data-p="custom"]'); await sleep(150);
    if (await js(`$('rangeMenu').hidden`)) throw new Error('range panel did not open');
    // pick two days in the calendar: the first enabled day of the shown month, then the last one
    const days = await js(`[...document.querySelectorAll('#rangeMenu .cal-day:not(.out):not(:disabled)')].map(b => b.dataset.d)`);
    if (days.length < 2) throw new Error('calendar shows no days');
    await click(`#rangeMenu .cal-day[data-d="${days[days.length - 1]}"]`);
    await click(`#rangeMenu .cal-day[data-d="${days[0]}"]`); // picked backwards on purpose: it must swap them
    const draft = await js(`JSON.stringify($('rangeMenu')._draft)`);
    if (JSON.parse(draft).from !== days[0] || JSON.parse(draft).to !== days[days.length - 1]) throw new Error('calendar range wrong: ' + draft);
    await click('#rangeMenu [data-nav="-1"]'); await click('#rangeMenu [data-nav="1"]');
    await click('#rangeMenu [data-apply]'); await sleep(200);
    const r = await js(`(() => { const g = range('custom', minTs); let tok = 0; for (const r of state.data.rows) if (r[0] >= g.from && r[0] < g.to) tok += r.tok;
      return { per: state.period, lead: $('ov-lead').textContent, want: customText(), tok, shown: +document.querySelector('#ov-hero .num[data-k="ov-tok"]').dataset.v, open: !$('rangeMenu').hidden }; })()`);
    if (r.per !== 'custom' || r.lead !== r.want) throw new Error('range not applied: ' + JSON.stringify(r));
    if (r.tok !== r.shown) throw new Error(`range total ${r.shown} != rows in range ${r.tok}`);
    if (r.open) throw new Error('panel stayed open');
    for (const q of ['7', '30', '90', 'pm']) { await click('#periods button[data-p="custom"]'); await click(`#rangeMenu [data-q="${q}"]`); }
  });
  await goto('prices');
  await scenario('price history view', async () => {
    for (let i = 0; i < 60 && !(await js(`!!document.querySelector('#priceHist .hmodel:not(.hhead)')`)); i++) await sleep(100);
    const used = await js(`document.querySelectorAll('#priceHist .hmodel:not(.hhead)').length`);
    if (!used) throw new Error('no models in the price history');
    await click('#priceHist [data-hmode="all"]');
    const all = await js(`document.querySelectorAll('#priceHist .hmodel:not(.hhead)').length`);
    if (all < used) throw new Error(`all models (${all}) fewer than yours (${used})`);
    await click('#histSearch'); await timed(cdp('Input.insertText', { text: 'opus' }));
    const hits = await js(`[...document.querySelectorAll('#priceHist .hname b')].map(b => b.textContent.toLowerCase())`);
    if (!hits.length || hits.some(h => !h.includes('opus') && !h.includes('claude'))) throw new Error('search did not filter: ' + hits.slice(0, 5));
    await js(`state.histQuery = ''; state.histMode = 'used'; renderPriceHistory()`);
    for (let i = 0; i < N(40); i++) await click('#priceHist [data-hmode]', rand(2));
  });
  await goto('limits');
  await scenario('limits pins spam', async () => {
    if (!(await centre('.pin[data-pin]'))) { await click('.nav a[data-view="limits"]'); return; }
    for (let i = 0; i < N(120); i++) await click('.pin[data-pin]', rand(12));
  });
  await scenario('backend update storm', async () => {
    // 100 "data changed" events at once while the user keeps clicking
    await js(`(() => { for (let i = 0; i < 100; i++) load(); })()`);
    for (let i = 0; i < N(150); i++) await (i % 2 ? click('#periods button', rand(6)) : click('.nav a:not([hidden])', rand(6)));
    await js(`Promise.all(Array.from({ length: 30 }, () => load()))`);
  });
  await scenario('resize storm', async () => {
    for (let i = 0; i < N(60); i++) {
      await timed(cdp('Emulation.setDeviceMetricsOverride', { width: 760 + rand(900), height: 540 + rand(400), deviceScaleFactor: 0, mobile: false }));
      if (i % 3 === 0) await click('.nav a:not([hidden])', rand(6));
    }
    await cdp('Emulation.clearDeviceMetricsOverride');
  }, { ackP95: 80 }); // each step lays out the whole window and redraws the chart: a heavier kind of input
  await scenario('chaos (random clicks)', async () => {
    // everything clickable except what leaves the window or touches the system (mini window, close, dialogs, autostart)
    const SAFE = `button:not(#miniBtn):not(#helpBtn):not(#openWhatsNew):not(#openTour):not(#csvBtn):not(#pngBtn):not(#prReport):not(#openData):not(#fetchPrices):not(#slBtn):not(#syncPick):not(#syncOff):not(#archClear):not(#shortcutOff):not(#updCheck):not(#updInstall):not(#profAdd):not(#mcpCopy):not(#limitsRefresh):not([data-act]):not(.ord-grip):not(#toolsIssue):not([data-tool-login]), .nav a, tr[data-p], th[data-sort], .proj, input[type=checkbox]:not(#setAuto):not(#setNotch)`;
    for (let i = 0; i < N(800); i++) {
      if (i % 50 === 0) await goto(['overview', 'projects', 'limits', 'sessions', 'prices', 'settings'][rand(6)]);
      if (i % 37 === 0) await key(String(1 + rand(6)), rand(2) === 1);
      await click(SAFE, rand(400));
    }
  });
  // Leave the app tidy: every view must still render after all of the above.
  await scenario('final walk through all views', async () => {
    for (const v of ['overview', 'projects', 'limits', 'sessions', 'prices', 'settings']) {
      await goto(v);
      const html = await js(`$('view-${v}').innerText.trim().length`);
      if (!html) throw new Error('empty view ' + v);
    }
  });
}

let code = 1;
try {
  await main();
  const failed = results.filter(r => !r.pass);
  console.log(`\n${results.length - failed.length}/${results.length} scenarios passed` + (failed.length ? `; failed: ${failed.map(r => r.name).join(', ')}` : ''));
  const report = path.join(os.tmpdir(), 'tt-stress-report.json');
  fs.writeFileSync(report, JSON.stringify({ exe: EXE, heavy: flag('heavy'), limits: LIMITS, results }, null, 2));
  console.log('report: ' + report);
  code = failed.length ? 1 : 0;
} catch (e) {
  console.error('stress test crashed:', e);
} finally {
  try { ws?.close(); } catch { }
  if (!flag('keep')) {
    try { app.kill(); } catch { }
    try { execFileSync('taskkill', ['/PID', String(app.pid), '/T', '/F'], { stdio: 'ignore' }); } catch { }
    await sleep(500);
    try { fs.rmSync(tmp, { recursive: true, force: true }); } catch { } // test data folder and synthetic logs
  }
  process.exit(code);
}
