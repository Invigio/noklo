// The UI's only door to the app: window.tt, backed by Tauri commands (src-tauri/src/lib.rs).
// Without Tauri (plain browser) it falls back to demo data from ?mock=<file.json>, used for screenshots.
'use strict';
(function () {
  const T = window.__TAURI__;
  const ua = navigator.userAgent;
  const platform = /Mac/.test(ua) ? 'darwin' : /Win/.test(ua) ? 'win32' : 'linux';

  if (T && T.core) {
    const call = (cmd, args) => T.core.invoke(cmd, args);
    const tt = {
      platform, version: '',
      getState: since => call('get_state', { since: since ?? null }),
      getRules: () => call('get_rules'),
      setRules: rules => call('set_rules', { rules }),
      setSettings: patch => call('set_settings', { patch }),
      refreshLimits: () => call('refresh_limits'),
      refreshPrices: () => call('refresh_prices'),
      getPriceHistory: () => call('get_price_history'),
      openUrl: url => call('open_url', { url }),
      toolLogin: id => call('tool_login', { id }),
      claudeLogin: () => call('tool_login', { id: 'claude' }),
      checkUpdate: () => call('check_update'),
      installUpdate: () => call('install_update'),
      onUpdateProgress: fn => { const un = T.event.listen('tt:update-progress', e => fn(e.payload)); return () => un.then(f => f()); },
      pickProfileDir: () => call('pick_profile_dir'),
      copyText: text => (navigator.clipboard?.writeText ? navigator.clipboard.writeText(text) : Promise.reject(new Error('no clipboard'))),
      exportCsv: (from, to, name, machine) => call('export_csv', { from: Math.round(from), to: Math.round(to), name, machine: machine || null }),
      savePng: (name, bytes) => call('save_png', { name, bytes: Array.from(bytes) }),
      saveCsv: (name, text) => call('save_csv', { name, text }),
      openDataDir: () => call('open_data_dir'),
      pickDataDir: () => call('pick_data_dir'),
      resetDataDir: () => call('reset_data_dir'),
      restartApp: () => call('restart_app'),
      clearArchive: () => call('clear_archive'),
      pickSyncDir: () => call('pick_sync_dir'),
      statusline: () => call('statusline_status'),
      setStatusline: on => call('statusline_set', { on }),
      getAutostart: () => call('get_autostart'),
      setAutostart: on => call('set_autostart', { on }),
      openMini: () => call('mini', { open: true }),
      closeMini: () => call('mini', { open: false }),
      resizeMini: height => call('resize_mini', { height }),
      resizeNotch: width => call('resize_notch', { width }),
      setChrome: () => { }, // window colours follow the CSS theme
      win: action => call('win_action', { action }),
      isMaximized: () => call('win_maximized'),
      onUpdate: fn => { const un = T.event.listen('tt:update', () => fn()); return () => un.then(f => f()); },
      onSettings: fn => { const un = T.event.listen('tt:settings', e => fn(e.payload)); return () => un.then(f => f()); },
    };
    call('app_info').then(i => { tt.version = i.version; tt.demo = !!i.demo; tt.customDataDir = !!i.customDataDir; const rb = document.getElementById('resetDataDir'); if (rb) rb.hidden = !tt.customDataDir; if (i.demo) { const b = document.querySelector('.brand .beta'); if (b) { b.textContent = 'demo'; b.title = 'TT_DEMO: made-up data'; } } }).catch(() => { });
    window.tt = tt;
    return;
  }

  // Browser preview / screenshots: read-only demo state.
  const src = new URLSearchParams(location.search).get('mock');
  let state = null;
  const load = () => state ? Promise.resolve(state) : fetch(src || 'mock-state.json').then(r => r.json()).then(s => (state = s));
  window.tt = {
    platform: 'browser', version: 'preview',
    getState: load, getRules: () => Promise.resolve({ models: [] }), setRules: () => load().then(s => s.prices),
    setSettings: p => load().then(s => (Object.assign(s.settings, p), s.settings)),
    refreshLimits: () => load().then(s => s.limits), refreshPrices: () => load().then(s => s.prices),
    getPriceHistory: () => Promise.resolve({ prices: [], used: {} }), openUrl: url => window.open(url), toolLogin: () => Promise.resolve(false), claudeLogin: () => Promise.resolve(false), checkUpdate: () => Promise.resolve({ available: false }), installUpdate: () => Promise.resolve(), onUpdateProgress: () => () => { }, pickProfileDir: () => Promise.resolve(null), copyText: () => Promise.resolve(),
    exportCsv: () => Promise.resolve(null), savePng: () => Promise.resolve(null), saveCsv: () => Promise.resolve(null), openDataDir: () => { }, pickDataDir: () => Promise.resolve(null), resetDataDir: () => Promise.resolve(null), restartApp: () => { }, clearArchive: () => Promise.resolve(0), pickSyncDir: () => Promise.resolve(null), statusline: () => Promise.resolve({ installed: false }), setStatusline: () => Promise.resolve({ installed: false }), openMini: () => { }, closeMini: () => { }, resizeMini: () => { }, resizeNotch: () => { }, setChrome: () => { },
    win: () => { }, isMaximized: () => Promise.resolve(false), onUpdate: () => () => { }, onSettings: () => () => { },
  };
})();
