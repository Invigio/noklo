'use strict';
/* global I18N */
/* global tt: provided by electron/preload.js */
const $ = id => document.getElementById(id);
const DAY = 864e5;
const APPS = {
  antigravity: { name: 'Antigravity', color: 'var(--ag)' },
  claude: { name: 'Claude Code', color: 'var(--cl)' },
  codex: { name: 'Codex (ChatGPT)', color: 'var(--cx)' },
};
const PERIODS = ['today', 'yesterday', 'week', 'month', 'year', 'all'];
const VIEWS = ['overview', 'projects', 'limits', 'sessions', 'prices', 'settings'];
const MINI = !!window.__TT_MINI__ || new URLSearchParams(location.search).has('mini');

const state = {
  period: localStorage.period || 'today', metric: 'tokens', sort: 'cost', view: 'overview', project: null, projectQuery: '',
  sessionApp: 'all', data: null, rules: null,
};

// ---------------------------------------------------------------- i18n + formatting
let lang = 'en', T = I18N.en;
function t(key, vars) {
  let s = T[key] ?? I18N.en[key] ?? key;
  if (vars) for (const [k, v] of Object.entries(vars)) s = s.split('{' + k + '}').join(v);
  return s;
}
const locale = () => lang === 'pl' ? 'pl-PL' : 'en-US';
const plural = (n, forms) => {
  if (lang === 'en') return n === 1 ? forms[0] : forms[1];
  return n === 1 ? forms[0] : (n % 10 >= 2 && n % 10 <= 4 && (n % 100 < 10 || n % 100 >= 20)) ? forms[1] : forms[2];
};
const nf = (d) => new Intl.NumberFormat(locale(), { minimumFractionDigits: d, maximumFractionDigits: d });
function tokParts(n) {
  const u = T.units;
  if (n >= 1e9) return [nf(2).format(n / 1e9), u[2]];
  if (n >= 1e6) return [nf(n >= 1e8 ? 0 : n >= 1e7 ? 1 : 2).format(n / 1e6), u[1]];
  if (n >= 1e4) return [nf(0).format(n / 1e3), u[0]];
  return [nf(0).format(n), ''];
}
const fmtTok = n => tokParts(n).join(lang === 'en' ? '' : ' ').trim();
const fmtInt = n => nf(0).format(n);
const esc = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));

// Money is computed in USD and shown in the chosen currency.
const currency = () => {
  const c = state.data?.settings?.currency || 'USD';
  return c !== 'USD' && !state.data?.fx?.perUsd?.[c] ? 'USD' : c;
};
const toCur = usd => currency() === 'USD' ? usd : usd * state.data.fx.perUsd[currency()];
const moneyFmt = (v, d) => new Intl.NumberFormat(locale(), { style: 'currency', currency: currency(), minimumFractionDigits: d, maximumFractionDigits: d });
const fmtMoney = usd => { const v = toCur(usd); return moneyFmt(v, Math.abs(v) >= 1000 ? 0 : 2).format(v); };

// ---------------------------------------------------------------- tools: order + visibility
function toolOrder() {
  const ids = (state.data?.settings?.tools || []).map(x => x.id).filter(id => APPS[id]);
  for (const k of Object.keys(APPS)) if (!ids.includes(k)) ids.push(k);
  return ids;
}
const userHidden = id => (state.data?.settings?.tools || []).some(x => x.id === id && !x.visible);
// A tool counts as used when it has any usage or its limits answer (installed and signed in).
const isUsed = id => (state.usedApps || new Set()).has(id) || ['ok', 'busy', 'expired'].includes(state.data?.limits?.[id]?.status);
const appIds = () => toolOrder().filter(id => !userHidden(id) && isUsed(id));
const appList = () => appIds().map(id => [id, APPS[id]]);

// ---------------------------------------------------------------- dates (local time)
const sod = d => new Date(d.getFullYear(), d.getMonth(), d.getDate());
function range(period, minTs) {
  const now = new Date(), t0 = sod(now);
  switch (period) {
    case 'today': return { from: +t0, to: +t0 + DAY, unit: 'hour' };
    case 'yesterday': return { from: +t0 - DAY, to: +t0, unit: 'hour' };
    case 'week': { const s = new Date(t0); s.setDate(s.getDate() - (now.getDay() + 6) % 7); const e = new Date(s); e.setDate(e.getDate() + 7); return { from: +s, to: +e, unit: 'day' }; }
    case 'month': return { from: +new Date(now.getFullYear(), now.getMonth(), 1), to: +new Date(now.getFullYear(), now.getMonth() + 1, 1), unit: 'day' };
    case 'year': return { from: +new Date(now.getFullYear(), 0, 1), to: +new Date(now.getFullYear() + 1, 0, 1), unit: 'month' };
    default: { const s = sod(new Date(isFinite(minTs) && minTs ? minTs : +t0)), to = +t0 + DAY; return { from: +s, to, unit: (to - s) / DAY <= 62 ? 'day' : 'month' }; }
  }
}
const bstart = (ts, u) => { const d = new Date(ts); return u === 'hour' ? +new Date(d.getFullYear(), d.getMonth(), d.getDate(), d.getHours()) : u === 'day' ? +sod(d) : +new Date(d.getFullYear(), d.getMonth(), 1); };
const bnext = (ts, u) => { const d = new Date(ts); return u === 'hour' ? +new Date(d.getFullYear(), d.getMonth(), d.getDate(), d.getHours() + 1) : u === 'day' ? +new Date(d.getFullYear(), d.getMonth(), d.getDate() + 1) : +new Date(d.getFullYear(), d.getMonth() + 1, 1); };
function blabel(ts, u, long) {
  const d = new Date(ts);
  if (u === 'hour') return long ? `${d.getHours()}:00–${d.getHours() + 1}:00` : String(d.getHours());
  if (u === 'day') return long ? d.toLocaleDateString(locale(), { weekday: 'long', day: 'numeric', month: 'short' }) : String(d.getDate());
  return d.toLocaleDateString(locale(), long ? { month: 'long', year: 'numeric' } : { month: 'short' });
}
const whenText = ts => new Date(ts).toLocaleString(locale(), { weekday: 'short', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
function untilText(ts) {
  let m = Math.round((ts - Date.now()) / 60000);
  if (m <= 0) return t('limit.renewed');
  const d = Math.floor(m / 1440); m -= d * 1440; const h = Math.floor(m / 60); m -= h * 60;
  return t('in', { x: d ? `${d} ${t('unit.d')} ${h} ${t('unit.h')}` : h ? `${h} ${t('unit.h')} ${m} ${t('unit.min')}` : `${m} ${t('unit.min')}` });
}
function ago(ts) {
  const m = Math.round((Date.now() - ts) / 60000);
  if (m < 1) return t('ago.now');
  if (m < 60) return t('ago.min', { n: m });
  const h = Math.round(m / 60);
  if (h < 24) return t('ago.h', { n: h });
  return new Date(ts).toLocaleDateString(locale(), { day: 'numeric', month: 'short' });
}

// ---------------------------------------------------------------- cost + aggregation
const NO_PRICE = { in: 0, out: 0, cacheRead: 0, cacheWrite5m: 0, cacheWrite1h: 0, source: 'none' };
// Price of a model at a given hour: your own price applies to every date; otherwise the rate in force that day.
function priceOf(m, ts) {
  const cur = state.data.prices.models[m] || NO_PRICE;
  if (ts == null || cur.source === 'manual') return cur;
  const h = state.data.priceHistory || [];
  for (let i = h.length - 1; i >= 0; i--) if (h[i].from <= ts && h[i].models[m]) return h[i].models[m];
  return cur;
}
const blank = () => ({ in: 0, out: 0, cr: 0, cw: 0, reason: 0, calls: 0, tokens: 0, cost: 0 });
function add(a, r) { a.in += r[3]; a.out += r[4]; a.cr += r[5]; a.cw += r[6] + r[7]; a.reason += r[8]; a.calls += r[9]; a.tokens += r.tok; a.cost += r.cost; }
const inScope = (r, project) => project == null || (r[10] || '') === project;
function summarize(from, to, project) {
  const total = blank(), apps = {}, models = new Map();
  let saved = 0;
  for (const r of state.data.rows) {
    if (r[0] < from || r[0] >= to || !inScope(r, project)) continue;
    const p = priceOf(r[2], r[0]); saved += r[5] * Math.max(0, p.in - p.cacheRead) / 1e6;
    add(total, r); add(apps[r[1]] ||= blank(), r);
    const k = r[1] + '|' + r[2];
    let m = models.get(k); if (!m) models.set(k, m = { app: r[1], model: r[2], ...blank() });
    add(m, r);
  }
  const inAll = total.in + total.cr + total.cw;
  return { total, apps, models: [...models.values()], saved, hit: inAll ? total.cr / inAll * 100 : 0 };
}
let minTs = 0;
function prepare() {
  minTs = Infinity;
  // Only the tools that are in use and not hidden count anywhere in the UI.
  const vis = new Set(appIds());
  state.data.rows = state.allRows.filter(r => vis.has(r[1]));
  for (const r of state.data.rows) {
    const p = priceOf(r[2], r[0]);
    r.cost = (r[3] * p.in + r[4] * p.out + r[5] * p.cacheRead + r[6] * p.cacheWrite5m + r[7] * p.cacheWrite1h) / 1e6;
    r.tok = r[3] + r[4] + r[5] + r[6] + r[7];
    if (r[0] < minTs) minTs = r[0];
  }
}

// ---------------------------------------------------------------- motion
// Numbers are rendered as <span class="num" data-k data-v data-kind>. After each render they count from the
// value last shown under the same key to the new one. Bars and meters grow on explicit changes (animate=true).
const motionOn = () => !matchMedia('(prefers-reduced-motion: reduce)').matches;
const numCache = new Map();
const FMT = {
  cur: v => moneyFmt(v, Math.abs(v) >= 1000 ? 0 : 2).format(v),                // display-currency value
  curbig: v => { const p = moneyFmt(v, Math.abs(v) >= 1000 ? 0 : 2).formatToParts(v);
    const ci = p.findIndex(x => x.type === 'currency'), ni = p.findIndex(x => x.type === 'integer');
    const n = p.filter(x => x.type !== 'currency' && x.type !== 'literal').map(x => x.value).join(''), sym = esc(ci >= 0 ? p[ci].value : currency());
    return ci >= 0 && ci < ni ? `<small class="pre">${sym}</small>${n}` : `${n}<small>${sym}</small>`; },
  tok: v => fmtTok(v),
  tokbig: v => { const [n, u] = tokParts(v); return `${n}<small>${u}</small>`; },
  int: v => fmtInt(v),
  pct: v => nf(0).format(v) + '%',
};
// value in display units (money already converted to the chosen currency)
const num = (key, value, kind, tag = 'span', cls = '') => `<${tag} class="num ${cls}" data-k="${esc(key)}" data-v="${value}" data-kind="${kind}">${FMT[kind](value)}</${tag}>`;
const money = (key, usd) => num(key, toCur(usd), 'cur');
let tweens = [], tweenRaf = 0;
function runNumbers() {
  const now = performance.now(), on = motionOn(), dur = state.nextTween || 520;
  state.nextTween = 0;
  for (const el of document.querySelectorAll('.num[data-k]')) {
    const k = el.dataset.k, to = Number(el.dataset.v), kind = el.dataset.kind;
    const from = numCache.get(k);
    numCache.set(k, to);
    // A redraw in the middle of a count: keep counting on the new element instead of jumping to the end.
    const running = tweens.find(x => x.key === k);
    if (running) {
      running.el = el;
      if (running.to !== to) { running.from = running.cur ?? running.from; running.to = to; running.t0 = now; }
      el.innerHTML = FMT[kind](running.cur ?? running.from);
      continue;
    }
    if (!on || from == null || from === to || el.offsetParent === null) continue;
    el.innerHTML = FMT[kind](from);
    tweens = tweens.filter(x => x.el !== el);
    tweens.push({ el, key: k, from, to, kind, t0: now, dur });
  }
  if (tweens.length && !tweenRaf) tweenRaf = requestAnimationFrame(stepTweens);
}
function stepTweens(now) {
  tweens = tweens.filter(x => {
    if (!x.el.isConnected) return false;
    const k = Math.min(1, (now - x.t0) / x.dur), e = x.dur > 600 ? (k < .5 ? 4 * k * k * k : 1 - Math.pow(-2 * k + 2, 3) / 2) : 1 - Math.pow(1 - k, 3);
    x.cur = x.from + (x.to - x.from) * e;
    x.el.innerHTML = FMT[x.kind](x.cur);
    return k < 1;
  });
  tweenRaf = tweens.length ? requestAnimationFrame(stepTweens) : 0;
}
// Bars and meters carry data-k; after a render each one slides from the width it had before.
// Brand-new ones (first time on screen, or a newly opened view) grow from zero.
const widthCache = new Map();
function animateWidths(root, fromZero) {
  const on = motionOn(), moved = [];
  for (const el of root.querySelectorAll('[data-wk]')) {
    const k = el.dataset.wk, target = el.style.width, prev = widthCache.get(k) ?? (fromZero ? '0%' : null);
    widthCache.set(k, target);
    if (!on || prev == null || prev === target) continue;
    el.style.transition = 'none'; el.style.width = prev; moved.push([el, target]);
  }
  const rings = [];
  for (const el of root.querySelectorAll('[data-ok]')) {
    const k = el.dataset.ok, target = el.style.strokeDashoffset, prev = widthCache.get(k) ?? (fromZero ? el.dataset.full : null);
    widthCache.set(k, target);
    if (!on || prev == null || prev === target) continue;
    el.style.transition = 'none'; el.style.strokeDashoffset = prev; rings.push([el, target]);
  }
  if (!moved.length && !rings.length) return;
  void root.offsetWidth; // commit the start values
  for (const [el, target] of moved) { el.style.transition = ''; el.style.width = target; }
  for (const [el, target] of rings) { el.style.transition = ''; el.style.strokeDashoffset = target; }
}

// ---------------------------------------------------------------- shell: theme, language, nav
function applyPrefs() {
  const s = state.data?.settings || {};
  const want = s.language && s.language !== 'auto' ? s.language : (navigator.language || 'en').toLowerCase().startsWith('pl') ? 'pl' : 'en';
  lang = I18N[want] ? want : 'en'; T = I18N[lang];
  document.documentElement.lang = lang;
  const dark = s.theme === 'dark' || (s.theme !== 'light' && matchMedia('(prefers-color-scheme: dark)').matches);
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  document.documentElement.classList.toggle('no-motion', !motionOn());
  if (dark !== applyPrefs.dark) { applyPrefs.dark = dark; tt.setChrome?.(dark); }
  for (const el of document.querySelectorAll('[data-i18n]')) el.textContent = t(el.dataset.i18n);
  for (const el of document.querySelectorAll('[data-i18n-title]')) el.title = t(el.dataset.i18nTitle);
  for (const el of document.querySelectorAll('[data-i18n-ph]')) el.placeholder = t(el.dataset.i18nPh);
}
matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => render());

function route() {
  const [v, ...rest] = location.hash.replace(/^#/, '').split('/');
  state.view = VIEWS.includes(v) ? v : 'overview';
  if (state.view === 'projects') state.project = rest.length ? decodeURIComponent(rest.join('/')) : null;
  for (const el of document.querySelectorAll('.nav a')) el.setAttribute('aria-current', el.dataset.view === state.view ? 'page' : 'false');
  for (const v2 of VIEWS) $('view-' + v2).hidden = v2 !== state.view;
  const changed = state.lastView !== state.view;
  state.lastView = state.view;
  render(changed);
}
addEventListener('hashchange', route);

function renderNav() {
  const nav = document.querySelector('.nav'), order = (state.data.settings?.nav || []).map(x => x.id).filter(v => VIEWS.includes(v));
  for (const v of VIEWS) if (!order.includes(v)) order.push(v);
  for (const v of order) {
    const a = nav.querySelector(`[data-view="${v}"]`);
    nav.appendChild(a);
    const hidden = (state.data.settings?.nav || []).some(x => x.id === v && !x.visible) && v !== 'overview' && v !== 'settings';
    a.hidden = hidden;
  }
}
function renderSwitch() {
  const sw = $('periods');
  sw.querySelectorAll('button').forEach(b => { b.textContent = t('period.' + b.dataset.p); b.setAttribute('aria-selected', b.dataset.p === state.period); });
  requestAnimationFrame(() => {
    const on = sw.querySelector('[aria-selected="true"]'); if (!on) return;
    $('thumb').style.width = on.offsetWidth + 'px'; $('thumb').style.transform = `translateX(${on.offsetLeft}px)`;
  });
  $('periods').hidden = ['limits', 'prices', 'settings', 'sessions'].includes(state.view);
  // Only views that show converted amounts get the currency switch (Prices are always per 1M tokens in USD).
  $('curSwitch').hidden = !['overview', 'projects'].includes(state.view);
  $('curSwitch').querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', b.dataset.c === currency()));
}

// ---------------------------------------------------------------- render
function render(animate) {
  if (!state.data) return;
  applyPrefs();
  prepare();
  if (MINI) return renderMini();
  renderSwitch();
  renderNav();
  $('pageTitle').textContent = state.view === 'projects' && state.project != null ? (state.project || t('project.none')) : t('nav.' + state.view);
  const rg = range(state.period, minTs);
  if (state.view === 'overview') renderDashboard('ov', rg, null);
  if (state.view === 'projects') renderProjects(rg);
  if (state.view === 'limits') renderLimits($('limitsFull'), false);
  if (state.view === 'sessions') renderSessions($('sessionsAll'), null, 30);
  if (state.view === 'prices') renderPrices();
  if (state.view === 'settings') renderSettings();
  runNumbers();
  animateWidths(document.body, !!animate);
  if (animate) { const v = $('view-' + state.view); v.classList.remove('enter'); void v.offsetWidth; if (motionOn()) v.classList.add('enter'); }
  renderLive();
}
// "updated now" / "updated 3 min ago": when the data last changed, not a clock.
function renderLive() {
  if (!state.data || $('live').classList.contains('err')) return;
  const ts = state.data.scannedAt;
  $('liveText').textContent = t('live.updated', { when: ago(ts) });
  $('live').title = t('live.title') + ' ' + new Date(ts).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit', second: '2-digit' });
}
setInterval(renderLive, 15e3);

// Dashboard block used by Overview and by a single project. `p` is the id prefix.
function renderDashboard(p, rg, project) {
  const s = summarize(rg.from, rg.to, project);
  renderHero(p, s);
  renderSplit($(p + '-split'), s);
  if (p === 'ov') renderLimits($('ov-limits'), true);
  renderChart($(p + '-chart'), $(p + '-chartTitle'), rg, project);
  renderModels($(p + '-models'), $(p + '-modelNote'), s);
  renderLedger($(p + '-ledger'), project);
  if (p === 'ov') renderRhythm($('ov-rhythm'));
  if (p === 'pr') renderSessions($('pr-sessions'), project, 6);
}

function renderHero(p, s) {
  const el = $(p + '-hero'), calls = s.total.calls, scope = p + '-';
  $(p + '-lead').textContent = t('lead.' + state.period);
  if (!calls) {
    const last = state.data.rows.reduce((m, r) => inScope(r, p === 'pr' ? state.project : null) ? Math.max(m, r[0]) : m, 0);
    el.innerHTML = `<div class="fig-row">${num(scope + 'tok', 0, 'tokbig', 'b')}<span>${t('hero.tokens', { n: 0, calls: plural(0, T.calls) })}</span></div>
      <div class="fig-row">${num(scope + 'cost', 0, 'curbig', 'b')}<span>${t('hero.cost')}</span></div>
      <p class="note">${last ? t('hero.last', { when: whenText(last) }) : t('hero.empty')}</p>`;
  } else {
    el.innerHTML = `<div class="fig-row">${num(scope + 'tok', s.total.tokens, 'tokbig', 'b')}<span>${t('hero.tokens', { n: num(scope + 'calls', calls, 'int'), calls: plural(calls, T.calls) })}</span></div>
      <div class="fig-row">${num(scope + 'cost', toCur(s.total.cost), 'curbig', 'b')}<span>${t('hero.cost')}</span></div>`;
  }
  $(p + '-extra').innerHTML = heroExtra(s, p);
}
function heroExtra(s, p) {
  const out = [];
  if (s.saved > 0.005) out.push(t('hero.saved', { money: fmtMoney(s.saved), pct: nf(0).format(s.hit) }));
  const rg = range(state.period, minTs), now = Date.now();
  if (state.period === 'today') { // spend over the last hour, for "how fast am I burning right now"
    let hour = 0;
    for (const r of state.data.rows) if (r[0] >= now - 2 * 3600e3 && inScope(r, p === 'pr' ? state.project : null)) hour += r.cost * Math.max(0, Math.min(1, (r[0] + 3600e3 - (now - 3600e3)) / 3600e3));
    if (hour > 0.005) out.push(t('hero.rate', { money: fmtMoney(hour) }));
  }
  if (['week', 'month', 'year'].includes(state.period) && now > rg.from && now < rg.to && s.total.cost > 0) {
    const done = (now - rg.from) / (rg.to - rg.from);
    if (done > 0.05) out.push(t('hero.forecast.' + state.period, { money: fmtMoney(s.total.cost / done) }));
  }
  let bar = '';
  const st = state.data.settings || {};
  const budget = p === 'ov' ? (state.period === 'today' ? st.dailyBudget : state.period === 'month' ? st.monthlyBudget : 0) : 0;
  if (budget > 0) {
    const pct = toCur(s.total.cost) / budget * 100;
    bar = `<div class="budget"><div class="row"><span>${t(state.period === 'today' ? 'budget.daily' : 'budget.monthly')}: ${moneyFmt(budget, 0).format(budget)}</span><b>${nf(0).format(pct)}%</b></div>
      ${meter(Math.min(100, pct), pct >= 100 ? 'full' : pct >= 80 ? 'hi' : '', 'budget')}</div>`;
  }
  return out.map(x => `<p class="saved">${x}</p>`).join('') + bar;
}
const meter = (pct, cls = '', key = '') => `<div class="meter"><span class="${cls}" ${key ? `data-wk="${esc(key)}"` : ''} style="width:${Math.max(0, Math.min(100, pct)).toFixed(2)}%"></span></div>`;

function renderSplit(el, s) {
  const T0 = s.total.tokens || 1;
  el.innerHTML = `<div class="rail" role="img" aria-label="${t('split.aria')}">` +
    appList().map(([k, a]) => `<span data-wk="rail-${el.id}-${k}" style="width:${((s.apps[k]?.tokens || 0) / T0 * 100).toFixed(2)}%;background:${a.color}"></span>`).join('') +
    `</div><div class="tools">` + appList().map(([k, a]) => {
      const v = s.apps[k] || blank();
      return `<div class="tool ${v.calls ? '' : 'none'}" style="--c:${a.color}"><div class="who"><i></i>${a.name}</div>
        <div class="fig">${money('split-' + el.id + k, v.cost)}</div><div class="sub">${t('split.sub', { tok: fmtTok(v.tokens), pct: Math.round(v.tokens / T0 * 100) })}</div></div>`;
    }).join('') + '</div>';
}

// ---------------------------------------------------------------- chart
// Same buckets as last time (currency, metric or live data changed): bars morph to their new height.
// New buckets (another period or project): the chart is rebuilt and bars grow in.
function renderChart(el, titleEl, rg, project) {
  const cost = state.metric === 'cost', fmt = cost ? fmtMoney : fmtTok;
  const bs = []; for (let x = rg.from; x < rg.to; x = bnext(x, rg.unit)) bs.push({ t: x, v: {} });
  const ix = new Map(bs.map((b, i) => [b.t, i]));
  for (const r of state.data.rows) {
    if (r[0] < rg.from || r[0] >= rg.to || !inScope(r, project)) continue;
    const b = bs[ix.get(bstart(r[0], rg.unit))]; if (!b) continue;
    b.v[r[1]] = (b.v[r[1]] || 0) + (cost ? r.cost : r.tok);
  }
  const tot = bs.map(b => Object.values(b.v).reduce((a, x) => a + x, 0)), max = Math.max(0, ...tot);
  titleEl.textContent = t('chart.' + rg.unit);
  if (!max) { el.innerHTML = `<div class="empty">${t('chart.empty')}</div>`; el._sig = null; return; }
  const W = el.clientWidth, H = el.clientHeight, L = 70, B = 22, TP = 6;
  if (W < 200) return; // not laid out yet; the ResizeObserver redraws
  const n = bs.length, slot = (W - L) / n, bw = Math.max(2, Math.min(30, slot * .62));
  const top = niceMax(max), y = v => TP + (H - TP - B) * (1 - v / top);
  const apps = appIds();
  const geo = []; // [y, height] per bucket x app, stacked
  bs.forEach(b => { let acc = 0; for (const k of apps) { const v = b.v[k] || 0, y1 = y(acc + v), h = v ? Math.max(1.5, y(acc) - y1) : 0; geo.push([v ? y1 : y(acc), h]); acc += v; } });
  const sig = [rg.from, rg.unit, n, W, H, project].join('|');
  Object.assign(el, { _bs: bs, _tot: tot, _fmt: fmt, _unit: rg.unit });
  if (el._sig === sig && el.querySelector('svg')) {
    el.querySelectorAll('rect.seg').forEach((r, i) => { r.style.y = geo[i][0] + 'px'; r.style.height = geo[i][1] + 'px'; });
    el.querySelectorAll('text.ax').forEach((tx, i) => { tx.textContent = fmt(top * (i + 1) / 3); });
    return;
  }
  el._sig = sig;
  const css = getComputedStyle(document.documentElement), col = k => css.getPropertyValue('--' + { antigravity: 'ag', claude: 'cl', codex: 'cx' }[k]).trim();
  let s = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="${esc(titleEl.textContent)}" class="${motionOn() ? 'grow' : ''}">`;
  for (let i = 1; i <= 3; i++) { const v = top * i / 3; s += `<line class="gl" x1="${L}" x2="${W}" y1="${y(v)}" y2="${y(v)}"/><text class="ax" x="${L - 10}" y="${y(v) + 4}" text-anchor="end">${fmt(v)}</text>`; }
  const every = Math.max(1, Math.ceil(n / Math.floor((W - L) / 34)));
  bs.forEach((b, i) => {
    const x = L + slot * i + (slot - bw) / 2;
    s += `<g class="bar" style="--i:${i}">` + apps.map((k, j) => { const [gy, gh] = geo[i * apps.length + j]; return `<rect class="seg" x="${x}" width="${bw}" style="y:${gy}px;height:${gh}px" fill="${col(k)}"/>`; }).join('') + '</g>';
    if (i % every === 0) s += `<text x="${x + bw / 2}" y="${H - 5}" text-anchor="middle">${blabel(b.t, rg.unit)}</text>`;
    s += `<rect class="hit" data-i="${i}" x="${L + slot * i}" y="${TP}" width="${slot}" height="${H - TP - B}"/>`;
  });
  const nowI = bs.findIndex(b => Date.now() >= b.t && Date.now() < bnext(b.t, rg.unit));
  if (nowI >= 0 && nowI < n - 1) { const x = L + slot * (nowI + 1); s += `<line class="now" x1="${x}" x2="${x}" y1="${TP}" y2="${H - B}"/>`; }
  el.innerHTML = s + `<line class="base" x1="${L}" x2="${W}" y1="${H - B}" y2="${H - B}"/></svg>`;
  const tip = $('tip');
  el.querySelectorAll('.hit').forEach(h => {
    h.onmousemove = e => {
      const i = +h.dataset.i, b = el._bs[i], f = el._fmt;
      tip.innerHTML = `<div class="h">${blabel(b.t, el._unit, true)}</div>` + appList().filter(([k]) => b.v[k]).map(([k, a]) =>
        `<div class="r"><span><i style="background:${a.color}"></i>${a.name}</span><b>${f(b.v[k])}</b></div>`).join('') +
        (el._tot[i] ? '' : `<div class="r"><span>${t('chart.none')}</span></div>`);
      tip.hidden = false;
      tip.style.left = Math.min(e.clientX + 14, innerWidth - tip.offsetWidth - 8) + 'px'; tip.style.top = e.clientY + 16 + 'px';
    };
    h.onmouseleave = () => { tip.hidden = true; };
  });
}
function niceMax(v) { const p = 10 ** Math.floor(Math.log10(v)); for (const m of [1, 1.5, 2, 3, 4, 5, 6, 8, 10]) if (m * p >= v) return m * p; return 10 * p; }

// ---------------------------------------------------------------- tables
const COLS = ['model', 'in', 'out', 'cr', 'cw', 'calls', 'tokens', 'cost'];
function renderModels(el, noteEl, { models, total }) {
  const k = state.sort;
  models.sort((a, b) => k === 'model' ? a.model.localeCompare(b.model) : b[k] - a[k]);
  noteEl.textContent = models.length ? t('models.note', { n: models.length, models: plural(models.length, T.modelsWord) }) : '';
  if (!models.length) { el.innerHTML = `<tbody><tr><td class="dim">${t('empty.period')}</td></tr></tbody>`; return; }
  el.innerHTML = '<thead><tr>' + COLS.map((c, i) => `<th data-sort="${c}" class="${i ? 'n' : ''} ${c === k ? 'on' : ''}" aria-sort="${c === k ? 'descending' : 'none'}">${t('col.' + c)}</th>`).join('') + '</tr></thead><tbody>' +
    models.map(m => {
      const p = priceOf(m.model), est = p.source === 'estimate' || p.source === 'none';
      return `<tr><td class="model" style="--c:${APPS[m.app].color}" title="${APPS[m.app].name}"><i></i>${esc(m.model)}</td>
      <td class="n">${fmtTok(m.in)}</td><td class="n">${fmtTok(m.out)}</td><td class="n dim">${fmtTok(m.cr)}</td><td class="n dim">${fmtTok(m.cw)}</td>
      <td class="n dim">${fmtInt(m.calls)}</td><td class="n">${fmtTok(m.tokens)}</td>
      <td class="n money">${money('m-' + el.id + m.app + m.model, m.cost)}${est ? `<span class="src" title="${t('price.estimateTip')}">${t('price.est')}</span>` : ''}</td></tr>`;
    }).join('') +
    `<tr class="sum"><td>${t('total')}</td><td class="n">${fmtTok(total.in)}</td><td class="n">${fmtTok(total.out)}</td><td class="n">${fmtTok(total.cr)}</td><td class="n">${fmtTok(total.cw)}</td><td class="n">${fmtInt(total.calls)}</td><td class="n">${num('mt-' + el.id, total.tokens, 'tok')}</td><td class="n">${money('mc-' + el.id, total.cost)}</td></tr></tbody>`;
}
document.addEventListener('click', e => {
  const th = e.target.closest('th[data-sort]'); if (th) { state.sort = th.dataset.sort; render(); }
  const tr = e.target.closest('tr[data-p]'); if (tr && tr.dataset.p !== state.period) setPeriod(tr.dataset.p);
});

function renderLedger(el, project) {
  el.innerHTML = '<tbody>' + PERIODS.map(k => {
    const rg = range(k, minTs), s = summarize(rg.from, rg.to, project);
    return `<tr data-p="${k}" class="${k === state.period ? 'on' : ''}" tabindex="0"><td>${t('period.' + k)}</td><td class="n"><div class="c">${money('led-' + el.id + k, s.total.cost)}</div><div class="t">${num('ledt-' + el.id + k, s.total.tokens, 'tok')}</div></td></tr>`;
  }).join('') + '</tbody>';
}

// ---------------------------------------------------------------- limits
const SCOPE_LABEL = s => s === 'Apps' ? t('scope.apps') : s;
function windowName(w) {
  const base = w.kind === 'span' ? t('kind.span', { h: w.hours >= 48 ? Math.round(w.hours / 24) + ' ' + t('unit.d') : Math.round(w.hours || 0) + ' ' + t('unit.h') }) : t('kind.' + w.kind);
  return w.scope ? `${SCOPE_LABEL(w.scope)}: ${base.toLowerCase()}` : base;
}
// "today 21:29", "tomorrow 19:59", "Fri 4 Dec 22:29"
function dayTime(ts) {
  const d = new Date(ts), now = new Date(), day = sod(d) - sod(now);
  const hm = d.toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });
  if (day === 0) return t('day.today', { time: hm });
  if (day === DAY) return t('day.tomorrow', { time: hm });
  return d.toLocaleDateString(locale(), { weekday: 'short', day: 'numeric', month: 'short' }) + ', ' + hm;
}
const inText = ts => untilText(ts).replace(/^\S+\s/, ''); // "2 h 5 min" without the "in"
// Coarser for far dates: "10 d" instead of "10 d 22 h".
const inShort = ts => { const d = Math.floor((ts - Date.now()) / DAY); return d >= 2 ? `${d} ${t('unit.d')}` : inText(ts); };
const winKey = (tool, w) => `${tool}|${w.kind}|${w.scope || ''}`;
// Same order in every tool: grouped by scope (in the order the tool reports them), shortest window first (5 h, then weekly).
const winHours = w => w.kind === '5h' ? 5 : w.kind === 'daily' ? 24 : w.kind === 'weekly' ? 168 : w.kind === 'monthly' ? 720 : w.hours || 1e6;
function sortWindows(wins) {
  const scopes = [...new Set(wins.map(w => w.scope || ''))];
  return wins.slice().sort((a, b) => scopes.indexOf(a.scope || '') - scopes.indexOf(b.scope || '') || winHours(a) - winHours(b));
}
// Default Overview set: Antigravity's Gemini quota, Claude Code's 5 h + weekly, every Codex limit.
const defaultPinned = (tool, w) => tool === 'antigravity' ? w.scope === 'Gemini' : tool === 'claude' ? !w.scope : true;
function pinned(tool, w) {
  const list = state.data.settings?.overviewLimits;
  return Array.isArray(list) ? list.includes(winKey(tool, w)) : defaultPinned(tool, w);
}
function togglePin(tool, key) {
  const L = state.data.limits || {};
  let list = state.data.settings?.overviewLimits;
  if (!Array.isArray(list)) list = Object.entries(L).flatMap(([k, l]) => (l.windows || []).filter(w => defaultPinned(k, w)).map(w => winKey(k, w)));
  list = list.includes(key) ? list.filter(x => x !== key) : [...list, key];
  saveSettings({ overviewLimits: list });
}
const RING = 2 * Math.PI * 19;
function ring(left, cls, key) {
  const off = (RING * (1 - Math.max(0, Math.min(100, left)) / 100)).toFixed(2);
  return `<div class="ring ${cls}"><svg viewBox="0 0 46 46" aria-hidden="true"><circle class="trk" cx="23" cy="23" r="19"/><circle class="val" cx="23" cy="23" r="19" stroke-dasharray="${RING.toFixed(2)}" data-ok="${esc(key)}" data-full="${RING.toFixed(2)}" style="stroke-dashoffset:${off}"/></svg><span>${num(key, Math.round(left), 'int')}<small>%</small></span></div>`;
}
function limitRow(w, tool, full) {
  const title = esc((w.models || []).join(', ')), key = 'lim-' + tool + (w.scope || '') + w.kind;
  const kind = w.kind === 'span' ? t('kind.span', { h: w.hours >= 48 ? Math.round(w.hours / 24) + ' ' + t('unit.d') : Math.round(w.hours || 0) + ' ' + t('unit.h') }) : t('kind.' + w.kind);
  const scope = w.scope ? `<span class="scope">${esc(SCOPE_LABEL(w.scope))}</span>` : '';
  const pin = full ? `<button class="pin ${pinned(tool, w) ? 'on' : ''}" data-pin="${esc(winKey(tool, w))}" data-tool="${tool}" title="${t(pinned(tool, w) ? 'limit.unpin' : 'limit.pin')}" aria-pressed="${pinned(tool, w)}"><svg viewBox="0 0 16 16"><path d="M9.8 1.5 14.5 6.2l-1.4 1.4-1-.2-2.6 2.6.3 2.6-1.4 1.4-2.6-2.6L2.5 14.8l-1.3-1.3 3.4-3.3L2 7.6 3.4 6.2l2.6.3 2.6-2.6-.2-1 1.4-1.4z"/></svg></button>` : '';
  if (w.paused) {
    return `<div class="lim2 paused" title="${title}">${ring(100, 'off', key)}<div class="lim-body"><div class="lim-name">${scope}${kind}</div>
      <div class="lim-when">${t('limit.pausedNote')}</div></div>${pin}</div>`;
  }
  const renewed = w.resetsAt && w.resetsAt < Date.now(); // renewal time passed since the last read
  const pct = renewed ? 0 : Math.max(0, Math.min(100, w.usedPct)), left = 100 - pct;
  const cls = left <= 5 ? 'full' : left <= 25 ? 'hi' : '';
  let when = '';
  if (renewed) when = `<span class="ok">${t('limit.renewedShort', { when: dayTime(w.resetsAt) })}</span>`;
  else if (w.resetsAt) when = `${t(left <= 0 ? 'limit.backAt2' : 'limit.resetAt2', { when: `<b>${dayTime(w.resetsAt)}</b>` })}<span class="in">${t('in', { x: inText(w.resetsAt) })}</span>`;
  let pace = '';
  if (!renewed && left > 0) {
    if (w.runsOutAt && w.runsOutAt > Date.now()) pace = `<div class="lim-pace bad">${t('limit.runsOut2', { when: `<b>${dayTime(w.runsOutAt)}</b>` })}</div>`;
    else if (w.ratePerHour > 0.05) pace = `<div class="lim-pace good">${t('limit.enough2')}</div>`;
  }
  return `<div class="lim2 ${cls}" title="${title}">${ring(left, cls, key)}<div class="lim-body"><div class="lim-name">${scope}${kind}</div>
    <div class="lim-when">${when}</div>${pace}</div>${pin}</div>`;
}
function resetCredits(l, compact) {
  const list = (l.resetList || []).filter(c => c.status === 'available').sort((a, b) => (a.expiresAt || 0) - (b.expiresAt || 0));
  if (!list.length) return l.resetCredits ? `<p class="note extra">${t('limit.resetCredits', { n: l.resetCredits })}</p>` : '';
  if (compact) return `<p class="note extra">${t('reset.summary', { n: list.length, in: list[0].expiresAt ? inShort(list[0].expiresAt) : '?' })}</p>`;
  return `<div class="resets"><div class="resets-h">${t('reset.title')}<b>${list.length}</b></div>` + list.map(c => `<div class="reset">
      <div><b>${esc(c.title || t('reset.default'))}</b><span class="note">${t(c.type === 'codex_rate_limits' ? 'reset.codex' : 'reset.other')}${c.supported === false ? ', ' + t('reset.unsupported') : ''}</span></div>
      <div class="r-when">${c.expiresAt ? t('reset.expires', { when: new Date(c.expiresAt).toLocaleDateString(locale(), { day: 'numeric', month: 'short' }), in: inShort(c.expiresAt) }) : ''}<span class="note">${c.grantedAt ? t('reset.granted', { when: new Date(c.grantedAt).toLocaleDateString(locale(), { day: 'numeric', month: 'short' }) }) : ''}</span></div></div>`).join('') + '</div>';
}
function localWindow(app, hours) {
  const from = Date.now() - hours * 3600e3, a = blank();
  for (const r of state.data.rows) if (r[1] === app && r[0] >= from - 3600e3 + 1) add(a, r);
  return a;
}
function renderLimits(el, compact) {
  const L = state.data.limits || {};
  el.innerHTML = appList().map(([k, a]) => {
    const l = L[k] || { status: 'loading' };
    let wins = sortWindows(l.windows || []);
    if (compact) {
      wins = wins.filter(w => pinned(k, w));
      if (!wins.length && l.status === 'ok') return '';
    }
    const plan = l.plan ? `<span class="plan">${esc(l.plan[0].toUpperCase() + l.plan.slice(1))}</span>` : '';
    let body = wins.map(w => limitRow(w, k, !compact)).join('');
    if (l.status === 'ok' && !(l.windows || []).length) body += `<p class="note">${t('limit.none')}</p>`;
    if (l.status === 'loading') body += `<p class="note">${t('limit.loading')}</p>`;
    else if (l.status !== 'ok') {
      const msg = t(`status.${k}.${l.status}`, { detail: l.detail || '' });
      body += `<p class="warn-msg">${esc(msg)}${l.windows && l.lastOkAt ? ' ' + t('limit.stale', { when: whenText(l.lastOkAt) }) : ''}</p>`;
    }
    if (k === 'claude' && l.status !== 'ok' && !compact) {
      const h5 = localWindow('claude', 5), d7 = localWindow('claude', 24 * 7);
      body += `<div class="est"><div><span>${t('est.5h')}</span><b>${fmtTok(h5.tokens)}</b><i>${fmtMoney(h5.cost)}</i></div><div><span>${t('est.7d')}</span><b>${fmtTok(d7.tokens)}</b><i>${fmtMoney(d7.cost)}</i></div></div>`;
    }
    body += resetCredits(l, compact);
    if (!compact && l.credits) body += `<p class="note extra">${t('limit.credits', { p: fmtInt(l.credits.prompt), f: fmtInt(l.credits.flow) })}</p>`;
    const checked = !compact && l.checkedAt ? `<span class="note">${t('limit.checkedAt', { when: new Date(l.checkedAt).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' }) })}</span>` : '';
    return `<div class="lim-col" style="--c:${a.color}"><div class="lim-head"><span class="who"><i></i>${a.name}</span><span class="lim-head-r">${checked}${plan}</span></div>${body}</div>`;
  }).join('') || `<p class="note">${t('limit.nonePinned')}</p>`;
}
document.addEventListener('click', e => { const b = e.target.closest('.pin[data-pin]'); if (b) togglePin(b.dataset.tool, b.dataset.pin); });

// ---------------------------------------------------------------- projects
function projectList(rg) {
  const map = new Map();
  for (const r of state.data.rows) {
    if (r[0] < rg.from || r[0] >= rg.to) continue;
    const k = r[10] || '';
    let p = map.get(k); if (!p) map.set(k, p = { name: k, apps: {}, tokens: 0, cost: 0, calls: 0, last: 0 });
    p.tokens += r.tok; p.cost += r.cost; p.calls += r[9]; p.last = Math.max(p.last, r[0]);
    p.apps[r[1]] = (p.apps[r[1]] || 0) + r.cost;
  }
  return [...map.values()].sort((a, b) => b.cost - a.cost);
}
function renderProjects(rg) {
  const all = projectList(rg), q = state.projectQuery.toLowerCase();
  const list = all.filter(p => !q || (p.name || t('project.none')).toLowerCase().includes(q));
  const total = all.reduce((s, p) => s + p.cost, 0) || 1;
  if (state.project == null && all.length) { location.replace('#projects/' + encodeURIComponent(all[0].name)); return; }
  $('projCount').textContent = t('projects.count', { n: all.length, word: plural(all.length, T.projectsWord) });
  $('projList').innerHTML = list.length ? list.map(p => {
    const split = appList().filter(([k]) => p.apps[k]).map(([k, a]) => `<span data-wk="ps-${esc(p.name)}-${k}" style="width:${(p.apps[k] / (p.cost || 1) * 100).toFixed(1)}%;background:${a.color}"></span>`).join('');
    return `<a class="proj ${p.name === state.project ? 'on' : ''}" href="#projects/${encodeURIComponent(p.name)}" ${p.name === state.project ? 'aria-current="true"' : ''}>
      <span class="pn">${esc(p.name || t('project.none'))}</span><b>${money('pl-' + p.name, p.cost)}</b>
      <div class="psplit">${split}</div><span class="note">${fmtTok(p.tokens)}, ${nf(0).format(p.cost / total * 100)}%, ${ago(p.last)}</span></a>`;
  }).join('') : `<p class="note pad">${t(all.length ? 'projects.noMatch' : 'empty.period')}</p>`;
  const has = state.project != null;
  $('projDetail').hidden = !has;
  $('projEmpty').hidden = has;
  if (has) renderDashboard('pr', rg, state.project);
}
$('projSearch').addEventListener('input', e => { state.projectQuery = e.target.value; render(); });

// ---------------------------------------------------------------- sessions
function renderSessionChips() {
  const chips = $('sessFilter');
  if (!appIds().includes(state.sessionApp)) state.sessionApp = 'all';
  chips.innerHTML = `<button data-app="all" aria-pressed="${state.sessionApp === 'all'}">${t('sessions.all')}</button>` + appList().map(([k, a]) => `<button data-app="${k}" aria-pressed="${state.sessionApp === k}">${a.name}</button>`).join('');
}
function renderSessions(el, project, max) {
  if (el.id === 'sessionsAll') renderSessionChips();
  const vis = new Set(appIds());
  const filterApp = project == null && state.view === 'sessions' ? state.sessionApp : 'all';
  const list = (state.data.sessions || []).filter(s =>
    vis.has(s.app) && (project == null || (s.project || '') === project) && (filterApp === 'all' || s.app === filterApp) &&
    Date.now() - s.lastTs < 7 * DAY && (s.calls >= 8 || Date.now() - s.lastTs < 10 * 60e3)).slice(0, max);
  if (!list.length) { el.innerHTML = `<p class="note">${t('sessions.none')}</p>`; return; }
  el.innerHTML = list.map(s => {
    const a = APPS[s.app], live = Date.now() - s.lastTs < 10 * 60e3;
    const pct = s.contextWindow ? Math.min(100, s.context / s.contextWindow * 100) : null;
    const ctx = pct != null ? meter(pct, pct >= 90 ? 'full' : pct >= 70 ? 'hi' : '', 'ses-' + s.app + s.id) + `<span class="note">${t('sessions.ctx', { a: fmtTok(s.context), b: fmtTok(s.contextWindow) })}</span>`
      : `<span class="note">${t('sessions.ctxOnly', { a: fmtTok(s.context) })}</span>`;
    return `<div class="sess ${live ? 'live' : ''}" style="--c:${a.color}">
      <div class="s-main"><b>${esc(s.title || s.project || t('project.none'))}</b><span class="note">${a.name}, ${esc(s.model)}</span></div>
      <div class="s-ctx">${ctx}</div>
      <div class="s-when">${live ? `<span class="live-dot">${t('sessions.live')}</span>` : ago(s.lastTs)}<span class="note">${fmtInt(s.calls)} ${plural(s.calls, T.calls)}</span></div></div>`;
  }).join('');
}
$('sessFilter').addEventListener('click', e => {
  const a = e.target.dataset.app; if (!a) return; state.sessionApp = a;
  $('sessFilter').querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', b.dataset.app === a)); render();
});

// ---------------------------------------------------------------- rhythm heatmap
function renderRhythm(el) {
  const from = Date.now() - 30 * DAY, grid = Array.from({ length: 7 }, () => new Array(24).fill(0));
  let total = 0;
  for (const r of state.data.rows) {
    if (r[0] < from) continue;
    const d = new Date(r[0]); grid[(d.getDay() + 6) % 7][d.getHours()] += r.cost; total += r.cost;
  }
  const max = Math.max(...grid.flat());
  if (!max) { el.innerHTML = `<p class="note">${t('rhythm.none')}</p>`; return; }
  const sum = (a, b) => grid.reduce((s, row) => s + row.slice(a, b).reduce((x, y) => x + y, 0), 0);
  const parts = [['morning', 6, 12], ['afternoon', 12, 18], ['evening', 18, 24], ['night', 0, 6]].map(([n, a, b]) => [n, sum(a, b)]);
  const peak = parts.reduce((m, p) => p[1] > m[1] ? p : m);
  const days = T.days;
  const cells = grid.map((row, i) => `<span class="dl">${days[i]}</span>` + row.map((v, h) =>
    `<i style="opacity:${v ? (0.15 + 0.85 * Math.sqrt(v / max)).toFixed(2) : 0.07}" title="${days[i]} ${h}:00, ${fmtMoney(v)}"></i>`).join('')).join('');
  const axis = '<span></span>' + [0, 6, 12, 18].map(h => `<span class="hl" style="grid-column:${h + 2} / span 6">${h}:00</span>`).join('');
  el.innerHTML = `<div class="heat">${cells}${axis}</div><p class="note rhythm-note">${t('rhythm.peak', { when: t('rhythm.' + peak[0]), money: fmtMoney(peak[1]), total: fmtMoney(total) })}</p>`;
}

// ---------------------------------------------------------------- prices
const reEsc = s => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const pinRule = m => state.rules?.models.find(r => r.override && r.match === '^' + reEsc(m) + '$');
function renderPrices() {
  const P = state.data.prices;
  $('pricesInfo').textContent = P.fetchedAt ? t('prices.fetched', { when: new Date(P.fetchedAt).toLocaleString(locale(), { day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' }) }) + (P.error ? ' ' + t('prices.error', { e: P.error }) : '') : t('prices.never');
  const appOf = m => state.data.rows.find(r => r[2] === m)?.[1];
  const badge = p => p.source === 'manual' ? `<span class="badge manual">${t('prices.manual')}</span>` : p.source === 'estimate' || p.source === 'none' ? `<span class="badge guess">${t('prices.estimate')}</span>` : `<span class="badge">${esc(p.source)}</span>`;
  const active = document.activeElement;
  if (active && active.closest && active.closest('#priceTable')) return; // don't rebuild while the user types
  const inp = (m, k, v, pinned) => `<input type="number" step="any" min="0" data-m="${esc(m)}" data-k="${k}" value="${+(+v).toFixed(4)}" class="${pinned ? 'pinned' : ''}" aria-label="${esc(m)} ${t('col.' + k)}">`;
  $('priceTable').innerHTML = `<thead><tr><th>${t('col.model')}</th><th>${t('prices.source')}</th><th class="n">${t('col.inPrice')}</th><th class="n">${t('col.outPrice')}</th><th class="n">${t('col.crPrice')}</th><th></th></tr></thead><tbody>` +
    Object.keys(P.models).sort().map(m => {
      const p = P.models[m], pin = !!pinRule(m), a = APPS[appOf(m)];
      return `<tr><td class="model" style="--c:${a ? a.color : 'var(--hair)'}"><i></i>${esc(m)}</td><td>${badge(p)}</td>
        <td class="n">${inp(m, 'in', p.in, pin)}</td><td class="n">${inp(m, 'out', p.out, pin)}</td><td class="n">${inp(m, 'cacheRead', p.cacheRead, pin)}</td>
        <td>${pin ? `<button class="link" data-reset="${esc(m)}">${t('prices.restore')}</button>` : ''}</td></tr>`;
    }).join('') + '</tbody>';
}
async function saveRules() { state.data.prices = await tt.setRules(state.rules); document.activeElement?.blur?.(); render(); }
$('priceTable').addEventListener('change', e => {
  const x = e.target, m = x.dataset.m; if (!m) return;
  const p = priceOf(m);
  let rule = pinRule(m);
  if (!rule) { rule = { match: '^' + reEsc(m) + '$', label: m, in: p.in, out: p.out, cacheRead: p.cacheRead, override: true }; state.rules.models.unshift(rule); }
  rule[x.dataset.k] = Math.max(0, Number(x.value) || 0);
  saveRules();
});
$('priceTable').addEventListener('click', e => {
  const m = e.target.dataset.reset; if (!m) return;
  state.rules.models = state.rules.models.filter(r => r !== pinRule(m)); saveRules();
});
$('fetchPrices').onclick = async () => {
  const b = $('fetchPrices'); b.disabled = true; b.textContent = t('prices.fetching');
  try { state.data.prices = await tt.refreshPrices(); b.textContent = t('prices.done'); render(); }
  catch { b.textContent = t('prices.failed'); }
  setTimeout(() => { b.disabled = false; b.textContent = t('prices.fetch'); }, 2000);
};

// ---------------------------------------------------------------- settings
function renderSettings() {
  const st = state.data.settings || {}, fx = state.data.fx;
  for (const seg of document.querySelectorAll('.seg[data-setting]')) {
    const cur = String(st[seg.dataset.setting] ?? '');
    seg.querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', b.dataset.v === cur));
  }
  const focus = document.activeElement;
  if (focus !== $('setDaily')) $('setDaily').value = st.dailyBudget || '';
  if (focus !== $('setMonthly')) $('setMonthly').value = st.monthlyBudget || '';
  document.querySelectorAll('.cur-code').forEach(el => { el.textContent = currency(); });
  $('setAlerts').checked = st.alerts !== false;
  const per = fx?.perUsd || {};
  $('fxNote').textContent = fx ? t('fx.note', { date: fx.date, src: fx.source || '', rates: ['EUR', 'PLN', 'GBP'].filter(c => per[c]).map(c => `${nf(4).format(per[c])} ${c}`).join(' · ') }) : t('fx.none');
  state.exportPeriod ||= state.period;
  $('expPeriod').innerHTML = PERIODS.map(p => `<button data-p="${p}" aria-pressed="${p === state.exportPeriod}">${t('period.' + p)}</button>`).join('');
  $('csvBtn').textContent = t('export.btn2');
  renderOrderList($('toolOrder'), 'tools', toolOrder().map(id => ({ id, label: APPS[id].name, color: APPS[id].color, note: isUsed(id) ? '' : t('layout.unused') })));
  const navOrder = (st.nav || []).map(x => x.id).filter(v => VIEWS.includes(v)); for (const v of VIEWS) if (!navOrder.includes(v)) navOrder.push(v);
  renderOrderList($('navOrder'), 'nav', navOrder.map(id => ({ id, label: t('nav.' + id), locked: id === 'overview' || id === 'settings' })));
  $('dataDir').textContent = state.data.dataDir || '';
  $('verText').textContent = t('about.version', { v: tt.version || '' });
}
const saveSettings = async (patch, animate) => { state.data.settings = await tt.setSettings(patch); render(animate); };
document.querySelectorAll('.seg[data-setting]').forEach(seg => seg.addEventListener('click', e => {
  const b = e.target.closest('button'); if (!b) return; if (seg.dataset.setting === 'currency') state.nextTween = 1100; saveSettings({ [seg.dataset.setting]: b.dataset.v });
}));
$('setDaily').onchange = e => saveSettings({ dailyBudget: Math.max(0, Number(e.target.value) || 0) });
$('setMonthly').onchange = e => saveSettings({ monthlyBudget: Math.max(0, Number(e.target.value) || 0) });
$('setAlerts').onchange = e => saveSettings({ alerts: e.target.checked });
$('curSwitch').addEventListener('click', e => { const c = e.target.dataset.c; if (c && c !== currency()) { state.nextTween = 1100; saveSettings({ currency: c }); } });
$('expPeriod').addEventListener('click', e => { const p = e.target.dataset.p; if (p) { state.exportPeriod = p; renderSettings(); } });
// Reorder / show-hide list used for tools and the side menu.
function renderOrderList(el, field, items) {
  const cur = state.data.settings?.[field] || [];
  const vis = id => cur.find(x => x.id === id)?.visible !== false;
  if (el._dragging) return; // never rebuild under the pointer
  const grip = `<svg viewBox="0 0 10 16" aria-hidden="true"><circle cx="3" cy="3" r="1.4"/><circle cx="7" cy="3" r="1.4"/><circle cx="3" cy="8" r="1.4"/><circle cx="7" cy="8" r="1.4"/><circle cx="3" cy="13" r="1.4"/><circle cx="7" cy="13" r="1.4"/></svg>`;
  el.innerHTML = items.map(it => `<div class="ord ${vis(it.id) ? '' : 'off'}" data-id="${it.id}">
      <button class="ord-grip" title="${t('layout.drag')}" aria-label="${t('layout.drag')}: ${esc(it.label)}">${grip}</button>
      ${it.color ? `<i style="background:${it.color}"></i>` : ''}<span class="ord-name">${esc(it.label)}${it.note ? `<small>${esc(it.note)}</small>` : ''}</span>
      <input type="checkbox" class="toggle-sw" ${vis(it.id) ? 'checked' : ''} ${it.locked ? 'disabled' : ''} aria-label="${t('layout.show')} ${esc(it.label)}"></div>`).join('');
  const save = ids => saveSettings({ [field]: ids.map(id => ({ id, visible: vis(id) })) });
  const ids = () => [...el.querySelectorAll('.ord')].map(r => r.dataset.id);
  el.onchange = e => {
    if (!e.target.matches('input[type=checkbox]')) return;
    const id = e.target.closest('.ord').dataset.id;
    saveSettings({ [field]: ids().map(x => ({ id: x, visible: x === id ? e.target.checked : vis(x) })) });
  };
  // Keyboard: Alt+↑ / Alt+↓ (or plain ↑ / ↓) on the grip moves the row.
  el.onkeydown = e => {
    const g = e.target.closest('.ord-grip'); if (!g || !['ArrowUp', 'ArrowDown'].includes(e.key)) return;
    e.preventDefault();
    const list = ids(), i = list.indexOf(g.closest('.ord').dataset.id), j = i + (e.key === 'ArrowUp' ? -1 : 1);
    if (j < 0 || j >= list.length) return;
    [list[i], list[j]] = [list[j], list[i]];
    const id = list[j];
    save(list).then(() => el.querySelector(`.ord[data-id="${id}"] .ord-grip`)?.focus());
  };
  // Mouse / touch: drag the whole row by its grip; the others slide out of the way.
  el.onpointerdown = e => {
    const g = e.target.closest('.ord-grip'); if (!g || e.button !== 0) return;
    e.preventDefault();
    const row = g.closest('.ord'), rows = [...el.querySelectorAll('.ord')], from = rows.indexOf(row);
    const tops = rows.map(r => r.offsetTop), h = row.offsetHeight + 4, y0 = e.clientY;
    let to = from;
    el._dragging = true; el.classList.add('dragging'); row.classList.add('lift');
    g.setPointerCapture(e.pointerId);
    const move = ev => {
      const dy = Math.max(tops[0] - tops[from], Math.min(tops[rows.length - 1] - tops[from], ev.clientY - y0));
      row.style.transform = `translateY(${dy}px)`;
      // new index = how many other rows have their middle above the dragged row's middle
      const mid = tops[from] + dy + row.offsetHeight / 2;
      to = rows.filter((r, k) => k !== from && tops[k] + r.offsetHeight / 2 < mid).length;
      for (let k = 0; k < rows.length; k++) if (k !== from) {
        const shift = from < k && k <= to ? -h : to <= k && k < from ? h : 0;
        rows[k].style.transform = shift ? `translateY(${shift}px)` : '';
      }
    };
    const end = () => {
      g.removeEventListener('pointermove', move); g.removeEventListener('pointerup', end); g.removeEventListener('pointercancel', end);
      el._dragging = false; el.classList.remove('dragging'); row.classList.remove('lift');
      rows.forEach(r => { r.style.transform = ''; });
      if (to === from) return;
      const list = rows.map(r => r.dataset.id), [id] = list.splice(from, 1);
      list.splice(to, 0, id);
      save(list);
    };
    g.addEventListener('pointermove', move); g.addEventListener('pointerup', end); g.addEventListener('pointercancel', end);
  };
}
$('csvBtn').onclick = async () => {
  const p = state.exportPeriod || state.period, rg = range(p, minTs);
  const res = await tt.exportCsv(rg.from, rg.to, `token-tracker-${p}.csv`);
  $('csvNote').textContent = res ? t('export.saved', { path: res }) : '';
};
$('openData').onclick = () => tt.openDataDir();
$('limitsRefresh').onclick = async () => {
  const b = $('limitsRefresh'); b.textContent = t('limit.checking');
  try { state.data.limits = await tt.refreshLimits(); render(); } finally { b.textContent = t('limit.check'); }
};
if (tt.getAutostart) {
  $('autoRow').hidden = false;
  tt.getAutostart().then(v => { $('setAuto').checked = v; });
  $('setAuto').onchange = e => tt.setAutostart(e.target.checked);
}

// ---------------------------------------------------------------- mini window
// The mini window remembers what it shows: cost or tokens, and for which period.
const MINI_PERIODS = ['today', 'week', 'month'];
const miniPrefs = () => ({
  metric: localStorage.miniMetric === 'tokens' ? 'tokens' : 'cost',
  period: MINI_PERIODS.includes(localStorage.miniPeriod) ? localStorage.miniPeriod : 'today',
});
function renderMini() {
  const mp = miniPrefs(), tokens = mp.metric === 'tokens';
  const rg = range(mp.period, minTs), s = summarize(rg.from, rg.to, null), L = state.data.limits || {};
  const worst = k => (L[k]?.windows || []).filter(w => !w.paused && pinned(k, w)).sort((a, b) => b.usedPct - a.usedPct)[0];
  const seg = (name, opts, cur) => `<div class="mini-seg" data-mini="${name}">` + opts.map(([v, label]) => `<button data-v="${v}" aria-pressed="${v === cur}">${label}</button>`).join('') + '</div>';
  const big = tokens ? num('mini-big-tok', s.total.tokens, 'tokbig', 'b') : num('mini-big-cost', toCur(s.total.cost), 'curbig', 'b');
  const small = tokens ? fmtMoney(s.total.cost) : fmtTok(s.total.tokens);
  $('mini').innerHTML = `<div class="mini-head" data-tauri-drag-region>
      ${seg('period', MINI_PERIODS.map(p => [p, t('period.' + p)]), mp.period)}
      ${seg('metric', [['cost', t('metric.cost')], ['tokens', t('metric.tokens')]], mp.metric)}
      <button class="ghost" id="miniClose" aria-label="${t('mini.close')}">×</button></div>
    <div class="mini-fig">${big}<span>${small}</span></div>` +
    appList().map(([k, a]) => {
      const w = worst(k), pct = w ? (w.resetsAt && w.resetsAt < Date.now() ? 0 : w.usedPct) : null;
      const lim = w ? meter(pct, pct >= 95 ? 'full' : pct >= 75 ? 'hi' : '', 'mini-' + k) + `<span class="note">${esc(windowName(w))}: ${t('limit.left', { pct: nf(0).format(100 - pct) })}${w.resetsAt ? ', ' + untilText(w.resetsAt) : ''}</span>`
        : `<span class="note">${esc(L[k] ? t(`status.${k}.${L[k].status}`, { detail: '' }) : t('limit.loading'))}</span>`;
      const fig = tokens ? num('mini-tok-' + k, s.apps[k]?.tokens || 0, 'tok') : money('mini-' + k, s.apps[k]?.cost || 0);
      return `<div class="mini-row" style="--c:${a.color}"><span class="who"><i></i>${a.name}</span><b>${fig}</b>${lim}</div>`;
    }).join('');
  $('miniClose').onclick = () => tt.closeMini();
  $('mini').querySelectorAll('.mini-seg').forEach(g => { g.onclick = e => {
    const v = e.target.closest('button')?.dataset.v; if (!v) return;
    localStorage[g.dataset.mini === 'metric' ? 'miniMetric' : 'miniPeriod'] = v; renderMini();
  }; });
  runNumbers();
  animateWidths(document.body, false);
}

// ---------------------------------------------------------------- events + loading
function setPeriod(p) { state.period = localStorage.period = p; render(); }
$('periods').addEventListener('click', e => { const p = e.target.dataset.p; if (p && p !== state.period) setPeriod(p); });
for (const id of ['ov-metric', 'pr-metric']) $(id).addEventListener('click', e => {
  const m = e.target.dataset.m; if (!m) return; state.metric = m;
  document.querySelectorAll('.toggle [data-m]').forEach(b => b.setAttribute('aria-pressed', b.dataset.m === m)); render();
});
$('miniBtn').onclick = () => tt.openMini();
addEventListener('keydown', e => {
  if (e.target.matches('input, select, textarea')) return;
  const n = Number(e.key);
  if (e.altKey && n >= 1 && n <= VIEWS.length) location.hash = '#' + VIEWS[n - 1];
  else if (!e.ctrlKey && !e.metaKey && !e.altKey && n >= 1 && n <= PERIODS.length) setPeriod(PERIODS[n - 1]);
});
let rz, lastW = 0;
new ResizeObserver(() => { const w = innerWidth; if (w === lastW) return; lastW = w; clearTimeout(rz); rz = setTimeout(render, 60); }).observe(document.body);
setInterval(() => { if (state.data) render(); }, 60e3); // countdowns and "x min ago"

async function load() {
  try {
    const [d, rules] = await Promise.all([tt.getState(), state.rules ? null : tt.getRules()]);
    const first = !state.data;
    // Same data as on screen (e.g. the echo of a setting we just saved): don't redraw.
    const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
    if (!first && d.scannedAt === state.data.scannedAt && same(d.settings, state.data.settings) && same(d.limits, state.data.limits) && same(d.fx, state.data.fx) && same(d.prices, state.data.prices)) return;
    state.data = d; state.allRows = d.rows; state.usedApps = new Set(d.rows.map(r => r[1])); if (rules) state.rules = rules;
    document.body.classList.toggle('platform-' + tt.platform, true);
    if (first && tt.win && tt.platform !== 'darwin' && tt.platform !== 'browser') {
      $('winctl').hidden = false;
      $('winctl').onclick = e => { const b = e.target.closest('button'); if (b) tt.win(b.dataset.act); };
    }
    $('live').className = 'live on';
    if (first) route(); else render();
  } catch (e) {
    $('live').className = 'live err';
    $('liveText').textContent = t('live.error');
    console.error(e);
  }
}
if (MINI) { document.body.classList.add('is-mini'); $('mini').hidden = false; }
tt.onUpdate(() => load());
document.fonts.ready.then(load);
