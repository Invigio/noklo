'use strict';
/* global I18N */
/* global tt: provided by bridge.js */
const $ = id => document.getElementById(id);
const DAY = 864e5;
// The tools, from the app's registry (state.tools). Without it (an older state, ?mock= screenshots) the first three.
// The first three keep their own colour variables (--ag/--cl/--cx, used beyond the tools too) and Codex its label.
const OLD_VAR = { antigravity: 'ag', claude: 'cl', codex: 'cx' };
const APPS = {
  antigravity: { name: 'Antigravity', color: 'var(--ag)', detected: true },
  claude: { name: 'Claude Code', color: 'var(--cl)', detected: true, loginCmd: 'claude' },
  codex: { name: 'Codex (ChatGPT)', color: 'var(--cx)', detected: true },
};
const colorVar = id => OLD_VAR[id] || 'tool-' + id;
function syncTools(list) {
  if (!Array.isArray(list) || !list.length) return;
  for (const x of list) {
    if (!x || typeof x.id !== 'string' || !/^[a-z0-9_-]+$/.test(x.id)) continue;
    APPS[x.id] = {
      name: x.id === 'codex' ? 'Codex (ChatGPT)' : String(x.name || x.id), color: `var(--${colorVar(x.id)})`,
      colors: Array.isArray(x.color) ? x.color : null, beta: !!x.beta, detected: !!x.detected, hasLimits: !!x.hasLimits, loginCmd: x.loginCmd || null,
    };
  }
  setToolColors();
}
// --tool-<id> on :root in the current theme's colour (the first three keep --ag/--cl/--cx from style.css).
function setToolColors() {
  const dark = document.documentElement.dataset.theme === 'dark', st = document.documentElement.style;
  for (const [id, a] of Object.entries(APPS)) if (!OLD_VAR[id] && a.colors) st.setProperty('--tool-' + id, a.colors[dark ? 1 : 0]);
}
const PERIODS = ['today', 'yesterday', 'week', 'month', 'year', 'all'];
const VIEWS = ['overview', 'projects', 'limits', 'sessions', 'prices', 'settings'];
const MINI = !!window.__TT_MINI__ || new URLSearchParams(location.search).has('mini');
const NOTCH = !!window.__TT_NOTCH__ || new URLSearchParams(location.search).has('notch');

const state = {
  period: localStorage.period || 'today', metric: 'tokens', sort: 'cost', view: 'overview', project: null, projectQuery: '',
  sessionApp: 'all', data: null, rules: null, settingsTab: 'general', curBrowserRegion: 'all', curBrowserQuery: '',
};

// ---------------------------------------------------------------- i18n + formatting
let lang = 'en', T = I18N.en;
function t(key, vars) {
  let s = T[key] ?? I18N.en[key] ?? key;
  if (vars) for (const [k, v] of Object.entries(vars)) s = s.split('{' + k + '}').join(v);
  return s;
}
// Languages of the UI: id, own name, locale for numbers and dates. The system language picks one of these;
// anything else gets English.
const LANGS = [
  ['en', 'English', 'en-US'], ['zh', '中文（简体）', 'zh-CN'], ['zh-TW', '中文（繁體）', 'zh-TW'], ['es', 'Español', 'es-ES'], ['hi', 'हिन्दी', 'hi-IN'],
  ['pt', 'Português', 'pt-BR'], ['ru', 'Русский', 'ru-RU'], ['ja', '日本語', 'ja-JP'], ['de', 'Deutsch', 'de-DE'], ['fr', 'Français', 'fr-FR'],
  ['ko', '한국어', 'ko-KR'], ['it', 'Italiano', 'it-IT'], ['tr', 'Türkçe', 'tr-TR'], ['id', 'Bahasa Indonesia', 'id-ID'], ['vi', 'Tiếng Việt', 'vi-VN'],
  ['pl', 'Polski', 'pl-PL'], ['uk', 'Українська', 'uk-UA'], ['nl', 'Nederlands', 'nl-NL'], ['th', 'ไทย', 'th-TH'], ['sv', 'Svenska', 'sv-SE'],
  ['ar', 'العربية', 'ar-SA'], ['bn', 'বাংলা', 'bn-BD'], ['ur', 'اردو', 'ur-PK'], ['mr', 'मराठी', 'mr-IN'], ['te', 'తెలుగు', 'te-IN'],
  ['sw', 'Kiswahili', 'sw-KE'], ['ha', 'Hausa', 'ha-NG'], ['pa', 'ਪੰਜਾਬੀ', 'pa-IN'], ['fil', 'Filipino', 'fil-PH'], ['ta', 'தமிழ்', 'ta-IN'],
  ['yue', '粵語', 'yue-HK'], ['fa', 'فارسی', 'fa-IR'], ['am', 'አማርኛ', 'am-ET'], ['jv', 'Basa Jawa', 'jv-ID'], ['gu', 'ગુજરાતી', 'gu-IN'],
  ['kn', 'ಕನ್ನಡ', 'kn-IN'], ['yo', 'Yorùbá', 'yo-NG'], ['ms', 'Bahasa Melayu', 'ms-MY'], ['my', 'မြန်မာ', 'my-MM'], ['ml', 'മലയാളം', 'ml-IN'],
  ['uz', 'Oʻzbekcha', 'uz-UZ'], ['az', 'Azərbaycanca', 'az-AZ'], ['ne', 'नेपाली', 'ne-NP'], ['ro', 'Română', 'ro-RO'], ['kk', 'Қазақша', 'kk-KZ'],
  ['el', 'Ελληνικά', 'el-GR'], ['cs', 'Čeština', 'cs-CZ'], ['hu', 'Magyar', 'hu-HU'], ['he', 'עברית', 'he-IL'], ['da', 'Dansk', 'da-DK'],
];
const RTL_LANGS = new Set(['ar', 'ur', 'fa', 'he']);
const LANG_ALIASES = { tl: 'fil', iw: 'he', in: 'id' };
const locale = () => (LANGS.find(l => l[0] === lang) || LANGS[0])[2];
function systemLang() {
  for (const l of navigator.languages?.length ? navigator.languages : [navigator.language || 'en']) {
    const tag = String(l).toLowerCase();
    if (tag.startsWith('yue') && I18N.yue) return 'yue';
    if (/^zh-(tw|hk|mo|hant)/.test(tag) && I18N['zh-TW']) return 'zh-TW'; // traditional characters
    const raw = tag.split('-')[0], base = LANG_ALIASES[raw] || raw;
    if (LANGS.some(x => x[0] === base) && I18N[base]) return base;
  }
  return 'en';
}
// Plural forms by the language's own rules (Intl.PluralRules): the word lists hold [one, few, many] (Polish, Russian,
// Ukrainian), [one, other] (most) or a single form (Chinese, Japanese, Korean, Thai, Vietnamese, Indonesian).
const pluralRules = new Map();
const plural = (n, forms) => {
  if (forms.length === 1) return forms[0];
  let r = pluralRules.get(lang); if (!r) pluralRules.set(lang, r = new Intl.PluralRules(locale()));
  const c = r.select(n);
  if (forms.length === 2) return c === 'one' ? forms[0] : forms[1];
  return c === 'one' ? forms[0] : c === 'few' ? forms[1] : forms[2];
};
// Building an Intl formatter costs ~0.1 ms; a render formats hundreds of numbers, so formatters are cached.
const fmtCache = new Map();
const cachedFmt = (key, make) => { let f = fmtCache.get(key); if (!f) fmtCache.set(key, f = make()); return f; };
const nf = d => cachedFmt(`n|${locale()}|${d}`, () => new Intl.NumberFormat(locale(), { minimumFractionDigits: d, maximumFractionDigits: d }));
function tokParts(n) {
  const u = T.units;
  if (n >= 1e9) return [nf(2).format(n / 1e9), u[2]];
  if (n >= 1e6) return [nf(n >= 1e8 ? 0 : n >= 1e7 ? 1 : 2).format(n / 1e6), u[1]];
  if (n >= 1e4) return [nf(0).format(n / 1e3), u[0]];
  return [nf(0).format(n), ''];
}
const fmtTok = n => tokParts(n).join(lang === 'en' ? '' : ' ').trim();
const fmtInt = n => nf(0).format(n);
const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

// Money is computed in USD and shown in the chosen currency.
const currency = () => {
  const c = state.data?.settings?.currency || 'USD';
  return c !== 'USD' && !state.data?.fx?.perUsd?.[c] ? 'USD' : c;
};
// Currencies you can pick (any the exchange-rate source has), with the symbol for the switch at the top.
// Top 50 world currencies plus every official currency across all 50 language zones (mirrors src-tauri/src/fx.rs).
const CURRENCIES = [
  'USD', 'EUR', 'GBP', 'PLN', 'CHF', 'JPY', 'CNY', 'KRW', 'BRL', 'CAD', 'AUD', 'INR', 'MXN', 'SEK', 'NOK', 'DKK', 'CZK', 'HUF', 'UAH', 'TRY', 'HKD', 'SGD', 'NZD', 'ZAR',
  'TWD', 'THB', 'IDR', 'MYR', 'PHP', 'VND', 'ILS', 'AED', 'SAR', 'RUB', 'CLP', 'COP', 'PEN', 'ARS', 'EGP', 'NGN', 'PKR', 'BDT', 'RON', 'BGN', 'RSD', 'ISK', 'QAR', 'KWD', 'MAD', 'KES',
  'AOA', 'MZN', 'CVE', 'STN', 'XOF', 'XAF', 'MOP', 'VES', 'GTQ', 'BOB', 'CUP', 'DOP', 'HNL', 'PYG', 'NIO', 'CRC', 'PAB', 'UYU',
  'XPF', 'CDF', 'MGA', 'HTG', 'RWF', 'BIF', 'DJF', 'KMF', 'GNF', 'MRU', 'DZD', 'TND', 'MUR', 'SCR', 'VUV',
  'BHD', 'OMR', 'JOD', 'IQD', 'LBP', 'LYD', 'SDG', 'YER', 'SYP', 'SOS',
  'GHS', 'UGX', 'TZS', 'ZMW', 'MWK', 'BWP', 'NAD', 'SZL', 'LSL', 'LRD', 'SLE', 'GMD', 'JMD', 'TTD', 'BBD', 'BSD', 'BZD', 'GYD', 'XCD', 'FJD', 'PGK', 'SBD', 'WST', 'TOP', 'BMD', 'KYD', 'SSP', 'ZWG',
  'SRD', 'AWG', 'XCG', 'LKR', 'NPR', 'BTN', 'MVR', 'IRR', 'AFN', 'TJS', 'BYN', 'KZT', 'UZS', 'AZN', 'KGS', 'TMT', 'MDL', 'GEL', 'AMD', 'BND', 'MMK', 'KHR', 'LAK', 'ETB', 'ERN', 'BAM', 'ALL', 'MKD',
];
const SYMBOLS = {
  USD: '$', EUR: '€', GBP: '£', PLN: 'zł', CHF: 'CHF', JPY: '¥', CNY: '元', KRW: '₩', BRL: 'R$', CAD: 'C$', AUD: 'A$', INR: '₹', MXN: 'MX$', SEK: 'SEK', NOK: 'NOK', DKK: 'DKK', CZK: 'Kč', HUF: 'Ft', UAH: '₴', TRY: '₺', HKD: 'HK$', SGD: 'S$', NZD: 'NZ$', ZAR: 'R',
  TWD: 'NT$', THB: '฿', IDR: 'Rp', MYR: 'RM', PHP: '₱', VND: '₫', ILS: '₪', AED: 'د.إ', SAR: '﷼', RUB: '₽', EGP: 'E£', NGN: '₦', PKR: '₨', BDT: '৳', RON: 'lei', BGN: 'лв', RSD: 'дин', ISK: 'kr', AOA: 'Kz', MZN: 'MT', MOP: 'MOP$', PEN: 'S/', CRC: '₡', PYG: '₲', GTQ: 'Q', HNL: 'L', NIO: 'C$', DOP: 'RD$', UYU: '$U', GHS: '₵', KES: 'KSh', TZS: 'TSh', UGX: 'USh', ETB: 'Br', LKR: 'Rs', NPR: '₨', KZT: '₸', AZN: '₼', GEL: '₾', AMD: '֏', KHR: '៛', LAK: '₭', MMK: 'K', XCG: 'Cg', AWG: 'ƒ',
};
const LANG_CURRENCIES = {
  en: ['USD', 'GBP', 'CAD', 'AUD', 'NZD', 'EUR', 'SGD', 'HKD', 'INR', 'PKR', 'NGN', 'PHP', 'ZAR', 'KES', 'GHS', 'UGX', 'TZS', 'ZMW', 'MWK', 'BWP', 'NAD', 'SZL', 'LSL', 'LRD', 'SLE', 'GMD', 'JMD', 'TTD', 'BBD', 'BSD', 'BZD', 'GYD', 'XCD', 'FJD', 'PGK', 'SBD', 'WST', 'TOP', 'BMD', 'KYD', 'SSP', 'ZWG'],
  pt: ['BRL', 'EUR', 'AOA', 'MZN', 'CVE', 'STN', 'XOF', 'XAF', 'MOP', 'USD'],
  es: ['MXN', 'EUR', 'COP', 'ARS', 'PEN', 'CLP', 'VES', 'GTQ', 'BOB', 'CUP', 'DOP', 'HNL', 'PYG', 'NIO', 'CRC', 'PAB', 'UYU', 'USD', 'XAF'],
  fr: ['EUR', 'CAD', 'CHF', 'XOF', 'XAF', 'XPF', 'CDF', 'MGA', 'HTG', 'RWF', 'BIF', 'DJF', 'KMF', 'GNF', 'MRU', 'DZD', 'MAD', 'TND', 'MUR', 'SCR', 'VUV'],
  ar: ['SAR', 'AED', 'EGP', 'QAR', 'KWD', 'BHD', 'OMR', 'JOD', 'IQD', 'LBP', 'LYD', 'DZD', 'MAD', 'TND', 'SDG', 'YER', 'SYP', 'SOS', 'MRU', 'DJF', 'KMF', 'ILS'],
  zh: ['CNY', 'SGD', 'MYR', 'HKD', 'MOP', 'TWD'],
  'zh-TW': ['TWD', 'HKD', 'MOP', 'CNY', 'SGD'],
  yue: ['HKD', 'MOP', 'CNY'],
  hi: ['INR', 'NPR', 'FJD', 'MUR'],
  de: ['EUR', 'CHF'],
  ru: ['RUB', 'BYN', 'KZT', 'KGS', 'UZS', 'TJS', 'TMT', 'AMD', 'AZN', 'GEL', 'MDL'],
  ja: ['JPY'], ko: ['KRW'], it: ['EUR', 'CHF'], tr: ['TRY'], id: ['IDR'], vi: ['VND'], pl: ['PLN', 'EUR'], uk: ['UAH'], nl: ['EUR', 'SRD', 'AWG', 'XCG'], th: ['THB'], sv: ['SEK', 'EUR'],
  bn: ['BDT', 'INR'], ur: ['PKR', 'INR'], mr: ['INR'], te: ['INR'], ta: ['INR', 'LKR', 'SGD', 'MYR'], pa: ['INR', 'PKR'], gu: ['INR'], kn: ['INR'], ml: ['INR', 'AED', 'SAR'], ne: ['NPR', 'INR', 'BTN'],
  fa: ['IRR', 'AFN', 'TJS'], he: ['ILS'], az: ['AZN'], uz: ['UZS'], kk: ['KZT'],
  fil: ['PHP'], ms: ['MYR', 'SGD', 'BND', 'IDR'], jv: ['IDR'], my: ['MMK'],
  sw: ['KES', 'TZS', 'UGX', 'RWF', 'BIF', 'CDF'], ha: ['NGN', 'XOF', 'GHS'], yo: ['NGN', 'XOF'], am: ['ETB'],
  ro: ['RON', 'MDL'], el: ['EUR'], cs: ['CZK'], hu: ['HUF'], da: ['DKK'],
};
// Offline 4x3 SVG flags (bundled MIT flag-icons + 3 union emblems).
const CUR_FLAG_OVERRIDE = { EUR: 'eu', XCG: 'cw', XPF: 'pf', XOF: 'xof', XAF: 'xaf', XCD: 'xcd' };
const curFlag = c => CUR_FLAG_OVERRIDE[c] || String(c || '').slice(0, 2).toLowerCase();
const langFlag = id => ((LANGS.find(l => l[0] === id) || LANGS[0])[2].split('-')[1] || 'xx').toLowerCase();
const flagHtml = (code, cls = '') => `<i class="flag${cls ? ' ' + cls : ''}" style="--flag:url(flags/${esc(code || 'xx')}.svg)" aria-hidden="true"></i>`;
const GLOBE_SVG = '<svg class="globe-ico" viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="7.2" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M3 10h14M10 2.8a11.2 11.2 0 0 1 0 14.4M10 2.8a11.2 11.2 0 0 0 0 14.4" fill="none" stroke="currentColor" stroke-width="1.4"/></svg>';
// Origin-first single or dual [primary, secondary] flags for pluricentric languages.
const LANG_FLAGS = {
  pt: ['pt', 'br'], en: ['gb', 'us'], es: ['es', 'mx'], fr: ['fr', 'ca'], de: ['de', 'ch'], nl: ['nl', 'be'],
  ar: ['sa', 'eg'], 'zh-TW': ['tw', 'hk'], yue: ['hk', 'mo'], bn: ['bd', 'in'], ur: ['pk', 'in'],
  pa: ['in', 'pk'], ta: ['in', 'lk'], ms: ['my', 'sg'], sw: ['tz', 'ke'], fa: ['ir', 'af'], ro: ['ro', 'md'],
};
const EURO_LANG_FLAG = { pt: 'pt', es: 'es', fr: 'fr', de: 'de', it: 'it', nl: 'nl', el: 'gr' };
function langBadgeHtml(id) {
  if (id === 'auto') return GLOBE_SVG;
  const codes = LANG_FLAGS[id] || [langFlag(id)];
  if (codes.length === 2) return `<span class="flag-pair" aria-hidden="true">${flagHtml(codes[0])}${flagHtml(codes[1], 'sub')}</span>`;
  return flagHtml(codes[0]);
}
// UN M.49 continent codes localized dynamically via Intl.DisplayNames({ type: 'region' }).
const LANG_REGION = {
  en: '150', es: '150', pt: '150', ru: '150', de: '150', fr: '150', it: '150', pl: '150', uk: '150', nl: '150', sv: '150', ro: '150', el: '150', cs: '150', hu: '150', da: '150',
  zh: '142', 'zh-TW': '142', hi: '142', ja: '142', ko: '142', id: '142', vi: '142', th: '142', bn: '142', ur: '142', mr: '142', te: '142', pa: '142', fil: '142', ta: '142', yue: '142', jv: '142', gu: '142', kn: '142', ms: '142', my: '142', ml: '142', uz: '142', ne: '142', kk: '142',
  tr: '145', ar: '145', fa: '145', az: '145', he: '145',
  sw: '002', ha: '002', yo: '002', am: '002',
};
const CUR_REGION = {
  // Europe (20)
  EUR: '150', GBP: '150', PLN: '150', CHF: '150', SEK: '150', NOK: '150', DKK: '150', CZK: '150', HUF: '150', UAH: '150', RON: '150', BGN: '150', RSD: '150', ISK: '150', BYN: '150', MDL: '150', BAM: '150', ALL: '150', MKD: '150', RUB: '150',
  // Americas (32)
  USD: '019', BRL: '019', CAD: '019', MXN: '019', CLP: '019', COP: '019', PEN: '019', ARS: '019', VES: '019', GTQ: '019', BOB: '019', CUP: '019', DOP: '019', HNL: '019', PYG: '019', NIO: '019', CRC: '019', PAB: '019', UYU: '019', HTG: '019', JMD: '019', TTD: '019', BBD: '019', BSD: '019', BZD: '019', GYD: '019', XCD: '019', BMD: '019', KYD: '019', SRD: '019', AWG: '019', XCG: '019',
  // Asia (29)
  JPY: '142', CNY: '142', KRW: '142', INR: '142', HKD: '142', SGD: '142', TWD: '142', THB: '142', IDR: '142', MYR: '142', PHP: '142', VND: '142', PKR: '142', BDT: '142', MOP: '142', LKR: '142', NPR: '142', BTN: '142', MVR: '142', AFN: '142', TJS: '142', KZT: '142', UZS: '142', KGS: '142', TMT: '142', BND: '142', MMK: '142', KHR: '142', LAK: '142',
  // Western Asia / Middle East (17)
  TRY: '145', ILS: '145', AED: '145', SAR: '145', QAR: '145', KWD: '145', BHD: '145', OMR: '145', JOD: '145', IQD: '145', LBP: '145', YER: '145', SYP: '145', IRR: '145', AZN: '145', GEL: '145', AMD: '145',
  // Africa (42)
  ZAR: '002', EGP: '002', NGN: '002', MAD: '002', KES: '002', AOA: '002', MZN: '002', CVE: '002', STN: '002', XOF: '002', XAF: '002', CDF: '002', MGA: '002', RWF: '002', BIF: '002', DJF: '002', KMF: '002', GNF: '002', MRU: '002', DZD: '002', TND: '002', MUR: '002', SCR: '002', LYD: '002', SDG: '002', SOS: '002', GHS: '002', UGX: '002', TZS: '002', ZMW: '002', MWK: '002', BWP: '002', NAD: '002', SZL: '002', LSL: '002', LRD: '002', SLE: '002', GMD: '002', SSP: '002', ZWG: '002', ETB: '002', ERN: '002',
  // Oceania (9)
  AUD: '009', NZD: '009', XPF: '009', VUV: '009', FJD: '009', PGK: '009', SBD: '009', WST: '009', TOP: '009',
};
// Single-entry = unambiguous auto-switch (with Undo toast); multi-entry = prompt dialog with flag tiles.
const LANG_AUTO_CUR = {
  en: ['USD', 'GBP', 'CAD', 'AUD', 'NZD', 'EUR', 'SGD', 'HKD', 'INR', 'ZAR', 'PHP', 'NGN'],
  pt: ['BRL', 'EUR', 'AOA', 'MZN', 'CVE', 'STN', 'MOP'],
  es: ['EUR', 'MXN', 'ARS', 'COP', 'CLP', 'PEN', 'UYU', 'CRC', 'DOP', 'GTQ', 'BOB', 'PYG'],
  fr: ['EUR', 'CAD', 'CHF', 'XOF', 'XAF', 'XPF', 'MAD', 'DZD', 'TND'],
  de: ['EUR', 'CHF'],
  it: ['EUR', 'CHF'],
  nl: ['EUR', 'SRD', 'AWG', 'XCG'],
  ar: ['SAR', 'AED', 'EGP', 'QAR', 'KWD', 'BHD', 'OMR', 'JOD', 'MAD', 'DZD', 'TND', 'IQD'],
  zh: ['CNY', 'SGD', 'MYR', 'HKD', 'TWD'],
  'zh-TW': ['TWD', 'HKD', 'MOP', 'CNY', 'SGD'],
  yue: ['HKD', 'MOP', 'CNY'],
  ru: ['RUB', 'BYN', 'KZT', 'KGS', 'UZS', 'AMD', 'AZN', 'GEL', 'MDL'],
  pl: ['PLN'], ja: ['JPY'], ko: ['KRW'], tr: ['TRY'], id: ['IDR'], jv: ['IDR'], vi: ['VND'],
  uk: ['UAH'], th: ['THB'], sv: ['SEK'], el: ['EUR'], cs: ['CZK'], hu: ['HUF'], da: ['DKK'],
  hi: ['INR'], mr: ['INR'], te: ['INR'], gu: ['INR'], kn: ['INR'],
  he: ['ILS'], az: ['AZN'], uz: ['UZS'], kk: ['KZT'], fil: ['PHP'], my: ['MMK'], am: ['ETB'],
  bn: ['BDT', 'INR'], ur: ['PKR', 'INR'], pa: ['INR', 'PKR'], ta: ['INR', 'LKR', 'SGD', 'MYR'],
  ml: ['INR', 'AED', 'SAR'], ne: ['NPR', 'INR', 'BTN'], fa: ['IRR', 'AFN', 'TJS'],
  ms: ['MYR', 'SGD', 'BND', 'IDR'], sw: ['KES', 'TZS', 'UGX', 'RWF', 'BIF', 'CDF'],
  ha: ['NGN', 'XOF', 'GHS'], yo: ['NGN', 'XOF'], ro: ['RON', 'MDL'],
};
const CUR_REGION_ORDER = ['150', '019', '142', '145', '002', '009'];
const LANG_REGION_ORDER = ['150', '142', '145', '002'];
const regionName = code => t('reg.' + code);
const curSymbol = c => SYMBOLS[c] || c;
const MAX_FAVS = 8;
// The ones in the switch at the top (Settings → Money), in your order; only those with a rate.
function favCurrencies() {
  const per = state.data?.fx?.perUsd || {}, list = state.data?.settings?.currencies;
  const fav = (Array.isArray(list) && list.length ? list : ['USD', 'EUR', 'PLN', 'GBP']).filter(c => c === 'USD' || per[c] || !state.data?.fx);
  return fav.length ? fav : ['USD'];
}
const toCur = usd => currency() === 'USD' ? usd : usd * state.data.fx.perUsd[currency()];
const moneyFmt = (v, d) => cachedFmt(`m|${locale()}|${currency()}|${d}`, () => new Intl.NumberFormat(locale(), { style: 'currency', currency: currency(), minimumFractionDigits: d, maximumFractionDigits: d }));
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
// Your own range: two calendar days, both included ("2026-11-24" .. "2026-12-05").
const ymd = ts => { const d = new Date(ts); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`; };
const dayStart = (s, plus = 0) => { const [y, m, d] = String(s).split('-').map(Number); return +new Date(y, m - 1, d + plus); };
const validYmd = s => /^\d{4}-\d{2}-\d{2}$/.test(s || '') && isFinite(dayStart(s));
state.custom = (() => {
  try { const c = JSON.parse(localStorage.customRange); if (validYmd(c.from) && validYmd(c.to)) return c; } catch { }
  const t0 = +sod(new Date()); return { from: ymd(t0 - 13 * DAY), to: ymd(t0) };
})();
function setCustom(from, to) {
  if (!validYmd(from) || !validYmd(to)) return false;
  if (from > to) [from, to] = [to, from];
  state.custom = { from, to }; localStorage.customRange = JSON.stringify(state.custom);
  return true;
}
// "24 Nov – 5 Dec" (the year only when it isn't this year or the two differ)
function customText() {
  const a = new Date(dayStart(state.custom.from)), b = new Date(dayStart(state.custom.to)), y = new Date().getFullYear();
  const withYear = a.getFullYear() !== b.getFullYear() || b.getFullYear() !== y;
  const f = d => d.toLocaleDateString(locale(), withYear ? { day: 'numeric', month: 'short', year: 'numeric' } : { day: 'numeric', month: 'short' });
  return state.custom.from === state.custom.to ? f(a) : `${f(a)} – ${f(b)}`;
}
const periodLabel = k => k === 'custom' ? customText() : t('period.' + k);
function range(period, minTs) {
  const now = new Date(), t0 = sod(now);
  switch (period) {
    case 'today': return { from: +t0, to: +t0 + DAY, unit: 'hour' };
    case 'yesterday': return { from: +t0 - DAY, to: +t0, unit: 'hour' };
    case 'week': { const s = new Date(t0); s.setDate(s.getDate() - (now.getDay() + 6) % 7); const e = new Date(s); e.setDate(e.getDate() + 7); return { from: +s, to: +e, unit: 'day' }; }
    case 'month': return { from: +new Date(now.getFullYear(), now.getMonth(), 1), to: +new Date(now.getFullYear(), now.getMonth() + 1, 1), unit: 'day' };
    case 'year': return { from: +new Date(now.getFullYear(), 0, 1), to: +new Date(now.getFullYear() + 1, 0, 1), unit: 'month' };
    case 'custom': { const from = dayStart(state.custom.from), to = dayStart(state.custom.to, 1), days = (to - from) / DAY; return { from, to, unit: days <= 2 ? 'hour' : days <= 62 ? 'day' : days <= 400 ? 'week' : 'month' }; }
    default: { const s = sod(new Date(isFinite(minTs) && minTs ? minTs : +t0)), to = +t0 + DAY; return { from: +s, to, unit: (to - s) / DAY <= 62 ? 'day' : 'month' }; }
  }
}
const bnext = (ts, u) => {
  const d = new Date(ts);
  if (u === 'hour') return +new Date(d.getFullYear(), d.getMonth(), d.getDate(), d.getHours() + 1);
  if (u === 'day') return +new Date(d.getFullYear(), d.getMonth(), d.getDate() + 1);
  if (u === 'week') return +new Date(d.getFullYear(), d.getMonth(), d.getDate() + 7);
  if (u === 'year') return +new Date(d.getFullYear() + 1, 0, 1);
  return +new Date(d.getFullYear(), d.getMonth() + 1, 1);
};
// Start of the hour / day / week (Monday) / month / year a moment falls in.
function alignTo(ts, u) {
  const d = new Date(ts);
  if (u === 'hour') return +new Date(d.getFullYear(), d.getMonth(), d.getDate(), d.getHours());
  if (u === 'day') return +sod(d);
  if (u === 'week') return +new Date(d.getFullYear(), d.getMonth(), d.getDate() - (d.getDay() + 6) % 7);
  if (u === 'year') return +new Date(d.getFullYear(), 0, 1);
  return +new Date(d.getFullYear(), d.getMonth(), 1);
}
function blabel(ts, u, long) {
  const d = new Date(ts), dm = x => x.toLocaleDateString(locale(), { day: 'numeric', month: 'short' });
  if (u === 'hour') return long ? `${d.getHours()}:00–${d.getHours() + 1}:00` : String(d.getHours());
  if (u === 'day') return long ? d.toLocaleDateString(locale(), { weekday: 'long', day: 'numeric', month: 'short' }) : String(d.getDate());
  if (u === 'week') return long ? `${dm(d)} – ${dm(new Date(bnext(ts, 'week') - DAY))}` : dm(d);
  if (u === 'year') return String(d.getFullYear());
  return d.toLocaleDateString(locale(), long ? { month: 'long', year: 'numeric' } : { month: 'short' });
}
// ---- chart grouping: any of these that gives 2 to 400 bars for the period
const UNITS = ['hour', 'day', 'week', 'month', 'year'];
function unitsFor(rg) {
  return memo(`u|${rg.from}|${rg.to}`, () => UNITS.filter(u => { let n = 0; for (let x = alignTo(rg.from, u); x < rg.to && n <= 400; x = bnext(x, u)) n++; return n >= 2 && n <= 400; }));
}
state.chartUnit = localStorage.chartUnit || '';
state.chartBy = localStorage.chartBy === 'machine' ? 'machine' : 'tool';
state.machine = localStorage.machineFilter || 'all';
state.compare = localStorage.compare === '1';
const chartUnit = rg => state.chartUnit && unitsFor(rg).includes(state.chartUnit) ? state.chartUnit : rg.unit;
// Multi-computer helpers (when shared folder contains 2+ machines)
const MACHINE_COLORS_LIGHT = ['#2E5BE6', '#0B8A73', '#C7860E', '#9B51E0', '#D9468F', '#0EA5E9', '#EA580C', '#65A30D'];
const MACHINE_COLORS_DARK = ['#6B8FF5', '#33B596', '#E2A43A', '#B784F2', '#F472B6', '#38BDF8', '#FB923C', '#A3E635'];
const allMachines = () => state.data?.machines || [];
const activeMachines = () => allMachines().filter(m => !m.hidden);
const multiMachine = () => activeMachines().length > 1;
const thisMachineId = () => allMachines().find(m => m.this)?.id || state.data?.settings?.machineId || '';
const machineColor = id => {
  const list = allMachines(), i = list.findIndex(m => m.id === id);
  const pal = document.documentElement.dataset.theme === 'dark' ? MACHINE_COLORS_DARK : MACHINE_COLORS_LIGHT;
  return pal[(i < 0 ? 0 : i) % pal.length];
};
const machineName = id => { const m = allMachines().find(x => x.id === id); return m ? (m.name || m.id) : id; };
function validateMachineFilter() {
  if (state.machine !== 'all' && !activeMachines().some(m => m.id === state.machine)) {
    state.machine = 'all';
    localStorage.machineFilter = 'all';
  }
}
function setMachineFilter(id) {
  state.machine = id || 'all';
  localStorage.machineFilter = state.machine;
  render(true);
}
const ICON_MONITOR = `<svg class="mach-ico" viewBox="0 0 20 20" aria-hidden="true"><rect x="2.5" y="3.5" width="15" height="10" rx="1.8"/><path d="M7 16.5h6M10 13.5v3" stroke-linecap="round"/></svg>`;
// The period before, for comparing: the day, week, month or year before, or as many days before your range.
function prevRange(period, rg) {
  const shift = (ts, days, months = 0, years = 0) => { const d = new Date(ts); return +new Date(d.getFullYear() - years, d.getMonth() - months, d.getDate() - days, d.getHours()); };
  switch (period) {
    case 'today': case 'yesterday': return { from: shift(rg.from, 1), to: rg.from };
    case 'week': return { from: shift(rg.from, 7), to: rg.from };
    case 'month': return { from: shift(rg.from, 0, 1), to: rg.from };
    case 'year': return { from: shift(rg.from, 0, 0, 1), to: rg.from };
    case 'custom': { const days = Math.round((rg.to - rg.from) / DAY); return { from: shift(rg.from, days), to: rg.from }; }
    default: return null;
  }
}
const whenText = ts => new Date(ts).toLocaleString(locale(), { weekday: 'short', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
// "2 h 5 min" until a moment (no "in": languages put it before or after, see untilText)
function leftText(ts) {
  let m = Math.max(0, Math.round((ts - Date.now()) / 60000));
  const d = Math.floor(m / 1440); m -= d * 1440; const h = Math.floor(m / 60); m -= h * 60;
  return d ? `${d} ${t('unit.d')} ${h} ${t('unit.h')}` : h ? `${h} ${t('unit.h')} ${m} ${t('unit.min')}` : `${m} ${t('unit.min')}`;
}
function untilText(ts) {
  if (Math.round((ts - Date.now()) / 60000) <= 0) return t('limit.renewed');
  return t('in', { x: leftText(ts) });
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
// Selection in Projects: a project name, or G + folder name for a folder that merges several projects.
const G = '\u0000';
const groups = () => state.data?.settings?.projectGroups || [];
let groupIndex = { src: null, byName: new Map(), of: new Map() };
function groupIdx() {
  const src = groups();
  if (groupIndex.src !== src) groupIndex = { src, byName: new Map(src.map(g => [g.name, new Set(g.members)])), of: new Map(src.flatMap(g => g.members.map(m => [m, g.name]))) };
  return groupIndex;
}
const isGroup = sel => typeof sel === 'string' && sel[0] === G;
const membersOf = sel => groupIdx().byName.get(sel.slice(1)) || new Set();
const groupOf = name => groupIdx().of.get(name);
const projOk = (name, sel) => sel == null || (isGroup(sel) ? membersOf(sel).has(name) : name === sel);
const inScope = (r, project) => project == null || projOk(r[10] || '', project);
const scopeName = sel => isGroup(sel) ? sel.slice(1) : (sel || t('project.none'));
// cache key of a selection: a folder's key includes its members, so editing the folder recomputes it
const sk = sel => isGroup(sel) ? sel + '|' + [...membersOf(sel)].join('\u0001') : sel;
// Results that only depend on the data are kept until the data changes (prepare() clears them), so
// switching back and forth between periods or views doesn't walk all rows again.
const calcCache = new Map();
const memo = (key, fn) => { let v = calcCache.get(key); if (v === undefined) calcCache.set(key, v = fn()); return v; };
const summarize = (from, to, project) => memo(`s|${from}|${to}|${sk(project)}`, () => summarizeRows(from, to, project));
const summarizeRows = (from, to, project) => sumRanges([{ from, to }], project)[0];
// Totals for several periods in one walk over the rows (the numbers of all six periods are needed at once).
function sumRanges(rgs, project) {
  const acc = rgs.map(() => ({ total: blank(), apps: {}, machines: {}, models: new Map(), saved: 0 }));
  for (const r of state.data.rows) {
    if (!inScope(r, project)) continue;
    for (let i = 0; i < rgs.length; i++) {
      if (r[0] < rgs[i].from || r[0] >= rgs[i].to) continue;
      const a = acc[i];
      a.saved += r.saved;
      add(a.total, r); add(a.apps[r[1]] ||= blank(), r);
      if (r.mid) add(a.machines[r.mid] ||= blank(), r);
      let m = a.models.get(r.mk); if (!m) a.models.set(r.mk, m = { app: r[1], model: r[2], ...blank() });
      add(m, r);
    }
  }
  return acc.map(({ total, apps, machines, models, saved }) => {
    const inAll = total.in + total.cr + total.cw;
    return { total, apps, machines, models: [...models.values()], saved, hit: inAll ? total.cr / inAll * 100 : 0 };
  });
}
// Fill the cache for all six periods of a project at once.
function summarizeAllPeriods(project, list = PERIODS) {
  const rgs = list.map(k => range(k, minTs)), miss = rgs.filter(g => !calcCache.has(`s|${g.from}|${g.to}|${sk(project)}`));
  if (miss.length > 1) sumRanges(miss, project).forEach((v, i) => calcCache.set(`s|${miss[i].from}|${miss[i].to}|${sk(project)}`, v));
}
let minTs = 0, prepared = {};
function prepare() {
  validateMachineFilter();
  // Only the tools that are in use and not hidden count anywhere in the UI.
  const ids = appIds(), key = ids.join(','), mKey = state.machine, ownId = thisMachineId();
  if (prepared.rows === state.allRows && prepared.prices === state.data.prices && prepared.hist === state.data.priceHistory && prepared.key === key && prepared.machine === mKey && state.data.rows) return;
  const needBase = prepared.rows !== state.allRows || prepared.prices !== state.data.prices || prepared.hist !== state.data.priceHistory || prepared.key !== key || !state.allVisRows;
  prepared = { rows: state.allRows, prices: state.data.prices, hist: state.data.priceHistory, key, machine: mKey };
  calcCache.clear();
  if (needBase) {
    const vis = new Set(ids);
    state.allVisRows = state.allRows.filter(r => vis.has(r[1]));
    for (const r of state.allVisRows) {
      const p = priceOf(r[2], r[0]);
      r.cost = (r[3] * p.in + r[4] * p.out + r[5] * p.cacheRead + r[6] * p.cacheWrite5m + r[7] * p.cacheWrite1h) / 1e6;
      r.saved = r[5] * Math.max(0, p.in - p.cacheRead) / 1e6;
      r.tok = r[3] + r[4] + r[5] + r[6] + r[7];
      r.mk = r[1] + '|' + r[2];
      r.mid = r[11] || ownId;
    }
  }
  state.data.rows = mKey === 'all' ? state.allVisRows : state.allVisRows.filter(r => r.mid === mKey);
  minTs = Infinity;
  for (const r of state.data.rows) if (r[0] < minTs) minTs = r[0];
}

// ---------------------------------------------------------------- motion
// Numbers are rendered as <span class="num" data-k data-v data-kind>. After each render they count from the
// value last shown under the same key to the new one. Bars and meters grow on explicit changes (animate=true).
const REDUCED = matchMedia('(prefers-reduced-motion: reduce)'), DARK = matchMedia('(prefers-color-scheme: dark)');
// Clicking fast: animations get shorter in step with the clicks (down to 35 % of their length at 3 clicks a second),
// so each click still moves, but a count never runs behind the next click. Only real spamming (another input
// within 150 ms) skips them, and they come back with the next calmer click.
let lastInput = 0, inputGap = Infinity;
for (const ev of ['pointerdown', 'keydown']) addEventListener(ev, () => { const n = performance.now(); inputGap = n - lastInput; lastInput = n; }, true);
const recentInput = () => performance.now() - lastInput < 400;
const rapid = () => inputGap < 150 && recentInput();
const motionSpeed = () => recentInput() && inputGap < 900 ? Math.max(.35, Math.min(1, inputGap / 900)) : 1;
let motionPaused = false, motionScale = 1;
const motionOn = () => !motionPaused && !REDUCED.matches;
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
  const now = performance.now(), on = motionOn(), dur = (state.nextTween || 520) * motionScale;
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
  const want = s.language && s.language !== 'auto' ? s.language : systemLang();
  lang = I18N[want] ? want : 'en'; T = I18N[lang];
  document.documentElement.lang = lang;
  document.documentElement.dir = RTL_LANGS.has(lang) ? 'rtl' : 'ltr';
  const dark = s.theme === 'dark' || (s.theme !== 'light' && DARK.matches);
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  if (dark !== applyPrefs.dark) setToolColors();
  document.documentElement.classList.toggle('no-motion', REDUCED.matches);
  if (dark !== applyPrefs.dark) { applyPrefs.dark = dark; tt.setChrome?.(dark); }
  if (applyPrefs.lang === lang) return; // static texts only change with the language
  applyPrefs.lang = lang;
  for (const el of document.querySelectorAll('[data-i18n]')) el.textContent = t(el.dataset.i18n);
  for (const el of document.querySelectorAll('[data-i18n-title]')) el.title = t(el.dataset.i18nTitle);
  for (const el of document.querySelectorAll('[data-i18n-ph]')) el.placeholder = t(el.dataset.i18nPh);
}
DARK.addEventListener('change', () => render());

// Views switch inside the page, without touching the URL: Chromium stops a page that navigates (even just
// its #hash) more than ~200 times in 10 s, so clicking the menu fast froze it for seconds.
let here = location.hash;
function go(hash) { here = hash; route(); }
document.addEventListener('click', e => {
  const a = e.target.closest('a[href^="#"]');
  if (!a || e.defaultPrevented || e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey) return;
  e.preventDefault();
  if (!wasPressed(a)) go(a.getAttribute('href'));
});
// Menu, period buttons, projects and period rows switch when the mouse button goes down, not up. Waiting for
// the click lost fast clicks: a click with the mouse moving a little started dragging the link (the 🚫 cursor)
// or selecting text, and then no click came at all. The click that follows the press is ignored.
let pressed = null;
const pressKey = el => (el.getAttribute('href') || '') + '|' + (el.dataset.p || '') + '|' + (el.closest('#pr-ledger') ? 'pr' : '');
const wasPressed = el => { const hit = pressed && pressed.key === pressKey(el) && performance.now() - pressed.t < 1500; if (hit) pressed = null; return hit; };
addEventListener('dragstart', e => e.preventDefault());
document.addEventListener('pointerdown', e => {
  pressed = null;
  if (e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
  const el = e.target.closest('.nav a[href^="#"], #periods button[data-p], tr[data-p]');
  if (!el) return;
  e.preventDefault(); // no text selection, no drag
  pressed = { key: pressKey(el), t: performance.now() };
  if (el.matches('a')) go(el.getAttribute('href'));
  else if (el.matches('#periods button')) {
    if (el.dataset.p !== state.period) setPeriod(el.dataset.p);
    if (el.dataset.p === 'custom') openRangeMenu(el, 'top');
  }
  else pickPeriodRow(el);
}, true);
function pickPeriodRow(tr) {
  const p = tr.dataset.p;
  if (tr.closest('#pr-ledger')) {
    state.projPeriod = localStorage.projPeriod = p; render();
    // the redraw replaced the tile: open from the new one (the old one is gone and sits at 0,0)
    if (p === 'custom') afterRender(() => openRangeMenu(document.querySelector('#pr-ledger tr[data-p="custom"]') || tr, 'pr'));
  } else if (p !== state.period) setPeriod(p);
}
function route() {
  const [v, ...rest] = here.replace(/^#/, '').split('/');
  state.view = VIEWS.includes(v) ? v : 'overview';
  if (state.view === 'projects') {
    const raw = rest.join('/');
    try { state.project = rest.length ? decodeURIComponent(raw) : null; } catch { state.project = rest.length ? raw : null; }
  }
  for (const el of document.querySelectorAll('.nav a')) el.setAttribute('aria-current', el.dataset.view === state.view ? 'page' : 'false');
  for (const v2 of VIEWS) $('view-' + v2).hidden = v2 !== state.view;
  closeMoveMenu(); closeRangeMenu();
  const changed = state.lastView !== state.view;
  state.lastView = state.view;
  render(changed);
}
addEventListener('hashchange', () => go(location.hash));

function renderNav() {
  const nav = document.querySelector('.nav'), order = (state.data.settings?.nav || []).map(x => x.id).filter(v => VIEWS.includes(v));
  for (const v of VIEWS) if (!order.includes(v)) order.push(v);
  const cur = [...nav.querySelectorAll('a[data-view]')].map(a => a.dataset.view);
  if (cur.join() !== order.join()) for (const v of order) nav.appendChild(nav.querySelector(`[data-view="${v}"]`));
  for (const v of order) {
    const a = nav.querySelector(`[data-view="${v}"]`);
    const hidden = (state.data.settings?.nav || []).some(x => x.id === v && !x.visible) && v !== 'overview' && v !== 'settings';
    a.hidden = hidden;
  }
}
function renderSwitch() {
  const sw = $('periods');
  sw.querySelectorAll('button').forEach(b => {
    b.textContent = b.dataset.p === 'custom' ? (state.period === 'custom' ? customText() : t('period.custom')) : t('period.' + b.dataset.p);
    b.setAttribute('aria-selected', b.dataset.p === state.period);
  });
  // Projects have their own period (the tiles in a project); the list always shows all time
  $('periods').hidden = ['limits', 'prices', 'settings', 'sessions', 'projects'].includes(state.view);
  // render() already runs right before a frame: place the thumb now, not one frame later
  const on = sw.querySelector('[aria-selected="true"]');
  if (on && !sw.hidden && on.offsetWidth) { $('thumb').style.width = on.offsetWidth + 'px'; $('thumb').style.transform = `translateX(${on.offsetLeft}px)`; }
  // Show the machine switcher only when 2+ active computers are synced (and not on Prices).
  const msBtn = $('machineSwitch');
  if (msBtn) {
    const showMs = multiMachine() && state.view !== 'prices';
    msBtn.hidden = !showMs;
    if (showMs) {
      const filtered = state.machine !== 'all';
      msBtn.classList.toggle('filtered', filtered);
      const mHtml = filtered
        ? `<i class="m-dot" style="background:${machineColor(state.machine)}"></i><span>${esc(machineName(state.machine))}</span>${CHEVRON}`
        : `${ICON_MONITOR}<span>${esc(t('sync.allShort', { n: activeMachines().length }))}</span>${CHEVRON}`;
      if (msBtn._html !== mHtml) { msBtn.innerHTML = mHtml; msBtn._html = mHtml; }
      msBtn.title = filtered ? t('sync.showing', { name: machineName(state.machine) }) : t('sync.all');
    }
  }
  // Show the currency switch across views that display money (Prices are always USD per 1M tokens).
  $('curSwitch').hidden = state.view === 'prices';
  const c = currency(), html = `${flagHtml(curFlag(c), 'sm')}<b>${esc(curSymbol(c))}</b>${curSymbol(c) === c ? '' : `<span>${c}</span>`}${CHEVRON}`;
  if ($('curSwitch')._html !== html) { $('curSwitch').innerHTML = html; $('curSwitch')._html = html; $('curSwitch').title = curName(c); }
}
$('machineSwitch')?.addEventListener('click', () => {
  const b = $('machineSwitch');
  openPicker(b, () => [
    ['all', t('sync.all'), t('sync.count', { n: activeMachines().length })],
    ...activeMachines().map(m => [m.id, m.name || m.id, (m.this ? t('sync.this') + ' · ' : '') + fmtTok(m.tokens || 0)]),
  ], state.machine, id => setMachineFilter(id));
});
function renderLocalMachineNote(el) {
  if (!el) return;
  const show = multiMachine() && state.machine !== 'all' && state.machine !== thisMachineId();
  el.hidden = !show;
  if (show) el.textContent = t('sync.localOnly', { name: machineName(thisMachineId()) });
}

// ---------------------------------------------------------------- render
// render() redraws at once, so a click shows in the very next frame. Asked again within the same frame
// (fast clicks, a click plus a data update), the extra redraws merge into one just before the next frame.
let renderQueued = false, renderAnimate = false, lastRender = -1e9;
const afterRenderFns = [];
const afterRender = fn => { afterRenderFns.push(fn); render(); };
function flushRender() {
  renderQueued = false;
  const a = renderAnimate; renderAnimate = false;
  try { renderNow(a); } catch (e) { console.error(e); }
  lastRender = performance.now();
  for (const fn of afterRenderFns.splice(0)) try { fn(); } catch (e) { console.error(e); }
}
function render(animate) {
  renderAnimate ||= !!animate;
  if (renderQueued) return;
  if (performance.now() - lastRender > 16) return flushRender();
  renderQueued = true;
  requestAnimationFrame(flushRender);
}
function renderNow(animate) {
  if (!state.data) return;
  motionPaused = rapid();
  if (motionPaused) animate = false;
  const ms = motionSpeed();
  if (ms !== motionScale) { motionScale = ms; document.documentElement.style.setProperty('--mf', ms); }
  applyPrefs();
  prepare();
  if (NOTCH) return renderNotch();
  if (MINI) return renderMini();
  renderSwitch();
  renderNav();
  $('pageTitle').textContent = state.view === 'projects' && state.project != null ? scopeName(state.project) : t('nav.' + state.view);
  const rg = range(state.period, minTs);
  if (state.view === 'overview') renderDashboard('ov', rg, null);
  if (state.view === 'projects') renderProjects(range('all', minTs));
  if (state.view === 'limits') { renderLocalMachineNote($('limLocalNote')); renderLimits($('limitsFull'), false); }
  if (state.view === 'sessions') { renderLocalMachineNote($('sessLocalNote')); renderSessions($('sessionsAll'), null, 30); }
  if (state.view === 'prices') { renderPrices(); renderPriceHistory(); }
  if (state.view === 'settings') renderSettings();
  runNumbers();
  animateWidths(document.body, !!animate);
  const v = $('view-' + state.view);
  if (animate) { v.classList.remove('enter'); void v.offsetWidth; if (motionOn()) v.classList.add('enter'); }
  else if (motionPaused) v.classList.remove('enter');
  renderLive();
  renderUpdate();
  renderHelpDot();
  if (tourIdx >= 0) placeTour();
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
  summarizeAllPeriods(project, [...PERIODS, 'custom']); // one walk over the rows for the numbers, the period table and the hero height
  const s = summarize(rg.from, rg.to, project);
  holdHeroHeight(p, project);
  renderHero(p, s);
  renderSplit($(p + '-split'), s);
  renderMachineBar($(p + '-machines'), s, p === 'pr');
  if (p === 'ov') { renderAdvice($('ov-advice')); renderLimits($('ov-limits'), true); renderOptimize($('ov-optimize')); }
  renderChart($(p + '-chart'), $(p + '-chartTitle'), rg, project, periodFor(p), p);
  renderNotes(p, rg, project);
  renderModels($(p + '-models'), $(p + '-modelNote'), s);
  renderLedger($(p + '-ledger'), project);
  if (p === 'ov') { renderRhythm($('ov-rhythm')); renderYear($('ov-year')); }
  if (p === 'pr') renderSessions($('pr-sessions'), project, 6);
}

// Switching the period must not move the period rows under the pointer (the next click hit another row).
// The rows sit right below the numbers, so the numbers keep the height of their tallest period (worked out
// once per view, project, width and data); everything that changes length comes after the rows.
function holdHeroHeight(p, project) {
  const st = state.data.settings || {}, col = $(p + '-hero').parentElement;
  const base = `hh|${p}|${sk(project)}|${lang}|${currency()}|${st.dailyBudget}|${st.monthlyBudget}|${state.custom.from}|${state.custom.to}`, key = base + '|' + col.clientWidth;
  let h = calcCache.get(key);
  if (h === undefined) calcCache.set(key, h = measureHero(p, project, col));
  col.style.minHeight = h + 'px';
}
// The tallest the numbers get over all periods, measured in a hidden copy inside the same box (same styles),
// so the page itself is not laid out seven times.
function measureHero(p, project, col) {
  summarizeAllPeriods(project, [...PERIODS, 'custom']);
  const box = document.createElement('div');
  box.className = 'hero-measure'; box.style.width = col.clientWidth + 'px';
  col.parentElement.appendChild(box);
  let h = 0;
  for (const k of [...PERIODS, 'custom']) {
    const r = range(k, minTs), x = heroParts(p, summarize(r.from, r.to, project), k);
    box.innerHTML = `<p class="lead">${esc(x.lead)}</p><div>${x.hero}</div><div>${x.extra}</div>`;
    h = Math.max(h, box.offsetHeight);
  }
  box.remove();
  return h;
}
// The project detail can show another period than the list: clicking its own "All periods" table changes
// only the detail. The period switch at the top sets both again.
state.projPeriod = [...PERIODS, 'custom'].includes(localStorage.projPeriod) ? localStorage.projPeriod : 'all';
const periodFor = p => p === 'pr' ? state.projPeriod : state.period;
const periodsOf = p => p === 'pr' ? [...PERIODS, 'custom'] : PERIODS;
function renderHero(p, s, per = periodFor(p)) {
  const x = heroParts(p, s, per);
  $(p + '-lead').textContent = x.lead;
  $(p + '-hero').innerHTML = x.hero;
  $(p + '-extra').innerHTML = x.extra;
}
function heroParts(p, s, per) {
  const calls = s.total.calls, scope = p + '-', project = p === 'pr' ? state.project : null;
  let hero;
  if (!calls) {
    const last = memo(`last|${sk(project)}`, () => state.data.rows.reduce((m, r) => inScope(r, project) ? Math.max(m, r[0]) : m, 0));
    hero = `<div class="fig-row">${num(scope + 'tok', 0, 'tokbig', 'b')}<span>${t('hero.tokens', { n: 0, calls: plural(0, T.calls) })}</span></div>
      <div class="fig-row">${num(scope + 'cost', 0, 'curbig', 'b')}<span>${t('hero.cost')}</span></div>
      <p class="note">${last ? t('hero.last', { when: whenText(last) }) : t('hero.empty')}</p>`;
  } else {
    hero = `<div class="fig-row">${num(scope + 'tok', s.total.tokens, 'tokbig', 'b')}<span>${t('hero.tokens', { n: num(scope + 'calls', calls, 'int'), calls: plural(calls, T.calls) })}</span></div>
      <div class="fig-row">${num(scope + 'cost', toCur(s.total.cost), 'curbig', 'b')}<span>${t('hero.cost')}</span></div>`;
  }
  return { lead: per === 'custom' ? customText() : t('lead.' + per), hero, extra: heroExtra(s, p, per) };
}
function heroExtra(s, p, per) {
  const out = [];
  if (s.saved > 0.005) out.push(t('hero.saved', { money: fmtMoney(s.saved), pct: nf(0).format(s.hit) }));
  const rg = range(per, minTs), now = Date.now();
  if (p === 'pr') { // a project that reads much less from cache than the rest of your work: say why that usually happens
    const all = summarize(rg.from, rg.to), inAll = s.total.in + s.total.cr + s.total.cw;
    if (inAll >= 1e6 && all.hit - s.hit >= 15) out.push(`<span class="hint">${t('hero.cacheLow', { pct: nf(0).format(s.hit), avg: nf(0).format(all.hit) })}</span>`);
  }
  if (per === 'today') { // spend over the last hour, for "how fast am I burning right now"
    let hour = 0;
    for (const r of state.data.rows) if (r[0] >= now - 2 * 3600e3 && inScope(r, p === 'pr' ? state.project : null)) hour += r.cost * Math.max(0, Math.min(1, (r[0] + 3600e3 - (now - 3600e3)) / 3600e3));
    if (hour > 0.005) out.push(t('hero.rate', { money: fmtMoney(hour) }));
  }
  if (['week', 'month', 'year'].includes(per) && now > rg.from && now < rg.to && s.total.cost > 0) {
    const done = (now - rg.from) / (rg.to - rg.from), band = per === 'year' ? null : forecastBand(s.total.cost, rg, p === 'pr' ? state.project : null);
    if (band) out.push(t('hero.forecastRange.' + per, { low: fmtMoney(band[0]), high: fmtMoney(band[1]) }));
    else if (done > 0.05) out.push(t('hero.forecast.' + per, { money: fmtMoney(s.total.cost / done) }));
  }
  if (p === 'ov' && per === 'month') {
    const plans = appIds().map(k => [k, planPriceUsd(k)]).filter(([, v]) => v > 0);
    const price = plans.reduce((a, [, v]) => a + v, 0), cost = plans.reduce((a, [k]) => a + (s.apps[k]?.cost || 0), 0);
    if (price > 0 && cost > 0.005) out.push(t('hero.planValue', { x: nf(1).format(cost / price), money: fmtMoney(price) }));
  }
  let bar = '';
  const st = state.data.settings || {};
  const budget = p === 'ov' ? (per === 'today' ? st.dailyBudget : per === 'month' ? st.monthlyBudget : 0) : 0;
  if (budget > 0) {
    const pct = toCur(s.total.cost) / budget * 100;
    bar = `<div class="budget"><div class="row"><span>${t(per === 'today' ? 'budget.daily' : 'budget.monthly')}: ${moneyFmt(budget, 0).format(budget)}</span><b>${nf(0).format(pct)}%</b></div>
      ${meter(Math.min(100, pct), pct >= 100 ? 'full' : pct >= 80 ? 'hi' : '', 'budget')}</div>`;
  }
  return out.map(x => `<p class="saved">${x}</p>`).join('') + bar;
}
// Week or month forecast as a range: what is spent so far plus the days left at a quiet (25th percentile) and a
// busy (75th percentile) day of the last 28 days. Needs 7 days with usage; a range under 10 % wide is not worth it.
function forecastBand(spent, rg, project) {
  const now = Date.now(), today = new Date(); today.setHours(0, 0, 0, 0);
  const sorted = memo(`fb|${+today}|${sk(project)}`, () => { // one walk over the rows per day and project
    const from = +today - 28 * DAY, days = new Array(28).fill(0);
    for (const r of state.data.rows) if (r[0] >= from && r[0] < +today && inScope(r, project)) days[Math.min(27, Math.floor((r[0] - from) / DAY))] += r.cost;
    return days.filter(v => v >= 0.005).length < 7 ? null : days.sort((a, b) => a - b);
  });
  if (!sorted) return null;
  const q = f => sorted[Math.floor(f * (sorted.length - 1))];
  const left = Math.max(0, (rg.to - now) / DAY);
  const low = spent + left * q(0.25), high = spent + left * q(0.75);
  return high > low * 1.1 ? [low, high] : null;
}
const meter = (pct, cls = '', key = '') => `<div class="meter"><span class="${cls}" ${key ? `data-wk="${esc(key)}"` : ''} style="width:${Math.max(0, Math.min(100, pct)).toFixed(2)}%"></span></div>`;

// Up to six tools side by side; with more, the five biggest of the period and one "Other tools (N)" for the rest.
function splitItems(s) {
  const all = appList().map(([k, a]) => [k, a, s.apps[k] || blank()]);
  if (all.length <= 6) return all;
  const used = all.filter(x => x[2].calls).sort((x, y) => y[2].cost - x[2].cost || y[2].tokens - x[2].tokens);
  if (used.length <= 6) return used.length ? used : all.slice(0, 3);
  const rest = used.slice(5), sum = { ...blank() };
  for (const [, , v] of rest) { sum.cost += v.cost; sum.tokens += v.tokens; sum.calls += v.calls; }
  return [...used.slice(0, 5), ['other', { name: t('split.other', { n: rest.length }), color: 'var(--graphite)' }, sum]];
}
function renderSplit(el, s) {
  const T0 = s.total.tokens || 1, items = splitItems(s);
  el.innerHTML = `<div class="rail" role="img" aria-label="${t('split.aria')}">` +
    appList().map(([k, a]) => `<span data-wk="rail-${el.id}-${k}" style="width:${((s.apps[k]?.tokens || 0) / T0 * 100).toFixed(2)}%;background:${a.color}"></span>`).join('') +
    `</div><div class="tools" data-count="${items.length}">` + items.map(([k, a, v]) =>
      `<div class="tool ${v.calls ? '' : 'none'}" style="--c:${a.color}"><div class="who">${k === 'other' ? '' : toolMark(k)}<span>${esc(a.name)}</span></div>
        <div class="fig">${money('split-' + el.id + k, v.cost)}</div><div class="sub">${t('split.sub', { tok: fmtTok(v.tokens), pct: Math.round(v.tokens / T0 * 100) })}</div></div>`).join('') + '</div>';
}

// ---------------------------------------------------------------- chart
// Same buckets as last time (currency, metric or live data changed): bars morph to their new height.
// New buckets (another period or project): the chart is rebuilt and bars grow in.
// ---- notes on days: "switched to Opus", "big refactor"; one project, or all (project '')
const noteTs = n => { const [y, m, d] = n.day.split('-').map(Number); return new Date(y, m - 1, d).getTime(); };
// Overview shows every note; a project shows its own notes and the ones for all projects
const noteIn = (n, project) => project == null || !n.project || n.project === project || projOk(n.project, project);
const notesIn = (from, to, project) => (state.data.settings?.notes || []).filter(n => { const x = noteTs(n); return x >= from && x < to && noteIn(n, project); });
function renderNotes(p, period0, project) {
  const box = $(p + '-notes'); if (!box || box.contains(document.activeElement)) return;
  const list = notesIn(period0.from, period0.to, project);
  const html = list.map(n => `<li><span class="nd">${esc(new Date(noteTs(n)).toLocaleDateString(locale(), { day: 'numeric', month: 'short' }))}</span><span class="nt">${esc(n.text)}</span>` +
    (project == null && n.project ? `<span class="np">${esc(scopeName(n.project))}</span>` : '') +
    `<button class="x" data-del="${esc(JSON.stringify([n.day, n.project, n.text]))}" aria-label="${esc(t('note.del'))}" title="${esc(t('note.del'))}">×</button></li>`).join('');
  const sig = html + '|' + t('note.add');
  if (box._sig === sig) return;
  box._sig = sig;
  box.innerHTML = (list.length ? `<ul>${html}</ul>` : '') + `<button class="ghost small" data-add>${t('note.add')}</button>` +
    `<form class="note-form" hidden><input type="date" required aria-label="${esc(t('note.day'))}"><input type="text" maxlength="140" required placeholder="${esc(t('note.ph'))}" aria-label="${esc(t('note.text'))}"><button class="small">${t('note.save')}</button></form>`;
  box._project = project;
}
['ov', 'pr'].forEach(p => {
  const box = $(p + '-notes'); if (!box) return;
  box.addEventListener('click', e => {
    const add = e.target.closest('[data-add]'), del = e.target.closest('[data-del]');
    if (add) {
      const f = box.querySelector('form'); f.hidden = false; add.hidden = true;
      f.elements[0].value = ymd(Date.now()); f.elements[0].max = ymd(Date.now()); f.elements[1].focus();
    }
    if (del) {
      const [day, project, text] = JSON.parse(del.dataset.del);
      box._sig = null;
      saveSettings({ notes: (state.data.settings.notes || []).filter(n => !(n.day === day && n.project === project && n.text === text)) });
    }
  });
  box.addEventListener('submit', e => {
    e.preventDefault();
    const f = e.target, day = f.elements[0].value, text = f.elements[1].value.trim();
    if (!/^\d{4}-\d{2}-\d{2}$/.test(day) || !text) return;
    const project = box._project == null ? '' : box._project;
    f.hidden = true; document.activeElement?.blur(); box._sig = null;
    saveSettings({ notes: [...(state.data.settings.notes || []), { day, project, text: text.slice(0, 140) }] });
  });
  box.addEventListener('keydown', e => { if (e.key === 'Escape' && e.target.closest('form')) { e.target.blur(); box._sig = null; render(); } });
});
function renderMachineBar(el, s, isProj) {
  if (!el) return;
  if (!multiMachine()) { el.hidden = true; return; }
  if (state.machine !== 'all') {
    el.hidden = false;
    el.className = 'mach-bar filtered';
    el.innerHTML = `<i class="m-dot" style="background:${machineColor(state.machine)}"></i><span>${esc(t('sync.showing', { name: machineName(state.machine) }))}</span><button type="button" class="link" data-mfilter="all">${esc(t('sync.showAll'))}</button>`;
    return;
  }
  const active = activeMachines();
  const list = active.map(m => ({ m, v: s.machines?.[m.id] || blank() })).filter(x => x.v.calls > 0 || !isProj).sort((a, b) => b.v.cost - a.v.cost || b.v.tokens - a.v.tokens);
  if (!list.length || (isProj && list.length === 1 && !s.total.calls)) { el.hidden = true; return; }
  const totalCost = list.reduce((a, x) => a + x.v.cost, 0);
  const totalTok = list.reduce((a, x) => a + x.v.tokens, 0) || 1;
  el.hidden = false;
  el.className = 'mach-bar';
  const rail = list.filter(x => x.v.tokens > 0).map(x => `<span style="width:${(x.v.tokens / totalTok * 100).toFixed(2)}%;background:${machineColor(x.m.id)}"></span>`).join('');
  const chips = list.map(({ m, v }) => {
    const share = totalCost > 0 ? v.cost / totalCost * 100 : (v.tokens / totalTok * 100);
    return `<button type="button" class="mach-chip" data-mfilter="${esc(m.id)}" title="${esc(fmtTok(v.tokens))}"><i class="m-dot" style="background:${machineColor(m.id)}"></i><span>${esc(m.name || m.id)}${m.this ? ` <small>(${esc(t('sync.this'))})</small>` : ''}</span><b>${fmtMoney(v.cost)}</b><small>${nf(0).format(share)}%</small></button>`;
  }).join('');
  el.innerHTML = `<div class="mach-bar-head"><span>${esc(t('sync.breakdown'))}</span><div class="rail">${rail}</div></div><div class="mach-chips">${chips}</div>`;
}
document.addEventListener('click', e => {
  const mf = e.target.closest('[data-mfilter]');
  if (mf) setMachineFilter(mf.dataset.mfilter);
});
function renderChart(el, titleEl, period0, project, period, p) {
  const cost = state.metric === 'cost', fmt = cost ? fmtMoney : fmtTok;
  const byMachine = multiMachine() && state.machine === 'all' && state.chartBy === 'machine';
  // bars per hour/day/week/month/year as picked; rows still only from the period itself
  const unit = chartUnit(period0), rg = { from: alignTo(period0.from, unit), to: period0.to, lo: period0.from, unit };
  const { bs, tot } = memo(`c|${rg.from}|${rg.lo}|${rg.to}|${unit}|${sk(project)}|${cost}|${byMachine ? 'm' : 't'}`, () => chartBuckets(rg, project, cost, byMachine));
  // the period before, drawn as outlines behind the bars (same position = same day of the week, of the month...)
  const before = state.compare ? prevRange(period, period0) : null;
  let prevTot = null;
  if (before) {
    const pg = { from: alignTo(before.from, unit), to: before.to, lo: before.from, unit };
    prevTot = memo(`c|${pg.from}|${pg.lo}|${pg.to}|${unit}|${sk(project)}|${cost}|${byMachine ? 'm' : 't'}`, () => chartBuckets(pg, project, cost, byMachine)).tot;
  }
  renderChartTools(p, period0, unit, period);
  const max = Math.max(0, ...tot, ...(prevTot || []));
  titleEl.textContent = t('chart.' + unit);
  renderCompareNote(p, tot, prevTot, bs, unit, fmt);
  if (!max) { el.innerHTML = `<div class="empty">${t('chart.empty')}</div>`; el._sig = null; return; }
  const W = el.clientWidth, H = el.clientHeight, L = 70, B = 22, TP = 6;
  if (W < 200) return; // not laid out yet; the ResizeObserver redraws
  const n = bs.length, slot = (W - L) / n, bw = Math.max(2, Math.min(30, slot * .62));
  const top = niceMax(max), y = v => TP + (H - TP - B) * (1 - v / top);
  const series = byMachine ? activeMachines().map(m => m.id) : appIds();
  const geo = []; // [y, height] per bucket x series, stacked
  bs.forEach(b => { let acc = 0; for (const k of series) { const v = b.v[k] || 0, y1 = y(acc + v), h = v ? Math.max(1.5, y(acc) - y1) : 0; geo.push([v ? y1 : y(acc), h]); acc += v; } });
  const notes = notesIn(rg.from, rg.to, project), bNotes = bs.map(b => notes.filter(x => { const ts = noteTs(x); return ts >= b.t && ts < bnext(b.t, rg.unit); }));
  const sig = [rg.from, rg.unit, n, W, H, project, series.join(','), byMachine ? 'm' : 't', !!prevTot, JSON.stringify(notes)].join('|');
  Object.assign(el, { _bs: bs, _tot: tot, _prev: prevTot, _fmt: fmt, _unit: rg.unit, _notes: bNotes, _byMachine: byMachine });
  const ghost = i => { const v = prevTot?.[i] || 0; return [y(v), v ? Math.max(1.5, y(0) - y(v)) : 0]; };
  if (el._sig === sig && el.querySelector('svg')) {
    el.querySelectorAll('rect.seg').forEach((r, i) => { r.style.y = geo[i][0] + 'px'; r.style.height = geo[i][1] + 'px'; });
    el.querySelectorAll('rect.prev').forEach((r, i) => { const [gy, gh] = ghost(i); r.style.y = gy + 'px'; r.style.height = gh + 'px'; });
    el.querySelectorAll('text.ax').forEach((tx, i) => { tx.textContent = fmt(top * (i + 1) / 3); });
    return;
  }
  el._sig = sig;
  const css = getComputedStyle(document.documentElement), col = k => byMachine ? machineColor(k) : css.getPropertyValue('--' + colorVar(k)).trim();
  let s = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="${esc(titleEl.textContent)}" class="${motionOn() ? 'grow' : ''}">`;
  for (let i = 1; i <= 3; i++) { const v = top * i / 3; s += `<line class="gl" x1="${L}" x2="${W}" y1="${y(v)}" y2="${y(v)}"/><text class="ax" x="${L - 10}" y="${y(v) + 4}" text-anchor="end">${fmt(v)}</text>`; }
  const every = Math.max(1, Math.ceil(n / Math.floor((W - L) / 34)));
  bs.forEach((b, i) => {
    const x = L + slot * i + (slot - bw) / 2;
    if (prevTot) { const [gy, gh] = ghost(i), gx = Math.max(L, x - Math.min(4, slot * .12)); s += `<rect class="prev" x="${gx}" width="${bw + (x - gx) * 2}" style="y:${gy}px;height:${gh}px"/>`; }
    s += `<g class="bar" style="--i:${i}">` + series.map((k, j) => { const [gy, gh] = geo[i * series.length + j]; return `<rect class="seg" x="${x}" width="${bw}" style="y:${gy}px;height:${gh}px" fill="${col(k)}"/>`; }).join('') + '</g>';
    if (i % every === 0) s += `<text x="${x + bw / 2}" y="${H - 5}" text-anchor="middle">${blabel(b.t, rg.unit)}</text>`;
    if (bNotes[i].length) s += `<circle class="note-dot" cx="${x + bw / 2}" cy="${H - B}" r="4"/>`;
    s += `<rect class="hit" data-i="${i}" x="${L + slot * i}" y="${TP}" width="${slot}" height="${H - TP - B}"/>`;
  });
  const nowI = bs.findIndex(b => Date.now() >= b.t && Date.now() < bnext(b.t, rg.unit));
  if (nowI >= 0 && nowI < n - 1) { const x = L + slot * (nowI + 1); s += `<line class="now" x1="${x}" x2="${x}" y1="${TP}" y2="${H - B}"/>`; }
  el.innerHTML = s + `<line class="base" x1="${L}" x2="${W}" y1="${H - B}" y2="${H - B}"/></svg>`;
  const tip = $('tip');
  el.querySelectorAll('.hit').forEach(h => {
    h.onmousemove = e => {
      const i = +h.dataset.i, b = el._bs[i], f = el._fmt;
      const rowsHtml = el._byMachine
        ? activeMachines().filter(m => b.v[m.id]).map(m => `<div class="r"><span><i style="background:${machineColor(m.id)}"></i>${esc(m.name || m.id)}</span><b>${f(b.v[m.id])}</b></div>`).join('')
        : appList().filter(([k]) => b.v[k]).map(([k, a]) => `<div class="r"><span><i style="background:${a.color}"></i>${esc(a.name)}</span><b>${f(b.v[k])}</b></div>`).join('');
      tip.innerHTML = `<div class="h">${blabel(b.t, el._unit, true)}</div>` + rowsHtml +
        (el._tot[i] ? '' : `<div class="r"><span>${t('chart.none')}</span></div>`) +
        (el._prev ? `<div class="r prev-r"><span>${t('chart.prev')}</span><b>${f(el._prev[i] || 0)}</b></div>` : '') +
        (el._notes[i] || []).map(x => `<div class="r note-r"><span>✎ ${esc(x.text)}</span></div>`).join('');
      tip.hidden = false;
      tip.style.left = Math.min(e.clientX + 14, innerWidth - tip.offsetWidth - 8) + 'px'; tip.style.top = e.clientY + 16 + 'px';
    };
    h.onmouseleave = () => { tip.hidden = true; };
  });
}
function chartBuckets(rg, project, cost, byMachine = false) {
  const bs = []; for (let x = rg.from; x < rg.to; x = bnext(x, rg.unit)) bs.push({ t: x, v: {} });
  const starts = bs.map(b => b.t), first = rg.lo ?? rg.from;
  for (const r of state.data.rows) {
    if (r[0] < first || r[0] >= rg.to || !inScope(r, project)) continue;
    let lo = 0, hi = starts.length - 1; // last bucket starting at or before the row
    while (lo < hi) { const mid = (lo + hi + 1) >> 1; if (starts[mid] <= r[0]) lo = mid; else hi = mid - 1; }
    const b = bs[lo], key = byMachine ? r.mid : r[1];
    b.v[key] = (b.v[key] || 0) + (cost ? r.cost : r.tok);
  }
  return { bs, tot: bs.map(b => Object.values(b.v).reduce((a, x) => a + x, 0)) };
}
// Above the chart: how to group the bars, and "compare with the period before".
function renderChartTools(p, period0, unit, period) {
  const units = unitsFor(period0), box = $(p + '-tools');
  const segs = units.length > 1 ? `<div class="seg small" role="group" aria-label="${t('chart.group')}">` + units.map(u => `<button data-unit="${u}" aria-pressed="${u === unit}">${t('grp.' + u)}</button>`).join('') + '</div>' : '';
  const bySeg = multiMachine() && state.machine === 'all'
    ? `<div class="seg small" role="group"><button data-chartby="tool" aria-pressed="${state.chartBy !== 'machine'}">${t('chart.byTool')}</button><button data-chartby="machine" aria-pressed="${state.chartBy === 'machine'}">${t('chart.byMachine')}</button></div>` : '';
  const can = !!prevRange(period, period0);
  const html = bySeg + segs + `<button class="chip" data-cmp aria-pressed="${state.compare && can}" ${can ? '' : 'disabled'} title="${t(can ? 'chart.compareTip' : 'chart.compareNo')}">${t('chart.compare')}</button>`;
  if (box._html !== html) { box.innerHTML = html; box._html = html; }
}
// "This period 1.2 bn · before 0.9 bn · +33 %": the period before only up to the same point in time.
function renderCompareNote(p, tot, prevTot, bs, unit, fmt) {
  const el = $(p + '-cmpNote');
  // while comparing, the line keeps its place even when there is nothing to compare ("All time"): nothing below moves
  if (!prevTot) { el.innerHTML = '&nbsp;'; el.hidden = !state.compare; el.style.visibility = 'hidden'; return; }
  el.style.visibility = '';
  const now = Date.now(), nowI = bs.findIndex(b => now >= b.t && now < bnext(b.t, unit)), upto = nowI >= 0 ? nowI : tot.length - 1;
  const a = tot.reduce((x, v) => x + v, 0), b = prevTot.slice(0, upto + 1).reduce((x, v) => x + v, 0);
  const d = b ? (a - b) / b * 100 : null;
  el.hidden = false;
  el.innerHTML = t('chart.cmpNote', { a: `<b>${fmt(a)}</b>`, b: `<b>${fmt(b)}</b>` }) + (d == null ? '' : ` <span class="${d > 0 ? 'up' : 'down'}">${d > 0 ? '+' : ''}${nf(0).format(d)}%</span>`);
}
document.addEventListener('click', e => {
  const cb = e.target.closest('[data-chartby]');
  if (cb) { state.chartBy = localStorage.chartBy = cb.dataset.chartby; render(); return; }
  const u = e.target.closest('[data-unit]');
  if (u) { state.chartUnit = localStorage.chartUnit = u.dataset.unit; render(); return; }
  const c = e.target.closest('[data-cmp]');
  if (c && !c.disabled) { state.compare = !state.compare; localStorage.compare = state.compare ? '1' : '0'; render(); }
});

// ---- your own range: a calendar panel under the "Range" button (or the project's range tile).
// Click the first day, then the last; quick picks on the left. Future days can't be picked.
const RANGE_PRESETS = ['7', '30', '90', 'tm', 'pm', 'ty'];
function presetRange(q) {
  const d = new Date(), t0 = +sod(d);
  if (q === 'tm') return [ymd(+new Date(d.getFullYear(), d.getMonth(), 1)), ymd(t0)];
  if (q === 'pm') return [ymd(+new Date(d.getFullYear(), d.getMonth() - 1, 1)), ymd(+new Date(d.getFullYear(), d.getMonth(), 0))];
  if (q === 'ty') return [ymd(+new Date(d.getFullYear(), 0, 1)), ymd(t0)];
  return [ymd(+new Date(d.getFullYear(), d.getMonth(), d.getDate() - (Number(q) - 1))), ymd(t0)];
}
const presetLabel = q => /^\d+$/.test(q) ? t('range.last', { n: q }) : t('range.' + q);
function openRangeMenu(anchor, target) {
  const m = $('rangeMenu');
  m._target = target;
  m._draft = { from: state.custom.from, to: state.custom.to, end: 'from', hover: null };
  const to = new Date(dayStart(state.custom.to));
  m._month = +new Date(to.getFullYear(), to.getMonth(), 1);
  m.innerHTML = `<div class="cal-side">${RANGE_PRESETS.map(q => `<button type="button" data-q="${q}">${presetLabel(q)}</button>`).join('')}</div><div class="cal-main"></div>`;
  renderCalendar();
  m.hidden = false;
  const r = anchor.getBoundingClientRect(), w = m.offsetWidth;
  m.style.left = Math.max(8, Math.min(r.right - w, innerWidth - w - 8)) + 'px';
  const h = m.offsetHeight, fits = r.bottom + 8 + h <= innerHeight - 8;
  m.style.top = (fits ? r.bottom + 8 : Math.max(8, r.top - 8 - h)) + 'px'; // under the button, or above it when there is no room
}
const fullDay = s => new Date(dayStart(s)).toLocaleDateString(locale(), { day: 'numeric', month: 'short', year: 'numeric' });
function renderCalendar() {
  const m = $('rangeMenu'), d = m._draft, month = new Date(m._month), today = ymd(Date.now());
  // while picking the end, the range follows the pointer
  const a = d.from, b = d.end === 'to' && d.hover ? d.hover : d.to, lo = a < b ? a : b, hi = a < b ? b : a;
  const first = new Date(month.getFullYear(), month.getMonth(), 1), start = new Date(first.getFullYear(), first.getMonth(), 1 - (first.getDay() + 6) % 7);
  const wd = Array.from({ length: 7 }, (_, i) => new Date(2024, 0, 1 + i).toLocaleDateString(locale(), { weekday: 'short' }).replace('.', ''));
  let cells = '';
  for (let i = 0; i < 42; i++) {
    const day = new Date(start.getFullYear(), start.getMonth(), start.getDate() + i), s = ymd(+day);
    const cls = ['cal-day', day.getMonth() !== month.getMonth() && 'out', s > today && 'dis', s === today && 'today',
      s >= lo && s <= hi && 'in', s === lo && 'start', s === hi && 'end'].filter(Boolean).join(' ');
    cells += `<button type="button" class="${cls}" data-d="${s}" ${s > today ? 'disabled' : ''} aria-label="${fullDay(s)}" aria-pressed="${s === lo || s === hi}">${day.getDate()}</button>`;
  }
  const days = Math.round((dayStart(hi, 1) - dayStart(lo)) / DAY);
  const canNext = +new Date(month.getFullYear(), month.getMonth() + 1, 1) <= Date.now();
  m.querySelector('.cal-main').innerHTML = `
    <div class="cal-ends">
      <button type="button" data-end="from" class="${d.end === 'from' ? 'on' : ''}"><small>${t('range.from')}</small><b>${fullDay(lo)}</b></button>
      <span class="cal-arrow">→</span>
      <button type="button" data-end="to" class="${d.end === 'to' ? 'on' : ''}"><small>${t('range.to')}</small><b>${fullDay(hi)}</b></button>
    </div>
    <div class="cal-nav"><button type="button" data-nav="-1" aria-label="${t('range.prev')}">‹</button>
      <span>${month.toLocaleDateString(locale(), { month: 'long', year: 'numeric' })}</span>
      <button type="button" data-nav="1" aria-label="${t('range.next')}" ${canNext ? '' : 'disabled'}>›</button></div>
    <div class="cal-grid">${wd.map(w => `<span class="cal-wd">${esc(w)}</span>`).join('')}${cells}</div>
    <div class="cal-foot"><span class="note">${t('range.days', { n: days, word: plural(days, T.daysWord || ['day', 'days', 'days']) })}</span>
      <button type="button" class="ghost" data-cancel>${t('range.cancel')}</button><button type="button" class="primary" data-apply>${t('range.apply')}</button></div>`;
}
const closeRangeMenu = () => { $('rangeMenu').hidden = true; };
function applyRange(from, to) {
  if (!setCustom(from, to)) return;
  const m = $('rangeMenu');
  if (m._target === 'pr') { state.projPeriod = localStorage.projPeriod = 'custom'; render(); } else setPeriod('custom');
  closeRangeMenu();
}
$('rangeMenu').addEventListener('click', e => {
  const m = $('rangeMenu'), d = m._draft, b = e.target.closest('button'); if (!b || b.disabled) return;
  if (b.dataset.q) { const [f, to] = presetRange(b.dataset.q); applyRange(f, to); return; }
  if (b.dataset.apply != null) { applyRange(d.from, d.to); return; }
  if (b.dataset.cancel != null) { closeRangeMenu(); return; }
  if (b.dataset.nav) { const x = new Date(m._month); m._month = +new Date(x.getFullYear(), x.getMonth() + Number(b.dataset.nav), 1); renderCalendar(); return; }
  if (b.dataset.end) { d.end = b.dataset.end; renderCalendar(); return; }
  if (b.dataset.d) {
    const s = b.dataset.d;
    if (d.end === 'from') { d.from = d.to = s; d.end = 'to'; } // first click: a new range starts here
    else { if (s < d.from) { d.to = d.from; d.from = s; } else d.to = s; d.end = 'from'; d.hover = null; }
    renderCalendar();
  }
});
// Hover only repaints the days in place: rebuilding them under the pointer could swallow the click that follows.
function paintRange() {
  const m = $('rangeMenu'), d = m._draft;
  const a = d.from, b = d.end === 'to' && d.hover ? d.hover : d.to, lo = a < b ? a : b, hi = a < b ? b : a;
  for (const el of m.querySelectorAll('.cal-day')) {
    const s = el.dataset.d;
    el.classList.toggle('in', s >= lo && s <= hi); el.classList.toggle('start', s === lo); el.classList.toggle('end', s === hi);
  }
  const ends = m.querySelectorAll('.cal-ends b');
  if (ends.length === 2) { ends[0].textContent = fullDay(lo); ends[1].textContent = fullDay(hi); }
  const n = Math.round((dayStart(hi, 1) - dayStart(lo)) / DAY), foot = m.querySelector('.cal-foot .note');
  if (foot) foot.textContent = t('range.days', { n, word: plural(n, T.daysWord || ['day', 'days', 'days']) });
}
$('rangeMenu').addEventListener('pointerover', e => {
  const m = $('rangeMenu'), b = e.target.closest('.cal-day');
  if (!b || b.disabled || m._draft.end !== 'to' || m._draft.hover === b.dataset.d) return;
  m._draft.hover = b.dataset.d; paintRange();
});
addEventListener('pointerdown', e => { if (!$('rangeMenu').hidden && !e.target.closest('#rangeMenu, [data-p="custom"]')) closeRangeMenu(); }, true);
addEventListener('keydown', e => {
  if ($('rangeMenu').hidden) return;
  if (e.key === 'Escape') closeRangeMenu();
  if (e.key === 'Enter' && !e.target.closest('input')) { e.preventDefault(); applyRange($('rangeMenu')._draft.from, $('rangeMenu')._draft.to); }
});
function niceMax(v) { const p = 10 ** Math.floor(Math.log10(v)); for (const m of [1, 1.5, 2, 3, 4, 5, 6, 8, 10]) if (m * p >= v) return m * p; return 10 * p; }

// ---------------------------------------------------------------- tables
// Model makers' logos (renderer/logos, from Lobe Icons, MIT; the marks belong to their owners). Mono ones take the text colour.
const MONO_LOGOS = new Set(['openai', 'grok', 'xiaomimimo', 'kimi', 'zed', 'githubcopilot', 'opencode', 'pi', 'cline', 'roocode', 'kilocode', 'goose', 'cursor', 'windsurf']);
const MODEL_LOGOS = [
  [/claude|opus|sonnet|haiku|fable/, 'claude-color'], [/gemma/, 'gemma-color'], [/gemini/, 'gemini-color'],
  [/gpt|codex|openai|chatgpt|^o\d/, 'openai'], [/grok/, 'grok'], [/qwen|qwq/, 'qwen-color'], [/kimi|moonshot/, 'kimi'],
  [/deepseek/, 'deepseek-color'], [/glm|zhipu|z-ai|zai/, 'zhipu-color'], [/mistral|devstral|codestral|magistral/, 'mistral-color'],
  [/llama/, 'meta-color'], [/minimax/, 'minimax-color'], [/nova/, 'nova-color'], [/command|cohere/, 'cohere-color'],
  [/mimo/, 'xiaomimimo'], [/longcat/, 'longcat-color'], [/hunyuan/, 'hunyuan-color'], [/step-/, 'stepfun-color'],
  [/ernie|wenxin/, 'wenxin-color'], [/doubao|seed/, 'doubao-color'],
  [/cursor/, 'cursor'], [/windsurf|cascade|codeium|swe-1/, 'windsurf'],
];
const logoTag = f => f ? `<i class="logo${MONO_LOGOS.has(f) ? ' mono' : ''}" style="--logo:url(logos/${f}.svg)" aria-hidden="true"></i>` : '<i></i>';
// Tools show their maker's logo (the tool's own when it isn't tied to one maker); no logo → the colour square.
// Zed from Simple Icons (CC0). Droid and Mux keep the colour square: their logos carry no licence we can use (none / AGPL).
const TOOL_LOGOS = {
  antigravity: 'gemini-color', claude: 'claude-color', codex: 'openai', gemini: 'gemini-color', qwen: 'qwen-color', kimi: 'kimi',
  grok: 'grok', copilot: 'githubcopilot', opencode: 'opencode', pi: 'pi', amp: 'amp-color', cline: 'cline', roo: 'roocode',
  kilo: 'kilocode', goose: 'goose', kiro: 'kiro-color', zed: 'zed',
  cursor: 'cursor', cowork: 'claude-color', windsurf: 'windsurf',
};
const toolMark = id => logoTag(TOOL_LOGOS[id]);
const modelMark = model => { const m = String(model).toLowerCase(); return logoTag(MODEL_LOGOS.find(([re]) => re.test(m))?.[1]); };
const COLS = ['model', 'in', 'out', 'cr', 'cw', 'calls', 'tokens', 'cost'];
function renderModels(el, noteEl, { models, total }) {
  const k = state.sort;
  models.sort((a, b) => k === 'model' ? a.model.localeCompare(b.model) : b[k] - a[k]);
  noteEl.textContent = models.length ? t('models.note', { n: models.length, models: plural(models.length, T.modelsWord) }) : '';
  if (!models.length) { el.innerHTML = `<tbody><tr><td class="dim">${t('empty.period')}</td></tr></tbody>`; return; }
  el.innerHTML = '<thead><tr>' + COLS.map((c, i) => `<th data-sort="${c}" class="${i ? 'n' : ''} ${c === k ? 'on' : ''}" aria-sort="${c === k ? 'descending' : 'none'}">${t('col.' + c)}</th>`).join('') + '</tr></thead><tbody>' +
    models.map(m => {
      const p = priceOf(m.model), est = p.source === 'estimate' || p.source === 'none';
      return `<tr><td class="model" style="--c:${APPS[m.app]?.color || 'var(--graphite)'}" title="${esc(m.model + ' · ' + (APPS[m.app]?.name || m.app))}">${modelMark(m.model)}${esc(m.model)}</td>
      <td class="n">${fmtTok(m.in)}</td><td class="n">${fmtTok(m.out)}</td><td class="n dim">${fmtTok(m.cr)}</td><td class="n dim">${fmtTok(m.cw)}</td>
      <td class="n dim">${fmtInt(m.calls)}</td><td class="n">${fmtTok(m.tokens)}</td>
      <td class="n money">${money('m-' + el.id + m.app + m.model, m.cost)}${est ? `<span class="src" title="${t('price.estimateTip')}">${t('price.est')}</span>` : ''}</td></tr>`;
    }).join('') +
    `<tr class="sum"><td>${t('total')}</td><td class="n">${fmtTok(total.in)}</td><td class="n">${fmtTok(total.out)}</td><td class="n">${fmtTok(total.cr)}</td><td class="n">${fmtTok(total.cw)}</td><td class="n">${fmtInt(total.calls)}</td><td class="n">${num('mt-' + el.id, total.tokens, 'tok')}</td><td class="n">${money('mc-' + el.id, total.cost)}</td></tr></tbody>`;
}
document.addEventListener('click', e => {
  const th = e.target.closest('th[data-sort]'); if (th) { state.sort = th.dataset.sort; render(); }
  const tr = e.target.closest('tr[data-p]');
  if (tr && !wasPressed(tr)) pickPeriodRow(tr);
});

function renderLedger(el, project) {
  const pr = el.id === 'pr-ledger', list = periodsOf(pr ? 'pr' : 'ov');
  const sums = list.map(k => { const g = range(k, minTs), x = summarize(g.from, g.to, project).total; return { cost: x.cost, tokens: x.tokens }; });
  el.innerHTML = '<tbody>' + list.map((k, i) =>
    `<tr data-p="${k}" class="${k === (pr ? periodFor('pr') : state.period) ? 'on' : ''} ${k === 'custom' ? 'custom' : ''}" tabindex="0"><td>${k === 'custom' ? `${t('period.custom')}<small>${customText()}</small>` : t('period.' + k)}</td><td class="n"><div class="c">${money('led-' + el.id + k, sums[i].cost)}</div><div class="t">${num('ledt-' + el.id + k, sums[i].tokens, 'tok')}</div></td></tr>`).join('') + '</tbody>';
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
const inText = leftText;
// A length of time: "25 min", "4 h", "4 h 10 min", "1 d 3 h" (minutes dropped once it is a day or more).
function durText(ms) {
  let m = Math.max(1, Math.round(ms / 60000));
  const d = Math.floor(m / 1440); m -= d * 1440;
  const h = Math.floor(m / 60); m -= h * 60;
  if (d) return `${d} ${t('unit.d')}` + (h ? ` ${h} ${t('unit.h')}` : '');
  if (h) return `${h} ${t('unit.h')}` + (m ? ` ${m} ${t('unit.min')}` : '');
  return `${m} ${t('unit.min')}`;
}
// Coarser for far dates: "10 d" instead of "10 d 22 h".
const inShort = ts => { const d = Math.floor((ts - Date.now()) / DAY); return d >= 2 ? `${d} ${t('unit.d')}` : inText(ts); };
const winKey = (tool, w) => `${tool}|${w.kind}|${w.scope || ''}`;
// Same order in every tool: grouped by scope (in the order the tool reports them), shortest window first (5 h, then weekly).
const winHours = w => w.kind === '5h' ? 5 : w.kind === 'daily' ? 24 : w.kind === 'weekly' ? 168 : w.kind === 'monthly' ? 720 : w.hours || 1e6;
function sortWindows(wins) {
  const scopes = [...new Set(wins.map(w => w.scope || ''))];
  return wins.slice().sort((a, b) => scopes.indexOf(a.scope || '') - scopes.indexOf(b.scope || '') || winHours(a) - winHours(b));
}
// Default Overview set: Antigravity's Gemini quota, Claude Code's 5 h + weekly, every Codex limit; any other tool's
// limits only once it has usage here.
const defaultPinned = (tool, w) => tool === 'antigravity' ? w.scope === 'Gemini' : tool === 'claude' ? !w.scope : tool === 'codex' ? true : !!state.usedApps?.has(tool);
const limitsOff = id => (state.data?.settings?.limitsOff || []).includes(id);
// Tools whose limits Noklo reads (and the user hasn't switched off).
const showsLimits = id => APPS[id]?.hasLimits !== false && !limitsOff(id);
// Status text: the tool's own one when there is one (Antigravity, Claude, Codex), otherwise a shared one.
function limitMsg(k, l) {
  const own = `status.${k}.${l.status}`;
  if (I18N.en[own]) return t(own, { detail: l.detail || '' });
  const a = APPS[k] || {};
  switch (l.status) {
    case 'expired': return a.loginCmd ? t('limits.loginRun', { cmd: a.loginCmd }) : t('limits.expired', { tool: a.name || k });
    case 'login': return t('limits.noLogin', { tool: a.name || k });
    case 'unsupported': return t('limits.unsupported');
    case 'busy': return t('limits.busy');
    default: return t('limits.error', { detail: l.detail || l.status || '' });
  }
}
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
    if (w.runsOutAt && w.runsOutAt > Date.now()) {
      const when = `<b>${dayTime(w.runsOutAt)}</b>`, early = w.resetsAt > w.runsOutAt ? durText(w.resetsAt - w.runsOutAt) : '';
      pace = `<div class="lim-pace bad">${early ? t('limit.runsOutEarly', { when, early: `<b>${early}</b>` }) : t('limit.runsOut2', { when })}</div>`;
    }
    else if (w.ratePerHour > 0.05) pace = `<div class="lim-pace good">${t('limit.enough2')}</div>`;
  }
  return `<div class="lim2 ${cls}" title="${title}">${ring(left, cls, key)}<div class="lim-body"><div class="lim-name">${scope}${kind}</div>
    <div class="lim-when">${when}</div>${pace}${full && !renewed ? burnSvg(tool, w) : ''}${full && w.kind === '5h' ? plan5h(tool) : ''}</div>${pin}</div>`;
}
// 5-hour window planner (Claude Code, Codex: the window starts with the first message after the last one ran out).
// From the hour you usually start on weekdays (median of the last 30 days, at least 5 days): send a short message
// 3 hours before, and the window renews 2 hours into your day, so the day gets two fresh windows instead of one.
function usualStart(tool) {
  return memo(`start|${tool}|${Math.floor(Date.now() / 3600e3)}`, () => {
    const from = Date.now() - 30 * DAY, first = new Map();
    for (const r of state.data.rows) {
      if (r[1] !== tool || r[0] < from || !r.tok) continue;
      const d = new Date(r[0]); if (d.getDay() === 0 || d.getDay() === 6) continue;
      const k = d.toDateString(), h = d.getHours() + d.getMinutes() / 60;
      if (!first.has(k) || h < first.get(k)) first.set(k, h);
    }
    const hs = [...first.values()].sort((a, b) => a - b);
    return hs.length >= 5 ? Math.floor(hs[Math.floor(hs.length / 2)]) : null;
  });
}
function plan5h(tool) {
  if (tool !== 'claude' && tool !== 'codex') return '';
  const s = usualStart(tool);
  if (s == null || s < 3 || s > 20) return '';
  const at = h => new Date(2000, 0, 1, h).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });
  return `<div class="lim-plan">${t('limit.plan5h', { start: `<b>${at(s)}</b>`, prime: `<b>${at(s - 3)}</b>`, renew: `<b>${at(s + 2)}</b>` })}</div>`;
}
// Burn-down of one window: use over this period from the samples the engine keeps (limits.rs add_samples), with
// a dashed line for an even pace from 0 at the start to 100 % at renewal.
function burnSvg(tool, w) {
  if (!w.hours || !w.resetsAt) return '';
  const h = (state.data.limits?.[tool]?.history || {})[`${w.kind}|${w.scope || ''}`] || [];
  const end = w.resetsAt, start = end - w.hours * 3600e3, now = Date.now();
  const pts = h.filter(s => s[2] === end && s[0] >= start).map(s => [s[0], s[1]]);
  if (pts.length < 2) return '';
  pts.push([now, w.usedPct]);
  const W = 200, H = 36, x = ts => ((Math.min(ts, end) - start) / (end - start) * W).toFixed(1), y = p => (H - Math.max(0, Math.min(100, p)) / 100 * (H - 2) - 1).toFixed(1);
  const line = pts.map(([ts, p]) => `${x(ts)},${y(p)}`).join(' ');
  return `<svg class="burn" viewBox="0 0 ${W} ${H}" preserveAspectRatio="none" role="img" aria-label="${esc(t('limit.burnChart'))}"><title>${esc(t('limit.burnChart'))}</title>
    <line x1="0" y1="${y(0)}" x2="${W}" y2="${y(100)}" class="even"/><line x1="${x(now)}" y1="0" x2="${x(now)}" y2="${H}" class="now"/><polyline points="${line}"/></svg>`;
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
// "Claude Code: 94% used, renews in 1 h 20 min. Codex is at 12%: a good time to switch." (worked out in advisor.rs)
function renderAdvice(el) {
  const a = state.data.advice;
  const ok = a && APPS[a.from] && APPS[a.to] && appIds().includes(a.from) && appIds().includes(a.to);
  el.hidden = !ok;
  if (ok) el.textContent = t('advice.switch', { from: APPS[a.from].name, pct: nf(0).format(a.fromPct), when: a.until ? untilText(a.until) : '', to: APPS[a.to].name, pct2: nf(0).format(a.toPct) });
}
// Plan prices (per-tool currency, Settings → Money) converted to USD for "worth N× its price".
const planPrices = () => state.data?.settings?.plans || {};
const planCurrencies = () => state.data?.settings?.planCurrencies || {};
// Existing saved prices without an entry in planCurrencies stay USD; empty rows default to the app's currency.
const planCurrency = k => {
  const c = planCurrencies()[k];
  if (c && CURRENCIES.includes(c)) return c;
  return planPrices()[k] > 0 ? 'USD' : currency();
};
function planPriceUsd(tool) {
  const raw = planPrices()[tool];
  if (!(raw > 0)) return null;
  const c = planCurrency(tool);
  if (c === 'USD') return raw;
  const r = state.data?.fx?.perUsd?.[c];
  return r > 0 ? raw / r : null;
}
function planWorth(tool) {
  const price = planPriceUsd(tool);
  if (!price) return null;
  const rg = range('month', minTs), s = summarize(rg.from, rg.to, null);
  return (s.apps[tool]?.cost || 0) / price;
}
function renderLimits(el, compact) {
  const L = state.data.limits || {};
  const cards = appList().filter(([k]) => showsLimits(k)).map(([k, a]) => {
    const l = L[k] || { status: 'loading' };
    let wins = sortWindows(l.windows || []);
    if (compact) {
      wins = wins.filter(w => pinned(k, w));
      // the Overview shows the first three's sign-in problems as before; other tools only their pinned limits
      if (!wins.length && (l.status === 'ok' || !OLD_VAR[k])) return '';
    }
    const worth = compact ? null : planWorth(k);
    const worthNote = worth != null ? `<span class="note">${t('limit.worth', { x: nf(1).format(worth) })}</span>` : '';
    const plan = l.plan ? `<span class="plan">${esc(l.plan[0].toUpperCase() + l.plan.slice(1))}</span>` : '';
    let body = wins.map(w => limitRow(w, k, !compact)).join('');
    if (l.status === 'ok' && !(l.windows || []).length) body += `<p class="note">${t('limit.none')}</p>`;
    if (l.status === 'loading') body += `<p class="note">${t('limit.loading')}</p>`;
    else if (l.status !== 'ok') {
      body += `<p class="warn-msg">${esc(limitMsg(k, l))}${l.windows && l.lastOkAt ? ' ' + t('limit.stale', { when: whenText(l.lastOkAt) }) : ''}</p>`;
      // A tool that renews its sign-in when started (`claude`, `gemini`): a button that opens a terminal running it.
      if (a.loginCmd && (l.status === 'expired' || l.status === 'login') && tt.platform) body += loginTried.has(k)
        ? `<p class="note extra">${k === 'claude' ? t('limit.claudeLoginNote') : t('limit.loginNote', { tool: esc(a.name) })}</p>`
        : `<button class="ghost relogin" data-tool-login="${k}">${t('limit.claudeLogin')}</button>`;
    }
    if (k === 'claude' && l.status !== 'ok' && !compact) {
      const h5 = localWindow('claude', 5), d7 = localWindow('claude', 24 * 7);
      body += `<div class="est"><div><span>${t('est.5h')}</span><b>${fmtTok(h5.tokens)}</b><i>${fmtMoney(h5.cost)}</i></div><div><span>${t('est.7d')}</span><b>${fmtTok(d7.tokens)}</b><i>${fmtMoney(d7.cost)}</i></div></div>`;
    }
    body += resetCredits(l, compact);
    if (!compact && l.credits) body += `<p class="note extra">${t('limit.credits', { p: fmtInt(l.credits.prompt), f: fmtInt(l.credits.flow) })}</p>`;
    const checked = !compact && l.checkedAt ? `<span class="note">${t('limit.checkedAt', { when: new Date(l.checkedAt).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' }) })}</span>` : '';
    const sub = checked + worthNote;
    return `<div class="lim-col" style="--c:${a.color}"><div class="lim-head"><span class="who">${toolMark(k)}${esc(a.name)}</span>${plan}</div>${sub ? `<div class="lim-sub">${sub}</div>` : ''}${body}</div>`;
  }).filter(Boolean);
  el.dataset.count = String(cards.length);
  el.innerHTML = cards.join('') || `<p class="note">${t(limitsAllOff() ? 'limit.allOff' : 'limit.nonePinned')}</p>`;
}
// Limits are switched off (Settings → Tools) for every listed tool that has them, or for every tool when none is listed.
function limitsAllOff() {
  const has = k => APPS[k]?.hasLimits !== false;
  const listed = appList().map(([k]) => k).filter(has);
  const ids = listed.length ? listed : Object.keys(APPS).filter(has);
  return ids.length > 0 && ids.every(limitsOff);
}
document.addEventListener('click', e => { const b = e.target.closest('.pin[data-pin]'); if (b) togglePin(b.dataset.tool, b.dataset.pin); });
// A sign-in ran out: open a terminal with the tool's own CLI (`claude`, `gemini`), which refreshes it. The engine
// re-reads the tool as soon as its login file changes, so the limits come back without another click.
const loginTried = new Set();
document.addEventListener('click', e => {
  const b = e.target.closest('[data-tool-login]'); if (!b) return;
  const id = b.dataset.toolLogin;
  loginTried.add(id); render();
  Promise.resolve(tt.toolLogin?.(id)).catch(() => { }).finally(() => setTimeout(() => { loginTried.delete(id); render(); }, 90e3));
});

// ---------------------------------------------------------------- projects
const projectList = rg => memo(`pl|${rg.from}|${rg.to}`, () => projectListRows(rg));
function projectListRows(rg) {
  const map = new Map();
  for (const r of state.data.rows) {
    if (r[0] < rg.from || r[0] >= rg.to) continue;
    const k = r[10] || '';
    let p = map.get(k); if (!p) map.set(k, p = { name: k, apps: {}, machines: {}, tokens: 0, cost: 0, calls: 0, last: 0 });
    p.tokens += r.tok; p.cost += r.cost; p.calls += r[9]; p.last = Math.max(p.last, r[0]);
    p.apps[r[1]] = (p.apps[r[1]] || 0) + r.cost;
    if (r.mid) p.machines[r.mid] = (p.machines[r.mid] || 0) + r.cost;
  }
  return [...map.values()].sort((a, b) => b.cost - a.cost);
}
// Folders first merged into one entry each (projects of a folder with no use in the period are left out).
function projectEntries(rg) {
  const all = projectList(rg), byName = new Map(all.map(p => [p.name, p])), folders = [], singles = [];
  for (const g of groups()) {
    const members = g.members.map(m => byName.get(m)).filter(Boolean).sort((a, b) => b.cost - a.cost);
    if (!members.length) continue;
    const e = { name: G + g.name, group: g.name, size: g.members.length, members, apps: {}, machines: {}, tokens: 0, cost: 0, calls: 0, last: 0 };
    for (const m of members) {
      e.tokens += m.tokens; e.cost += m.cost; e.calls += m.calls; e.last = Math.max(e.last, m.last);
      for (const [k, v] of Object.entries(m.apps)) e.apps[k] = (e.apps[k] || 0) + v;
      for (const [k, v] of Object.entries(m.machines || {})) e.machines[k] = (e.machines[k] || 0) + v;
    }
    folders.push(e);
  }
  for (const p of all) if (!groupOf(p.name)) singles.push(p);
  const byCost = (a, b) => b.cost - a.cost;
  return { all, folders: folders.sort(byCost), singles: singles.sort(byCost) };
}
let _openGroups = []; try { const v = JSON.parse(localStorage.openGroups || '[]'); if (Array.isArray(v)) _openGroups = v; } catch {}
const openGroups = new Set(_openGroups);
const saveOpen = () => { localStorage.openGroups = JSON.stringify([...openGroups]); };
const ICON_FOLDER = `<svg class="ico" viewBox="0 0 20 20" aria-hidden="true"><path d="M2.5 5.5a1.5 1.5 0 0 1 1.5-1.5h4l2 2h6a1.5 1.5 0 0 1 1.5 1.5v7.5a1.5 1.5 0 0 1-1.5 1.5H4a1.5 1.5 0 0 1-1.5-1.5z"/></svg>`;
const ICON_MORE = `<svg viewBox="0 0 20 20" aria-hidden="true"><circle cx="5" cy="10" r="1.6"/><circle cx="10" cy="10" r="1.6"/><circle cx="15" cy="10" r="1.6"/></svg>`;
const ICON_CHEV = `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="m7 5 5 5-5 5" fill="none" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>`;

// ---- smart folders: projects whose names start the same ("ic-monitor", "ic-monitor-main") are offered as a folder
const SEP = /[-_. ]+/;
function folderNameFor(names) {
  const lower = names.map(n => n.toLowerCase());
  let pre = lower.reduce((a, b) => { let i = 0; while (i < a.length && i < b.length && a[i] === b[i]) i++; return a.slice(0, i); });
  // keep whole words only: cut a word in the middle back to the last separator (unless it is a full name)
  if (!lower.includes(pre)) pre = pre.replace(/[^-_. ]*$/, '');
  let words = pre.split(SEP).filter(Boolean);
  while (words.length > 1 && /^\d+$/.test(words[words.length - 1])) words.pop(); // "scratch-2026-11" -> "scratch"
  let name = words.join('-');
  if (!name || name.length < 2) name = (lower[0].split(SEP)[0] || '').replace(/\d+$/, '');
  if (!name || name.length < 2) name = names[0];
  const start = lower[0].indexOf(name); // original casing when it is the start of a real name ("Veyra")
  const nice = start === 0 ? names[0].slice(0, name.length) : name;
  let out = nice, n = 2;
  while (groups().some(g => g.name === out)) out = `${nice} ${n++}`;
  return out;
}
let _dismissed = []; try { const v = JSON.parse(localStorage.folderTipsOff || '[]'); if (Array.isArray(v)) _dismissed = v; } catch {}
const dismissed = new Set(_dismissed);
function folderSuggestions() {
  return memo(`sg|${JSON.stringify(groups())}|${dismissed.size}`, () => {
    const allTime = range('all', minTs), list = projectList(allTime).filter(p => p.name && !groupOf(p.name));
    const names = list.map(p => p.name), cost = new Map(list.map(p => [p.name, p.cost]));
    const by = new Map();
    for (const n of names) {
      const w = n.toLowerCase().split(SEP)[0].replace(/\d+$/, '');
      if (w.length < 2) continue;
      if (!by.has(w)) by.set(w, []);
      by.get(w).push(n);
    }
    return [...by.values()].filter(ms => ms.length >= 2).map(ms => ({ key: [...ms].sort().join('\u0001'), members: ms, name: folderNameFor(ms) }))
      .filter(s => !dismissed.has(s.key))
      .sort((a, b) => b.members.reduce((x, m) => x + cost.get(m), 0) - a.members.reduce((x, m) => x + cost.get(m), 0)); // what you spend most on first
  });
}

function renderProjects(rg) {
  const { all, folders, singles } = projectEntries(rg), q = state.projectQuery.toLowerCase();
  const entries = [...folders, ...singles].sort((a, b) => b.cost - a.cost);
  const hit = p => (p.group ?? (p.name || t('project.none'))).toLowerCase().includes(q);
  // a folder whose selection no longer exists (renamed or ungrouped elsewhere): pick again
  if (isGroup(state.project) && !groups().some(g => G + g.name === state.project)) state.project = null;
  if (state.project == null && entries.length) { // nothing picked yet: show the biggest one
    state.project = entries[0].name; here = '#projects/' + encodeURIComponent(state.project);
    $('pageTitle').textContent = scopeName(state.project);
  }
  const has = state.project != null;
  $('projDetail').hidden = !has;
  $('projEmpty').hidden = has;
  renderGroupBar();
  if (has) renderDashboard('pr', range(periodFor('pr'), minTs), state.project);
  const listEl = $('projList');
  // never rebuild the list under a drag or while a folder name is being typed in it
  if (pdrag || listEl.contains(document.activeElement) && document.activeElement.matches('input')) return;
  const total = all.reduce((s, p) => s + p.cost, 0) || 1;
  $('projCount').textContent = t('projects.countAll', { n: all.length, word: plural(all.length, T.projectsWord) });
  const row = (p, child, inFolder) => {
    const on = p.name === state.project;
    const open = p.group && (openGroups.has(p.group) || !!q || (!isGroup(state.project) && groupOf(state.project) === p.group));
    const split = appList().filter(([k]) => p.apps[k]).map(([k, a]) => `<span data-wk="ps-${esc(p.name)}-${k}" style="width:${(p.apps[k] / (p.cost || 1) * 100).toFixed(1)}%;background:${a.color}"></span>`).join('');
    const label = p.group
      ? (state.renaming === p.group
        ? `<input class="grp-name" data-rename="${esc(p.group)}" value="${esc(p.group)}" maxlength="60" aria-label="${t('group.rename')}">`
        : `${ICON_FOLDER}<span class="gname">${esc(p.group)}</span><span class="cnt">${p.size}</span>`)
      : esc(p.name || t('project.none'));
    const sub = p.group ? `${t('group.count', { n: p.members.length, word: plural(p.members.length, T.projectsWord) })}, ` : '';
    const btn = p.group
      ? `<button class="proj-btn proj-tg ${open ? 'open' : ''}" data-tg="${esc(p.group)}" aria-expanded="${open}" title="${t(open ? 'group.collapse' : 'group.expand')}" aria-label="${t(open ? 'group.collapse' : 'group.expand')}: ${esc(p.group)}">${ICON_CHEV}</button>`
      : `<button class="proj-btn proj-act" data-proj="${esc(p.name)}" title="${t('group.menu')}" aria-label="${t('group.menu')}: ${esc(p.name || t('project.none'))}" aria-haspopup="menu">${ICON_MORE}</button>`;
    const mIds = multiMachine() && state.machine === 'all' ? Object.keys(p.machines || {}).filter(id => activeMachines().some(m => m.id === id)) : [];
    const mDots = mIds.length ? `<span class="m-dots" title="${esc(mIds.map(machineName).join(', '))}">${mIds.map(id => `<i class="m-dot" style="background:${machineColor(id)}"></i>`).join('')}</span>` : '';
    const kids = p.group && open ? p.members.filter(m => !q || hit(p) || hit(m)) : [];
    return `<div class="proj-row ${child ? 'child' : ''} ${p.group ? 'folder' : ''}" data-kind="${p.group ? 'g' : 'p'}" data-name="${esc(p.group ?? p.name)}" ${inFolder ? `data-in="${esc(inFolder)}"` : ''}>
      <a class="proj ${on ? 'on' : ''} ${p.group ? 'grp' : ''}" href="#projects/${encodeURIComponent(p.name)}" ${on ? 'aria-current="true"' : ''}>
      <span class="pn">${label}</span><b>${money('pl-' + p.name, p.cost)}</b>
      <div class="psplit">${split}</div><span class="note">${sub}${fmtTok(p.tokens)}, ${nf(0).format(p.cost / total * 100)}%, ${ago(p.last)}${mDots}</span></a>${btn}</div>` +
      (kids.length ? `<div class="proj-kids">${kids.map(m => row(m, true, p.group)).join('')}</div>` : '');
  };
  const fl = folders.filter(p => !q || hit(p) || p.members.some(hit)), sl = singles.filter(p => !q || hit(p));
  const sugg = q ? [] : folderSuggestions().slice(0, 2);
  let html = sugg.map(s => `<div class="proj-sugg" data-key="${esc(s.key)}" title="${esc(s.members.join(', '))}">
      <span class="sg-i">${ICON_FOLDER}</span>
      <div class="sg-t"><b>${esc(s.name)}</b><span class="cnt">${s.members.length}</span></div>
      <div class="sg-m">${t('group.suggest')}</div>
      <button class="link" data-sg="ok">${t('group.suggestOk')}</button><button class="sg-x" data-sg="no" title="${t('group.suggestNo')}" aria-label="${t('group.suggestNo')}">×</button></div>`).join('');
  if (!groups().length && !q && all.length > 1) html += `<p class="proj-hint">${t('group.hint')}</p>`;
  if (fl.length) html += `<div class="proj-sec">${t('group.folders')}</div>` + fl.map(p => row(p, false)).join('');
  if (fl.length && sl.length) html += `<div class="proj-sec">${t('group.projects')}</div>`;
  html += sl.map(p => row(p, false)).join('');
  if (!fl.length && !sl.length) html += `<p class="note pad">${t(all.length ? 'projects.noMatch' : 'empty.period')}</p>`;
  listEl.innerHTML = html;
  const ren = listEl.querySelector('input.grp-name');
  if (ren && !ren._focused) { ren._focused = true; ren.focus(); ren.select(); }
}
// Above a folder's numbers: which projects it holds, rename, ungroup.
function renderGroupBar() {
  const bar = $('grpBar'), sel = state.project;
  bar.hidden = !isGroup(sel);
  if (bar.hidden || bar.contains(document.activeElement) && document.activeElement.tagName === 'INPUT') return;
  const g = groups().find(x => G + x.name === sel); if (!g) return;
  bar.innerHTML = `<span class="note">${ICON_FOLDER}${t('group.bar', { n: g.members.length, word: plural(g.members.length, T.projectsWord) })}: ${g.members.map(m => esc(m || t('project.none'))).join(', ')}</span>
    <span class="grp-acts"><button class="link" data-gact="rename">${t('group.rename')}</button><button class="link" data-gact="ungroup">${t('group.ungroup')}</button></span>`;
}

// ---- folder editing (saved in settings, so the mini window and the next start see it too); every change can be undone
const copyGroups = () => groups().map(g => ({ name: g.name, members: [...g.members] }));
function saveGroups(next, toast) {
  const before = copyGroups();
  saveSettings({ projectGroups: next.filter(g => g.name && g.members.length) });
  if (toast) showToast(toast, () => saveSettings({ projectGroups: before }));
}
function moveToGroup(proj, name, toast) {
  const next = copyGroups().map(g => ({ ...g, members: g.members.filter(m => m !== proj) }));
  if (name) {
    let g = next.find(x => x.name === name); if (!g) next.push(g = { name, members: [] });
    g.members.push(proj);
    openGroups.add(name); saveOpen();
  }
  saveGroups(next, toast);
}
// Drop a project on another one: a new folder with both, named after what they have in common, with the name
// open for typing right away (Enter keeps it, Esc too: the folder is already made).
function makeFolder(members, select = true) {
  const name = folderNameFor(members);
  const next = copyGroups().map(g => ({ ...g, members: g.members.filter(m => !members.includes(m)) }));
  next.push({ name, members: [...members] });
  openGroups.add(name); saveOpen();
  state.renaming = name;
  if (select) { state.project = G + name; here = '#projects/' + encodeURIComponent(state.project); }
  saveGroups(next, t('group.made', { name }));
}
function renameGroup(from, to) {
  to = to.trim().slice(0, 60);
  if (!to || to === from) return;
  const next = copyGroups(), src = next.find(g => g.name === from);
  if (!src) return;
  const dst = next.find(g => g.name === to);
  if (dst) { dst.members.push(...src.members); next.splice(next.indexOf(src), 1); } else src.name = to; // same name = merge the folders
  if (openGroups.delete(from)) { openGroups.add(to); saveOpen(); }
  if (state.project === G + from) { state.project = G + to; here = '#projects/' + encodeURIComponent(state.project); }
  const oldNotes = state.data.settings.notes || [], notes = oldNotes.map(n => n.project === G + from ? { ...n, project: G + to } : n);
  const changedNotes = notes.some((n, i) => n !== oldNotes[i]);
  saveGroups(next);
  if (changedNotes) saveSettings({ notes });
}
function ungroup(name) {
  if (state.project === G + name) state.project = null;
  const oldNotes = state.data.settings.notes || [], notes = oldNotes.map(n => n.project === G + name ? { ...n, project: '' } : n);
  const changedNotes = notes.some((n, i) => n !== oldNotes[i]);
  saveGroups(copyGroups().filter(g => g.name !== name), t('group.ungrouped', { name }));
  if (changedNotes) saveSettings({ notes });
}
$('grpBar').addEventListener('click', e => {
  const act = e.target.closest('[data-gact]')?.dataset.gact, name = scopeName(state.project);
  if (act === 'ungroup') ungroup(name);
  if (act === 'rename') {
    $('grpBar').innerHTML = `<form class="grp-rename"><input maxlength="60" value="${esc(name)}" aria-label="${t('group.rename')}"><button class="link">${t('group.save')}</button></form>`;
    const inp = $('grpBar').querySelector('input'); inp.focus(); inp.select();
    $('grpBar').querySelector('form').onsubmit = ev => { ev.preventDefault(); inp.blur(); renameGroup(name, inp.value); renderGroupBar(); };
    inp.onkeydown = ev => { if (ev.key === 'Escape') { inp.blur(); renderGroupBar(); } };
  }
});
// typing a folder name in the list
$('projList').addEventListener('keydown', e => {
  const inp = e.target.closest('input.grp-name'); if (!inp) return;
  if (e.key === 'Enter') { e.preventDefault(); inp.blur(); }
  if (e.key === 'Escape') { e.preventDefault(); inp.value = inp.dataset.rename; inp.blur(); }
});
$('projList').addEventListener('focusout', e => {
  const inp = e.target.closest?.('input.grp-name'); if (!inp) return;
  const from = inp.dataset.rename;
  state.renaming = null;
  if (inp.value.trim() && inp.value.trim() !== from) renameGroup(from, inp.value); else render();
});
$('projList').addEventListener('dblclick', e => {
  const r = e.target.closest('.proj-row.folder'); if (!r || e.target.closest('input')) return;
  state.renaming = r.dataset.name; render();
});
$('projList').addEventListener('click', e => {
  if (e.target.closest('input.grp-name')) { e.preventDefault(); return; }
  const tg = e.target.closest('.proj-tg');
  if (tg) { const g = tg.dataset.tg; openGroups.has(g) ? openGroups.delete(g) : openGroups.add(g); saveOpen(); render(); return; }
  const act = e.target.closest('.proj-act');
  if (act) { openMoveMenu(act, act.dataset.proj); return; }
  const sg = e.target.closest('[data-sg]');
  if (sg) {
    const box = sg.closest('.proj-sugg'), key = box.dataset.key;
    if (sg.dataset.sg === 'ok') makeFolder(key.split('\u0001'));
    else { dismissed.add(key); localStorage.folderTipsOff = JSON.stringify([...dismissed]); render(); }
  }
});

// ---- drag a project onto another (new folder), onto a folder (add), or out of its folder
let pdrag = null;
function dropTarget(x, y) {
  const el = document.elementFromPoint(x, y);
  if (!el) return null;
  if (el.closest('.proj-out') && groupOf(pdrag.name)) return { act: 'out' };
  const row = el.closest('#projList .proj-row'); if (!row) return null;
  const kind = row.dataset.kind, name = row.dataset.name, cur = groupOf(pdrag.name);
  if (kind === 'p' && name === pdrag.name) return null;
  if (kind === 'g') return name === cur ? null : { act: 'join', row, folder: name };
  const its = groupOf(name);
  if (its) return its === cur ? null : { act: 'join', row, folder: its };
  return { act: 'merge', row, other: name };
}
function dragLabel(tg) {
  if (!tg) return t('group.dragHint');
  if (tg.act === 'out') return t('group.dropOut');
  if (tg.act === 'join') return t('group.dropJoin', { name: tg.folder });
  return t('group.dropMerge', { name: tg.other || t('project.none') });
}
$('projList').addEventListener('pointerdown', e => {
  if (e.button !== 0 || e.target.closest('button, input')) return;
  const row = e.target.closest('.proj-row'); if (!row) return;
  if (pdrag) endDrag(false); // a second press while dragging: drop the first drag
  e.preventDefault(); // no text selection; the click that follows still selects the project
  pdrag = { row, kind: row.dataset.kind, name: row.dataset.name, x0: e.clientX, y0: e.clientY, id: e.pointerId, started: false };
});
addEventListener('pointermove', e => {
  if (!pdrag || e.pointerId !== pdrag.id) return;
  if (!pdrag.started) {
    if (pdrag.kind !== 'p' || Math.hypot(e.clientX - pdrag.x0, e.clientY - pdrag.y0) < 8) return;
    pdrag.started = true;
    pdrag.row.classList.add('lifted');
    document.body.classList.add('proj-dragging');
    $('projOut').textContent = t('group.dropOut'); $('projOut').hidden = !groupOf(pdrag.name); // over the search box: nothing shifts
    const g = pdrag.ghost = document.createElement('div');
    g.className = 'proj-ghost';
    g.innerHTML = `<b>${esc(pdrag.name || t('project.none'))}</b><span>${t('group.dragHint')}</span>`;
    document.body.appendChild(g);
    pdrag.over = null;
  }
  pdrag.ghost.style.transform = `translate(${e.clientX + 14}px, ${e.clientY + 12}px)`;
  const tg = dropTarget(e.clientX, e.clientY);
  if (pdrag.over?.row !== tg?.row || pdrag.over?.act !== tg?.act) {
    pdrag.over?.row?.classList.remove('drop-merge', 'drop-join');
    tg?.row?.classList.add(tg.act === 'merge' ? 'drop-merge' : 'drop-join');
    $('projOut').classList.toggle('over', tg?.act === 'out');
    pdrag.ghost.querySelector('span').textContent = dragLabel(tg);
    pdrag.ghost.classList.toggle('ok', !!tg);
    pdrag.over = tg;
  }
  // near the top or bottom edge of the list: scroll it
  const list = $('projList'), r = list.getBoundingClientRect(), edge = 36;
  if (e.clientY < r.top + edge) list.scrollTop -= 12; else if (e.clientY > r.bottom - edge) list.scrollTop += 12;
});
function endDrag(drop) {
  const d = pdrag; pdrag = null;
  if (!d?.started) return;
  d.ghost.remove();
  d.row.classList.remove('lifted');
  d.over?.row?.classList.remove('drop-merge', 'drop-join');
  document.body.classList.remove('proj-dragging');
  $('projOut').hidden = true; $('projOut').classList.remove('over');
  suppressClick = performance.now();
  const tg = drop ? d.over : null;
  if (tg?.act === 'merge') makeFolder([tg.other, d.name]);
  else if (tg?.act === 'join') moveToGroup(d.name, tg.folder, t('group.added', { name: d.name || t('project.none'), folder: tg.folder }));
  else if (tg?.act === 'out') moveToGroup(d.name, null, t('group.taken', { name: d.name || t('project.none') }));
  else render();
}
let suppressClick = 0; // a drag ends with a click on whatever is under the pointer: ignore it
document.addEventListener('click', e => { if (performance.now() - suppressClick < 300 && e.target.closest('#projList')) { e.preventDefault(); e.stopImmediatePropagation(); } }, true);
addEventListener('pointerup', e => { if (pdrag && e.pointerId === pdrag.id) endDrag(true); });
addEventListener('pointercancel', () => endDrag(false));
addEventListener('keydown', e => { if (e.key === 'Escape' && pdrag?.started) endDrag(false); });
addEventListener('blur', () => endDrag(false));

// ---- small message at the bottom with Undo
let toastTimer = 0;
function showToast(text, undo) {
  const el = $('toast');
  el.innerHTML = `<span>${esc(text)}</span>` + (undo ? `<button class="link">${t('group.undo')}</button>` : '');
  el.hidden = false;
  el.querySelector('button')?.addEventListener('click', () => { el.hidden = true; undo(); });
  clearTimeout(toastTimer); toastTimer = setTimeout(() => { el.hidden = true; }, 6000);
}

// "…" menu next to a project: the same as dragging, for the keyboard and for anyone who prefers a menu
function openMoveMenu(anchor, proj) {
  const menu = $('projMenu'), cur = groupOf(proj);
  menu.innerHTML = `<div class="pop-h">${t('group.menuTitle', { name: esc(proj || t('project.none')) })}</div>` +
    groups().map(g => `<button role="menuitem" data-g="${esc(g.name)}" class="${g.name === cur ? 'on' : ''}">${ICON_FOLDER}<span>${esc(g.name)}</span><small>${g.members.length}</small></button>`).join('') +
    (cur ? `<button role="menuitem" data-g="" class="muted">${t('group.none')}</button>` : '') +
    `<form class="pop-new"><input maxlength="60" placeholder="${t('group.newPh')}" aria-label="${t('group.newPh')}"><button class="link">${t('group.create')}</button></form>`;
  menu.hidden = false; menu._proj = proj;
  const r = anchor.getBoundingClientRect(), w = menu.offsetWidth, h = menu.offsetHeight;
  menu.style.left = Math.max(8, Math.min(r.right + 6, innerWidth - w - 8)) + 'px';
  menu.style.top = Math.max(8, Math.min(r.top - 6, innerHeight - h - 8)) + 'px';
  (groups().length ? menu.querySelector('button') : menu.querySelector('input')).focus();
}
const closeMoveMenu = () => { $('projMenu').hidden = true; };
$('projMenu').addEventListener('click', e => {
  const b = e.target.closest('button[data-g]'); if (!b) return;
  const proj = $('projMenu')._proj, g = b.dataset.g || null;
  moveToGroup(proj, g, g ? t('group.added', { name: proj || t('project.none'), folder: g }) : t('group.taken', { name: proj || t('project.none') }));
  closeMoveMenu();
});
$('projMenu').addEventListener('submit', e => {
  e.preventDefault();
  const name = e.target.querySelector('input').value.trim().slice(0, 60); if (!name) return;
  const proj = $('projMenu')._proj;
  moveToGroup(proj, name, t('group.added', { name: proj || t('project.none'), folder: name })); closeMoveMenu();
});
addEventListener('pointerdown', e => { if (!$('projMenu').hidden && !e.target.closest('#projMenu, .proj-act')) closeMoveMenu(); }, true);
addEventListener('keydown', e => { if (e.key === 'Escape' && !$('projMenu').hidden) closeMoveMenu(); });
$('projSearch').addEventListener('input', e => { state.projectQuery = e.target.value; render(); });

// ---------------------------------------------------------------- sessions
function renderSessionChips() {
  const chips = $('sessFilter');
  if (!appIds().includes(state.sessionApp)) state.sessionApp = 'all';
  chips.innerHTML = `<button data-app="all" aria-pressed="${state.sessionApp === 'all'}">${t('sessions.all')}</button>` + appList().map(([k, a]) => `<button data-app="${k}" aria-pressed="${state.sessionApp === k}">${esc(a.name)}</button>`).join('');
}
// A session's cost at API prices, from its tokens per model (engine: session "usage"; only tools with one session per file).
function sessionCost(s) {
  if (!s.usage) return 0;
  if (s._cost !== undefined && s._costKey === state.data.prices && s._histKey === state.data.priceHistory) return s._cost;
  let c = 0;
  for (const [m, u] of Object.entries(s.usage)) { const p = priceOf(m, s.lastTs); c += (u[0] * p.in + u[1] * p.out + u[2] * p.cacheRead + u[3] * p.cacheWrite5m + u[4] * p.cacheWrite1h) / 1e6; }
  s._costKey = state.data.prices; s._histKey = state.data.priceHistory; return (s._cost = c);
}
const SUBAGENT_TOOLS = new Set(['Task', 'Agent']);
// Tool calls by shown name: MCP tools (mcp__server__tool) go together as "MCP".
function toolCounts(tools) {
  const out = {};
  for (const [k, n] of Object.entries(tools || {})) { const name = k.startsWith('mcp__') ? 'MCP' : k; out[name] = (out[name] || 0) + n; }
  return out;
}
// "Edit 34 · Bash 20 · Read 12 · 3 subagents" (Claude Code and Codex count their tool calls)
function toolLine(s) {
  const e = Object.entries(toolCounts(s.tools)); if (!e.length) return '';
  const sub = e.filter(([k]) => SUBAGENT_TOOLS.has(k)).reduce((a, [, n]) => a + n, 0);
  const top = e.filter(([k]) => !SUBAGENT_TOOLS.has(k)).sort((a, b) => b[1] - a[1]).slice(0, 4).map(([k, n]) => `${esc(k)} ${fmtInt(n)}`);
  if (sub) top.push(t('sessions.subagents', { n: fmtInt(sub) }));
  return `<span class="note tools-line">${top.join(', ')}</span>`;
}
// Above the list: which tools the listed sessions call most, as a share of all their tool calls.
function renderToolSummary(list) {
  const sum = {};
  for (const s of list) for (const [k, n] of Object.entries(toolCounts(s.tools))) sum[k] = (sum[k] || 0) + n;
  const total = Object.values(sum).reduce((a, b) => a + b, 0), el = $('sessSummary');
  el.hidden = !total;
  if (!total) return;
  const top = Object.entries(sum).sort((a, b) => b[1] - a[1]).slice(0, 6).map(([k, n]) => `${esc(SUBAGENT_TOOLS.has(k) ? t('sessions.subagentWord') : k)} ${nf(0).format(n / total * 100)}%`);
  el.innerHTML = t('sessions.toolsSummary', { n: fmtInt(total), list: top.join(', ') });
}
const fmtApproxMoney = usd => { const v = toCur(usd); return moneyFmt(v, Math.abs(v) >= 10 ? 0 : 2).format(v); };
function renderOptimize(el) {
  if (!el) return;
  const opt = state.data?.optimize, cb = opt?.costBasis, findings = opt?.findings || [];
  const total = (cb?.planCoveredUsd || 0) + (cb?.paygUsd || 0);
  if (!findings.length && total < 0.01) { el.hidden = true; return; }
  const planPct = total > 0 ? Math.round(cb.planCoveredUsd / total * 100) : 0;
  const meta = total >= 0.01 ? `<div class="opt-meta"><span>${esc(t('opt.plan'))}: <b>${fmtMoney(cb.planCoveredUsd)}</b> (${planPct}%)</span><span>${esc(t('opt.payg'))}: <b>${fmtMoney(cb.paygUsd)}</b></span>${cb.estimatedSavedUsd > 0.5 ? `<span class="opt-saved">${esc(t('opt.saved', { money: fmtMoney(cb.estimatedSavedUsd) }))}</span>` : ''}</div>` : '';
  const bar = total >= 0.01 ? `<div class="opt-bar" aria-hidden="true"><i class="plan" style="width:${planPct}%"></i><i class="payg" style="width:${100 - planPct}%"></i></div>` : '';
  const items = findings.map(f => {
    let msg = '';
    if (f.kind === 'highContext') msg = t('opt.highContext', { n: f.count, pct: f.pct });
    else if (f.kind === 'heavyLoop') msg = t('opt.heavyLoop', { n: f.count });
    else if (f.kind === 'lowCache') msg = t('opt.lowCache', { project: f.project || '', pct: f.pct });
    else if (f.kind === 'cheaperPlan') msg = t('opt.cheaperPlan', { tool: APPS[f.tool]?.name || f.tool || '', n: f.count, pct: f.pct });
    return `<li><span>${esc(msg)}</span><span class="save">${esc(t('opt.save', { money: fmtApproxMoney(f.saveUsd) }))}</span></li>`;
  }).join('');
  el.innerHTML = `<div class="opt-head"><h2>${esc(t('opt.title'))}</h2>${meta}</div>${bar}${items ? `<ul class="opt-list">${items}</ul>` : ''}`;
  el.hidden = false;
}
function renderSessions(el, project, max) {
  if (el.id === 'sessionsAll') renderSessionChips();
  const vis = new Set(appIds());
  const filterApp = project == null && state.view === 'sessions' ? state.sessionApp : 'all';
  const byCost = el.id === 'sessionsAll' && state.sessionSort === 'cost';
  let list = (state.data.sessions || []).filter(s =>
    vis.has(s.app) && projOk(s.project || '', project) && (filterApp === 'all' || s.app === filterApp) &&
    (byCost ? sessionCost(s) > 0 : Date.now() - s.lastTs < 7 * DAY && (s.calls >= 8 || Date.now() - s.lastTs < 10 * 60e3)));
  if (byCost) list.sort((a, b) => sessionCost(b) - sessionCost(a));
  list = list.slice(0, max);
  if (el.id === 'sessionsAll') {
    renderToolSummary(list);
    const br = {};
    for (const s of list) if (s.branch) br[s.branch] = (br[s.branch] || 0) + sessionCost(s);
    const bEl = $('sessBranches');
    if (bEl) {
      const topBr = Object.entries(br).sort((a, b) => b[1] - a[1]).slice(0, 5);
      bEl.hidden = !topBr.length;
      if (topBr.length) bEl.textContent = t('sessions.branches', { list: topBr.map(([n, c]) => c > 0.005 ? `${n} (${fmtMoney(c)})` : n).join(', ') });
    }
  }
  if (!list.length) { el.innerHTML = `<p class="note">${t('sessions.none')}</p>`; return; }
  const ctxAt = ctxThreshold();
  el.innerHTML = list.map(s => {
    const a = APPS[s.app] || { name: s.app, color: 'var(--graphite)' }, live = Date.now() - s.lastTs < 10 * 60e3;
    const pct = s.contextWindow ? Math.min(100, s.context / s.contextWindow * 100) : null;
    const ctx = pct != null ? meter(pct, pct >= Math.min(99, ctxAt + 8) ? 'full' : pct >= Math.max(30, ctxAt - 12) ? 'hi' : '', 'ses-' + s.app + s.id) + `<span class="note">${t('sessions.ctx', { a: fmtTok(s.context), b: fmtTok(s.contextWindow) })}${pct >= ctxAt ? `<span class="ctx-warn">${esc(t('sessions.ctxWarn'))}</span>` : ''}</span>`
      : `<span class="note">${t('sessions.ctxOnly', { a: fmtTok(s.context) })}</span>`;
    const branchTag = s.branch ? `<span class="branch-pill">⎇ ${esc(s.branch)}</span>` : '';
    return `<div class="sess ${live ? 'live' : ''}" style="--c:${a.color}">
      <div class="s-main"><b>${esc(s.title || s.project || t('project.none'))}${branchTag}</b><span class="note">${esc(a.name)}, ${modelMark(s.model)}${esc(s.model)}${sessionCost(s) > 0 ? `, <span class="money">${fmtMoney(sessionCost(s))}</span>` : ''}</span>${toolLine(s)}</div>
      <div class="s-ctx">${ctx}</div>
      <div class="s-when">${live ? `<span class="live-dot">${t('sessions.live')}</span>` : ago(s.lastTs)}<span class="note">${fmtInt(s.calls)} ${plural(s.calls, T.calls)}</span></div></div>`;
  }).join('');
}
state.sessionSort = 'recent';
$('sessSort').addEventListener('click', e => {
  const k = e.target.dataset.s; if (!k) return; state.sessionSort = k;
  $('sessSort').querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', b.dataset.s === k)); render();
});
$('sessFilter').addEventListener('click', e => {
  const a = e.target.dataset.app; if (!a) return; state.sessionApp = a;
  $('sessFilter').querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', b.dataset.app === a)); render();
});

// ---------------------------------------------------------------- rhythm heatmap
function renderRhythm(el) {
  const { grid, total } = memo(`r|${Math.floor(Date.now() / 3600e3)}`, () => {
    const from = Date.now() - 30 * DAY, grid = Array.from({ length: 7 }, () => new Array(24).fill(0));
    let total = 0;
    for (const r of state.data.rows) {
      if (r[0] < from) continue;
      const d = new Date(r[0]); grid[(d.getDay() + 6) % 7][d.getHours()] += r.cost; total += r.cost;
    }
    return { grid, total };
  });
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

// ---------------------------------------------------------------- last 12 months: one square a day (by cost)
function renderYear(el) {
  const today = new Date(); today.setHours(0, 0, 0, 0);
  // start on the Monday 52 weeks back, so each column is one week (Monday on top)
  const start = new Date(today); start.setDate(start.getDate() - 7 * 52 - (today.getDay() + 6) % 7);
  const n = Math.round((today - start) / DAY) + 1;
  const key = d => d.getFullYear() * 1e4 + d.getMonth() * 100 + d.getDate();
  const days = memo(`y|${+today}`, () => {
    const by = new Map();
    for (const r of state.data.rows) {
      if (r[0] < +start) continue;
      const k = key(new Date(r[0])); by.set(k, (by.get(k) || 0) + r.cost);
    }
    return Array.from({ length: n }, (_, i) => { const d = new Date(start.getFullYear(), start.getMonth(), start.getDate() + i); return { d, v: by.get(key(d)) || 0 }; });
  });
  const max = Math.max(0, ...days.map(x => x.v));
  if (!max) { el.innerHTML = el._html = `<p class="note">${t('rhythm.none')}</p>`; return; }
  let streak = 0, run = 0, active = 0, top = days[0];
  for (const x of days) { if (x.v >= 0.005) { active++; run++; streak = Math.max(streak, run); } else run = 0; if (x.v > top.v) top = x; }
  const fd = d => d.toLocaleDateString(locale(), { day: 'numeric', month: 'short', year: 'numeric' });
  const level = v => v < 0.005 ? 0 : Math.min(4, 1 + Math.floor(4 * Math.sqrt(v / max) - 1e-9));
  const cells = days.map(x => `<i class="l${level(x.v)}" title="${fd(x.d)}: ${fmtMoney(x.v)}"></i>`).join('');
  // month names over the week where the month starts
  const months = [];
  for (let w = 0; w * 7 < n; w++) { const d = days[w * 7].d; if (w === 0 || d.getDate() <= 7) months.push(`<span style="grid-column:${w + 1}">${d.toLocaleDateString(locale(), { month: 'short' })}</span>`); }
  const html = `<div class="year-scroll"><div class="year-months">${months.join('')}</div><div class="year">${cells}</div></div>
    <p class="note rhythm-note">${t('year.note', { days: fmtInt(active), streak: fmtInt(streak), day: fd(top.d), money: fmtMoney(top.v) })}</p>`;
  if (el._html !== html) el.innerHTML = el._html = html; // 366 squares: only redrawn when something in them changed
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
      return `<tr><td class="model" style="--c:${a ? a.color : 'var(--hair)'}">${modelMark(m)}${esc(m)}</td><td>${badge(p)}</td>
        <td class="n">${inp(m, 'in', p.in, pin)}</td><td class="n">${inp(m, 'out', p.out, pin)}</td><td class="n">${inp(m, 'cacheRead', p.cacheRead, pin)}</td>
        <td>${pin ? `<button class="link" data-reset="${esc(m)}">${t('prices.restore')}</button>` : ''}</td></tr>`;
    }).join('') + '</tbody>';
}
async function saveRules() {
  try { state.data.prices = await tt.setRules(state.rules); document.activeElement?.blur?.(); render(); }
  catch (e) { console.error(e); showToast(String(e)); }
}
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
// ---- price history: how list prices changed (llm-prices.com); old usage is priced at the rate of its day
state.histMode = 'used';
state.histQuery = '';
async function loadPriceHistory(force) {
  if (state.priceHist && !force) return;
  try { state.priceHist = await tt.getPriceHistory(); } catch (e) { console.error(e); state.priceHist = { prices: [], used: {} }; }
  if (state.view === 'prices') renderPriceHistory();
}
const histDate = ms => new Date(ms).toLocaleDateString(locale(), { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC' });
const usd = v => v == null ? '–' : '$' + nf(v >= 10 ? 2 : v >= 1 ? 2 : 3).format(v);
// One model's prices over time, oldest first: [{ from, to, in, out, cacheRead }]
function histRows(segs) {
  const now = Date.now();
  return segs.map((s, i) => {
    const prev = segs[i - 1], ch = prev && prev.in ? (s.in - prev.in) / prev.in * 100 : null;
    const when = s.from > now ? t('hist.planned', { when: histDate(s.from) }) : s.from <= 0 ? (s.to ? t('hist.until', { when: histDate(s.to) }) : t('hist.always')) : t('hist.since', { when: histDate(s.from) }) + (s.to && s.to <= now ? ' – ' + histDate(s.to) : '');
    return `<div class="hseg ${s.from > now ? 'planned' : ''} ${!s.to || s.to > now ? (s.from <= now ? 'now' : '') : 'past'}">
      <span class="hwhen">${when}</span><span class="hp">${usd(s.in)} <i>/</i> ${usd(s.out)}</span><span class="hc">${usd(s.cacheRead)}</span>
      ${ch == null ? '<span></span>' : `<span class="hch ${ch > 0 ? 'up' : 'down'}">${ch > 0 ? '+' : ''}${nf(0).format(ch)}%</span>`}</div>`;
  }).join('');
}
function renderPriceHistory() {
  const box = $('priceHist'), H = state.priceHist;
  if (!H) { box.innerHTML = `<p class="note">${t('limit.loading')}</p>`; loadPriceHistory(); return; }
  const q = state.histQuery.toLowerCase();
  let groups;
  if (state.histMode === 'used') {
    groups = Object.entries(H.used || {}).map(([model, segs]) => ({ title: model, sub: segs[0]?.id, segs: segs.map(s => ({ ...s, cacheRead: s.cacheRead })) }));
  } else {
    const by = new Map();
    for (const p of H.prices || []) {
      if (!by.has(p.id)) by.set(p.id, { title: p.name || p.id, sub: p.vendor, segs: [] });
      by.get(p.id).segs.push({ from: p.from_date ? Date.parse(p.from_date + 'T00:00:00Z') : 0, to: p.to_date ? Date.parse(p.to_date + 'T00:00:00Z') : null, in: p.input, out: p.output, cacheRead: p.input_cached });
    }
    groups = [...by.values()];
  }
  groups = groups.filter(g => !q || (g.title + ' ' + (g.sub || '')).toLowerCase().includes(q));
  groups.forEach(g => g.segs.sort((a, b) => a.from - b.from));
  // models whose price changed first, then by name
  groups.sort((a, b) => (b.segs.length > 1) - (a.segs.length > 1) || a.title.localeCompare(b.title));
  const changed = groups.filter(g => g.segs.length > 1).length;
  const head = `<div class="sec-head"><div><h2>${t('hist.title')}</h2><p class="note wide">${t('hist.note')}</p>
      <p class="note">${H.fetchedAt ? t('hist.fetched', { when: new Date(H.fetchedAt).toLocaleString(locale(), { day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' }) }) : t('prices.never')}. <a class="link" href="https://www.llm-prices.com" data-ext>llm-prices.com</a></p></div>
      <div class="hist-tools"><div class="seg small"><button data-hmode="used" aria-pressed="${state.histMode === 'used'}">${t('hist.used')}</button><button data-hmode="all" aria-pressed="${state.histMode === 'all'}">${t('hist.all', { n: new Set((H.prices || []).map(p => p.id)).size })}</button></div>
      <input type="search" id="histSearch" value="${esc(state.histQuery)}" placeholder="${t('hist.search')}" aria-label="${t('hist.search')}"></div></div>`;
  const body = groups.length ? groups.map(g => `<div class="hmodel ${g.segs.length > 1 ? 'changed' : ''}">
      <div class="hname"><b>${esc(g.title)}</b>${g.sub && g.sub !== g.title ? `<small>${esc(g.sub)}</small>` : ''}${g.segs.length > 1 ? `<span class="cnt">${t('hist.changes', { n: g.segs.length - 1 })}</span>` : ''}</div>
      <div class="hsegs">${g.segs.length ? histRows(g.segs) : `<span class="note">${t('hist.noData')}</span>`}</div></div>`).join('')
    : `<p class="note pad">${t('hist.none')}</p>`;
  const legend = `<div class="hmodel hhead"><div></div><div class="hseg hlegend"><span>${t('hist.when')}</span><span>${t('hist.inout')}</span><span>${t('col.crPrice')}</span><span></span></div></div>`;
  const keep = document.activeElement?.id === 'histSearch' ? document.activeElement.selectionStart : null;
  box.innerHTML = head + `<p class="note hist-sum">${t('hist.summary', { n: changed })}</p>` + legend + body;
  if (keep != null) { const i = $('histSearch'); i.focus(); i.setSelectionRange(keep, keep); }
}
$('priceHist').addEventListener('click', e => {
  const b = e.target.closest('[data-hmode]'); if (b) { state.histMode = b.dataset.hmode; renderPriceHistory(); return; }
  const a = e.target.closest('a[data-ext]'); if (a) { e.preventDefault(); tt.openUrl?.(a.href); }
});
$('priceHist').addEventListener('input', e => { if (e.target.id === 'histSearch') { state.histQuery = e.target.value; renderPriceHistory(); } });
$('fetchPrices').onclick = async () => {
  const b = $('fetchPrices'); b.disabled = true; b.textContent = t('prices.fetching');
  try { state.data.prices = await tt.refreshPrices(); b.textContent = t('prices.done'); await loadPriceHistory(true); load(); }
  catch { b.textContent = t('prices.failed'); }
  setTimeout(() => { b.disabled = false; b.textContent = t('prices.fetch'); }, 2000);
};

// ---------------------------------------------------------------- settings
// A list that opens from a button: one row per choice (name, a second name, ✓), always inside the window.
// It lives at the end of <body>, so nothing in the page (scrolling, animations) can move it off its button.
// A list that opens from a button: one row per choice (name, a second name, ✓), always inside the window.
// It lives at the end of <body>, so nothing in the page (scrolling, animations) can move it off its button.
// `build()` returns the rows: [id, name, second name] or [null, null, null, heading]; a 5th item true/false adds
// a star (favourite) that toggles in place through `onStar(id)` without closing the list.
function openPicker(btn, build, cur, onPick, onStar, opts = {}) {
  const m = $('picker');
  if (!m.hidden && m._btn === btn) { closePicker(); return; }
  const cfg = typeof opts === 'string' ? { searchHint: opts } : (opts || {});
  Object.assign(m, { _btn: btn, _pick: onPick, _star: onStar, _build: build, _cur: cur, _q: '', _region: 'all', _cfg: cfg });
  const rows = build(), searchable = rows.filter(x => !x[3]).length > 15;
  const wide = searchable && innerWidth >= 640;
  m.classList.toggle('wide', wide);
  const ph = cfg.searchHint ? `${cfg.searchHint}…` : '…';
  const regHtml = cfg.regions?.length ? `<div class="pk-regions">${cfg.regions.map(([id, label]) => `<button type="button" class="pk-reg" data-reg="${esc(id)}" aria-pressed="${id === 'all'}">${esc(label)}</button>`).join('')}</div>` : '';
  const footHtml = cfg.footer ? `<div class="pk-foot"><button type="button" class="link" data-pk-foot="1">${esc(cfg.footer.label)}</button></div>` : '';
  m.innerHTML = (searchable ? `<div class="pk-find"><input type="search" class="pk-search" placeholder="${esc(ph)}" aria-label="${esc(cfg.searchHint || ph)}" autocomplete="off">${regHtml}</div>` : '') + `<div class="pk-list${wide ? ' cols-2' : ''}"></div>` + footHtml;
  fillPicker();
  m.hidden = false;
  btn.setAttribute('aria-expanded', 'true');
  const r = btn.getBoundingClientRect(), below = innerHeight - r.bottom - 12, above = r.top - 12, down = below >= Math.min(m.scrollHeight, above);
  m.style.maxHeight = Math.max(200, Math.min(500, down ? below : above)) + 'px';
  m.style.minWidth = (wide ? Math.min(540, innerWidth - 16) : Math.max(280, Math.min(400, r.width))) + 'px';
  m.style.left = Math.max(8, Math.min(r.right - m.offsetWidth, innerWidth - m.offsetWidth - 8)) + 'px';
  m.style.top = (down ? r.bottom + 6 : r.top - 6 - m.offsetHeight) + 'px';
  const on = m.querySelector('[aria-checked="true"]');
  on?.focus({ preventScroll: true }); on?.scrollIntoView({ block: 'nearest' });
}
function fillPicker() {
  const m = $('picker'), list = m.querySelector('.pk-list') || m, cur = m._cur, q = (m._q || '').trim().toLowerCase(), reg = m._region || 'all', top = list.scrollTop, badgeFn = m._cfg?.badgeFn;
  const langPrefSet = reg === 'lang' ? new Set(LANG_CURRENCIES[lang] || []) : null;
  m.querySelectorAll('.pk-reg').forEach(b => b.setAttribute('aria-pressed', b.dataset.reg === reg));
  const raw = m._build();
  const seen = new Set();
  const rows = raw.filter(([id, a, b, head, , , region]) => {
    if (head) return !q && reg === 'all';
    if (q) {
      if (!`${id} ${a || ''} ${b || ''}`.toLowerCase().includes(q)) return false;
      if (seen.has(id)) return false;
      seen.add(id);
      return true;
    }
    if (reg === 'all') return true;
    if (reg === 'lang') {
      if (!langPrefSet.has(id) || seen.has(id)) return false;
      seen.add(id);
      return true;
    }
    if (region !== reg || seen.has(id)) return false;
    seen.add(id);
    return true;
  });
  list.innerHTML = rows.map(([id, a, b, head, star, flag, , isoTag]) => {
    if (head) return `<div class="pk-head">${esc(head)}</div>`;
    const badge = badgeFn ? badgeFn(id) : (flag ? flagHtml(flag) : '');
    const hasBadge = !!badge;
    const tag = isoTag ? `<span class="pk-iso">${esc(isoTag)}</span>` : '';
    return `<button role="menuitemradio" data-id="${esc(id)}" aria-checked="${id === cur}" class="${star == null ? '' : 'has-star'}${hasBadge ? ' has-flag' : ''}">${badge}<b>${esc(a)}</b><small>${tag}${b && b !== a ? esc(b) : ''}</small>` +
      (star == null ? '' : `<span class="pk-star ${star ? 'on' : ''}" data-star="${esc(id)}" role="checkbox" aria-checked="${star}" title="${t(star ? 'cur.unstar' : 'cur.star')}" aria-label="${t(star ? 'cur.unstar' : 'cur.star')}">${star ? '★' : '☆'}</span>`) +
      `<i>${id === cur ? '✓' : ''}</i></button>`;
  }).join('') || `<div class="pk-head">${esc(t('projects.noMatch'))}</div>`;
  list.scrollTop = top;
}
function closePicker() { const m = $('picker'); m.hidden = true; m._btn?.setAttribute('aria-expanded', 'false'); m._btn = null; }
$('picker').addEventListener('input', e => {
  if (!e.target.classList.contains('pk-search')) return;
  $('picker')._q = e.target.value;
  fillPicker();
});
$('picker').addEventListener('click', e => {
  const m = $('picker');
  const regBtn = e.target.closest('[data-reg]');
  if (regBtn) { e.stopPropagation(); m._region = regBtn.dataset.reg; m._q = ''; const inp = m.querySelector('.pk-search'); if (inp) inp.value = ''; fillPicker(); return; }
  if (e.target.closest('[data-pk-foot]')) { const fn = m._cfg?.footer?.onClick; closePicker(); fn?.(); return; }
  const st = e.target.closest('[data-star]');
  if (st) { e.stopPropagation(); m._star?.(st.dataset.star); fillPicker(); return; } // a star: keep the list open
  const b = e.target.closest('[data-id]'); if (!b) return;
  const pick = m._pick; closePicker(); pick(b.dataset.id);
});
$('picker').addEventListener('keydown', e => {
  if (e.target.classList.contains('pk-search')) {
    if (e.key === 'ArrowDown') { e.preventDefault(); $('picker').querySelector('[data-id]')?.focus(); }
    return;
  }
  if (e.key === 'f' || e.key === '*') { const b = document.activeElement?.closest?.('[data-id]'); const st = b?.querySelector('[data-star]'); if (st) { e.preventDefault(); $('picker')._star?.(st.dataset.star); fillPicker(); $('picker').querySelector(`[data-id="${b.dataset.id}"]`)?.focus(); } return; }
  if (!['ArrowDown', 'ArrowUp'].includes(e.key)) return;
  e.preventDefault();
  const all = [...$('picker').querySelectorAll('[data-id]')], i = all.indexOf(document.activeElement);
  all[Math.max(0, Math.min(all.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))]?.focus();
});
addEventListener('pointerdown', e => { if (!$('picker').hidden && !e.target.closest('#picker') && e.target.closest('button') !== $('picker')._btn) closePicker(); }, true);
addEventListener('keydown', e => { if (e.key === 'Escape' && !$('picker').hidden) closePicker(); });
const CHEVRON = `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="m6 8 4 4 4-4" fill="none" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>`;

// Language: own name, origin/dual flags, continent filter chips, ISO code badge, and "System" globe first.
function renderLangPick() {
  const st = state.data.settings || {}, cur = st.language && st.language !== 'auto' ? st.language : 'auto';
  const sysId = systemLang(), sys = LANGS.find(l => l[0] === sysId);
  const label = cur === 'auto' ? `${t('set.langAuto')} (${sys[1]})` : (LANGS.find(l => l[0] === cur) || LANGS[0])[1];
  $('langBtn').innerHTML = `<span class="btn-flag">${langBadgeHtml(cur)}<span>${esc(label)}</span></span>${CHEVRON}`;
}
function curRegionTabs() {
  return [['all', t('sessions.all')], ['lang', t('set.language')], ...CUR_REGION_ORDER.map(r => [r, regionName(r)])];
}
function langRegionTabs() {
  return [['all', t('sessions.all')], ...LANG_REGION_ORDER.map(r => [r, regionName(r)])];
}
$('langBtn').addEventListener('click', () => {
  const st = state.data.settings || {}, cur = st.language && st.language !== 'auto' ? st.language : 'auto';
  const names = (() => { try { return new Intl.DisplayNames([locale()], { type: 'language' }); } catch { return null; } })();
  const sysId = systemLang(), sys = LANGS.find(l => l[0] === sysId);
  openPicker($('langBtn'),
    () => [
      ['auto', t('set.langAuto'), sys[1], null, null, null, LANG_REGION[sysId], ''],
      ...LANGS.map(([id, own]) => [id, own, id === lang ? '' : names?.of(id) || '', null, null, null, LANG_REGION[id], id.toUpperCase()]),
    ],
    cur,
    id => { saveSettings({ language: id }); maybeMatchLanguageCurrency(id); },
    null,
    { searchHint: t('set.language'), regions: langRegionTabs(), badgeFn: langBadgeHtml });
});

// Currency: one list, opened from the top bar or from Settings. Your favourites (★) are on top; the star on any
// row adds it to or takes it off them without closing the list.
const curNameCache = new Map();
const curName = code => {
  const k = locale() + '|' + code;
  let v = curNameCache.get(k);
  if (v === undefined) {
    try { v = cachedFmt(`cn|${locale()}`, () => new Intl.DisplayNames([locale()], { type: 'currency' })).of(code) || code; }
    catch { v = code; }
    curNameCache.set(k, v);
  }
  return v;
};
const curLabel = c => curSymbol(c) === c ? c : `${curSymbol(c)}  ${c}`;
function availCurrencies() {
  const per = state.data?.fx?.perUsd || {};
  return CURRENCIES.filter(c => c === 'USD' || per[c] || !state.data?.fx);
}
function currencyRows() {
  const fav = favCurrencies(), avail = availCurrencies();
  const favSet = new Set(fav), langPref = (LANG_CURRENCIES[lang] || []).filter(c => avail.includes(c) && !favSet.has(c)), langSet = new Set(langPref);
  const rest = avail.filter(c => !favSet.has(c) && !langSet.has(c));
  return [
    [null, null, null, t('cur.favs')],
    ...fav.filter(c => avail.includes(c)).map(c => [c, curLabel(c), curName(c), null, true, curFlag(c), CUR_REGION[c]]),
    [null, null, null, t('cur.all')],
    ...[...langPref, ...rest].map(c => [c, curLabel(c), curName(c), null, false, curFlag(c), CUR_REGION[c]]),
  ];
}
function toggleFavCurrency(c) {
  const fav = favCurrencies();
  let next = fav.includes(c) ? fav.filter(x => x !== c) : [...fav, c];
  if (!next.length) next = [c]; // never none
  if (next.length > MAX_FAVS) next = next.slice(next.length - MAX_FAVS);
  saveSettings({ currencies: next });
}
function openCurrencies(btn, withFooter = false) {
  openPicker(btn, currencyRows, currency(),
    c => { if (c !== currency()) { state.nextTween = 1100; saveSettings({ currency: c }); } },
    toggleFavCurrency,
    {
      searchHint: t('set.currency'),
      regions: curRegionTabs(),
      footer: withFooter ? { label: t('cur.manage'), onClick: () => { setSettingsTab('currency'); go('#settings'); } } : null,
    });
}
function renderCurrencyPick() {
  const c = currency();
  $('curBtn').innerHTML = `<span class="btn-flag">${flagHtml(curFlag(c))}<span><b>${esc(c)}</b> ${esc(curName(c))}</span></span>${CHEVRON}`;
}
$('curBtn').addEventListener('click', () => openCurrencies($('curBtn'), false));
$('curSwitch').addEventListener('click', () => openCurrencies($('curSwitch'), true));

// Smart language -> currency matching: silent + Undo for single-currency languages, flag dialog for multi-currency.
function maybeMatchLanguageCurrency(newLangId) {
  if (!state.data || state.data.testMode || state.data.settings?.autoCurrency === false) return;
  const resolved = newLangId === 'auto' ? systemLang() : newLangId;
  const avail = availCurrencies();
  const choices = (LANG_AUTO_CUR[resolved] || LANG_CURRENCIES[resolved] || []).filter(c => avail.includes(c));
  const cur = currency();
  if (!choices.length || choices.includes(cur)) return;
  if (choices.length === 1) {
    const target = choices[0], prev = cur;
    state.nextTween = 1100;
    saveSettings({ currency: target });
    showToast(t('cur.autoSwitched', { cur: `${target} (${curSymbol(target)})` }), () => { state.nextTween = 1100; saveSettings({ currency: prev }); });
    return;
  }
  openCurrencyPrompt(resolved, choices);
}
function openCurrencyPrompt(langId, choices) {
  if (MINI || NOTCH) return;
  const dlg = $('curPrompt'); if (!dlg) return;
  const langOwn = (LANGS.find(l => l[0] === langId) || [langId, langId])[1];
  const cur = currency();
  const opts = choices.map(c => {
    const euroSub = c === 'EUR' ? EURO_LANG_FLAG[langId] : null;
    const badge = euroSub
      ? `<span class="flag-pair lg" aria-hidden="true">${flagHtml('eu', 'lg')}${flagHtml(euroSub, 'sub')}</span>`
      : flagHtml(curFlag(c), 'lg');
    return `<button type="button" class="cur-opt" data-cur-opt="${esc(c)}">${badge}<span class="cur-opt-txt"><b><span class="cur-iso">${esc(c)}</span> <span class="cur-sym">${esc(curSymbol(c))}</span></b><small>${esc(curName(c))}</small></span></button>`;
  }).join('');
  dlg.innerHTML = `<div class="wn-wrap"><div class="wn-head"><div><h1 id="curPromptTitle">${esc(t('cur.promptTitle', { lang: langOwn }))}</h1><p>${esc(t('cur.promptSub', { cur }))}</p></div><button type="button" class="wn-x" data-cp="close" aria-label="${esc(t('mini.close'))}">×</button></div>` +
    `<div class="cur-opt-grid">${opts}</div>` +
    `<div class="wn-foot"><span></span><button type="button" class="ghost" data-cp="close" autofocus>${esc(t('cur.keep', { cur }))}</button></div></div>`;
  if (!dlg.open) dlg.showModal();
}
$('curPrompt')?.addEventListener('click', e => {
  if (e.target.closest('[data-cp="close"]')) { $('curPrompt').close(); return; }
  const pick = e.target.closest('[data-cur-opt]')?.dataset.curOpt;
  if (pick) {
    $('curPrompt').close();
    if (pick !== currency()) { state.nextTween = 1100; saveSettings({ currency: pick }); }
  }
});
if (typeof HTMLDialogElement !== 'undefined' && !('closedBy' in HTMLDialogElement.prototype)) {
  const dlg = $('curPrompt');
  let downOut = false;
  const out = e => { const r = dlg.getBoundingClientRect(); return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom; };
  dlg?.addEventListener('pointerdown', e => { downOut = dlg.open && out(e); });
  dlg?.addEventListener('pointerup', e => { if (downOut && dlg.open && out(e)) dlg.close(); downOut = false; });
}

// ---- a newer version on GitHub: a note in the menu and in Settings → About
let updBusy = false, updStatusText = '';
function renderUpdate() {
  const u = state.data?.update, st = state.data?.settings || {};
  const has = !!(u && u.available && st.updateCheck !== false);
  const canInst = !!(has && u.canInstall);
  $('updBanner').hidden = !has;
  if (has) {
    const sub = updBusy && updStatusText ? updStatusText : canInst ? t('upd.install') : t('upd.get');
    $('updBanner').innerHTML = `<b>${t('upd.available', { v: esc(u.latest) })}</b><span class="upd-act">${esc(sub)}</span>`;
  }
  const instBtn = $('updInstall');
  if (instBtn) {
    instBtn.hidden = !canInst;
    instBtn.disabled = updBusy;
    instBtn.textContent = updBusy && updStatusText ? updStatusText : t('upd.install');
  }
  if (!$('updNote')) return;
  $('setUpdates').checked = st.updateCheck !== false;
  $('updNote').textContent = updBusy && updStatusText ? updStatusText : !u || !u.checkedAt ? '' : u.error ? t('upd.error') : u.available ? t('upd.available', { v: u.latest }) : t('upd.latest', { v: tt.version || '' });
}
async function runInstallUpdate() {
  if (updBusy) return;
  const u = state.data?.update;
  if (!u?.available) return;
  if (!u.canInstall) { if (u.url) tt.openUrl?.(u.url); return; }
  updBusy = true; updStatusText = t('upd.downloading', { pct: 0 }); renderUpdate();
  try {
    await tt.installUpdate();
  } catch (e) {
    updBusy = false; updStatusText = '';
    const msg = t('upd.fail', { err: String(e) });
    if ($('updNote')) $('updNote').textContent = msg;
    showToast(msg);
    renderUpdate();
  }
}
$('updBanner').addEventListener('click', runInstallUpdate);
$('updInstall')?.addEventListener('click', runInstallUpdate);
tt.onUpdateProgress?.(p => {
  if (!updBusy) return;
  if (p?.stage === 'downloading') updStatusText = t('upd.downloading', { pct: p.pct || 0 });
  else if (p?.stage === 'verifying') updStatusText = t('upd.verifying');
  else if (p?.stage === 'installing') updStatusText = t('upd.installing');
  renderUpdate();
});
$('setUpdates').onchange = e => { saveSettings({ updateCheck: e.target.checked }); if (e.target.checked) checkUpdates(); };
async function checkUpdates() {
  const b = $('updCheck'); b.disabled = true; b.textContent = t('limit.checking');
  try { state.data.update = await tt.checkUpdate(); } catch (e) { console.error(e); }
  b.disabled = false; b.textContent = t('upd.check'); renderUpdate();
}
$('updCheck').onclick = checkUpdates;
const SET_TABS = ['general', 'currency', 'tools', 'alerts', 'data', 'integrations'];
function placeSetThumb() {
  const th = $('setThumb'), nav = $('setNav');
  if (!th || !nav) return;
  const active = nav.querySelector('.set-tab[aria-selected="true"]');
  if (!active || th.hidden) return;
  th.style.width = active.offsetWidth + 'px';
  th.style.height = active.offsetHeight + 'px';
  th.style.transform = `translate(${active.offsetLeft}px, ${active.offsetTop}px)`;
}
function applySettingsSearch(q) {
  const query = (q || '').trim().toLowerCase();
  const th = $('setThumb');
  if (!query) {
    if (th) th.hidden = false;
    document.querySelectorAll('.set-pane .srch-hide').forEach(el => el.classList.remove('srch-hide'));
    document.querySelectorAll('.set-pane').forEach(p => { p.hidden = p.dataset.pane !== state.settingsTab; });
    if (state.settingsTab === 'currency' && state.data) renderCurrencyBrowser();
    requestAnimationFrame(placeSetThumb);
    return;
  }
  if (th) th.hidden = true;
  document.querySelectorAll('.set-pane').forEach(pane => {
    let anyCard = false;
    pane.querySelectorAll('.set-card').forEach(card => {
      const cardHead = (card.querySelector('h2')?.textContent || '').toLowerCase();
      const rows = [...card.querySelectorAll('.set-row, .budget-item')];
      let anyRow = false;
      rows.forEach(r => {
        const hit = !r.hidden && (cardHead.includes(query) || r.textContent.toLowerCase().includes(query));
        r.classList.toggle('srch-hide', !hit);
        if (hit) anyRow = true;
      });
      const showCard = anyRow || (rows.length === 0 && card.textContent.toLowerCase().includes(query));
      card.classList.toggle('srch-hide', !showCard);
      if (showCard) anyCard = true;
    });
    pane.hidden = !anyCard;
  });
}
function setSettingsTab(tab, clearSearch = false) {
  if (!SET_TABS.includes(tab)) tab = 'general';
  state.settingsTab = tab;
  if (clearSearch && $('setSearch') && $('setSearch').value) {
    $('setSearch').value = '';
    document.querySelectorAll('.set-pane .srch-hide').forEach(el => el.classList.remove('srch-hide'));
    if ($('setThumb')) $('setThumb').hidden = false;
  }
  document.querySelectorAll('#setNav .set-tab').forEach(b => b.setAttribute('aria-selected', String(b.dataset.tab === tab)));
  const searching = !!($('setSearch')?.value || '').trim();
  if (!searching) {
    document.querySelectorAll('.set-pane').forEach(p => { p.hidden = p.dataset.pane !== tab; });
    if (tab === 'currency' && state.data) renderCurrencyBrowser();
  }
  requestAnimationFrame(placeSetThumb);
}
$('setNav')?.addEventListener('click', e => {
  const b = e.target.closest('.set-tab');
  if (b) setSettingsTab(b.dataset.tab, true);
});
$('goCurTab')?.addEventListener('click', () => setSettingsTab('currency', true));
$('setSearch')?.addEventListener('input', e => applySettingsSearch(e.target.value));
$('setNav')?.addEventListener('keydown', e => {
  if (!['ArrowDown', 'ArrowUp', 'ArrowLeft', 'ArrowRight'].includes(e.key)) return;
  const tabs = [...document.querySelectorAll('#setNav .set-tab')], i = tabs.indexOf(document.activeElement);
  if (i < 0) return;
  e.preventDefault();
  const dir = ['ArrowDown', 'ArrowRight'].includes(e.key) ? 1 : -1;
  const next = tabs[(i + dir + tabs.length) % tabs.length];
  next.focus();
  setSettingsTab(next.dataset.tab, true);
});
function renderCurrencyBrowser() {
  const c = currency(), avail = availCurrencies(), fav = favCurrencies(), favSet = new Set(fav);
  const langList = (LANG_CURRENCIES[lang] || []).filter(x => avail.includes(x)), langSet = new Set(langList);
  const heroFlag = $('curHeroFlag');
  if (heroFlag) heroFlag.style.setProperty('--flag', `url(flags/${esc(curFlag(c))}.svg)`);
  if ($('curHeroCode')) $('curHeroCode').textContent = c;
  if ($('curHeroName')) $('curHeroName').textContent = curName(c);
  if ($('setAutoCur')) $('setAutoCur').checked = state.data?.settings?.autoCurrency !== false;
  const favStrip = $('curFavStrip');
  if (favStrip) {
    favStrip.innerHTML = fav.filter(x => avail.includes(x)).map(x => `<div class="cur-fav-chip${x === c ? ' on' : ''}" data-fav-pick="${esc(x)}" role="button" tabindex="0">${flagHtml(curFlag(x), 'sm')}<b>${esc(x)}</b><small>${esc(curSymbol(x))}</small></div>`).join('');
  }
  const searchEl = $('curBrowserSearch');
  if (searchEl) {
    const ph = `${t('set.currency')}…`;
    searchEl.placeholder = ph;
    searchEl.setAttribute('aria-label', t('set.currency'));
    if (document.activeElement !== searchEl && searchEl.value !== state.curBrowserQuery) searchEl.value = state.curBrowserQuery;
  }
  const counts = { all: avail.length, lang: langList.length };
  for (const r of CUR_REGION_ORDER) counts[r] = avail.filter(x => CUR_REGION[x] === r).length;
  const regEl = $('curBrowserRegions');
  if (regEl) {
    regEl.innerHTML = curRegionTabs().map(([id, label]) => `<button type="button" class="cur-chip" data-cb-reg="${esc(id)}" aria-pressed="${state.curBrowserRegion === id}"><span>${esc(label)}</span><small>${counts[id] || 0}</small></button>`).join('');
  }
  const grid = $('curBrowserGrid');
  if (!grid) return;
  const top = grid.scrollTop;
  const q = (state.curBrowserQuery || '').trim().toLowerCase(), reg = state.curBrowserRegion || 'all';
  let list = avail;
  if (q) {
    list = avail.filter(x => `${x} ${curSymbol(x)} ${curName(x)}`.toLowerCase().includes(q));
  } else if (reg === 'lang') {
    list = langList;
  } else if (reg !== 'all') {
    list = avail.filter(x => CUR_REGION[x] === reg);
  } else {
    const ordered = [...fav.filter(x => avail.includes(x)), ...langList.filter(x => !favSet.has(x)), ...avail.filter(x => !favSet.has(x) && !langSet.has(x))];
    list = ordered;
  }
  grid.innerHTML = list.map(x => {
    const isOn = x === c, isFav = favSet.has(x);
    return `<div class="cur-tile${isOn ? ' on' : ''}" data-cb-pick="${esc(x)}" role="button" tabindex="0" aria-pressed="${isOn}">` +
      `${flagHtml(curFlag(x))}` +
      `<div class="cur-tile-txt"><b><span class="cur-iso">${esc(x)}</span><small>${esc(curSymbol(x))}</small></b><span class="cur-nm">${esc(curName(x))}</span></div>` +
      `<button type="button" class="pk-star${isFav ? ' on' : ''}" data-cb-star="${esc(x)}" aria-label="${esc(t(isFav ? 'cur.unstar' : 'cur.star'))}" aria-pressed="${isFav}">${isFav ? '★' : '☆'}</button>` +
      `</div>`;
  }).join('') || `<p class="note">${esc(t('projects.noMatch'))}</p>`;
  grid.scrollTop = top;
}
$('setAutoCur')?.addEventListener('change', e => saveSettings({ autoCurrency: e.target.checked }));
$('curFavStrip')?.addEventListener('click', e => {
  const b = e.target.closest('[data-fav-pick]');
  if (b && b.dataset.favPick !== currency()) { state.nextTween = 1100; saveSettings({ currency: b.dataset.favPick }); }
});
$('curFavStrip')?.addEventListener('keydown', e => {
  if (e.key !== 'Enter' && e.key !== ' ') return;
  const b = e.target.closest('[data-fav-pick]');
  if (b) { e.preventDefault(); b.click(); }
});
$('curBrowserSearch')?.addEventListener('input', e => {
  state.curBrowserQuery = e.target.value;
  renderCurrencyBrowser();
});
$('curBrowserRegions')?.addEventListener('click', e => {
  const b = e.target.closest('[data-cb-reg]');
  if (!b) return;
  state.curBrowserRegion = b.dataset.cbReg;
  state.curBrowserQuery = '';
  if ($('curBrowserSearch')) $('curBrowserSearch').value = '';
  renderCurrencyBrowser();
});
$('curBrowserGrid')?.addEventListener('click', e => {
  const st = e.target.closest('[data-cb-star]');
  if (st) { e.stopPropagation(); toggleFavCurrency(st.dataset.cbStar); return; }
  const card = e.target.closest('[data-cb-pick]');
  if (card && card.dataset.cbPick !== currency()) { state.nextTween = 1100; saveSettings({ currency: card.dataset.cbPick }); }
});
$('curBrowserGrid')?.addEventListener('keydown', e => {
  if (e.key !== 'Enter' && e.key !== ' ') return;
  if (e.target.closest('[data-cb-star]')) return;
  const card = e.target.closest('[data-cb-pick]');
  if (card) { e.preventDefault(); card.click(); }
});
function renderSettings() {
  const st = state.data.settings || {}, fx = state.data.fx;
  setSettingsTab(state.settingsTab);
  renderLangPick();
  for (const seg of document.querySelectorAll('.seg[data-setting]')) {
    const cur = String(st[seg.dataset.setting] ?? '');
    seg.querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', b.dataset.v === cur));
  }
  const focus = document.activeElement;
  if (focus !== $('setDaily')) $('setDaily').value = st.dailyBudget || '';
  if (focus !== $('setMonthly')) $('setMonthly').value = st.monthlyBudget || '';
  document.querySelectorAll('.cur-code').forEach(el => { el.textContent = currency(); });
  $('setAlerts').checked = st.alerts !== false;
  if (focus !== $('setAlertAt')) $('setAlertAt').value = (st.alertAt || [80, 95]).join(', ');
  $('setRenew').checked = st.renewAlerts === true;
  $('setUseIt').checked = st.useItAlerts === true;
  $('setSpike').checked = st.spikeAlerts !== false;
  $('setWeekly').checked = st.weeklySummary !== false;
  $('setStatus').checked = st.statusAlerts === true;
  if (document.activeElement !== $('setShortcut')) $('setShortcut').value = prettyShortcut(st.shortcut || '');
  $('setTrayRing').checked = st.trayRing !== false;
  if ($('trayTextRow')) { $('trayTextRow').hidden = tt.platform !== 'darwin'; $('setTrayText').checked = st.trayText === true; }
  if ($('touchBarRow')) { $('touchBarRow').hidden = !(tt.platform === 'darwin' && state.data.touchBarSupported); $('setTouchBar').checked = st.touchBar !== false; }
  if ($('setNotch')) $('setNotch').checked = st.notchBar === true;
  if ($('setContext')) $('setContext').checked = st.contextAlerts !== false;
  const ctxAt = ctxThreshold();
  if ($('setContextAt') && focus !== $('setContextAt')) $('setContextAt').value = ctxAt;
  $('setContextAt')?.closest('.pct-input')?.classList.toggle('is-off', st.contextAlerts === false);
  if ($('setContextNote')) $('setContextNote').textContent = t('set.contextNote', { pct: nf(0).format(ctxAt) });
  const renderHudPanel = (prefix, itemsKey, leftKey, periodKey, hiddenKey, on) => {
    $(prefix + 'Cust')?.classList.toggle('is-off', !on);
    const perEl = $(prefix === 'notch' ? 'setNotchPeriod' : 'setTbPeriod');
    const curPer = HUD_PERIODS.includes(st[periodKey]) ? st[periodKey] : 'today';
    perEl?.querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.v === curPer)));
    const modeEl = $(prefix === 'notch' ? 'setNotchMode' : 'setTbMode');
    const mode = st[leftKey] === true ? 'left' : 'used';
    modeEl?.querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.v === mode)));
    const itemsEl = $(prefix === 'notch' ? 'setNotchItems' : 'setTbItems');
    if (itemsEl) {
      const active = new Set(hudItemList(st, itemsKey));
      itemsEl.innerHTML = HUD_ITEM_DEFS().map(([k, label]) => `<button type="button" class="hud-chip" data-hitem="${k}" aria-pressed="${active.has(k)}">${esc(label)}</button>`).join('');
    }
    const wrapEl = $(prefix === 'notch' ? 'setNotchToolsWrap' : 'setTbToolsWrap');
    const toolsEl = $(prefix === 'notch' ? 'setNotchTools' : 'setTbTools');
    if (wrapEl && toolsEl) {
      const apps = appList(), hidden = new Set(st[hiddenKey] || []);
      wrapEl.hidden = apps.length <= 1;
      toolsEl.innerHTML = apps.map(([k, a]) => `<button type="button" class="hud-chip" style="--c:${a.color}" data-htool="${esc(k)}" aria-pressed="${!hidden.has(k)}">${toolMark(k)}${esc(a.name)}</button>`).join('');
    }
  };
  renderHudPanel('notch', 'notchItems', 'notchLeft', 'notchPeriod', 'notchHiddenTools', st.notchBar === true);
  if ($('notchPreview')) $('notchPreview').innerHTML = buildNotchHtml(st);
  renderHudPanel('tb', 'touchBarItems', 'touchBarLeft', 'touchBarPeriod', 'touchBarHiddenTools', st.touchBar !== false);
  if ($('tbPreview')) $('tbPreview').innerHTML = buildTouchBarPreview(st);
  if ($('setMiniItems')) {
    const active = new Set(miniItemList(st));
    $('setMiniItems').innerHTML = MINI_ITEM_DEFS().map(([k, label]) => `<button type="button" class="hud-chip" data-mitem="${k}" aria-pressed="${active.has(k)}">${esc(label)}</button>`).join('');
  }
  if ($('setMiniToolsWrap') && $('setMiniTools')) {
    const apps = appList(), hidden = new Set(st.miniHiddenTools || []);
    $('setMiniToolsWrap').hidden = apps.length <= 1;
    $('setMiniTools').innerHTML = apps.map(([k, a]) => `<button type="button" class="hud-chip" style="--c:${a.color}" data-mtool="${esc(k)}" aria-pressed="${!hidden.has(k)}">${toolMark(k)}${esc(a.name)}</button>`).join('');
  }
  renderProfiles();
  const per = fx?.perUsd || {};
  $('fxNote').textContent = fx ? t('fx.note', { date: fx.date, src: fx.source || '', rates: favCurrencies().filter(c => c !== 'USD' && per[c]).map(c => `${nf(per[c] >= 100 ? 2 : 4).format(per[c])} ${c}`).join(', ') }) : t('fx.none');
  renderCurrencyPick();
  $('curNote').textContent = t('cur.note');
  renderCurrencyBrowser();
  state.exportPeriod ||= state.period;
  $('expPeriod').innerHTML = PERIODS.map(p => `<button data-p="${p}" aria-pressed="${p === state.exportPeriod}">${t('period.' + p)}</button>`).join('');
  $('csvBtn').textContent = t('export.btn2');
  renderToolList();
  const navOrder = (st.nav || []).map(x => x.id).filter(v => VIEWS.includes(v)); for (const v of VIEWS) if (!navOrder.includes(v)) navOrder.push(v);
  renderOrderList($('navOrder'), 'nav', navOrder.map(id => ({ id, label: t('nav.' + id), locked: id === 'overview' || id === 'settings' })));
  $('dataDir').textContent = state.data.dataDir || '';
  if ($('resetDataDir')) $('resetDataDir').hidden = !tt.customDataDir;
  $('setKeep').checked = st.keepHistory !== false;
  renderSync(st, focus);
  if (slState) renderStatusline(); else loadStatusline();
  renderPlans();
  const archived = state.data.archive?.files || 0;
  $('archRow').hidden = !archived;
  $('archNote').textContent = t('set.archived', { n: nf(0).format(archived) });
  $('verText').textContent = t('about.version', { v: tt.version || '' });
}
// A change shows at once; saving runs behind it, one call at a time, with changes made meanwhile merged into
// the next call. So 50 fast clicks = a few saves, and what is saved is always the last click.
let settingsQueue = null, settingsSaving = null;
const sameJson = (a, b) => JSON.stringify(a) === JSON.stringify(b);
function saveSettings(patch, animate) {
  state.data.settings = { ...state.data.settings, ...patch };
  render(animate);
  settingsQueue = { ...settingsQueue, ...patch };
  return settingsSaving ||= (async () => {
    try {
      while (settingsQueue) {
        const p = settingsQueue; settingsQueue = null;
        const saved = await tt.setSettings(p);
        // the app may correct a value (unknown currency, wrong type): take its version unless more changes are queued
        if (!settingsQueue && saved && !sameJson(saved, state.data.settings)) { state.data.settings = saved; render(); }
      }
      return state.data.settings;
    } catch (e) {
      console.error(e); settingsQueue = null; setTimeout(load); // out of sync: reload what is really saved
    } finally { settingsSaving = null; }
  })();
}
const settingsBusy = () => !!(settingsSaving || settingsQueue);
document.querySelectorAll('.seg[data-setting]').forEach(seg => seg.addEventListener('click', e => {
  const b = e.target.closest('button'); if (!b) return; if (seg.dataset.setting === 'currency') state.nextTween = 1100; saveSettings({ [seg.dataset.setting]: b.dataset.v });
}));
$('setDaily').onchange = e => saveSettings({ dailyBudget: Math.max(0, Number(e.target.value) || 0) });
$('setMonthly').onchange = e => saveSettings({ monthlyBudget: Math.max(0, Number(e.target.value) || 0) });
$('setAlerts').onchange = e => saveSettings({ alerts: e.target.checked });
// "70, 90" → [70, 90]; the engine keeps 1–100, each once, rising, at most 4
$('setAlertAt').onchange = e => {
  const v = [...new Set((e.target.value.match(/\d+/g) || []).map(Number).filter(n => n >= 1 && n <= 100))].sort((a, b) => a - b).slice(0, 4);
  saveSettings({ alertAt: v.length ? v : [80, 95] });
  e.target.value = (v.length ? v : [80, 95]).join(', ');
};
$('setRenew').onchange = e => saveSettings({ renewAlerts: e.target.checked });
$('setUseIt').onchange = e => saveSettings({ useItAlerts: e.target.checked });
$('setSpike').onchange = e => saveSettings({ spikeAlerts: e.target.checked });
$('setWeekly').onchange = e => saveSettings({ weeklySummary: e.target.checked });
$('setStatus').onchange = e => saveSettings({ statusAlerts: e.target.checked });
$('setTrayRing').onchange = e => saveSettings({ trayRing: e.target.checked });
if ($('setTrayText')) $('setTrayText').onchange = e => saveSettings({ trayText: e.target.checked });
if ($('setTouchBar')) $('setTouchBar').onchange = e => saveSettings({ touchBar: e.target.checked });
if ($('setNotch')) $('setNotch').onchange = e => saveSettings({ notchBar: e.target.checked });
if ($('setContext')) $('setContext').onchange = e => saveSettings({ contextAlerts: e.target.checked });
if ($('setContextAt')) $('setContextAt').onchange = e => {
  const n = Math.min(99, Math.max(30, Math.round(Number(e.target.value) || 82)));
  e.target.value = n;
  saveSettings({ contextAlertAt: n });
};
$('setNotchPeriod')?.addEventListener('click', e => {
  const b = e.target.closest('button'); if (!b) return;
  saveSettings({ notchPeriod: b.dataset.v });
});
$('setNotchMode')?.addEventListener('click', e => {
  const b = e.target.closest('button'); if (!b) return;
  saveSettings({ notchLeft: b.dataset.v === 'left' });
});
$('setNotchItems')?.addEventListener('click', e => {
  const b = e.target.closest('[data-hitem]'); if (!b) return;
  toggleHudItem('notchItems', b.dataset.hitem);
});
$('setNotchTools')?.addEventListener('click', e => {
  const b = e.target.closest('[data-htool]'); if (!b) return;
  toggleHudTool('notchHiddenTools', b.dataset.htool);
});
$('setTbPeriod')?.addEventListener('click', e => {
  const b = e.target.closest('button'); if (!b) return;
  saveSettings({ touchBarPeriod: b.dataset.v });
});
$('setTbMode')?.addEventListener('click', e => {
  const b = e.target.closest('button'); if (!b) return;
  saveSettings({ touchBarLeft: b.dataset.v === 'left' });
});
$('setTbItems')?.addEventListener('click', e => {
  const b = e.target.closest('[data-hitem]'); if (!b) return;
  toggleHudItem('touchBarItems', b.dataset.hitem);
});
$('setTbTools')?.addEventListener('click', e => {
  const b = e.target.closest('[data-htool]'); if (!b) return;
  toggleHudTool('touchBarHiddenTools', b.dataset.htool);
});
$('setMiniItems')?.addEventListener('click', e => {
  const b = e.target.closest('[data-mitem]'); if (!b) return;
  toggleMiniItem(b.dataset.mitem);
});
$('setMiniTools')?.addEventListener('click', e => {
  const b = e.target.closest('[data-mtool]'); if (!b) return;
  toggleMiniTool(b.dataset.mtool);
});
$('setOpenMini')?.addEventListener('click', () => tt.openMini());
function renderProfiles() {
  const el = $('profList'); if (!el) return;
  const list = state.data?.settings?.profiles || [];
  el.innerHTML = list.map((p, i) => `<div class="prof-item"><span><b>${esc(p.name)}</b> <span class="note">(${esc(APPS[p.tool]?.name || p.tool)})</span></span><span class="note" title="${esc(p.dir)}">${esc(p.dir)}</span><button class="link" data-prof-del="${i}">${esc(t('set.profRemove'))}</button></div>`).join('');
}
$('profList')?.addEventListener('click', e => {
  const b = e.target.closest('[data-prof-del]'); if (!b) return;
  const idx = Number(b.dataset.profDel), next = (state.data.settings.profiles || []).filter((_, i) => i !== idx);
  saveSettings({ profiles: next });
});
$('profAdd')?.addEventListener('click', async () => {
  const tool = $('profTool').value, name = ($('profName').value || '').trim();
  const b = $('profAdd'); b.disabled = true;
  try {
    const dir = await tt.pickProfileDir();
    if (dir) {
      const label = name || dir.split(/[\\/]/).filter(Boolean).pop() || 'Account';
      const next = [...(state.data.settings.profiles || []), { tool, name: label.slice(0, 30), dir }];
      $('profName').value = '';
      saveSettings({ profiles: next });
    }
  } catch (e) { showToast(String(e)); }
  b.disabled = false;
});
$('mcpCopy')?.addEventListener('click', async () => {
  const cfg = JSON.stringify({ mcpServers: { noklo: { command: 'noklo-cli', args: ['mcp'] } } }, null, 2);
  try { await tt.copyText(cfg); if ($('mcpNote')) $('mcpNote').textContent = t('set.mcpCopied'); }
  catch (e) { showToast(String(e)); }
});

$('expPeriod').addEventListener('click', e => { const p = e.target.dataset.p; if (p) { state.exportPeriod = p; renderSettings(); } });
// Settings → Layout → Tools: the tools found on this computer (or with usage) first, in your order; the other
// supported ones folded under "Show all supported tools". Beta tools carry a badge, tools with limits a
// "Fetch limits" switch (off = not asked, saved numbers dropped at the next check).
let showAllTools = false;
function renderToolList() {
  const ids = toolOrder(), found = id => APPS[id].detected !== false || isUsed(id);
  const items = [...ids.filter(found), ...ids.filter(id => !found(id))].map(id => {
    const a = APPS[id], missing = !found(id);
    return {
      id, label: a.name, color: a.color, logo: !!TOOL_LOGOS[id], hidden: missing && !showAllTools, dim: missing,
      note: missing ? t('tools.notFound') : isUsed(id) ? '' : t('layout.unused'),
      badge: a.beta ? `<span class="badge beta" title="${esc(t('tools.betaNote'))}">${t('tools.beta')}</span>` : '',
      extra: a.hasLimits ? `<label class="ord-lim"><span>${t('tools.fetchLimits')}</span><input type="checkbox" class="toggle-sw sm" data-lim="${id}" ${limitsOff(id) ? '' : 'checked'} aria-label="${esc(t('tools.fetchLimits') + ': ' + a.name)}"></label>` : '',
    };
  });
  renderOrderList($('toolOrder'), 'tools', items);
  const nNf = items.filter(it => it.dim).length, anyLim = items.some(it => !it.hidden && it.extra), anyBeta = items.some(it => !it.hidden && it.badge);
  $('toolsAll').hidden = !nNf;
  $('toolsAll').setAttribute('aria-expanded', showAllTools);
  $('toolsAll').textContent = `${showAllTools ? '▾' : '▸'} ${t('tools.showAll')}: ${nNf}`;
  $('toolsLimNote').hidden = !anyLim; $('toolsLimNote').textContent = t('tools.fetchLimitsNote');
  $('toolsBetaNote').hidden = !anyBeta; $('toolsBetaText').textContent = t('tools.betaNote');
}
$('toolsAll').onclick = () => { showAllTools = !showAllTools; renderToolList(); };
$('toolsIssue').onclick = () => tt.openUrl('https://github.com/Invigio/noklo/issues/new?template=wrong-numbers.yml');
// Reorder / show-hide list used for tools and the side menu. Hidden rows (tools not found) keep their place after
// the shown ones and are skipped by drag and the arrow keys.
function renderOrderList(el, field, items) {
  const cur = state.data.settings?.[field] || [];
  const vis = id => cur.find(x => x.id === id)?.visible !== false;
  if (el._dragging) return; // never rebuild under the pointer
  const grip = `<svg viewBox="0 0 10 16" aria-hidden="true"><circle cx="3" cy="3" r="1.4"/><circle cx="7" cy="3" r="1.4"/><circle cx="3" cy="8" r="1.4"/><circle cx="7" cy="8" r="1.4"/><circle cx="3" cy="13" r="1.4"/><circle cx="7" cy="13" r="1.4"/></svg>`;
  el.innerHTML = items.map(it => `<div class="ord ${vis(it.id) ? '' : 'off'} ${it.dim ? 'nf' : ''}" data-id="${it.id}"${it.hidden ? ' hidden' : ''}>
      <button class="ord-grip" title="${t('layout.drag')}" aria-label="${t('layout.drag')}: ${esc(it.label)}">${grip}</button>
      ${it.logo ? toolMark(it.id) : it.color ? `<i style="background:${it.color}"></i>` : ''}<span class="ord-name">${esc(it.label)}${it.badge || ''}${it.note ? `<small>${esc(it.note)}</small>` : ''}</span>${it.extra || ''}
      <input type="checkbox" class="toggle-sw" ${vis(it.id) ? 'checked' : ''} ${it.locked ? 'disabled' : ''} aria-label="${t('layout.show')} ${esc(it.label)}"></div>`).join('');
  const save = ids => saveSettings({ [field]: ids.map(id => ({ id, visible: vis(id) })) });
  const ids = () => [...el.querySelectorAll('.ord')].map(r => r.dataset.id);
  const shown = () => [...el.querySelectorAll('.ord:not([hidden])')].map(r => r.dataset.id);
  const withHidden = list => list.concat(ids().filter(id => !list.includes(id)));
  el.onchange = e => {
    if (!e.target.matches('input[type=checkbox]')) return;
    const lim = e.target.dataset.lim;
    if (lim) {
      const off = (state.data.settings?.limitsOff || []).filter(x => x !== lim);
      saveSettings({ limitsOff: e.target.checked ? off : [...off, lim] });
      return;
    }
    const id = e.target.closest('.ord').dataset.id;
    saveSettings({ [field]: ids().map(x => ({ id: x, visible: x === id ? e.target.checked : vis(x) })) });
  };
  // Keyboard: Alt+↑ / Alt+↓ (or plain ↑ / ↓) on the grip moves the row.
  el.onkeydown = e => {
    const g = e.target.closest('.ord-grip'); if (!g || !['ArrowUp', 'ArrowDown'].includes(e.key)) return;
    e.preventDefault();
    const list = shown(), i = list.indexOf(g.closest('.ord').dataset.id), j = i + (e.key === 'ArrowUp' ? -1 : 1);
    if (j < 0 || j >= list.length) return;
    [list[i], list[j]] = [list[j], list[i]];
    const id = list[j];
    save(withHidden(list));
    afterRender(() => el.querySelector(`.ord[data-id="${id}"] .ord-grip`)?.focus());
  };
  // Mouse / touch: drag the whole row by its grip; the others slide out of the way.
  el.onpointerdown = e => {
    const g = e.target.closest('.ord-grip'); if (!g || e.button !== 0) return;
    e.preventDefault();
    const row = g.closest('.ord'), rows = [...el.querySelectorAll('.ord:not([hidden])')], from = rows.indexOf(row);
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
      save(withHidden(list));
    };
    g.addEventListener('pointermove', move); g.addEventListener('pointerup', end); g.addEventListener('pointercancel', end);
  };
}
$('csvBtn').onclick = async () => {
  try {
    const p = state.exportPeriod || state.period, rg = range(p, minTs);
    const mid = state.machine !== 'all' ? state.machine : null;
    const res = await tt.exportCsv(rg.from, rg.to, `noklo-${p}.csv`, mid);
    $('csvNote').textContent = res ? t('export.saved', { path: res }) : '';
  } catch (e) { console.error(e); showToast(String(e)); }
};
// Share card: a 1200×630 PNG of the export period (tokens, cost at API prices, tools, top models). Drawn here,
// saved by the native side. Only totals and model names go into it, no projects or paths.
function drawCard(p) {
  const rg = range(p, minTs), s = summarize(rg.from, rg.to), W = 1200, H = 630;
  const cv = document.createElement('canvas'); cv.width = W; cv.height = H;
  const g = cv.getContext('2d'), css = getComputedStyle(document.documentElement);
  const col = c => { const m = /^var\((--[\w-]+)\)$/.exec(c); return m ? css.getPropertyValue(m[1]).trim() || '#888' : c; };
  const font = (w, px) => `${w} ${px}px system-ui, -apple-system, "Segoe UI", sans-serif`;
  g.fillStyle = '#121417'; g.fillRect(0, 0, W, H);
  g.fillStyle = '#8a929c'; g.font = font(600, 26); g.fillText('Noklo', 64, 84);
  const last = new Date(Math.min(rg.to, Date.now()) - 1);
  const dates = p === 'all' ? '' : `, ${new Date(Math.max(rg.from, minTs)).toLocaleDateString(locale(), { day: 'numeric', month: 'short', year: 'numeric' })} – ${last.toLocaleDateString(locale(), { day: 'numeric', month: 'short', year: 'numeric' })}`;
  g.fillStyle = '#e9ecef'; g.font = font(600, 34); g.fillText(periodLabel(p) + dates, 64, 150);
  g.fillStyle = '#ffffff'; g.font = font(750, 96); g.fillText(t('card.tokens', { n: fmtTok(s.total.tokens) }), 64, 270);
  g.fillStyle = '#b8c0c8'; g.font = font(500, 38); g.fillText(t('card.cost', { money: fmtMoney(s.total.cost) }), 64, 330);
  // tools: one bar, then the biggest four with their share
  const apps = appList().filter(([k]) => s.apps[k]?.tokens).sort((a, b) => s.apps[b[0]].tokens - s.apps[a[0]].tokens), T0 = s.total.tokens || 1;
  let x = 64; const bw = W - 128;
  for (const [k, a] of apps) { const w = s.apps[k].tokens / T0 * bw; g.fillStyle = col(a.color); g.fillRect(x, 380, Math.max(w, 2), 18); x += w; }
  g.font = font(500, 24); x = 64;
  for (const [k, a] of apps.slice(0, 4)) {
    const label = `${a.name} ${Math.round(s.apps[k].tokens / T0 * 100)}%`;
    if (x + 26 + g.measureText(label).width > W - 64) break;
    g.fillStyle = col(a.color); g.fillRect(x, 428, 16, 16); g.fillStyle = '#d5dae0'; g.fillText(label, x + 26, 444); x += g.measureText(label).width + 64;
  }
  // top models by cost
  const top = [...s.models].sort((a, b) => b.cost - a.cost).slice(0, 3);
  g.fillStyle = '#8a929c'; g.font = font(600, 22); g.fillText(t('card.models'), 64, 510);
  g.font = font(500, 24); x = 64;
  for (const m of top) {
    const label = `${m.model}  ${fmtMoney(m.cost)}`, w = g.measureText(label).width;
    if (x + w > W - 64) break; // only what fits on the card
    g.fillStyle = '#e9ecef'; g.fillText(label, x, 548); x += w + 56;
  }
  g.fillStyle = '#5f6872'; g.font = font(500, 20); g.fillText('github.com/Invigio/noklo', 64, 598);
  return cv;
}
$('pngBtn').onclick = async () => {
  try {
    const p = state.exportPeriod || state.period;
    const blob = await new Promise(r => drawCard(p).toBlob(r, 'image/png'));
    const res = blob && await tt.savePng(`noklo-${p}.png`, new Uint8Array(await blob.arrayBuffer()));
    $('csvNote').textContent = res ? t('export.saved', { path: res }) : '';
  } catch (e) { console.error(e); showToast(String(e)); }
};
// Client report: one project over its chosen period, a line per day (hours with agent activity, calls, tokens,
// cost) and a total. Same format as the full CSV export (";" and decimal commas, opens in Excel).
function projectReport(project, p) {
  const rg = range(p, minTs), days = new Map(), c = currency(), rate = c !== 'USD' ? state.data.fx?.perUsd?.[c] || null : null;
  for (const r of state.data.rows) {
    if (r[0] < rg.from || r[0] >= rg.to || !inScope(r, project)) continue;
    const d = new Date(r[0]), k = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
    let x = days.get(k); if (!x) days.set(k, x = { ...blank(), hours: new Set(), models: new Set() });
    add(x, r); x.hours.add(d.getHours()); x.models.add(r[2]);
  }
  const num = v => v.toFixed(4).replace('.', ','), q = v => { const s = /^[=+\-@\t\r]/.test(v) ? "'" + v : v; return /[;"\n,\r]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s; };
  const cur = rate ? [`cost_${c.toLowerCase()}`] : [];
  const lines = [['date', 'hours_active', 'calls', 'input', 'output', 'cache_read', 'cache_write', 'tokens', 'cost_usd', ...cur, 'models'].join(';')];
  const tot = { ...blank(), hours: 0 };
  for (const [k, x] of [...days].sort((a, b) => a[0] < b[0] ? -1 : 1)) {
    lines.push([k, x.hours.size, x.calls, x.in, x.out, x.cr, x.cw, x.tokens, num(x.cost), ...(rate ? [num(x.cost * rate)] : []), q([...x.models].join(', '))].join(';'));
    for (const f of ['calls', 'in', 'out', 'cr', 'cw', 'tokens', 'cost']) tot[f] += x[f];
    tot.hours += x.hours.size;
  }
  lines.push(['total', tot.hours, tot.calls, tot.in, tot.out, tot.cr, tot.cw, tot.tokens, num(tot.cost), ...(rate ? [num(tot.cost * rate)] : []), ''].join(';'));
  return '\ufeff' + lines.join('\r\n') + '\r\n'; // BOM: Excel reads the project and model names as UTF-8
}
$('prReport').onclick = async () => {
  try {
    const project = state.project; if (project == null) return;
    const p = periodFor('pr'), res = await tt.saveCsv(`noklo-report-${scopeName(project)}-${p}.csv`, projectReport(project, p));
    $('prReportNote').textContent = res ? t('export.saved', { path: res }) : '';
  } catch (e) { console.error(e); showToast(String(e)); }
};
// Global shortcut for the mini window: press the keys in the field. Stored as the shortcut plugin reads it
// ("Ctrl+Alt+KeyT"); needs Ctrl, Alt or the Windows/Cmd key, so a plain letter never gets taken system-wide.
const prettyShortcut = sc => sc.split('+').map(k => k.replace(/^Key/, '').replace(/^Digit/, '').replace(/^Super$/, navigator.platform.startsWith('Mac') ? 'Cmd' : 'Win')).join(' + ');
$('setShortcut').addEventListener('keydown', async e => {
  if (e.key === 'Tab') return;
  e.preventDefault();
  if (['Escape', 'Backspace', 'Delete'].includes(e.key) && !e.ctrlKey && !e.altKey && !e.metaKey) { saveShortcut(''); return; }
  if (['Control', 'Alt', 'Shift', 'Meta', 'AltGraph'].includes(e.key)) return; // wait for the main key
  if (!e.ctrlKey && !e.altKey && !e.metaKey) { $('shortcutNote').textContent = t('set.shortcutNeedMod'); return; }
  if (!/^(Key[A-Z]|Digit\d|F\d{1,2}|Space|Arrow(Up|Down|Left|Right))$/.test(e.code)) return;
  saveShortcut([e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Super', e.code].filter(Boolean).join('+'));
});
async function saveShortcut(sc) {
  $('shortcutNote').textContent = '';
  const st = await saveSettings({ shortcut: sc });
  const now = (st || state.data.settings || {}).shortcut || '';
  $('setShortcut').value = prettyShortcut(now);
  if (now !== sc) $('shortcutNote').textContent = t('set.shortcutTaken');
  $('setShortcut').blur();
}
$('shortcutOff').onclick = () => saveShortcut('');
$('openData').onclick = () => tt.openDataDir();
$('changeDataDir')?.addEventListener('click', async () => {
  try {
    const dir = await tt.pickDataDir();
    if (!dir) return;
    $('dataDir').textContent = dir;
    showToast(t('set.dataMoved'));
    setTimeout(() => tt.restartApp(), 650);
  } catch (e) { showToast(String(e)); }
});
$('resetDataDir')?.addEventListener('click', async () => {
  try {
    const dir = await tt.resetDataDir();
    if (!dir) return;
    $('dataDir').textContent = dir;
    showToast(t('set.dataMoved'));
    setTimeout(() => tt.restartApp(), 650);
  } catch (e) { showToast(String(e)); }
});
// Settings → Money → Plan prices: one field per tool you use that has plan limits, each with its own currency.
function renderPlans() {
  const el = $('plansList'), plans = planPrices();
  if (el.contains(document.activeElement) && document.activeElement.tagName === 'INPUT') return;
  const openKey = !$('picker').hidden && el.contains($('picker')._btn) ? $('picker')._btn.dataset.planCur : null;
  const ids = appIds().filter(k => APPS[k].hasLimits !== false);
  el.closest('.set-row').hidden = !ids.length;
  el.innerHTML = ids.map(k => {
    const cur = planCurrency(k);
    return `<div class="plan-item"><label for="plan-${k}">${esc(APPS[k].name)}</label><span class="money-input"><input id="plan-${k}" type="number" min="0" step="any" placeholder="0" data-plan="${k}" data-cur="${cur}" value="${plans[k] || ''}" aria-label="${esc(t('set.plans') + ': ' + APPS[k].name)}"><button type="button" class="cur-code cur-pick" data-plan-cur="${k}" aria-haspopup="menu" aria-expanded="false" aria-label="${esc(t('set.currency') + ': ' + APPS[k].name)}">${flagHtml(curFlag(cur), 'sm')}<span>${esc(cur)}</span>${CHEVRON}</button></span></div>`;
  }).join('');
  if (openKey) {
    const nb = el.querySelector(`[data-plan-cur="${openKey}"]`);
    if (nb) { nb.setAttribute('aria-expanded', 'true'); $('picker')._btn = nb; }
  }
}
$('plansList').addEventListener('change', e => {
  const k = e.target.dataset.plan; if (!k) return;
  const v = Math.max(0, Number(e.target.value) || 0), next = { ...planPrices() }, cur = e.target.dataset.cur || planCurrency(k);
  if (v > 0) {
    next[k] = v;
    const nextCur = { ...planCurrencies(), [k]: cur };
    saveSettings({ plans: next, planCurrencies: nextCur });
  } else {
    delete next[k];
    saveSettings({ plans: next });
  }
});
$('plansList').addEventListener('click', e => {
  const btn = e.target.closest('[data-plan-cur]'); if (!btn) return;
  const k = btn.dataset.planCur;
  openPicker(btn, currencyRows, planCurrency(k), c => {
    if (c !== planCurrency(k)) saveSettings({ planCurrencies: { ...planCurrencies(), [k]: c } });
  }, toggleFavCurrency, { searchHint: t('set.currency'), regions: curRegionTabs() });
});
// Settings → Claude Code status line: install or remove ours (it writes Claude Code's settings, so only on a click)
let slState = null, slLoading = false;
function renderStatusline() {
  const s = slState || {}, b = $('slBtn'), n = $('slNote');
  b.textContent = s.installed && !s.otherCopy ? t('set.slOff') : t('set.slOn');
  n.textContent = s.installed && s.otherCopy ? t('set.slCopy') : s.installed ? (s.readingAt ? t('set.slLast', { t: ago(s.readingAt) }) : t('set.slWaiting')) : s.other ? t('set.slKeeps', { cmd: s.other }) : '';
}
async function loadStatusline() {
  if (slLoading) return;
  slLoading = true;
  try { slState = await tt.statusline(); } catch (e) { console.error(e); } finally { slLoading = false; }
  renderStatusline();
}
$('slBtn').onclick = async () => {
  const b = $('slBtn'); b.disabled = true;
  try { slState = await tt.setStatusline(!(slState?.installed && !slState?.otherCopy)); } catch (e) { showToast(String(e)); }
  b.disabled = false; renderStatusline();
};
// Other computers: each Noklo writes its own usage into one shared folder and reads the others'.
function renderSync(st, focus) {
  const dir = st.syncDir || '', ms = state.data.machines || [], activeCount = ms.filter(m => !m.hidden).length;
  $('syncDir').textContent = dir || t('sync.none');
  $('syncOff').hidden = !dir;
  $('syncWarn').hidden = !dir || ms.length > 0;
  $('syncWarn').textContent = t('sync.missing');
  if (focus !== $('syncName')) $('syncName').value = st.machineName || '';
  $('syncRow').hidden = !ms.length;
  $('syncList').innerHTML = ms.map(m => {
    const sub = `${fmtTok(m.tokens || 0)} · ${m.updatedAt ? esc(ago(m.updatedAt)) : '—'}`;
    const onlyBtn = !m.hidden && activeCount > 1 ? `<button type="button" class="link" data-sync-only="${esc(m.id)}">${esc(t('sync.only'))}</button>` : '';
    const tog = !m.this ? `<input type="checkbox" class="toggle-sw sm" data-sync-toggle="${esc(m.id)}" ${m.hidden ? '' : 'checked'} aria-label="${esc(m.name || m.id)}">` : '';
    return `<div class="sync-item${m.hidden ? ' off' : ''}"><div class="sync-item-main"><i class="m-dot" style="background:${machineColor(m.id)}"></i><div class="sync-item-txt"><b>${esc(m.name || m.id)}${m.this ? ` <span class="note">(${esc(t('sync.this'))})</span>` : ''}</b><span class="note">${sub}</span></div></div><div class="sync-item-acts">${onlyBtn}${tog}</div></div>`;
  }).join('');
}
$('syncList').addEventListener('click', e => {
  const b = e.target.closest('[data-sync-only]');
  if (!b) return;
  state.machine = localStorage.machineFilter = b.dataset.syncOnly;
  go('#overview');
});
$('syncList').addEventListener('change', e => {
  const id = e.target.dataset.syncToggle;
  if (!id) return;
  const cur = new Set(state.data.settings?.syncHiddenMachines || []);
  if (e.target.checked) cur.delete(id); else cur.add(id);
  const next = [...cur];
  state.data.machines = (state.data.machines || []).map(m => m.id === id ? { ...m, hidden: !e.target.checked } : m);
  saveSettings({ syncHiddenMachines: next });
  render();
});
$('syncPick').onclick = async () => {
  const b = $('syncPick'); b.disabled = true;
  try { const dir = await tt.pickSyncDir(); if (dir) saveSettings({ syncDir: dir }); } catch (e) { showToast(String(e)); }
  b.disabled = false;
};
$('syncOff').onclick = () => saveSettings({ syncDir: '' });
$('syncName').onchange = e => { const v = e.target.value.trim().slice(0, 40); if (v) saveSettings({ machineName: v }); else e.target.value = state.data.settings.machineName || ''; };
$('setKeep').onchange = e => saveSettings({ keepHistory: e.target.checked });
// Clearing can't be undone, so it takes a second click within 4 s.
let archSure = 0;
$('archClear').onclick = async () => {
  const b = $('archClear');
  if (Date.now() - archSure > 4000) { archSure = Date.now(); b.textContent = t('set.archSure'); setTimeout(() => { if (Date.now() - archSure >= 4000) b.textContent = t('set.archClear'); }, 4100); return; }
  archSure = 0; b.disabled = true;
  try { await tt.clearArchive(); } catch (e) { console.error(e); }
  b.disabled = false; b.textContent = t('set.archClear');
};
$('limitsRefresh').onclick = async () => {
  const b = $('limitsRefresh'); b.textContent = t('limit.checking');
  try { state.data.limits = await tt.refreshLimits(); render(); } finally { b.textContent = t('limit.check'); }
};
if (tt.getAutostart) {
  $('autoRow').hidden = false;
  tt.getAutostart().then(v => { $('setAuto').checked = v; }).catch(e => console.error(e));
  $('setAuto').onchange = e => tt.setAutostart(e.target.checked);
}

// ---------------------------------------------------------------- mini window & Notch HUD / Touch Bar
const HUD_PERIODS = ['today', 'week', 'month'];
const HUD_ORDER = ['tool', 'short', 'long', 'cost', 'tokens', 'context'];
const NOTCH_DEFAULT = ['tool', 'short', 'long', 'cost', 'context'];
const TB_DEFAULT = ['tool', 'short', 'cost', 'context'];
const MINI_ORDER = ['sub', 'limits', 'context', 'hideZero'];
const MINI_DEFAULT = ['sub', 'limits', 'context'];
const TOOL_SHORT = {
  antigravity: 'AG', claude: 'CC', codex: 'CX', gemini: 'GM', qwen: 'QW', opencode: 'OC',
  pi: 'PI', kimi: 'KM', droid: 'FD', copilot: 'CP', grok: 'GK', amp: 'AM', cline: 'CL',
  roo: 'RO', kilo: 'KL', goose: 'GS', zed: 'ZD', mux: 'MX', kiro: 'KR', cursor: 'CR',
  cowork: 'CD', windsurf: 'WS',
};
const HUD_ITEM_DEFS = () => [
  ['tool', t('hud.tool')],
  ['short', t('hud.short')],
  ['long', t('hud.long')],
  ['cost', t('metric.cost')],
  ['tokens', t('metric.tokens')],
  ['context', t('hud.compact')],
];
const MINI_ITEM_DEFS = () => [
  ['hideZero', t('hud.hideZero')],
  ['limits', t('hud.limits')],
  ['sub', t('hud.subMetric')],
  ['context', t('hud.compact')],
];
const ctxThreshold = () => Math.min(99, Math.max(30, Number(state.data?.settings?.contextAlertAt) || 82));
const hudItemList = (st, key) => {
  const def = key === 'touchBarItems' ? TB_DEFAULT : NOTCH_DEFAULT;
  const raw = Array.isArray(st?.[key]) ? st[key] : def;
  const out = HUD_ORDER.filter(k => raw.includes(k));
  return out.some(x => x !== 'tool') ? out : ['cost'];
};
const miniItemList = st => {
  const raw = Array.isArray(st?.miniItems) ? st.miniItems : MINI_DEFAULT;
  return MINI_ORDER.filter(k => raw.includes(k));
};
function toggleHudItem(key, k) {
  const cur = hudItemList(state.data?.settings, key);
  const next = cur.includes(k) ? cur.filter(x => x !== k) : HUD_ORDER.filter(x => x === k || cur.includes(x));
  if (!next.some(x => x !== 'tool')) return; // keep at least one metric item visible
  saveSettings({ [key]: next });
}
function toggleHudTool(key, id) {
  const apps = appList().map(([k]) => k);
  const hidden = new Set(state.data?.settings?.[key] || []);
  if (hidden.has(id)) {
    hidden.delete(id);
  } else {
    const visibleLeft = apps.filter(k => !hidden.has(k) && k !== id).length;
    if (apps.length > 1 && visibleLeft === 0) return; // keep at least one source tool selected
    hidden.add(id);
  }
  saveSettings({ [key]: [...hidden] });
}
function toggleMiniItem(k) {
  const cur = miniItemList(state.data?.settings);
  const next = cur.includes(k) ? cur.filter(x => x !== k) : MINI_ORDER.filter(x => x === k || cur.includes(x));
  saveSettings({ miniItems: next });
}
const toggleMiniTool = id => toggleHudTool('miniHiddenTools', id);
const SVG_SLIDERS = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2 4h7M12 4h2M9 2.5v3M2 8h3M8 8h6M5 6.5v3M2 12h8M13 12h1M10 10.5v3"/></svg>';
// The mini window remembers what it shows: cost or tokens, and for which period.
const MINI_PERIODS = ['today', 'week', 'month'];
const miniPrefs = () => ({
  metric: localStorage.miniMetric === 'tokens' ? 'tokens' : 'cost',
  period: MINI_PERIODS.includes(localStorage.miniPeriod) ? localStorage.miniPeriod : 'today',
});
function computeHudData(st, itemsKey, leftKey, periodKey, hiddenKey) {
  const items = hudItemList(st, itemsKey), showLeft = st?.[leftKey] === true, showTool = items.includes('tool');
  const period = HUD_PERIODS.includes(st?.[periodKey]) ? st[periodKey] : 'today';
  const hidden = new Set(st?.[hiddenKey] || []), ctxAt = ctxThreshold(), now = Date.now();
  const vis = appIds(), allowed = vis.filter(k => !hidden.has(k));
  const scope = allowed.length ? allowed : vis;
  const scopeSet = new Set(scope);
  const rg = range(period, minTs), s = summarize(rg.from, rg.to, null), L = state.data.limits || {};
  let cost = 0, tokens = 0;
  for (const k of scope) { cost += s.apps[k]?.cost || 0; tokens += s.apps[k]?.tokens || 0; }
  let short = null, shortTool = null, long = null, longTool = null, longKind = 'weekly';
  for (const k of scope) {
    if (!showsLimits(k)) continue;
    for (const w of (L[k]?.windows || [])) {
      if (w.paused || (w.resetsAt && w.resetsAt < now)) continue;
      if (w.kind === 'weekly' || w.kind === 'monthly') {
        if (long === null || w.usedPct > long) { long = w.usedPct; longTool = k; longKind = w.kind; }
      } else if (short === null || w.usedPct > short) {
        short = w.usedPct; shortTool = k;
      }
    }
  }
  const hotCtx = (state.data.sessions || []).some(se => scopeSet.has(se.app) && now - se.lastTs < 15 * 60e3 && se.contextWindow >= 32000 && Math.round(se.context / se.contextWindow * 100) >= ctxAt);
  const pctTxt = v => `${Math.round(showLeft ? Math.max(0, 100 - v) : v)}%`;
  return { items, showTool, scope, cost, tokens, short, shortTool, long, longTool, longKind, hotCtx, pctTxt };
}
function buildNotchHtml(st) {
  const d = computeHudData(st, 'notchItems', 'notchLeft', 'notchPeriod', 'notchHiddenTools');
  const mark = (tid, txt) => `<span class="n-seg" style="--c:${APPS[tid]?.color || 'var(--graphite)'}">${toolMark(tid)}${txt}</span>`;
  const parts = [];
  let taggedAny = false;
  for (const k of d.items) {
    if (k === 'short' && d.short !== null) {
      const txt = `5h ${d.pctTxt(d.short)}`;
      if (d.showTool && d.shortTool) { taggedAny = true; parts.push(mark(d.shortTool, txt)); } else parts.push(txt);
    } else if (k === 'long' && d.long !== null) {
      const txt = `${d.longKind === 'monthly' ? '30d' : '7d'} ${d.pctTxt(d.long)}`;
      if (d.showTool && d.longTool) { taggedAny = true; parts.push(mark(d.longTool, txt)); } else parts.push(txt);
    } else if (k === 'cost') {
      const txt = fmtMoney(d.cost);
      if (d.showTool && !taggedAny && d.scope.length === 1) { taggedAny = true; parts.push(mark(d.scope[0], txt)); } else parts.push(txt);
    } else if (k === 'tokens') {
      const txt = fmtTok(d.tokens);
      if (d.showTool && !taggedAny && d.scope.length === 1) { taggedAny = true; parts.push(mark(d.scope[0], txt)); } else parts.push(txt);
    } else if (k === 'context' && d.hotCtx) {
      parts.push(`<span class="n-warn">⚠ /compact</span>`);
    }
  }
  if (!parts.length) parts.push(d.items.includes('tokens') ? fmtTok(d.tokens) : fmtMoney(d.cost));
  return parts.join(`<span class="n-sep">·</span>`);
}
function buildTouchBarPreview(st) {
  const d = computeHudData(st, 'touchBarItems', 'touchBarLeft', 'touchBarPeriod', 'touchBarHiddenTools');
  const tag = id => TOOL_SHORT[id] || 'AI';
  const parts = [];
  let taggedAny = false;
  for (const k of d.items) {
    if (k === 'short' && d.short !== null) {
      const p = d.showTool && d.shortTool ? (taggedAny = true, `${tag(d.shortTool)} `) : '';
      parts.push(`${p}${d.pctTxt(d.short)}`);
    } else if (k === 'long' && d.long !== null) {
      const lbl = d.longKind === 'monthly' ? '30d' : '7d';
      const p = d.showTool && d.longTool ? (taggedAny = true, `${tag(d.longTool)} `) : '';
      parts.push(`${p}${lbl} ${d.pctTxt(d.long)}`);
    } else if (k === 'cost') {
      const p = d.showTool && !taggedAny && d.scope.length === 1 ? (taggedAny = true, `${tag(d.scope[0])} `) : '';
      parts.push(`${p}${esc(fmtMoney(d.cost))}`);
    } else if (k === 'tokens') {
      const p = d.showTool && !taggedAny && d.scope.length === 1 ? (taggedAny = true, `${tag(d.scope[0])} `) : '';
      parts.push(`${p}${esc(fmtTok(d.tokens))}`);
    } else if (k === 'context' && d.hotCtx) {
      parts.push(`<span class="n-warn">⚠ /compact</span>`);
    }
  }
  if (!parts.length) parts.push(esc(fmtMoney(d.cost)));
  return parts.join(`<span class="n-sep">·</span>`);
}
function renderNotch() {
  const el = $('notch'); if (!el) return;
  el.innerHTML = `<span class="notch-in">${buildNotchHtml(state.data.settings || {})}</span>`;
  el.onclick = () => tt.openMini();
  const inEl = el.querySelector('.notch-in');
  if (inEl) {
    const wantW = Math.min(660, Math.max(96, Math.ceil(inEl.scrollWidth + 28)));
    if (Math.abs(wantW - (renderNotch._w || 0)) > 2) { renderNotch._w = wantW; tt.resizeNotch?.(wantW); }
  }
}
function renderMini() {
  const mp = miniPrefs(), tokens = mp.metric === 'tokens';
  const st = state.data.settings || {}, mItems = new Set(miniItemList(st)), hiddenTools = new Set(st.miniHiddenTools || []), ctxAt = ctxThreshold(), now = Date.now();
  const rg = range(mp.period, minTs), s = summarize(rg.from, rg.to, null), L = state.data.limits || {};
  // the most used limit right now (one whose renewal time has passed counts as fresh, 0 %)
  const used = w => w.resetsAt && w.resetsAt < now ? 0 : w.usedPct;
  const worst = k => (L[k]?.windows || []).filter(w => !w.paused && pinned(k, w)).sort((a, b) => used(b) - used(a))[0];
  const seg = (name, opts, cur) => `<div class="mini-seg" data-mini="${name}">` + opts.map(([v, label]) => `<button data-v="${v}" aria-pressed="${v === cur}">${label}</button>`).join('') + '</div>';
  const big = tokens ? num('mini-big-tok', s.total.tokens, 'tokbig', 'b') : num('mini-big-cost', toCur(s.total.cost), 'curbig', 'b');
  const small = tokens ? fmtMoney(s.total.cost) : fmtTok(s.total.tokens);
  const allApps = appList();
  const tools = allApps.filter(([k]) => !hiddenTools.has(k) && (!mItems.has('hideZero') || (s.apps[k]?.tokens || 0) > 0 || (s.apps[k]?.cost || 0) > 0));
  let hot = null, hotPct = 0;
  if (mItems.has('context')) {
    for (const se of (state.data.sessions || [])) {
      if (now - se.lastTs >= 15 * 60e3 || !(se.contextWindow >= 32000)) continue;
      const pct = Math.min(100, Math.round(se.context / se.contextWindow * 100));
      if (pct >= ctxAt && pct > hotPct) { hot = se; hotPct = pct; }
    }
  }
  const warnHtml = hot ? `<div class="mini-ctx-warn">⚠ ${esc(APPS[hot.app]?.name || hot.app)} · ${nf(0).format(hotPct)}% · ${esc(t('sessions.ctxWarn'))}</div>` : '';
  const cfgHtml = state.miniCfgOpen ? `<div class="mini-cfg">
    <div class="hud-chips">${MINI_ITEM_DEFS().map(([k, label]) => `<button type="button" class="hud-chip" data-mitem="${k}" aria-pressed="${mItems.has(k)}">${esc(label)}</button>`).join('')}</div>
    ${allApps.length > 1 ? `<div class="hud-chips">${allApps.map(([k, a]) => `<button type="button" class="hud-chip" style="--c:${a.color}" data-mtool="${esc(k)}" aria-pressed="${!hiddenTools.has(k)}">${toolMark(k)}${esc(a.name)}</button>`).join('')}</div>` : ''}
  </div>` : '';
  const rowsHtml = tools.length ? tools.map(([k, a]) => {
    const w = worst(k), rawPct = w ? (w.resetsAt && w.resetsAt < now ? 0 : w.usedPct) : null, pct = rawPct === null ? null : Math.max(0, Math.min(100, rawPct));
    const lim = !mItems.has('limits') ? ''
      : w ? meter(pct, pct >= 95 ? 'full' : pct >= 75 ? 'hi' : '', 'mini-' + k) + `<span class="note">${esc(windowName(w))}: ${t('limit.left', { pct: nf(0).format(100 - pct) })}${w.resetsAt ? ', ' + untilText(w.resetsAt) : ''}</span>`
      : !showsLimits(k) || L[k]?.status === 'ok' || (!OLD_VAR[k] && L[k]) ? '' : `<span class="note">${esc(L[k] ? limitMsg(k, { ...L[k], detail: '' }) : t('limit.loading'))}</span>`;
    const fig = tokens ? num('mini-tok-' + k, s.apps[k]?.tokens || 0, 'tok') : money('mini-' + k, s.apps[k]?.cost || 0);
    return `<div class="mini-row" style="--c:${a.color}"><span class="who">${toolMark(k)}${esc(a.name)}</span><b>${fig}</b>${lim}</div>`;
  }).join('') : `<p class="note mini-empty">${esc(t('empty.period'))}</p>`;
  $('mini').innerHTML = `<div class="mini-top"><div class="mini-head" data-tauri-drag-region>
      ${seg('period', MINI_PERIODS.map(p => [p, t('period.' + p)]), mp.period)}
      ${seg('metric', [['cost', t('metric.cost')], ['tokens', t('metric.tokens')]], mp.metric)}
      <span class="mini-actions"><button type="button" class="ghost" id="miniCfgBtn" aria-label="${esc(t('hud.customize'))}" title="${esc(t('hud.customize'))}" aria-expanded="${!!state.miniCfgOpen}">${SVG_SLIDERS}</button><button type="button" class="ghost" id="miniClose" aria-label="${esc(t('mini.close'))}">×</button></span></div>
    <div class="mini-fig">${big}${mItems.has('sub') ? `<span>${small}</span>` : ''}</div>${warnHtml}${cfgHtml}</div><div class="mini-list">${rowsHtml}</div>`;
  $('miniClose').onclick = () => tt.closeMini();
  $('miniCfgBtn').onclick = () => { state.miniCfgOpen = !state.miniCfgOpen; renderMini(); };
  $('mini').querySelectorAll('.mini-cfg [data-mitem]').forEach(b => { b.onclick = () => toggleMiniItem(b.dataset.mitem); });
  $('mini').querySelectorAll('.mini-cfg [data-mtool]').forEach(b => { b.onclick = () => toggleMiniTool(b.dataset.mtool); });
  $('mini').querySelectorAll('.mini-seg').forEach(g => { g.onclick = e => {
    const v = e.target.closest('button')?.dataset.v; if (!v) return;
    localStorage[g.dataset.mini === 'metric' ? 'miniMetric' : 'miniPeriod'] = v; renderMini();
  }; });
  runNumbers();
  animateWidths(document.body, false);
  const topEl = $('mini').querySelector('.mini-top'), listEl = $('mini').querySelector('.mini-list');
  if (topEl && listEl) {
    const want = Math.ceil(topEl.offsetHeight + listEl.scrollHeight + 24);
    if (Math.abs(want - (renderMini._h || 0)) > 1) { renderMini._h = want; tt.resizeMini?.(want); }
  }
}

// ---------------------------------------------------------------- events + loading
function setPeriod(p) { state.period = localStorage.period = p; render(); }
$('periods').addEventListener('click', e => { const p = e.target.dataset.p; if (p && !wasPressed(e.target) && p !== state.period) setPeriod(p); });
for (const id of ['ov-metric', 'pr-metric']) $(id).addEventListener('click', e => {
  const m = e.target.dataset.m; if (!m) return; state.metric = m;
  document.querySelectorAll('.toggle [data-m]').forEach(b => b.setAttribute('aria-pressed', b.dataset.m === m)); render();
});
$('miniBtn').onclick = () => tt.openMini();
addEventListener('keydown', e => {
  if (e.target.matches('input, select, textarea')) return;
  const n = Number(e.key);
  if (e.altKey && n >= 1 && n <= VIEWS.length) go('#' + VIEWS[n - 1]);
  else if (!e.ctrlKey && !e.metaKey && !e.altKey && n >= 1 && n <= PERIODS.length) setPeriod(PERIODS[n - 1]);
});
const SVG_MAX = '<svg viewBox="0 0 10 10"><rect x="1.5" y="1.5" width="7" height="7"/></svg>';
const SVG_RESTORE = '<svg viewBox="0 0 10 10"><rect x="1.5" y="3" width="5.5" height="5.5"/><path d="M3 3V1.5h5.5V7H7"/></svg>';
function syncMaxIcon() {
  if (MINI || NOTCH || !tt.isMaximized) return;
  tt.isMaximized().then(max => {
    const b = document.querySelector('#winctl [data-act="maximize"]');
    if (b) { b.innerHTML = max ? SVG_RESTORE : SVG_MAX; b.setAttribute('aria-label', max ? 'Restore' : 'Maximize'); }
  }).catch(() => {});
}
// ---------------------------------------------------------------- onboarding tour & what's new
const RELEASE_KEY = '0.5';
const TOUR_STEPS = [
  { view: 'overview', sel: ['#view-overview .hero'], t: 'tour.s1.t', b: 'tour.s1.b', top0: true },
  { view: 'overview', sel: ['#ov-limits', '#view-overview .sec-head'], t: 'tour.s2.t', b: 'tour.s2.b', block: 'start' },
  { view: 'overview', sel: ['#periods', '#view-overview .chart-card'], t: 'tour.s3.t', b: 'tour.s3.b', top0: true },
  { view: 'projects', sel: ['#view-projects .proj-side', '#view-projects'], t: 'tour.s4.t', b: 'tour.s4.b', top0: true },
  { view: 'overview', sel: ['.side-foot', '.nav'], t: 'tour.s5.t', b: 'tour.s5.b', top0: true },
  { view: 'settings', tab: 'general', sel: ['#view-settings .set-bar', '#set-pane-general .set-card'], t: 'tour.s6.t', b: 'tour.s6.b', top0: true },
];
const WN_ICONS = {
  update: '<path d="M12 3v12m0 0-4-4m4 4 4-4M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2"/>',
  coins: '<circle cx="9" cy="9" r="6"/><path d="M15 9a6 6 0 1 1-6 6"/>',
  gauge: '<path d="M12 14l4-4"/><circle cx="12" cy="14" r="2"/><path d="M3.34 19a10 10 0 1 1 17.32 0"/>',
  ring: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="5"/>',
  users: '<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75"/>',
  shield: '<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/><path d="m9 12 2 2 4-4"/>',
};
const WN_CARDS = [
  { id: 1, icon: 'update', jump: () => { setSettingsTab('general', true); go('#settings'); setTimeout(() => $('updCheck')?.scrollIntoView({ block: 'center', behavior: 'smooth' }), 60); } },
  { id: 2, icon: 'coins', jump: () => { setSettingsTab('currency'); go('#settings'); setTimeout(() => $('plansList')?.scrollIntoView({ block: 'center', behavior: 'smooth' }), 60); } },
  { id: 3, icon: 'gauge', jump: () => { go('#overview'); setTimeout(() => ($('ov-optimize')?.hidden ? go('#sessions') : $('ov-optimize').scrollIntoView({ block: 'center', behavior: 'smooth' })), 60); } },
  { id: 4, icon: 'ring', jump: () => { setSettingsTab('alerts'); go('#settings'); setTimeout(() => $('setTrayRing')?.scrollIntoView({ block: 'center', behavior: 'smooth' }), 60); } },
  { id: 5, icon: 'users', jump: () => { setSettingsTab('tools'); go('#settings'); setTimeout(() => $('profTool')?.scrollIntoView({ block: 'center', behavior: 'smooth' }), 60); } },
  { id: 6, icon: 'shield', jump: () => { setSettingsTab('integrations'); go('#settings'); setTimeout(() => $('mcpCopy')?.scrollIntoView({ block: 'center', behavior: 'smooth' }), 60); } },
];
let tourIdx = -1, tourInvoker = null, tourFadeTimer = 0;
function renderHelpDot() {
  $('helpBtn')?.classList.toggle('unread', !!(state.data && state.data.settings?.seenVersion !== RELEASE_KEY));
}
function findTourTarget(step) {
  for (const s of step.sel) {
    const el = document.querySelector(s);
    if (el && !el.hidden && el.offsetWidth > 0 && el.offsetHeight > 0) return el;
  }
  return null;
}
function ensureTourDom() {
  const card = $('tourCard');
  if (!card || card._built) return card;
  const dots = TOUR_STEPS.map((_, i) => `<button type="button" class="tour-dot" data-tour-go="${i}" aria-label="${esc(t('tour.step', { a: i + 1, b: TOUR_STEPS.length }))}"><i></i></button>`).join('');
  card.innerHTML = `<div class="tour-top"><span class="tour-step" id="tourStepLbl"></span><span class="tour-dots">${dots}</span></div>` +
    `<div class="tour-copy" id="tourCopy"><h2 id="tourTitle"></h2><p id="tourBody"></p></div>` +
    `<div class="tour-foot"><button type="button" class="link" data-tour="skip"></button>` +
    `<button type="button" class="ghost" data-tour="prev"></button>` +
    `<button type="button" class="primary" data-tour="next"></button></div>`;
  card._built = true;
  return card;
}
function startTour(idx = 0, invoker = document.activeElement) {
  if (MINI || NOTCH) return;
  const dlg = $('whatsNew'); if (dlg?.open) dlg.close();
  closePicker();
  const card = ensureTourDom(), wasClosed = tourIdx < 0;
  if (wasClosed) tourInvoker = invoker;
  document.body.classList.add('in-tour');
  tourIdx = Math.max(0, Math.min(TOUR_STEPS.length - 1, idx));
  const step = TOUR_STEPS[tourIdx];
  if (step.tab) setSettingsTab(step.tab, true);
  if (state.view !== step.view) go('#' + step.view);
  const content = document.querySelector('.content'), target = findTourTarget(step);
  if (step.top0 && content) content.scrollTop = 0;
  else target?.scrollIntoView({ block: step.block || 'nearest' });
  $('tourStepLbl').textContent = t('tour.step', { a: tourIdx + 1, b: TOUR_STEPS.length });
  $('tourTitle').textContent = t(step.t);
  $('tourBody').textContent = t(step.b);
  card.querySelectorAll('.tour-dot').forEach((d, i) => {
    d.setAttribute('aria-label', t('tour.step', { a: i + 1, b: TOUR_STEPS.length }));
    if (i === tourIdx) d.setAttribute('aria-current', 'step');
    else d.removeAttribute('aria-current');
  });
  card.querySelector('[data-tour="skip"]').textContent = t('tour.skip');
  const prevBtn = card.querySelector('[data-tour="prev"]');
  prevBtn.hidden = false;
  prevBtn.disabled = tourIdx === 0;
  prevBtn.textContent = t('tour.back');
  const nextBtn = card.querySelector('[data-tour="next"]');
  nextBtn.textContent = t(tourIdx === TOUR_STEPS.length - 1 ? 'tour.done' : 'tour.next');
  if (!wasClosed && !REDUCED.matches) {
    const copy = $('tourCopy');
    copy.classList.add('fade');
    clearTimeout(tourFadeTimer);
    tourFadeTimer = setTimeout(() => copy.classList.remove('fade'), 90);
  }
  card.hidden = false;
  $('tourSpot').hidden = !target;
  placeTour();
  requestAnimationFrame(placeTour);
  if (wasClosed) nextBtn.focus({ preventScroll: true });
}
function placeTour() {
  if (tourIdx < 0) return;
  const step = TOUR_STEPS[tourIdx], card = $('tourCard'), spot = $('tourSpot');
  card.style.left = '';
  card.style.top = '';
  const el = findTourTarget(step);
  if (!el) {
    spot.hidden = true;
    card.classList.remove('top-dock');
    return;
  }
  const r = el.getBoundingClientRect(), p = 8;
  const sl = Math.max(4, r.left - p), st = Math.max(4, r.top - p);
  const sw = Math.min(innerWidth - 8, r.width + p * 2), sh = Math.min(innerHeight - 8, r.height + p * 2);
  spot.hidden = false;
  spot.dataset.step = String(tourIdx + 1);
  spot.classList.toggle('edge-top', st <= 16);
  spot.style.left = Math.round(sl) + 'px';
  spot.style.top = Math.round(st) + 'px';
  spot.style.width = Math.round(sw) + 'px';
  spot.style.height = Math.round(sh) + 'px';
  if (innerHeight < 620) {
    const cr = card.getBoundingClientRect();
    const overlap = !(sl + sw < cr.left || sl > cr.right || st + sh < cr.top || st > cr.bottom);
    card.classList.toggle('top-dock', overlap);
  } else {
    card.classList.remove('top-dock');
  }
}
function endTour() {
  if (tourIdx < 0) return;
  tourIdx = -1;
  document.body.classList.remove('in-tour');
  clearTimeout(tourFadeTimer);
  $('tourCopy')?.classList.remove('fade');
  $('tourSpot').hidden = true;
  $('tourCard').hidden = true;
  $('tourCard').classList.remove('top-dock');
  if (state.data && (!state.data.settings?.tourDone || state.data.settings?.seenVersion !== RELEASE_KEY)) {
    saveSettings({ tourDone: true, seenVersion: RELEASE_KEY });
  }
  tourInvoker?.focus?.({ preventScroll: true });
  tourInvoker = null;
}
$('tourCard')?.addEventListener('click', e => {
  const dot = e.target.closest('[data-tour-go]');
  if (dot) { startTour(Number(dot.dataset.tourGo)); return; }
  const b = e.target.closest('[data-tour]'); if (!b) return;
  const act = b.dataset.tour;
  if (act === 'skip') endTour();
  else if (act === 'prev' && tourIdx > 0) startTour(tourIdx - 1);
  else if (act === 'next') { if (tourIdx < TOUR_STEPS.length - 1) startTour(tourIdx + 1); else endTour(); }
});
document.querySelector('.content')?.addEventListener('scroll', () => { if (tourIdx >= 0) placeTour(); }, { passive: true });
addEventListener('keydown', e => {
  if (tourIdx < 0 || e.target.matches('input, select, textarea')) return;
  if (e.key === 'Escape') { e.preventDefault(); endTour(); }
  else if (e.key === 'ArrowRight') { e.preventDefault(); if (tourIdx < TOUR_STEPS.length - 1) startTour(tourIdx + 1); else endTour(); }
  else if (e.key === 'ArrowLeft' && tourIdx > 0) { e.preventDefault(); startTour(tourIdx - 1); }
});
function openWhatsNew() {
  if (MINI || NOTCH) return;
  if (tourIdx >= 0) endTour();
  closePicker();
  const dlg = $('whatsNew'); if (!dlg) return;
  const cards = WN_CARDS.map(c => `<div class="wn-card"><div class="wn-card-h"><span class="wn-ico" aria-hidden="true"><svg viewBox="0 0 24 24">${WN_ICONS[c.icon]}</svg></span><span>${esc(t('wn.c' + c.id + '.t'))}</span></div><p>${esc(t('wn.c' + c.id + '.b'))}</p><button type="button" class="link" data-wn-jump="${c.id}">${esc(t('wn.try'))}</button></div>`).join('');
  dlg.innerHTML = `<div class="wn-wrap"><div class="wn-head"><div><h1 id="wnTitle">${esc(t('wn.title', { v: RELEASE_KEY }))}<span class="wn-ver">v${esc(tt.version || '0.5.1')}</span></h1><p>${esc(t('wn.sub'))}</p></div><button type="button" class="wn-x" data-wn="close" aria-label="${esc(t('mini.close'))}">×</button></div>` +
    `<div class="wn-grid">${cards}</div>` +
    `<div class="wn-foot"><div class="wn-links"><button type="button" class="link" data-wn="tour">${esc(t('wn.tour'))}</button><button type="button" class="link" data-wn="changelog">${esc(t('wn.changelog'))}</button></div><button type="button" class="primary" data-wn="close" autofocus>${esc(t('wn.close'))}</button></div></div>`;
  if (!dlg.open) dlg.showModal();
  if (state.data && state.data.settings?.seenVersion !== RELEASE_KEY) saveSettings({ seenVersion: RELEASE_KEY });
}
$('whatsNew')?.addEventListener('click', e => {
  const act = e.target.closest('[data-wn]')?.dataset.wn;
  if (act === 'close') { $('whatsNew').close(); return; }
  if (act === 'tour') { $('whatsNew').close(); startTour(0, $('helpBtn')); return; }
  if (act === 'changelog') { tt.openUrl?.('https://github.com/Invigio/noklo/blob/main/CHANGELOG.md'); return; }
  const jid = Number(e.target.closest('[data-wn-jump]')?.dataset.wnJump);
  if (jid) { $('whatsNew').close(); WN_CARDS.find(c => c.id === jid)?.jump(); }
});
// Fallback light-dismiss for engines without <dialog closedby="any">
if (typeof HTMLDialogElement !== 'undefined' && !('closedBy' in HTMLDialogElement.prototype)) {
  const dlg = $('whatsNew');
  let downOut = false;
  const out = e => { const r = dlg.getBoundingClientRect(); return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom; };
  dlg?.addEventListener('pointerdown', e => { downOut = dlg.open && out(e); });
  dlg?.addEventListener('pointerup', e => { if (downOut && dlg.open && out(e)) dlg.close(); downOut = false; });
}
$('helpBtn')?.addEventListener('click', () => {
  openPicker($('helpBtn'), () => [
    ['tour', t('tour.menu'), t('tour.menuSub')],
    ['wn', t('wn.menu', { v: RELEASE_KEY }), t('wn.menuSub')],
  ], '', id => id === 'tour' ? startTour(0, $('helpBtn')) : openWhatsNew());
});
$('openWhatsNew')?.addEventListener('click', openWhatsNew);
$('openTour')?.addEventListener('click', () => startTour(0, $('openTour')));

let rz, lastW = 0;
new ResizeObserver(() => {
  syncMaxIcon();
  if (state.data) {
    const sw = $('periods'), on = sw?.querySelector('[aria-selected="true"]');
    if (on && !sw.hidden && on.offsetWidth) { $('thumb').style.width = on.offsetWidth + 'px'; $('thumb').style.transform = `translateX(${on.offsetLeft}px)`; }
  }
  if (state.view === 'settings') placeSetThumb();
  if (tourIdx >= 0) placeTour();
  const w = innerWidth; if (w === lastW) return; lastW = w; clearTimeout(rz); rz = setTimeout(render, 60);
}).observe(document.body);
setInterval(() => { if (state.data) render(); }, 60e3); // countdowns and "x min ago"

// One load at a time; asks that come in meanwhile are merged into one more load after it. Two loads in
// flight could finish out of order and leave older data on screen.
let loading = null, loadAgain = false;
function load() {
  if (loading) { loadAgain = true; return loading; }
  return loading = (async () => {
    try { do { loadAgain = false; await loadOnce(); } while (loadAgain); } finally { loading = null; }
  })();
}
// Data changed in the background (logs, limits): reload when the user pauses clicking (at most 2 s later).
let bgTimer = 0, bgSince = 0;
function loadSoon() {
  bgSince ||= performance.now();
  clearTimeout(bgTimer);
  const quiet = performance.now() - lastInput, waited = performance.now() - bgSince;
  if (quiet >= 300 || waited >= 2000) { bgSince = 0; load(); return; }
  bgTimer = setTimeout(loadSoon, 300 - quiet);
}
async function loadOnce() {
  try {
    const [d, rules] = await Promise.all([tt.getState(state.data?.rowsVersion), state.rules ? null : tt.getRules()]);
    const first = !state.data;
    // Only the rows from `rowsFrom` on came back (see Engine::state_since): keep ours before that hour.
    if (d.rowsFrom != null && state.allRows) d.rows = d.rowsFrom >= 8.64e15 && !d.rows.length ? state.allRows : state.allRows.filter(r => r[0] < d.rowsFrom).concat(d.rows);
    if (!first && settingsBusy()) d.settings = state.data.settings; // a save is on its way: keep what the user just picked
    // Same data as on screen (e.g. the echo of a setting we just saved): don't redraw.
    const same = sameJson;
    if (!first && d.scannedAt === state.data.scannedAt && same(d.settings, state.data.settings) && same(d.limits, state.data.limits) && same(d.fx, state.data.fx) && same(d.prices, state.data.prices) && same(d.update, state.data.update) && same(d.advice, state.data.advice) && same(d.optimize, state.data.optimize) && same(d.machines, state.data.machines) && same(d.archive, state.data.archive) && same(d.sessions, state.data.sessions) && same(d.priceHistory, state.data.priceHistory) && (!d.tools || same(d.tools, state.data.tools))) return;
    if (d.tools) syncTools(d.tools); else if (!first) d.tools = state.data.tools;
    state.data = d; state.allRows = d.rows; state.usedApps = new Set(d.rows.map(r => r[1])); if (rules) state.rules = rules;
    document.body.classList.toggle('platform-' + tt.platform, true);
    if (first && tt.win && tt.platform !== 'darwin' && tt.platform !== 'browser') {
      $('winctl').hidden = false;
      $('winctl').onclick = e => { const b = e.target.closest('button'); if (b) { tt.win(b.dataset.act); if (b.dataset.act === 'maximize') setTimeout(syncMaxIcon, 80); } };
      syncMaxIcon();
    }
    $('live').className = 'live on';
    if (first) route(); else render();
    if (first && !MINI && !NOTCH && !d.testMode && tt.platform !== 'browser') {
      if (d.freshInstall && !d.settings?.tourDone) {
        saveSettings({ tourDone: true, seenVersion: RELEASE_KEY });
        setTimeout(() => startTour(0, $('helpBtn')), 180);
      } else if (d.settings?.seenVersion !== RELEASE_KEY) {
        saveSettings({ seenVersion: RELEASE_KEY });
        setTimeout(() => openWhatsNew(), 180);
      }
    }
  } catch (e) {
    $('live').className = 'live err';
    $('liveText').textContent = t('live.error');
    console.error(e);
  }
}
if (NOTCH) { document.body.classList.add('is-notch'); $('notch').hidden = false; }
else if (MINI) { document.body.classList.add('is-mini'); $('mini').hidden = false; }
tt.onUpdate(() => loadSoon());
// Settings changed in another window (mini window, tray): take them unless this window is saving its own.
tt.onSettings?.(s => { if (state.data && s && !settingsBusy() && !sameJson(s, state.data.settings)) { state.data.settings = s; render(); } });
document.fonts.ready.then(load);
