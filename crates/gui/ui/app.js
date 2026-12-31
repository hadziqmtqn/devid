// The Devid window (Phase 7, D-026): renders daemon state and sends daemon requests (D-012).
// Messages use the CLI's and TUI's wording, in sentence case. The DOM is built with h(), which
// only ever sets text, never HTML from data.
'use strict';

const { invoke } = window.__TAURI__.core;
const daemon = (req) => invoke('daemon', { req });
// The words for this system (Phase 17 W5c): main.rs sets DEVID_PLATFORM before this file runs.
const WIN = window.DEVID_PLATFORM === 'windows';
const LINUX = window.DEVID_PLATFORM === 'linux';
// Only macOS draws the window's buttons over the sidebar (app.css, .dv-lights).
document.documentElement.classList.toggle('no-lights', !!window.DEVID_PLATFORM && window.DEVID_PLATFORM !== 'macos');
const OS = WIN ? {
  here: 'this PC', files: 'Explorer', inFiles: '', key: 'Ctrl+', icon: 'notification-area icon', iconIn: 'the notification area',
  app: 'Devid.app', theApp: 'Devid.app',
  term: 'a terminal', Term: 'A terminal window', inTerm: 'Terminal', admin: 'Windows asks for an administrator', path: 'your PATH as Windows keeps it',
  fpm: 'php-cgi', builds: 'The PHP project\'s own Windows builds.', extFor: 'Windows', managers: 'nvm, fnm, Volta',
  portsLost: 'Another program holds port 80 or 443. The health check in Settings names it.',
  notify: 'A Windows notification with the sender and the subject. Turn Devid\'s notifications off or on in Windows Settings › System › Notifications.',
  notifyOn: 'Notifications are on',
} : LINUX ? { // No icon: the app is its window (D-069).
  here: 'this computer', files: 'the file manager', inFiles: '', key: 'Ctrl+', icon: '', iconIn: '',
  app: 'Devid app', theApp: 'the Devid app',
  term: 'a terminal', Term: 'A terminal window', inTerm: 'terminal', admin: 'sudo', path: 'your login shell\'s PATH (nvm, ~/.cargo/bin)',
  fpm: 'php-fpm', builds: 'Static builds for x86_64 Linux.', extFor: 'Linux', managers: 'nvm, fnm, Volta',
  portsLost: 'A firewall tool may have removed Devid\'s port redirect. Run devid helper install in a terminal to restore it.',
  notify: 'A desktop notification with the sender and the subject, while Devid is open.',
  notifyOn: 'Notifications are on',
} : {
  here: 'this Mac', files: 'Finder', inFiles: ' in Finder', key: '⌘', icon: 'menu-bar icon', iconIn: 'the menu bar',
  app: 'Devid.app', theApp: 'Devid.app',
  term: 'Terminal', Term: 'Terminal', inTerm: 'Terminal', admin: 'sudo', path: 'your login shell\'s PATH (nvm, ~/.cargo/bin)',
  fpm: 'php-fpm', builds: 'Static builds for Intel and Apple silicon Macs.', extFor: 'macOS', managers: 'nvm, fnm, Volta, Homebrew',
  portsLost: 'Another app switched off Devid\'s port redirect, often OrbStack, Docker, UTM, Parallels Desktop or Internet Sharing. Run devid helper install in Terminal to restore it.',
  notify: 'A macOS notification with the sender and the subject. The first time, macOS asks: choose Options, then Allow.',
  notifyOn: 'Notifications are on; if macOS asks, choose Options, then Allow',
};
// The daemon's paths separate folders with \ on Windows, so paths made or compared here do too.
const SEP = WIN ? '\\' : '/';
const inFolder = (path, folder) => path.startsWith(folder + SEP);
const fileName = (path) => path.split(SEP).pop();
const homeTilde = (path) => path.replace(/^\/(Users|home)\/[^/]+/, '~');
const SUPPORTED_PHP = ['8.3', '8.4', '8.5', '8.6']; // php::SUPPORTED (D-009, D-062)
const SERVERS = {
  nginx: { label: 'nginx', hint: 'Fast and familiar if you come from Valet or Forge.', recommended: true },
  caddy: { label: 'Caddy', hint: 'Short, readable config.' },
  apache: { label: 'Apache', hint: 'The httpd that ships with macOS. For apps that rely on .htaccess.' },
};
// App types (D-035), in sites::PRESETS order: [key, label].
const PRESETS = [['laravel', 'Laravel'], ['ci4', 'CodeIgniter 4'], ['ci3', 'CodeIgniter 3'], ['symfony', 'Symfony'],
  ['wordpress', 'WordPress'], ['ghost', 'Ghost'], ['php', 'PHP'], ['next', 'Next.js'], ['nuxt', 'Nuxt'], ['node', 'Node.js'], ['vite', 'Vite'], ['static', 'Static']];
const MODES = { php: 'PHP', static: 'Static', proxy: 'Proxy' };
const EXT_INFO = {
  xdebug: 'Debugger; turn it on only while debugging.',
  pcov: 'Code coverage for PHPUnit and Pest.',
  apcu: 'In-memory cache',
  igbinary: 'Serializer for Redis and cache',
  imagick: 'Image processing with ImageMagick',
  ldap: 'LDAP client',
  memcached: 'Memcached client',
  mongodb: 'MongoDB driver',
  msgpack: 'MessagePack serializer',
  swoole: 'Async server for Laravel Octane',
};
const ICONS = {
  sites: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="6.2"/><ellipse cx="8" cy="8" rx="2.7" ry="6.2"/><path d="M2 8h12"/></svg>',
  php: '<svg viewBox="0 0 16 16"><path d="M5 4 1.5 8 5 12M11 4l3.5 4L11 12M9.3 2.8 6.7 13.2"/></svg>',
  node: '<svg viewBox="0 0 16 16"><path d="M8 1.7 13.4 4.8v6.4L8 14.3 2.6 11.2V4.8z"/><path d="M8 5.6v4.8"/></svg>',
  server: '<svg viewBox="0 0 16 16"><rect x="2" y="2.5" width="12" height="4.5" rx="1.3"/><rect x="2" y="9" width="12" height="4.5" rx="1.3"/><circle class="f" cx="4.8" cy="4.75" r=".9"/><circle class="f" cx="4.8" cy="11.25" r=".9"/></svg>',
  mail: '<svg viewBox="0 0 16 16"><rect x="1.8" y="3.2" width="12.4" height="9.6" rx="1.6"/><path d="m2.4 4.3 5.6 4.5 5.6-4.5"/></svg>',
  databases: '<svg viewBox="0 0 16 16"><ellipse cx="8" cy="3.9" rx="5.2" ry="2"/><path d="M2.8 3.9v8.2c0 1.1 2.3 2 5.2 2s5.2-.9 5.2-2V3.9M2.8 8c0 1.1 2.3 2 5.2 2s5.2-.9 5.2-2"/></svg>',
  valkey: '<svg viewBox="0 0 16 16"><path d="M8 1.8 13.4 4.9v6.2L8 14.2 2.6 11.1V4.9z"/><path d="M5.4 6.4 8 7.9l2.6-1.5M8 7.9v3.2"/></svg>',
  logs: '<svg viewBox="0 0 16 16"><rect x="3" y="1.8" width="10" height="12.4" rx="1.6"/><path d="M5.5 5.5h5M5.5 8h5M5.5 10.5h3"/></svg>',
  agents: '<svg viewBox="0 0 16 16"><path d="M6.5 2c.45 2.8 1.7 4.05 4.5 4.5-2.8.45-4.05 1.7-4.5 4.5-.45-2.8-1.7-4.05-4.5-4.5 2.8-.45 4.05-1.7 4.5-4.5zM12 9.6c.22 1.3.8 1.88 2.1 2.1-1.3.22-1.88.8-2.1 2.1-.22-1.3-.8-1.88-2.1-2.1 1.3-.22 1.88-.8 2.1-2.1z"/></svg>',
  settings: '<svg viewBox="0 0 16 16"><path d="M2.5 4.5h7M12.5 4.5h1M2.5 11.5h1M6.5 11.5h7"/><circle cx="11" cy="4.5" r="1.6"/><circle cx="5" cy="11.5" r="1.6"/></svg>',
  folder: '<svg viewBox="0 0 16 16"><path d="M1.8 4.2a1.2 1.2 0 0 1 1.2-1.2h3.3l1.5 1.5H13a1.2 1.2 0 0 1 1.2 1.2v6.6A1.2 1.2 0 0 1 13 13.5H3a1.2 1.2 0 0 1-1.2-1.2z"/></svg>',
  more: '<svg viewBox="0 0 16 16"><circle class="f" cx="3.5" cy="8" r="1.3"/><circle class="f" cx="8" cy="8" r="1.3"/><circle class="f" cx="12.5" cy="8" r="1.3"/></svg>',
  open: '<svg viewBox="0 0 16 16"><path d="M9.5 2.5h4v4M13.5 2.5 7.5 8.5M11.5 9.5v3a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1h3"/></svg>',
  plus: '<svg viewBox="0 0 16 16"><path d="M8 3v10M3 8h10"/></svg>',
  chevron: '<svg viewBox="0 0 16 16"><path d="m4 6 4 4 4-4"/></svg>',
  back: '<svg viewBox="0 0 16 16"><path d="M10 3.5 5.5 8l4.5 4.5"/></svg>',
  next: '<svg viewBox="0 0 16 16"><path d="m6 3.5 4.5 4.5L6 12.5"/></svg>',
  refresh: '<svg viewBox="0 0 16 16"><path d="M13 8a5 5 0 1 1-1.5-3.6M13 2.5v3h-3"/></svg>',
  play: '<svg viewBox="0 0 16 16"><path class="f" d="M5 3.2v9.6L12.8 8z"/></svg>',
  stop: '<svg viewBox="0 0 16 16"><rect class="f" x="4" y="4" width="8" height="8" rx="1.2"/></svg>',
  search: '<svg viewBox="0 0 16 16"><circle cx="7" cy="7" r="5"/><path d="m11 11 3.5 3.5"/></svg>',
  check: '<svg viewBox="0 0 16 16"><path d="m3.5 8.5 3 3 6-7"/></svg>',
  close: '<svg viewBox="0 0 16 16"><path d="m4 4 8 8M12 4l-8 8"/></svg>',
  trash: '<svg viewBox="0 0 16 16"><path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5"/></svg>',
  clip: '<svg viewBox="0 0 16 16"><path d="M10.5 5.5 6 10a1.4 1.4 0 0 0 2 2l5-5a2.8 2.8 0 0 0-4-4L4 8a4.2 4.2 0 0 0 6 6l3.5-3.5"/></svg>',
  file: '<svg viewBox="0 0 16 16"><path d="M4 1.8h5.2L12.5 5v9.2H4z"/><path d="M9 1.8V5h3.5"/></svg>',
  download: '<svg viewBox="0 0 16 16"><path d="M8 2.5v8M4.8 7.5 8 10.7l3.2-3.2M3 13.5h10"/></svg>',
  info: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="6.2"/><path d="M8 7.3v4"/><circle class="f" cx="8" cy="5" r=".85"/></svg>',
  help: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="6.2"/><path d="M6.2 6.3a1.85 1.85 0 0 1 3.6.55c0 1.25-1.8 1.55-1.8 2.75"/><circle class="f" cx="8" cy="11.45" r=".85"/></svg>',
  terminal: '<svg viewBox="0 0 16 16"><rect x="1.8" y="2.5" width="12.4" height="11" rx="1.6"/><path d="m4.6 6.2 2 1.8-2 1.8M8.4 10.2h3"/></svg>',
};

const S = {
  page: 'sites',
  status: null,
  error: null,
  data: {},
  keys: {},
  busy: '',
  // The open log; `tail` is its last line while it has no newline yet. `seen` and `errors` feed the
  // sources' badges: new error lines in the logs not on screen, since the Logs page first saw them.
  log: { name: null, offset: null, lines: [], tail: '', follow: true, newBelow: 0, tags: {},
    level: 'all', query: '', srcQuery: '', open: {}, seen: {}, errors: {} },
  updates: null, // {text, changes}
  devid: null, // {text, available}
  upd: { dv: null, rt: null }, // an update of Devid or of PHP and the web server: running, or how it ended
  doctor: null, // {checks} or {error} or {busy}
  ext: null, // the open Extensions dialog
  site: null, // the site whose detail view is open (Phase 8 A5)
  logPanel: null, // the command whose log shows under its site's commands
  mailDl: null, // the first `mail on`'s download: {got, size}
  mailPort: null, // the SMTP port being typed, until it is applied
  mailSettings: false, // Mail's settings instead of its inbox (D-051)
  // The inbox: the open message (`msg` once it arrived), its tab, and the search. `stay` keeps the
  // message opened in the Unread view listed after it is read; `extra` is the Headers or Raw tab.
  inbox: { cur: null, msg: null, tab: 'preview', q: '', filter: 'all', stay: null, extra: null },
  // Databases (D-061): the engine on screen, its accounts (asked again only when its server changes
  // or `stale`), a first start's download, the port being typed, the series the release offers, and
  // the terminal apps on this Mac with the one picked last.
  db: { eng: null, users: null, usersKey: '', usersErr: null, stale: false, dl: null, port: null, avail: null, builds: {}, terms: null, term: null },
  // Valkey (D-073): how it is doing with when that was asked, the sites and the one whose .env lines are
  // copied, the numbers being typed, and the viewer (vkFresh): what is looked for, the names so far, and
  // the open one with what it holds. `asked` and `reads` count the requests, so a late answer is dropped.
  vk: { health: null, healthKey: '', healthAt: 0, sites: [], have: null, use: null, typed: {}, asked: 0, reads: 0 },
  // Node.js (D-072): `node_list` with what it was asked for (`nodeKey`) and the request on its way, the
  // release's builds, and this window's running install.
  nd: { list: null, key: '', at: 0, asking: null, askingKey: '', avail: null, availAsking: null, dl: null },
  // AI Agents (D-067): `devid mcp agents --json` and when it was asked, the Allow changes switch, and
  // the client whose JSON shows.
  ag: { data: null, at: 0, allow: false, client: 'cursor' },
};
const $ = (id) => document.getElementById(id);

// ---------- DOM helpers ----------

function h(tag, attrs, ...kids) {
  const [name, ...classes] = tag.split('.');
  const el = document.createElement(name || 'div');
  if (classes.length) el.className = classes.join(' ');
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v == null || v === false) continue;
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'checked' || k === 'value' || k === 'disabled') el[k] = v;
    // The page's policy (style-src 'self') ignores a style attribute; the style object is allowed.
    else if (k === 'style') el.style.cssText = v;
    // A title shows as a hint, not as WebKit's native tooltip (see "hints" below). A frame keeps its
    // title: there it names the frame for screen readers and shows nothing.
    else if (k === 'title' && name !== 'iframe') {
      el.dataset.hint = v;
      if (attrs['aria-label'] !== v) el.setAttribute('aria-description', v);
    } else el.setAttribute(k, v === true ? '' : v);
  }
  for (const kid of kids.flat(Infinity)) if (kid != null && kid !== false) el.append(kid);
  return el;
}

function icon(name) {
  const t = document.createElement('template');
  t.innerHTML = ICONS[name]; // constant markup, never data
  const svg = t.content.firstElementChild;
  svg.setAttribute('class', 'dv-ico');
  svg.setAttribute('aria-hidden', 'true');
  return svg;
}

const btn = (label, onclick, cls = '', extra = {}) =>
  h('button.dv-btn' + (cls ? '.' + cls : ''), { type: 'button', onclick, disabled: !!S.busy, ...extra }, label);
/** A button that shows the running action's label while it is the one running (act's `where`). */
const busyBtn = (key, label, onclick, cls = '') => btn(S.busyAt === key ? S.busy : label, onclick, cls);
const capital = (s) => s.charAt(0).toUpperCase() + s.slice(1);
const plural = (n, word) => n + ' ' + word + (n === 1 ? '' : 's');
const card = (...rows) => h('div.dv-card', {}, rows);
const row = (...kids) => h('div.dv-row', {}, kids);
const text = (title, sub) => h('div.dv-grow', {}, h('div', {}, title), sub ? h('div.dv-sub', {}, sub) : null);

// ---------- tooltips ----------

/** A (?) that shows `about` on hover or keyboard focus. Fixed on the body, as the menus are, so no
 *  card or scroll area clips it; screen readers read the same text from its label. */
function tip(about) {
  return h('span.dv-tip', { tabindex: '0', role: 'img', 'aria-label': about, 'data-tip': about,
    onmouseenter: showTip, onmouseleave: hideTip, onfocus: showTip, onblur: hideTip,
    onkeydown: (e) => { if (e.key === 'Escape' && tipOpen) { hideTip(); e.stopPropagation(); } } }, icon('help'));
}

let tipOpen = null;
function showTip(e) {
  hideTip();
  const a = e.currentTarget;
  hideHint();
  tipOpen = tooltipAt(a, a.dataset.tip);
}
/** A tooltip with `text`, on the body above `a`, or below it when there is no room above. */
function tooltipAt(a, text) {
  const t = h('div.dv-tooltip', { role: 'tooltip' }, text);
  document.body.append(t);
  const r = a.getBoundingClientRect(), w = t.offsetWidth, ht = t.offsetHeight;
  t.style.left = Math.round(Math.min(Math.max(8, r.left + r.width / 2 - w / 2), innerWidth - w - 8)) + 'px';
  t.style.top = Math.round(r.top - ht - 6 >= 8 ? r.top - ht - 6 : r.bottom + 6) + 'px';
  return t;
}
/** Like closeMenu: a redraw that waited for the tooltip runs now. */
function hideTip() {
  if (!tipOpen) return;
  tipOpen.remove();
  tipOpen = null;
  if (S.dirty) renderPage();
}

// ---------- hints ----------

// WebKit shows a `title` as a native macOS tooltip: a window of its own, outside the web view. When
// a redraw removes the element under the mouse, or the window goes to the back, that window can stay
// on screen over every app. So h() keeps a title as data-hint, and this draws it in the page, where
// it goes away with the element. Unlike a (?) tooltip, a hint never holds back a redraw.
let hintOpen = null;
let hintNext = null;
let hintTimer = 0;
let hintWatch = null;
const HINT_DELAY = 600;

function showHint(a) {
  hideHint();
  if (!a.isConnected || tipOpen) return;
  hintOpen = { a, t: tooltipAt(a, a.dataset.hint) };
  hintOpen.t.classList.add('is-hint');
  hintWatch = new MutationObserver(() => { if (!a.isConnected) hideHint(); });
  hintWatch.observe(document.body, { childList: true, subtree: true });
}
function hideHint() {
  clearTimeout(hintTimer);
  hintNext = null;
  if (!hintOpen) return;
  hintWatch.disconnect();
  hintOpen.t.remove();
  hintOpen = null;
}
/** The element whose hint the mouse is over. A disabled control may get no mouse events in WebKit,
 *  so app.css lets them through to its parent, and this finds the control by its box. */
function hintAt(e) {
  const a = e.target.closest?.('[data-hint]');
  if (a) return a;
  for (const d of e.target.querySelectorAll?.('[data-hint]:disabled') || []) {
    const r = d.getBoundingClientRect();
    if (e.clientX >= r.left && e.clientX < r.right && e.clientY >= r.top && e.clientY < r.bottom) return d;
  }
  return null;
}
document.addEventListener('mousemove', (e) => {
  const a = hintAt(e);
  if (a === (hintOpen?.a || hintNext)) return;
  hideHint();
  if (!a) return;
  hintNext = a;
  hintTimer = setTimeout(() => showHint(a), HINT_DELAY);
});
document.documentElement.addEventListener('mouseleave', hideHint);
for (const ev of ['mousedown', 'keydown', 'wheel', 'scroll']) document.addEventListener(ev, hideHint, true);
document.addEventListener('visibilitychange', hideHint);
window.addEventListener('blur', hideHint);

/** A row's title with its explanation in a tooltip; with `id`, the title labels that control. */
const titled = (title, about, id) => h('div.dv-grow', {},
  id ? h('label', { for: id }, title) : h('span', {}, title), about ? tip(about) : null);

const portsText = (st) => st.standard_ports
  ? 'HTTP 80 → ' + st.http_port + ' · HTTPS 443 → ' + st.https_port + (st.standard_ports_ok === false ? ' · not working' : '')
  : 'HTTP ' + st.http_port + ' · HTTPS ' + st.https_port;

/** `human_size` in crates/cli/src/tui/app.rs. */
function humanSize(bytes) {
  return bytes >= 1048576 ? (bytes / 1048576).toFixed(1) + ' MB' : Math.ceil(bytes / 1024) + ' KB';
}

function andList(items) {
  return items.length > 1 ? items.slice(0, -1).join(', ') + ' and ' + items[items.length - 1] : items.join('');
}

// ---------- toasts, menus, dialogs ----------

function toast(message, bad = false, sub = '') {
  const t = h('div.dv-toast' + (bad ? '.bad' : ''), { role: bad ? 'alert' : 'status' }, h('div', {}, message), sub ? h('div.dv-sub', {}, sub) : null);
  $('toasts').append(t);
  setTimeout(() => t.remove(), bad ? 9000 : 4500);
}

let menuOpen = null;
/** `side`: an element to open beside, bottoms aligned (the status card), instead of below the anchor. */
function menu(anchor, entries, list = false, side = null) {
  closeMenu();
  const pick = (e) => ({ type: 'button', disabled: !!S.busy || !!e.disabled, onclick: () => { closeMenu(); e.run(); } });
  const m = h('div.dv-menu' + (list ? '.is-list' : ''), { role: 'menu' },
    entries.filter(Boolean).map((e) =>
      e === '-' ? h('hr.dv-sep') :
      e.header ? h('div.dv-menu-h', {}, e.dot ? h('span.dv-dot.' + e.dot, { 'aria-hidden': 'true' }) : null, e.header) :
      e.row ? h('div.dv-menu-row', { role: 'group', 'aria-label': e.label }, e.row.map((x) =>
        h('button.dv-btn' + (x.checked ? '.primary' : ''), { ...pick(x), role: 'menuitemradio', 'aria-checked': String(x.checked) }, x.label))) :
      h('button.dv-mi' + (e.danger ? '.danger' : ''), { ...pick(e), role: 'checked' in e ? 'menuitemradio' : 'menuitem',
        'aria-checked': 'checked' in e ? String(e.checked) : null, title: e.title || null },
      'checked' in e ? h('span.dv-mark', { 'aria-hidden': 'true' }, e.checked ? '✓' : '') : null,
      h('span.dv-ellipsis', {}, e.label), e.kbd ? h('span.dv-kbd', {}, e.kbd) : null)));
  document.body.append(m);
  const r = (side || anchor).getBoundingClientRect();
  const top = side ? r.bottom - m.offsetHeight : r.bottom + 4 + m.offsetHeight > innerHeight ? r.top - 4 - m.offsetHeight : r.bottom + 4;
  m.style.top = Math.max(8, top) + 'px';
  m.style.left = Math.max(8, Math.min(side ? r.right + 8 : r.right - m.offsetWidth, innerWidth - m.offsetWidth - 8)) + 'px';
  anchor.setAttribute('aria-expanded', 'true');
  menuOpen = { m, anchor };
  ((list && m.querySelector('[aria-checked="true"]')) || m.querySelector('button'))?.focus();
}

function closeMenu() {
  if (!menuOpen) return;
  menuOpen.anchor.setAttribute('aria-expanded', 'false');
  menuOpen.m.remove();
  menuOpen = null;
  if (S.dirty) renderPage();
}

/** The prototype's select field; its list is the same menu as the ⋯ menus, not a native pop-up. */
function dropdown(label, value, options, pick, shown) {
  return h('button.dv-select', { type: 'button', 'aria-label': label, 'aria-haspopup': 'menu', 'aria-expanded': 'false', disabled: !!S.busy,
    onclick: (e) => menu(e.currentTarget, options.map((o) => ({ label: o.label, kbd: o.kbd, checked: o.value === value,
      run: () => { if (o.value !== value) pick(o.value); } })), true) },
  h('span', {}, shown || (options.find((o) => o.value === value) || { label: value }).label), icon('chevron'));
}

const moreBtn = (label, entries) =>
  h('button.dv-btn.ghost.icon', { type: 'button', 'aria-label': label, 'aria-haspopup': 'menu', 'aria-expanded': 'false',
    onclick: (e) => menu(e.currentTarget, entries()) }, icon('more'));

/** The open dialog's way out and what leaving it would lose, and the answer to a question over it. */
let dialog = null;
let answerOver = null;

/**
 * Shows a dialog, or draws the open one again. Its X, Esc and a click outside all run `close`, or do
 * nothing while there is none (an install that runs). `unsaved` says what they would lose, as the
 * title, sentence and button of the question that comes first; the dialog's own buttons don't ask.
 */
function showDialog(node, close, unsaved = () => null) {
  const o = $('overlay'), shown = o.firstElementChild;
  const scroll = shown?.scrollTop || 0; // a redraw of the same dialog keeps its place
  const same = shown?.getAttribute('aria-labelledby') === node.getAttribute('aria-labelledby');
  const focused = same && document.activeElement?.getAttribute('aria-label');
  if (!same) answerOver?.(false);
  dialog = { close, unsaved };
  node.prepend(closeX(leaveDialog, !close));
  o.replaceChildren(node);
  o.hidden = false;
  node.scrollTop = same ? scroll : 0;
  if (answerOver) return;
  focusIn(node, focused);
}

/** Focuses the control with this label, which a redraw may have made anew, else the dialog's first. */
function focusIn(node, label) {
  (label && node.querySelector('[aria-label="' + CSS.escape(label) + '"]') || node.querySelector('[data-focus]')
    || node.querySelector('button:not(.dv-x)'))?.focus({ preventScroll: true });
}
/** The field being typed in keeps the focus, for when the answer is to stay. */
const closeX = (run, off = false) => h('button.dv-btn.ghost.icon.dv-x', { type: 'button', 'aria-label': 'Close', disabled: off,
  onmousedown: (e) => e.preventDefault(), onclick: run }, icon('close'));

function closeDialog() {
  answerOver?.(false);
  dialog = null;
  $('overlay').hidden = true;
  $('overlay').replaceChildren();
  S.ext = null;
  hideTip();
  if (S.dirty) renderPage();
}

async function leaveDialog() {
  if (!dialog?.close || answerOver) return;
  const lost = dialog.unsaved();
  if (!lost || await askOver(...lost)) dialog?.close();
}

/** A question over the open dialog, which stays as it is underneath: what was typed is still there. */
function askOver(title, message, action) {
  const under = $('overlay'), back = document.activeElement;
  return new Promise((resolve) => {
    const done = (yes) => {
      answerOver = null;
      over.remove();
      under.inert = false;
      if (!yes && back && under.contains(back)) back.focus({ preventScroll: true });
      else if (!yes) focusIn(under, back?.getAttribute('aria-label'));
      resolve(yes);
    };
    const node = question('over', { title, message, action, destructive: true, stay: 'Keep open' }, done);
    node.prepend(closeX(() => done(false)));
    const over = h('div.dv-overlay.is-over', {}, node);
    onOutside(over, () => done(false));
    answerOver = done;
    under.inert = true;
    document.body.append(over);
    focusIn(node);
  });
}

/** A click beside the dialog. It has to start there too: a selection dragged out of a field is none,
 *  and neither is the press that closes a menu. */
function onOutside(o, run) {
  let started = false;
  o.addEventListener('mousedown', (e) => {
    started = e.target === o && !menuOpen;
    if (e.target === o) e.preventDefault(); // the focus stays in the dialog
  });
  o.addEventListener('click', (e) => { if (started && e.target === o) run(); started = false; });
}
onOutside($('overlay'), leaveDialog);

/** What a form asks before it goes, once it differs from how it opened. */
const DISCARD = ['Discard your changes?', 'What you filled in is not saved yet.', 'Discard'];
/** `unsaved` for the form `f`: whether one of `fields` is no longer what it is now. */
function changedFrom(f, fields) {
  const start = fields.map((k) => f[k]);
  return () => !f.busy && fields.some((k, i) => f[k] !== start[i]) ? DISCARD : null;
}

/** A question's box: a short title, one sentence on the effect, the way back and the action (D-026). */
function question(id, { title, message, note, action, destructive, stay = 'Cancel' }, done) {
  return h('div.dv-dialog', { role: 'alertdialog', 'aria-modal': 'true', 'aria-labelledby': id + '-t', 'aria-describedby': id + (note ? '-m ' + id + '-n' : '-m') },
    h('h2', { id: id + '-t' }, title),
    h(note ? 'p' : 'p.dv-sub', { id: id + '-m' }, message),
    note ? h('p.dv-sub', { id: id + '-n' }, note) : null,
    h('div.dv-dialog-btns', {},
      h('button.dv-btn', { type: 'button', onclick: () => done(false), 'data-focus': destructive }, stay),
      h('button.dv-btn.' + (destructive ? 'danger' : 'primary'), { type: 'button', onclick: () => done(true), 'data-focus': !destructive }, action)));
}

/** A confirmation; `note` adds a quieter line on what stays as it is. */
function ask(title, message, action, destructive = false, note = '') {
  return new Promise((resolve) => {
    const done = (yes) => { closeDialog(); resolve(yes); };
    showDialog(question('ask', { title, message, note, action, destructive }, done), () => done(false));
  });
}

/**
 * Runs one action at a time; a toast shows the result. `where` shows `label` meanwhile:
 * 'card' in the sidebar's status card (actions on running services only), a button's key on
 * that button (busyBtn), or nowhere for quick actions.
 */
async function act(label, run, done, where = '') {
  if (S.busy) return;
  S.busy = label;
  S.busyAt = where;
  renderChrome();
  renderPage();
  try {
    const reply = await run();
    const message = typeof done === 'function' ? done(reply) : done;
    if (message) toast(message);
  } catch (e) {
    toast(String(e), true);
  } finally {
    S.busy = '';
    S.busyAt = '';
    await refresh(true);
  }
}

// ---------- shared actions ----------

const restart = (service) => act('Restarting ' + service + '…', () => daemon({ cmd: 'restart', service }), 'Restarted ' + service, 'card');
const startAll = () => act('Starting…', () => daemon({ cmd: 'start_all' }), 'Started all services', 'card');
async function stopAll() {
  if (await ask('Stop all services?', 'The web server and every ' + OS.fpm + ' stop. Sites are down until you start them.', 'Stop all'))
    act('Stopping…', () => daemon({ cmd: 'stop_all' }), 'Stopped all services', 'card');
}
const openTarget = (target) => act('Opening…', () => invoke('open', { target }), (msg) => msg);

// ---------- pages ----------

const PAGES = {
  sites: { title: 'Sites', heading: () => openedSite() && siteHost(openedSite()),
    sub: () => openedSite() ? openedSite().path + ' · ' + openedSite().preset_label
      : 'Every site is served at https://name.' + (S.status?.tld || 'test') + ' with a local certificate.',
    // An open site also shows its Node.js, which the CLI may change meanwhile.
    load: async () => ({ ...await daemon({ cmd: 'sites' }), node: S.site && S.status.node }), render: (d) => (openedSite() ? siteDetail(openedSite()) : sitesPage(d)),
    // A site's detail opens it, which is also what wakes an on-demand site (D-054).
    tools: () => S.site ? [btn('Open in browser', () => openTarget({ what: 'site', name: S.site }), '', { title: 'Open ' + (openedSite()?.url || '') })] : [
      // D-063: a new project, or a folder that exists (the prototype's "Link a site").
      h('button.dv-btn.ghost.icon', { type: 'button', 'aria-label': 'Add a site', title: 'Add a site', 'aria-haspopup': 'menu', 'aria-expanded': 'false',
        disabled: !!S.busy, onclick: (e) => menu(e.currentTarget, [{ label: 'New project…', kbd: OS.key + 'N', run: newProject }, { label: 'Link a folder…', run: linkSite }]) },
      icon('plus'))] },
  php: { title: 'PHP', sub: () => 'PHP 8.3 to 8.6 side by side; pick one per site.',
    load: () => daemon({ cmd: 'php_list' }), render: phpPage },
  node: { title: 'Node.js', sub: () => 'Node.js, Bun, pnpm and Yarn for your sites and your terminal.', load: loadNode, render: nodePage,
    about: 'Devid looks for what is already on ' + OS.here + ' first: ' + OS.managers + ' and your PATH. It installs its own copy only when you ask, and never changes or removes yours. '
      + 'None of this runs in the background.' },
  server: { title: 'Web Server', sub: () => 'Status, engine choice and configuration.', load: () => daemon({ cmd: 'server_list' }), render: serverPage },
  mail: { title: 'Mail', heading: () => (S.mailSettings && S.status?.mail?.state === 'running' ? 'Mail settings' : 'Mail'), sub: mailSub,
    load: loadMail, render: mailRender, patch: mailPatch, tools: mailTools },
  databases: { title: 'Databases', heading: () => (S.vk.shown ? 'What is in Valkey' : 'Databases'),
    sub: () => !S.vk.shown ? 'MySQL, MariaDB, PostgreSQL, MongoDB and Valkey, run by Devid on ' + OS.here + '.' : vkSub(),
    load: loadDatabases, render: (d) => (S.vk.shown ? vkPage() : dbRender(d)), patch: () => S.vk.shown && !!$('vk-items') && vkHasList(),
    tools: () => (S.vk.shown && vkServer().state === 'running' ? [h('button.dv-btn', { type: 'button', onclick: () => vkLook() }, icon('refresh'), 'Refresh')] : []) },
  logs: { title: 'Logs', sub: () => 'Log files in ' + (S.status?.home || '~/.devid') + SEP + 'log.', load: loadLogs, render: logsPage },
  agents: { title: 'AI Agents', sub: () => 'Let your coding agent see your sites, PHP, logs, databases and mail.', load: loadAgents, render: agentsPage,
    about: 'Devid speaks MCP, the protocol coding agents use for tools. The agent starts devid mcp when it needs it and ends it when it stops, so nothing runs in the background. It talks only to Devid on ' + OS.here + '.' },
  settings: { title: 'Settings', sub: () => 'Preferences for Devid on ' + OS.here + '.', load: async () => ({}), render: settingsPage },
};

/** The prototype's "Link a site": a folder, then what Devid detects there, before anything is saved. */
function linkSite() {
  const st = S.status;
  const f = { path: '', p: null, port: '', php: st.default_php, error: '', busy: false };
  const unsaved = changedFrom(f, ['path']); // the port and the PHP version come with the folder
  const choose = async () => {
    let path;
    try { path = await invoke('choose_folder', { purpose: 'link' }); } catch (e) { f.error = String(e); }
    if (path) {
      try {
        const p = await daemon({ cmd: 'link_preview', name: null, path });
        Object.assign(f, { path, p, port: String(p.upstream), php: p.php, error: p.taken ? p.host + ' is already in use by ' + p.taken + '.' : '' });
      } catch (e) { Object.assign(f, { path, p: null, error: String(e) }); }
    }
    draw();
  };
  const save = async () => {
    const p = f.p;
    if (!p) { f.error = 'Choose a folder first.'; return draw(); }
    if (p.taken) return draw();
    const port = Number(f.port);
    if (p.mode === 'proxy' && !(Number.isInteger(port) && port > 0 && port < 65536)) { f.error = f.port + ' is not a port (1 to 65535)'; return draw(); }
    Object.assign(f, { busy: true, error: '' });
    draw();
    const site = { site: p.site, cwd: '/' };
    try {
      await daemon({ cmd: 'link', name: null, path: f.path });
      if (p.mode === 'proxy' && port !== p.upstream) await daemon({ cmd: 'app_set', ...site, upstream: port });
      if (p.mode === 'php' && f.php !== st.default_php) await daemon({ cmd: 'isolate', version: f.php, ...site });
      closeDialog();
      toast(p.host + ' is linked', false, 'https://' + p.host + (p.mode === 'proxy' ? ' → localhost:' + port : p.mode === 'php' ? ' · PHP ' + f.php : ''));
      refresh(true);
    } catch (e) { Object.assign(f, { busy: false, error: String(e) }); draw(); }
  };
  const draw = () => showDialog(h('div.dv-dialog', { role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'lk-t' },
    h('h2', { id: 'lk-t' }, 'Link a site'),
    h('p.dv-sub', {}, 'Any folder can be served, also outside your parked folders. Its name becomes the domain.'),
    h('div.lk-folder', {}, h('span.dv-avatar.folder', {}, icon('folder')),
      h('span.dv-grow.dv-mono.dv-ellipsis', { title: f.path }, f.path || 'No folder chosen yet'),
      h('button.dv-btn', { type: 'button', onclick: choose, disabled: f.busy, 'data-focus': !f.p }, 'Choose…')),
    f.p && h('div.lk-grid', {},
      h('span.dv-sub', {}, 'Domain'), h('span.dv-mono', {}, f.p.host),
      h('span.dv-sub', {}, 'Type'), h('span', {}, h('span.dv-chip.muted', {}, f.p.preset_label), f.p.detected ? '' : h('span.dv-sub', {}, ' nothing detected; served as PHP')),
      f.p.mode === 'proxy' && [h('label.dv-sub', { for: 'lk-port' }, 'Dev server port'),
        h('span.dv-line', {}, h('input.dv-input.dv-mono.port', { id: 'lk-port', value: f.port, inputmode: 'numeric', autocomplete: 'off',
          oninput: (e) => { f.port = e.target.value.trim(); }, onkeydown: (e) => { if (e.key === 'Enter') save(); } }),
        h('span.dv-sub', {}, 'https://' + f.p.host + ' forwards to it'))],
      f.p.mode === 'php' && [h('span.dv-sub', {}, 'PHP version'),
        h('span', {}, h('div.dv-seg', { role: 'group', 'aria-label': 'PHP version' }, st.php.map((x) => x.version).map((v) =>
          h('button', { type: 'button', 'aria-pressed': String(f.php === v), onclick: () => { f.php = v; draw(); } },
            v + (v === st.default_php ? ' (default)' : '')))))]),
    f.error ? h('p.dv-error', { role: 'alert' }, f.error) : null,
    h('div.dv-dialog-btns', {}, h('button.dv-btn', { type: 'button', onclick: closeDialog }, 'Cancel'),
      h('button.dv-btn.primary', { type: 'button', onclick: save, disabled: f.busy || !f.p || !!f.p.taken, 'data-focus': !!f.p }, f.busy ? 'Linking…' : 'Link site'))),
  closeDialog, unsaved);
  draw();
}

async function parkFolder() {
  const path = await invoke('choose_folder', { purpose: 'park' }).catch((e) => toast(String(e), true));
  if (path) act('Parking…', () => daemon({ cmd: 'park', path }), 'Parked ' + path);
}

// ---------- New project (D-063, Phase 15 N4) ----------

/** How the sheet shows each template that `new_templates` lists: its group, a monogram tile, the
 *  tool it runs and a Node template's usual dev port. Which templates exist, and what this Mac
 *  lacks for one, come from the daemon. */
const NP_TPL = {
  laravel: { group: 'php' },
  wordpress: { group: 'php', tool: 'WP-CLI: core download, config create, core install' },
  // D-065: `--multisite`.
  symfony: { group: 'php' },
  codeigniter: { group: 'php', tool: 'composer create-project codeigniter4/appstarter' },
  php: { group: 'php', tool: 'a folder with index.php' },
  static: { group: 'php', tool: 'a folder with index.html' },
  react: { group: 'js', tool: 'npm create vite@latest -- --template react-ts', port: 5173 },
  vue: { group: 'js', tool: 'npm create vite@latest -- --template vue-ts', port: 5173 },
  svelte: { group: 'js', tool: 'npm create vite@latest -- --template svelte-ts', port: 5173 },
  vite: { group: 'js', tool: 'npm create vite@latest -- --template vanilla-ts', port: 5173 },
  next: { group: 'js', tool: 'npx create-next-app@latest', port: 3000 },
  nuxt: { group: 'js', tool: 'npm create nuxt@latest', port: 3000 },
  sveltekit: { group: 'js', tool: 'npx sv create', port: 5173 },
  astro: { group: 'js', tool: 'npm create astro@latest', port: 4321 },
  express: { group: 'js', tool: 'package.json and server.js from Devid, then npm install express', port: 3000 },
  ghost: { group: 'js', tool: 'npx ghost-cli@latest install local', port: 2368 },
};
/** Each template's logo: its brand's mark from Simple Icons 16.37.0 (CC0-1.0), in the brand's color. The marks
 *  are their owners' trademarks, shown only to name each framework. A black mark (null) takes the
 *  text color, so it shows in both themes; SvelteKit uses Svelte's mark and static sites HTML5's. */
const NP_LOGO = {
  laravel: ['#FF2D20', 'M23.642 5.43a.364.364 0 01.014.1v5.149c0 .135-.073.26-.189.326l-4.323 2.49v4.934a.378.378 0 01-.188.326L9.93 23.949a.316.316 0 01-.066.027c-.008.002-.016.008-.024.01a.348.348 0 01-.192 0c-.011-.002-.02-.008-.03-.012-.02-.008-.042-.014-.062-.025L.533 18.755a.376.376 0 01-.189-.326V2.974c0-.033.005-.066.014-.098.003-.012.01-.02.014-.032a.369.369 0 01.023-.058c.004-.013.015-.022.023-.033l.033-.045c.012-.01.025-.018.037-.027.014-.012.027-.024.041-.034H.53L5.043.05a.375.375 0 01.375 0L9.93 2.647h.002c.015.01.027.021.04.033l.038.027c.013.014.02.03.033.045.008.011.02.021.025.033.01.02.017.038.024.058.003.011.01.021.013.032.01.031.014.064.014.098v9.652l3.76-2.164V5.527c0-.033.004-.066.013-.098.003-.01.01-.02.013-.032a.487.487 0 01.024-.059c.007-.012.018-.02.025-.033.012-.015.021-.03.033-.043.012-.012.025-.02.037-.028.014-.01.026-.023.041-.032h.001l4.513-2.598a.375.375 0 01.375 0l4.513 2.598c.016.01.027.021.042.031.012.01.025.018.036.028.013.014.022.03.034.044.008.012.019.021.024.033.011.02.018.04.024.06.006.01.012.021.015.032zm-.74 5.032V6.179l-1.578.908-2.182 1.256v4.283zm-4.51 7.75v-4.287l-2.147 1.225-6.126 3.498v4.325zM1.093 3.624v14.588l8.273 4.761v-4.325l-4.322-2.445-.002-.003H5.04c-.014-.01-.025-.021-.04-.031-.011-.01-.024-.018-.035-.027l-.001-.002c-.013-.012-.021-.025-.031-.04-.01-.011-.021-.022-.028-.036h-.002c-.008-.014-.013-.031-.02-.047-.006-.016-.014-.027-.018-.043a.49.49 0 01-.008-.057c-.002-.014-.006-.027-.006-.041V5.789l-2.18-1.257zM5.23.81L1.47 2.974l3.76 2.164 3.758-2.164zm1.956 13.505l2.182-1.256V3.624l-1.58.91-2.182 1.255v9.435zm11.581-10.95l-3.76 2.163 3.76 2.163 3.759-2.164zm-.376 4.978L16.21 7.087 14.63 6.18v4.283l2.182 1.256 1.58.908zm-8.65 9.654l5.514-3.148 2.756-1.572-3.757-2.163-4.323 2.489-3.941 2.27z'],
  wordpress: ['#21759B', 'M21.469 6.825c.84 1.537 1.318 3.3 1.318 5.175 0 3.979-2.156 7.456-5.363 9.325l3.295-9.527c.615-1.54.82-2.771.82-3.864 0-.405-.026-.78-.07-1.11m-7.981.105c.647-.03 1.232-.105 1.232-.105.582-.075.514-.93-.067-.899 0 0-1.755.135-2.88.135-1.064 0-2.85-.15-2.85-.15-.585-.03-.661.855-.075.885 0 0 .54.061 1.125.09l1.68 4.605-2.37 7.08L5.354 6.9c.649-.03 1.234-.1 1.234-.1.585-.075.516-.93-.065-.896 0 0-1.746.138-2.874.138-.2 0-.438-.008-.69-.015C4.911 3.15 8.235 1.215 12 1.215c2.809 0 5.365 1.072 7.286 2.833-.046-.003-.091-.009-.141-.009-1.06 0-1.812.923-1.812 1.914 0 .89.513 1.643 1.06 2.531.411.72.89 1.643.89 2.977 0 .915-.354 1.994-.821 3.479l-1.075 3.585-3.9-11.61.001.014zM12 22.784c-1.059 0-2.081-.153-3.048-.437l3.237-9.406 3.315 9.087c.024.053.05.101.078.149-1.12.393-2.325.609-3.582.609M1.211 12c0-1.564.336-3.05.935-4.39L7.29 21.709C3.694 19.96 1.212 16.271 1.211 12M12 0C5.385 0 0 5.385 0 12s5.385 12 12 12 12-5.385 12-12S18.615 0 12 0'],
  symfony: [null, 'M24 12c0 6.628-5.372 12-12 12S0 18.628 0 12 5.372 0 12 0s12 5.372 12 12zm-6.753-7.561c-1.22.042-2.283.715-3.075 1.644-.878 1.02-1.461 2.229-1.881 3.461-.753-.614-1.332-1.414-2.539-1.761-.966-.297-2.015-.105-2.813.514-.41.319-.71.757-.861 1.254-.36 1.176.381 2.225.719 2.6l.737.79c.15.154.519.56.339 1.138-.193.631-.951 1.037-1.732.799-.348-.106-.848-.366-.734-.73.045-.15.152-.263.21-.391.052-.11.077-.194.095-.242.141-.465-.053-1.07-.551-1.223-.465-.143-.939-.03-1.125.566-.209.68.117 1.913 1.86 2.449 2.04.628 3.765-.484 4.009-1.932.153-.907-.255-1.582-1.006-2.447l-.612-.677c-.371-.37-.497-1.002-.114-1.485.324-.409.785-.584 1.539-.379 1.103.3 1.594 1.063 2.412 1.68-.338 1.11-.56 2.223-.759 3.222l-.123.746c-.585 3.07-1.033 4.757-2.194 5.726-.234.166-.57.416-1.073.434-.266.005-.352-.176-.355-.257-.006-.184.15-.271.255-.353.154-.083.39-.224.372-.674-.016-.532-.456-.994-1.094-.973-.477.017-1.203.465-1.176 1.286.028.85.819 1.485 2.012 1.444.638-.021 2.062-.281 3.464-1.949 1.633-1.911 2.09-4.101 2.434-5.706l.383-2.116c.213.024.441.042.69.048 2.032.044 3.049-1.01 3.064-1.776.01-.464-.304-.921-.744-.91-.386.009-.718.278-.806.654-.094.428.646.813.068 1.189-.41.266-1.146.452-2.184.3l.188-1.042c.386-1.976.859-4.407 2.661-4.467.132-.007.612.006.623.323.003.105-.022.134-.147.375-.115.155-.174.345-.168.537.017.504.4.836.957.816.743-.023.955-.748.945-1.119-.032-.874-.952-1.424-2.17-1.386z'],
  codeigniter: ['#EF4223', 'M11.466 0c.88 1.423-.28 3.306-1.207 4.358-.899 1.02-1.992 1.873-2.985 2.8-1.066.996-2.091 2.044-2.967 3.213-1.753 2.339-2.827 5.28-2.038 8.199.788 2.916 3.314 4.772 6.167 5.429-1.44-.622-2.786-2.203-2.79-3.82-.003-1.765 1.115-3.262 2.505-4.246-.167.632-.258 1.21.155 1.774a1.68 1.68 0 0 0 1.696.642c1.487-.326 1.556-1.96.674-2.914-.872-.943-1.715-2.009-1.384-3.377.167-.685.588-1.328 1.121-1.787-.41 1.078.755 2.14 1.523 2.67 1.332.918 2.793 1.612 4.017 2.688 1.288 1.132 2.24 2.661 2.047 4.435-.208 1.923-1.736 3.26-3.45 3.936 3.622-.8 7.365-3.61 7.44-7.627.093-3.032-1.903-5.717-5.158-7.384.19.48.074.697-.058.924-.55.944-2.082 1.152-2.835.184-1.205-1.548.025-3.216.197-4.855.215-2.055-1.073-4.049-2.67-5.242z'],
  php: ['#777BB4', 'M7.01 10.207h-.944l-.515 2.648h.838c.556 0 .97-.105 1.242-.314.272-.21.455-.559.55-1.049.092-.47.05-.802-.124-.995-.175-.193-.523-.29-1.047-.29zM12 5.688C5.373 5.688 0 8.514 0 12s5.373 6.313 12 6.313S24 15.486 24 12c0-3.486-5.373-6.312-12-6.312zm-3.26 7.451c-.261.25-.575.438-.917.551-.336.108-.765.164-1.285.164H5.357l-.327 1.681H3.652l1.23-6.326h2.65c.797 0 1.378.209 1.744.628.366.418.476 1.002.33 1.752a2.836 2.836 0 0 1-.305.847c-.143.255-.33.49-.561.703zm4.024.715l.543-2.799c.063-.318.039-.536-.068-.651-.107-.116-.336-.174-.687-.174H11.46l-.704 3.625H9.388l1.23-6.327h1.367l-.327 1.682h1.218c.767 0 1.295.134 1.586.401s.378.7.263 1.299l-.572 2.944h-1.389zm7.597-2.265a2.782 2.782 0 0 1-.305.847c-.143.255-.33.49-.561.703a2.44 2.44 0 0 1-.917.551c-.336.108-.765.164-1.286.164h-1.18l-.327 1.682h-1.378l1.23-6.326h2.649c.797 0 1.378.209 1.744.628.366.417.477 1.001.331 1.751zM17.766 10.207h-.943l-.516 2.648h.838c.557 0 .971-.105 1.242-.314.272-.21.455-.559.551-1.049.092-.47.049-.802-.125-.995s-.524-.29-1.047-.29z'],
  static: ['#E34F26', 'M1.5 0h21l-1.91 21.563L11.977 24l-8.564-2.438L1.5 0zm7.031 9.75l-.232-2.718 10.059.003.23-2.622L5.412 4.41l.698 8.01h9.126l-.326 3.426-2.91.804-2.955-.81-.188-2.11H6.248l.33 4.171L12 19.351l5.379-1.443.744-8.157H8.531z'],
  react: ['#61DAFB', 'M14.23 12.004a2.236 2.236 0 0 1-2.235 2.236 2.236 2.236 0 0 1-2.236-2.236 2.236 2.236 0 0 1 2.235-2.236 2.236 2.236 0 0 1 2.236 2.236zm2.648-10.69c-1.346 0-3.107.96-4.888 2.622-1.78-1.653-3.542-2.602-4.887-2.602-.41 0-.783.093-1.106.278-1.375.793-1.683 3.264-.973 6.365C1.98 8.917 0 10.42 0 12.004c0 1.59 1.99 3.097 5.043 4.03-.704 3.113-.39 5.588.988 6.38.32.187.69.275 1.102.275 1.345 0 3.107-.96 4.888-2.624 1.78 1.654 3.542 2.603 4.887 2.603.41 0 .783-.09 1.106-.275 1.374-.792 1.683-3.263.973-6.365C22.02 15.096 24 13.59 24 12.004c0-1.59-1.99-3.097-5.043-4.032.704-3.11.39-5.587-.988-6.38-.318-.184-.688-.277-1.092-.278zm-.005 1.09v.006c.225 0 .406.044.558.127.666.382.955 1.835.73 3.704-.054.46-.142.945-.25 1.44-.96-.236-2.006-.417-3.107-.534-.66-.905-1.345-1.727-2.035-2.447 1.592-1.48 3.087-2.292 4.105-2.295zm-9.77.02c1.012 0 2.514.808 4.11 2.28-.686.72-1.37 1.537-2.02 2.442-1.107.117-2.154.298-3.113.538-.112-.49-.195-.964-.254-1.42-.23-1.868.054-3.32.714-3.707.19-.09.4-.127.563-.132zm4.882 3.05c.455.468.91.992 1.36 1.564-.44-.02-.89-.034-1.345-.034-.46 0-.915.01-1.36.034.44-.572.895-1.096 1.345-1.565zM12 8.1c.74 0 1.477.034 2.202.093.406.582.802 1.203 1.183 1.86.372.64.71 1.29 1.018 1.946-.308.655-.646 1.31-1.013 1.95-.38.66-.773 1.288-1.18 1.87-.728.063-1.466.098-2.21.098-.74 0-1.477-.035-2.202-.093-.406-.582-.802-1.204-1.183-1.86-.372-.64-.71-1.29-1.018-1.946.303-.657.646-1.313 1.013-1.954.38-.66.773-1.286 1.18-1.868.728-.064 1.466-.098 2.21-.098zm-3.635.254c-.24.377-.48.763-.704 1.16-.225.39-.435.782-.635 1.174-.265-.656-.49-1.31-.676-1.947.64-.15 1.315-.283 2.015-.386zm7.26 0c.695.103 1.365.23 2.006.387-.18.632-.405 1.282-.66 1.933-.2-.39-.41-.783-.64-1.174-.225-.392-.465-.774-.705-1.146zm3.063.675c.484.15.944.317 1.375.498 1.732.74 2.852 1.708 2.852 2.476-.005.768-1.125 1.74-2.857 2.475-.42.18-.88.342-1.355.493-.28-.958-.646-1.956-1.1-2.98.45-1.017.81-2.01 1.085-2.964zm-13.395.004c.278.96.645 1.957 1.1 2.98-.45 1.017-.812 2.01-1.086 2.964-.484-.15-.944-.318-1.37-.5-1.732-.737-2.852-1.706-2.852-2.474 0-.768 1.12-1.742 2.852-2.476.42-.18.88-.342 1.356-.494zm11.678 4.28c.265.657.49 1.312.676 1.948-.64.157-1.316.29-2.016.39.24-.375.48-.762.705-1.158.225-.39.435-.788.636-1.18zm-9.945.02c.2.392.41.783.64 1.175.23.39.465.772.705 1.143-.695-.102-1.365-.23-2.006-.386.18-.63.406-1.282.66-1.933zM17.92 16.32c.112.493.2.968.254 1.423.23 1.868-.054 3.32-.714 3.708-.147.09-.338.128-.563.128-1.012 0-2.514-.807-4.11-2.28.686-.72 1.37-1.536 2.02-2.44 1.107-.118 2.154-.3 3.113-.54zm-11.83.01c.96.234 2.006.415 3.107.532.66.905 1.345 1.727 2.035 2.446-1.595 1.483-3.092 2.295-4.11 2.295-.22-.005-.406-.05-.553-.132-.666-.38-.955-1.834-.73-3.703.054-.46.142-.944.25-1.438zm4.56.64c.44.02.89.034 1.345.034.46 0 .915-.01 1.36-.034-.44.572-.895 1.095-1.345 1.565-.455-.47-.91-.993-1.36-1.565z'],
  vue: ['#4FC08D', 'M24,1.61H14.06L12,5.16,9.94,1.61H0L12,22.39ZM12,14.08,5.16,2.23H9.59L12,6.41l2.41-4.18h4.43Z'],
  svelte: ['#FF3E00', 'M10.354 21.125a4.44 4.44 0 0 1-4.765-1.767 4.109 4.109 0 0 1-.703-3.107 3.898 3.898 0 0 1 .134-.522l.105-.321.287.21a7.21 7.21 0 0 0 2.186 1.092l.208.063-.02.208a1.253 1.253 0 0 0 .226.83 1.337 1.337 0 0 0 1.435.533 1.231 1.231 0 0 0 .343-.15l5.59-3.562a1.164 1.164 0 0 0 .524-.778 1.242 1.242 0 0 0-.211-.937 1.338 1.338 0 0 0-1.435-.533 1.23 1.23 0 0 0-.343.15l-2.133 1.36a4.078 4.078 0 0 1-1.135.499 4.44 4.44 0 0 1-4.765-1.766 4.108 4.108 0 0 1-.702-3.108 3.855 3.855 0 0 1 1.742-2.582l5.589-3.563a4.072 4.072 0 0 1 1.135-.499 4.44 4.44 0 0 1 4.765 1.767 4.109 4.109 0 0 1 .703 3.107 3.943 3.943 0 0 1-.134.522l-.105.321-.286-.21a7.204 7.204 0 0 0-2.187-1.093l-.208-.063.02-.207a1.255 1.255 0 0 0-.226-.831 1.337 1.337 0 0 0-1.435-.532 1.231 1.231 0 0 0-.343.15L8.62 9.368a1.162 1.162 0 0 0-.524.778 1.24 1.24 0 0 0 .211.937 1.338 1.338 0 0 0 1.435.533 1.235 1.235 0 0 0 .344-.151l2.132-1.36a4.067 4.067 0 0 1 1.135-.498 4.44 4.44 0 0 1 4.765 1.766 4.108 4.108 0 0 1 .702 3.108 3.857 3.857 0 0 1-1.742 2.583l-5.589 3.562a4.072 4.072 0 0 1-1.135.499m10.358-17.95C18.484-.015 14.082-.96 10.9 1.068L5.31 4.63a6.412 6.412 0 0 0-2.896 4.295 6.753 6.753 0 0 0 .666 4.336 6.43 6.43 0 0 0-.96 2.396 6.833 6.833 0 0 0 1.168 5.167c2.229 3.19 6.63 4.135 9.812 2.108l5.59-3.562a6.41 6.41 0 0 0 2.896-4.295 6.756 6.756 0 0 0-.665-4.336 6.429 6.429 0 0 0 .958-2.396 6.831 6.831 0 0 0-1.167-5.168Z'],
  vite: ['#9135FF', 'M13.056 23.238a.57.57 0 0 1-1.02-.355v-5.202c0-.63-.512-1.143-1.144-1.143H5.148a.57.57 0 0 1-.464-.903l3.777-5.29c.54-.753 0-1.804-.93-1.804H.57a.574.574 0 0 1-.543-.746.6.6 0 0 1 .08-.157L5.008.78a.57.57 0 0 1 .467-.24h14.589a.57.57 0 0 1 .466.903l-3.778 5.29c-.54.755 0 1.806.93 1.806h5.745c.238 0 .424.138.513.322a.56.56 0 0 1-.063.603z'],
  next: [null, 'M18.665 21.978C16.758 23.255 14.465 24 12 24 5.377 24 0 18.623 0 12S5.377 0 12 0s12 5.377 12 12c0 3.583-1.574 6.801-4.067 9.001L9.219 7.2H7.2v9.596h1.615V9.251l9.85 12.727Zm-3.332-8.533 1.6 2.061V7.2h-1.6v6.245Z'],
  nuxt: ['#00DC82', 'M13.4642 19.8295h8.9218c.2834 0 .5618-.0723.8072-.2098a1.5899 1.5899 0 0 0 .5908-.5732 1.5293 1.5293 0 0 0 .216-.783 1.529 1.529 0 0 0-.2167-.7828L17.7916 7.4142a1.5904 1.5904 0 0 0-.5907-.573 1.6524 1.6524 0 0 0-.807-.2099c-.2833 0-.5616.0724-.807.2098a1.5904 1.5904 0 0 0-.5907.5731L13.4642 9.99l-2.9954-5.0366a1.5913 1.5913 0 0 0-.591-.573 1.6533 1.6533 0 0 0-.8071-.2098c-.2834 0-.5617.0723-.8072.2097a1.5913 1.5913 0 0 0-.591.573L.2168 17.4808A1.5292 1.5292 0 0 0 0 18.2635c-.0001.2749.0744.545.216.783a1.59 1.59 0 0 0 .5908.5732c.2454.1375.5238.2098.8072.2098h5.6003c2.219 0 3.8554-.9454 4.9813-2.7899l2.7337-4.5922L16.3935 9.99l4.3944 7.382h-5.8586ZM7.123 17.3694l-3.9083-.0009 5.8586-9.8421 2.9232 4.921-1.9572 3.2892c-.7478 1.1967-1.5972 1.6328-2.9163 1.6328z'],
  sveltekit: ['#FF3E00', 'M10.354 21.125a4.44 4.44 0 0 1-4.765-1.767 4.109 4.109 0 0 1-.703-3.107 3.898 3.898 0 0 1 .134-.522l.105-.321.287.21a7.21 7.21 0 0 0 2.186 1.092l.208.063-.02.208a1.253 1.253 0 0 0 .226.83 1.337 1.337 0 0 0 1.435.533 1.231 1.231 0 0 0 .343-.15l5.59-3.562a1.164 1.164 0 0 0 .524-.778 1.242 1.242 0 0 0-.211-.937 1.338 1.338 0 0 0-1.435-.533 1.23 1.23 0 0 0-.343.15l-2.133 1.36a4.078 4.078 0 0 1-1.135.499 4.44 4.44 0 0 1-4.765-1.766 4.108 4.108 0 0 1-.702-3.108 3.855 3.855 0 0 1 1.742-2.582l5.589-3.563a4.072 4.072 0 0 1 1.135-.499 4.44 4.44 0 0 1 4.765 1.767 4.109 4.109 0 0 1 .703 3.107 3.943 3.943 0 0 1-.134.522l-.105.321-.286-.21a7.204 7.204 0 0 0-2.187-1.093l-.208-.063.02-.207a1.255 1.255 0 0 0-.226-.831 1.337 1.337 0 0 0-1.435-.532 1.231 1.231 0 0 0-.343.15L8.62 9.368a1.162 1.162 0 0 0-.524.778 1.24 1.24 0 0 0 .211.937 1.338 1.338 0 0 0 1.435.533 1.235 1.235 0 0 0 .344-.151l2.132-1.36a4.067 4.067 0 0 1 1.135-.498 4.44 4.44 0 0 1 4.765 1.766 4.108 4.108 0 0 1 .702 3.108 3.857 3.857 0 0 1-1.742 2.583l-5.589 3.562a4.072 4.072 0 0 1-1.135.499m10.358-17.95C18.484-.015 14.082-.96 10.9 1.068L5.31 4.63a6.412 6.412 0 0 0-2.896 4.295 6.753 6.753 0 0 0 .666 4.336 6.43 6.43 0 0 0-.96 2.396 6.833 6.833 0 0 0 1.168 5.167c2.229 3.19 6.63 4.135 9.812 2.108l5.59-3.562a6.41 6.41 0 0 0 2.896-4.295 6.756 6.756 0 0 0-.665-4.336 6.429 6.429 0 0 0 .958-2.396 6.831 6.831 0 0 0-1.167-5.168Z'],
  astro: ['#BC52EE', 'M8.358 20.162c-1.186-1.07-1.532-3.316-1.038-4.944.856 1.026 2.043 1.352 3.272 1.535 1.897.283 3.76.177 5.522-.678.202-.098.388-.229.608-.36.166.473.209.95.151 1.437-.14 1.185-.738 2.1-1.688 2.794-.38.277-.782.525-1.175.787-1.205.804-1.531 1.747-1.078 3.119l.044.148a3.158 3.158 0 0 1-1.407-1.188 3.31 3.31 0 0 1-.544-1.815c-.004-.32-.004-.642-.048-.958-.106-.769-.472-1.113-1.161-1.133-.707-.02-1.267.411-1.415 1.09-.012.053-.028.104-.045.165h.002zm-5.961-4.445s3.24-1.575 6.49-1.575l2.451-7.565c.092-.366.36-.614.662-.614.302 0 .57.248.662.614l2.45 7.565c3.85 0 6.491 1.575 6.491 1.575L16.088.727C15.93.285 15.663 0 15.303 0H8.697c-.36 0-.615.285-.784.727l-5.516 14.99z'],
  express: [null, 'M12.262 16.666h1.146l6.975-9.325H19.22zm9.778 1.441v.004l-4.334-5.706-.557.74 4.873 6.682H.945V4.173h9.505l5.026 6.7.574-.772-4.374-5.928h.003l-.719-.945H0v17.544h24zM10.917 8.705a3.8 3.8 0 0 0-1.292-1.183q-.796-.45-1.916-.45c-.746 0-1.37.14-1.906.424a3.76 3.76 0 0 0-1.31 1.12 4.9 4.9 0 0 0-.75 1.581 7.17 7.17 0 0 0 0 3.696c.148.567.402 1.101.75 1.573a3.5 3.5 0 0 0 1.31 1.066q.803.39 1.906.389 1.77 0 2.739-.868.966-.867 1.328-2.457h-1.139q-.271 1.084-.977 1.734-.704.651-1.952.65-.812 0-1.392-.342a3.1 3.1 0 0 1-.957-.869 3.5 3.5 0 0 1-.551-1.182 5 5 0 0 1-.17-1.133 9 9 0 0 0-.015-.286 4.5 4.5 0 0 1 .015-.829c.047-.418.147-.83.296-1.223A3.7 3.7 0 0 1 5.54 9.05a2.9 2.9 0 0 1 .922-.742q.541-.28 1.246-.28c.47 0 .869.093 1.23.28q.541.281.922.742.379.461.587 1.057t.225 1.246H5.625l.004.957h6.182a7.3 7.3 0 0 0-.18-1.924 4.9 4.9 0 0 0-.715-1.68z'],
  ghost: [null, 'M12 0C5.373 0 0 5.373 0 12s5.373 12 12 12 12-5.373 12-12S18.627 0 12 0zm.256 2.313c2.47.005 5.116 2.008 5.898 2.962l.244.3c1.64 1.994 3.569 4.34 3.569 6.966 0 3.719-2.98 5.808-6.158 7.508-1.433.766-2.98 1.508-4.748 1.508-4.543 0-8.366-3.569-8.366-8.112 0-.706.17-1.425.342-2.15.122-.515.244-1.033.307-1.549.548-4.539 2.967-6.795 8.422-7.408a4.29 4.29 0 01.49-.026Z'],
};
const NP_ORDER = ['laravel', 'wordpress', 'symfony', 'codeigniter', 'php', 'static', 'react', 'vue', 'svelte', 'vite', 'next', 'nuxt', 'sveltekit', 'astro', 'express', 'ghost'];
const NP_ACCOUNT_STEP = 'Making the database account'; // newproject::steps
const NP_VALKEY_STEP = 'Starting Valkey';
/** Whether the project keeps its cache, queue and sessions in Valkey (D-073), and whether that comes first. */
const npValkey = (np) => np.valkey && !!npTemplate(np)?.valkey;
const npValkeyMissing = (np) => npValkey(np) && !vkServer().installed?.length;
const npDbName = (name) => name.replace(/-/g, '_');
const npTemplate = (np) => np.templates?.find((t) => t.template === np.tpl);
const npWebApp = (np) => np.tpl !== 'symfony' || np.kit !== 'skeleton';

/** What a template's database choices run on, as `newproject::choose` takes them; SQLite needs no server. */
const NP_DB = { mysql: 'mysql', mariadb: 'mariadb', pgsql: 'postgresql' };

/** The engine a choice makes an account on. */
function npEngine(np) {
  const t = npTemplate(np);
  if (!t || !t.dbs.length || !npWebApp(np)) return null;
  return NP_DB[np.db || t.dbs[0]] || null;
}

/** `newproject::check_name`, plus what the page knows: the sites, and the accounts of a database
 *  that runs (one that is off is checked when the job starts). */
function npNameIssue(np) {
  const n = np.name;
  if (!n) return 'Type a name.';
  if (!/^[a-z][a-z0-9-]{0,31}$/.test(n) || n.endsWith('-')) return 'Lowercase letters, digits and -, starting with a letter (at most 32).';
  if (np.sites?.includes(n)) return 'A site named ' + n + ' exists already.';
  const eng = npEngine(np);
  if (eng && np.users[eng]?.includes(npDbName(n))) return dbLabel(eng) + ' has an account ' + npDbName(n) + ' already; pick another name.';
  return '';
}

/** What this Mac lacks for a template (the daemon's `limits`) that Create does not install first. */
const npLimits = (t) => (t?.limits || []).filter((l) => !l.includes('Node.js'));

const NP_PM = { npm: 'npm', pnpm: 'pnpm', yarn: 'Yarn', bun: 'Bun' };
/** The project's package manager: the template's own (Ghost's installer takes pnpm), or the one chosen. */
const npPm = (np) => npTemplate(np)?.pm || np.pm;
/** The settings file a job writes its database account to. */
const NP_DB_FILE = { symfony: '.env.local', wordpress: 'wp-config.php', ghost: 'config.development.json' };

/** What Create installs first (D-072): Devid's Node.js where none that fits is here, and the package manager.
 *  Yarn comes with Devid's Node.js. */
function npGets(np) {
  const js = NP_TPL[np.tpl]?.group === 'js', pm = npPm(np), a = S.nd.avail, gets = [];
  const add = (tool, series) => {
    const build = tool === 'node' ? a?.node[series] : a?.[tool];
    gets.push({ tool, series, label: ndLabel(tool, series || ''), version: build?.version, size: ndSize(tool, series),
      problem: build?.problem || (a && !build ? 'Devid has no ' + (tool === 'node' ? 'Node.js' : NP_PM[tool]) + ' for this computer.' : '') });
  };
  if (js ? !np.node : np.tpl === 'laravel' && np.kit && !np.kits) add('node', a ? a.suggested : '26');
  if (js && pm !== 'npm' && !np.pms.includes(pm) && !(pm === 'yarn' && gets.length)) add(pm);
  return gets;
}
/** Why the choice cannot be made here, or ''. */
const npBlock = (np) => npLimits(npTemplate(np))[0] || npGets(np).find((g) => g.problem)?.problem || '';

function npTool(np) {
  if (np.tpl === 'laravel') return 'composer create-project ' + (np.kit ? 'laravel/' + np.kit + '-starter-kit --stability=dev' : 'laravel/laravel');
  if (np.tpl === 'symfony') return np.kit ? 'composer create-project symfony/skeleton' : 'composer create-project symfony/skeleton, then composer require webapp';
  if (np.tpl === 'wordpress' && np.multisite) return 'WP-CLI: core download, config create, core multisite-install';
  const tool = NP_TPL[np.tpl]?.tool || '';
  // npm runs each framework's own create tool; the chosen manager installs what it made.
  if (np.pm === 'npm' || !npTemplate(np)?.pms.length) return tool;
  if (np.tpl === 'express') return tool.replace('npm install', np.pm + ' add');
  return tool + (np.tpl === 'next' ? ' --use-' + np.pm : np.tpl === 'nuxt' ? ' -- --packageManager ' + np.pm : '');
}

/** The facts on Node.js and the package manager: what is here, and what comes first. */
function npNodeFacts(np) {
  const js = NP_TPL[np.tpl]?.group === 'js', gets = npGets(np), pm = npPm(np), missing = gets.some((g) => g.tool === pm), out = [];
  if (js && np.node) out.push([(np.node.by === 'Devid' ? 'Devid’s' : 'Your') + ' Node.js ' + np.node.version + (np.node.by && np.node.by !== 'Devid' ? ' (' + np.node.by + ')' : '')
    + (missing ? '' : ' and ' + NP_PM[pm]), false]);
  for (const g of gets) {
    const size = g.size ? ' (' + g.size + ')' : '';
    out.push([g.tool !== 'node' ? 'No ' + g.label + ' here: Devid installs ' + (g.version && g.tool !== 'yarn' ? g.label + ' ' + g.version : 'its own') + ' first' + size
      : (np.node ? 'No fitting Node.js' : 'No Node.js on ' + OS.here) + ': Devid installs its own ' + g.series + ' first' + size, true]);
  }
  return out;
}

/** One line each on what Devid sets up, from the daemon's state: [text, needs attention]. */
function npFacts(np) {
  const st = S.status, meta = NP_TPL[np.tpl] || {}, eng = npEngine(np), out = [];
  if (meta.group === 'js') {
    out.push(...npNodeFacts(np));
    out.push([(np.tpl === 'ghost' ? 'Runs' : 'Dev server') + ' on a free port from ' + meta.port + ', started by the site’s first visit', false]);
  }
  if (eng) {
    const d = (st.databases || []).find((x) => x.engine === eng), label = dbLabel(eng);
    const none = !d?.installed?.length;
    out.push([d?.state === 'running' ? label + ' ' + (d.series || '') + ' runs on port ' + d.port
      : none ? label + ' is not installed: Devid downloads it first, then runs it on a free port' : label + ' is off: Devid starts it first', none]);
    out.push(['A ' + label + ' account and database ', h('span.dv-mono', { 'data-np-db': '' }, npDbName(np.name || 'name')),
      np.users[eng] ? '' : ', checked when the job starts', false]);
    if (np.tpl === 'wordpress') out.push(['Admin account admin, with a password shown once', false]);
    if (np.tpl === 'wordpress' && np.multisite) out.push(['A network: ', h('span.dv-mono', {}, 'wp site create --slug=shop'), ' adds ',
      h('span.dv-mono', {}, np.multisite === 'subdomain' ? 'shop.' + (np.name || 'name') + '.' + (st.tld || 'test') : (np.name || 'name') + '.' + (st.tld || 'test') + '/shop'), false]);
  } else if (['laravel', 'ghost'].includes(np.tpl) || (np.tpl === 'symfony' && npWebApp(np))) {
    out.push(['SQLite in the project, no server to run', false]);
  }
  if (npValkey(np)) {
    const d = vkServer(), none = npValkeyMissing(np), size = S.db.builds.valkey?.size;
    out.push([none ? 'Valkey is not installed: Devid downloads it first' + (size ? ' (' + humanSize(size) + ')' : '')
      : d.state === 'running' ? 'Valkey runs on port ' + d.port : 'Valkey is off: Devid starts it first' + (d.port ? ' (port ' + d.port + ')' : ''), none]);
  }
  if (np.tpl === 'ghost') out.push(['You make your account at /ghost, once it runs', false]);
  if ((['laravel', 'ghost'].includes(np.tpl) || (np.tpl === 'symfony' && npWebApp(np))) && st.mail?.state === 'running')
    out.push(['Mail goes to Devid’s inbox (127.0.0.1:' + st.mail.port + ')', false]);
  if (np.tpl === 'laravel' && np.kit) out.push(...npNodeFacts(np), ['npm install and the build run inside create-project', false]);
  if (['php', 'static', 'codeigniter'].includes(np.tpl)) out.push(['Opens as soon as it is made', false]);
  return out;
}

/** The sheet's entry: the + menu on Sites, or ⌘N. A running job, or one that failed while hidden,
 *  shows again. */
async function newProject() {
  if (S.np && (S.np.stage === 'making' || S.np.unseen)) { Object.assign(S.np, { hidden: false, unseen: false }); return npDraw(); }
  const np = { stage: 'form', tpl: 'laravel', name: '', kit: '', db: '', php: '', multisite: '', valkey: false, folder: '', other: '', error: '',
    pm: 'npm', templates: null, node: null, kits: null, pms: [], pre: [], fix: null, parked: [], sites: [], users: {}, steps: [], times: {}, log: '', dl: null };
  S.np = np;
  if (!S.nd.avail) S.nd.availAsking = null;
  npDraw();
  try {
    const [t, sites] = await Promise.all([daemon({ cmd: 'new_templates' }), daemon({ cmd: 'sites' })]);
    Object.assign(np, npHere(t), { parked: sites.parked || [], sites: (sites.sites || []).map((s) => s.name) });
    np.folder = np.parked[0] || 'sites';
  } catch (e) { np.error = String(e); }
  np.changed = changedFrom(np, ['tpl', 'name', 'kit', 'db', 'php', 'multisite', 'valkey', 'folder', 'other', 'pm']);
  if (S.np !== np) return;
  npDraw();
  // The accounts of each database that runs, so a taken name shows before Create.
  for (const eng of Object.values(NP_DB)) {
    if ((S.status?.databases || []).find((d) => d.engine === eng)?.state !== 'running') continue;
    try { np.users[eng] = ((await daemon({ cmd: 'db_user_list', engine: eng })).users || []).map((u) => u.name); } catch { /* checked by the job */ }
  }
  if (S.np === np && np.stage === 'form') npDraw();
}

/** What `new_templates` says is here: the Node.js a project gets, the one the starter kits get, and the managers. */
const npHere = (t) => ({ templates: t.templates, node: t.node, kits: t.kits_node, pms: t.pms || [] });

function npClose() {
  if (S.np?.stage === 'making') S.np.hidden = true;
  else S.np = null;
  closeDialog();
}

/** What closing the sheet would lose: the form, also behind a job that made nothing, or a password shown once. */
function npUnsaved(np) {
  if (np.stage === 'form' || npNothing(np)) return np.changed?.() || null;
  return np.stage === 'ready' && np.reply.admin && !np.kept
    ? ['Close without the password?', 'You have not copied the WordPress password, and Devid does not keep it.', 'Close'] : null;
}

/** A failed job that stopped before it made anything: the form is still what it was. */
const npNothing = (np) => np.stage === 'failed' && !!(np.pre.some((s) => s.state !== 'done') || np.needs?.node || np.needs?.tool);
/** Whether a running job may draw the sheet again: not under a pressed button, which would lose its click. */
const npLive = (np) => S.np === np && !np.hidden && np.stage === 'making' && !$('overlay').hidden && !$('overlay').querySelector(':active');

function npDraw() {
  const np = S.np;
  if (!np || np.hidden) return;
  // A redraw replaces the sheet. The template list keeps its scroll, and so does the form while its
  // template stays, so a pick never jumps; the chosen template stays in view, as when ↓ passes the
  // list's end.
  const q = (sel) => document.querySelector('.dv-dialog.np ' + sel);
  const list = q('.np-list')?.scrollTop || 0, panel = np.drawn === np.tpl ? q('.np-panel')?.scrollTop || 0 : 0;
  // A pick elsewhere (np.focus: 'item' or a select's label) gets the focus back, never the Name
  // field: WebKit leaves the field focused through a click on a button, and handing it the focus
  // again opened its suggestions after every pick.
  const want = np.focus;
  np.focus = null;
  if (want) document.activeElement?.blur();
  const body = np.stage === 'form' ? npForm(np) : np.stage === 'ready' ? npReady(np) : npJob(np);
  showDialog(h('div.dv-dialog.np', { role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'np-t' }, body), npClose, () => npUnsaved(np));
  np.drawn = np.stage === 'form' && np.templates ? np.tpl : null;
  if (q('.np-list')) q('.np-list').scrollTop = list;
  if (q('.np-panel')) q('.np-panel').scrollTop = panel;
  q('.np-item[aria-checked="true"]')?.scrollIntoView({ block: 'nearest' });
  if (want && np.stage === 'form') {
    (want === 'item' ? q('.np-item[aria-checked="true"]') : q('[aria-label="' + CSS.escape(want) + '"]'))?.focus({ preventScroll: true });
  }
  if (np.stage === 'form') npSync(np);
  // The versions and sizes of what would be downloaded, asked once and only when something would be.
  if (np.stage === 'form' && np.templates && !S.nd.avail && !np.askedSizes && npGets(np).length) {
    np.askedSizes = true;
    loadNodeAvailable().then(() => { if (S.np === np && np.stage === 'form') npDraw(); });
  }
}

/** Typing changes only the hint, the account name and the Create button, so the field keeps its caret. */
function npSync(np) {
  const issue = npNameIssue(np);
  const parent = np.folder === 'other' ? np.other : np.folder === 'sites' ? '~/Sites' : np.folder;
  const hint = $('np-name-h'), input = $('np-name'), create = $('np-create');
  if (hint) {
    hint.textContent = np.name && issue ? issue : 'https://' + (np.name || 'name') + '.' + (S.status?.tld || 'test') + ' · ' + parent + SEP + (np.name || 'name');
    hint.className = 'np-hint' + (np.name && issue ? ' is-err' : '');
  }
  if (input) input.setAttribute('aria-invalid', String(!!(np.name && issue)));
  if (create) create.disabled = !!issue || !!npBlock(np) || !np.templates;
  for (const el of document.querySelectorAll('[data-np-db]')) el.textContent = npDbName(np.name || 'name');
}

/** A template's logo (NP_LOGO), or its initial for a template Devid has no mark for. */
function npLogo(k) {
  if (!Object.hasOwn(NP_LOGO, k)) return k.charAt(0).toUpperCase();
  const t = document.createElement('template');
  t.innerHTML = '<svg viewBox="0 0 24 24"><path d="' + NP_LOGO[k][1] + '"/></svg>'; // constant markup, never data
  const svg = t.content.firstElementChild;
  svg.style.fill = NP_LOGO[k][0] || 'currentColor';
  return svg;
}

/** The sheet's select field: the app's dropdown in the shape of the Name field (np-field), with its
 *  list opening under it, as wide as the field. An option may be disabled, with a title saying why. */
function npSelect(label, value, options, pick) {
  const cur = options.find((o) => o.value === value) || { label: value };
  return h('button.dv-select.np-field', { type: 'button', 'aria-label': label, 'aria-haspopup': 'menu', 'aria-expanded': 'false', disabled: !!S.busy,
    onclick: (e) => {
      const field = e.currentTarget;
      menu(field, options.map((o) => ({ label: o.label, checked: o.value === value, disabled: o.disabled, title: o.title,
        run: () => {
          if (o.value === value) return field.focus();
          if (S.np) S.np.focus = label;
          pick(o.value);
        } })), true);
      const r = field.getBoundingClientRect(), m = menuOpen?.m;
      if (m) {
        m.style.minWidth = r.width + 'px';
        m.style.left = Math.max(8, Math.min(r.left, innerWidth - m.offsetWidth - 8)) + 'px';
      }
    } },
  h('span.dv-ellipsis', {}, cur.label), icon('chevron'));
}

function npForm(np) {
  const st = S.status;
  const t = npTemplate(np), meta = NP_TPL[np.tpl] || {}, block = npBlock(np);
  const set = (patch) => () => { Object.assign(np, patch); npDraw(); };
  const tile = (k, cls = '') => h('span.np-logo' + cls, { 'aria-hidden': 'true' }, npLogo(k));
  const list = np.templates ? [['php', 'PHP'], ['js', 'JavaScript · Node.js']].map(([group, title]) => [
    h('div.np-group', {}, title),
    NP_ORDER.map((k) => np.templates.find((x) => x.template === k)).filter((x) => x && (NP_TPL[x.template]?.group || 'php') === group).map((x) => {
      const why = npLimits(x).map(capital).join(' ');
      return h('button.np-item', { type: 'button', role: 'radio', 'aria-checked': String(np.tpl === x.template), title: why || null,
        onclick: () => { np.focus = 'item'; set({ tpl: x.template, kit: '', db: '', php: '', multisite: '', valkey: false })(); }, onkeydown: npArrow },
      tile(x.template), h('span.dv-grow.dv-ellipsis', {}, x.label), why ? h('span.np-flag', { 'aria-label': why }) : null);
    })]) : h('div.dv-sub.np-loading', {}, np.error ? '' : 'Loading the templates…');
  const phpOptions = [{ value: '', label: 'Default (' + st.default_php + ')' }]
    .concat(st.php.map((p) => ({ value: p.version, label: p.version })));
  const folders = np.parked.map((p) => ({ value: p, label: p + ' (parked)' }))
    .concat(np.parked.length ? [] : [{ value: 'sites', label: '~/Sites, made and parked' }],
      [{ value: 'other', label: np.other ? np.other : 'Another folder…' }]);
  const pickFolder = async (v) => {
    if (v === 'other') {
      const path = await invoke('choose_folder', { purpose: 'new' }).catch((e) => { toast(String(e), true); return null; });
      if (!path) return npDraw();
      np.other = path;
    }
    np.folder = v;
    npDraw();
  };
  // The template's options, each a labelled select in one row of equal columns.
  const opt = (label, about, field) => h('div', {}, h('div.np-label', {}, label, tip(about)), field);
  const kind = np.tpl === 'symfony' ? 'Kind' : 'Starter kit', noDbs = Object.entries(t?.no_dbs || {});
  const opts = t ? [
    meta.group !== 'js' && np.tpl !== 'static' ? opt('PHP', 'Default follows Devid’s default PHP. A version pins the site to it, as Isolate does.',
      npSelect('PHP version', np.php, phpOptions, (v) => { np.php = v; npDraw(); })) : null,
    t.kits.length ? opt(kind, np.tpl === 'symfony' ? 'The web app adds Twig, Doctrine, forms and Mailer (composer require webapp), without Docker files. The skeleton is the bare kernel, with no database layer.'
      : 'Laravel’s starter kits build with Vite+, which needs Node.js 22.18+, 24.11+ or 26+. They come from each kit’s main branch, as Laravel’s installer takes them.',
    npSelect(kind, np.kit, [{ value: '', label: np.tpl === 'symfony' ? 'Web app' : 'None' }].concat(t.kits.map((k) =>
      ({ value: k, label: capital(k) }))),
    (v) => { np.kit = v; if (v === 'skeleton') np.db = ''; npDraw(); })) : null,
    t.dbs.length + noDbs.length > 1 && npWebApp(np) ? opt('Database', (np.tpl === 'ghost' ? 'SQLite needs no server. For MySQL, Devid' : t.dbs.includes('sqlite') ? 'SQLite needs no server. For the others, Devid' : 'Devid')
      + ' makes an account and a database named after the project, writes them to ' + (NP_DB_FILE[np.tpl] || '.env')
      + (np.tpl === 'laravel' ? ' and migrates' : '') + '. A database that is off starts first.',
      npSelect('Database', np.db || t.dbs[0], t.dbs.map((d) => ({ value: d, label: d === 'sqlite' ? 'SQLite' : dbLabel(NP_DB[d]) || d }))
        .concat(noDbs.map(([d, why]) => ({ value: d, label: dbLabel(NP_DB[d]), disabled: true, title: t.label + ' ' + why + '.' }))),
        (v) => { np.db = v; npDraw(); })) : null,
    np.tpl === 'wordpress' ? opt('Sites', 'One site, or a network of sites with one install. In subfolders: name.test/shop. On subdomains: shop.name.test, which Devid serves with the site’s certificate.',
      npSelect('Sites', np.multisite, [{ value: '', label: 'One site' }, { value: 'subdir', label: 'In subfolders' },
        { value: 'subdomain', label: 'On subdomains' }], (v) => { np.multisite = v; npDraw(); })) : null,
  ].filter(Boolean) : [];
  return [
    h('div.np-head', {}, h('h2', { id: 'np-t' }, 'New project'),
      h('p.dv-sub', {}, 'Made with each framework’s own tool, then served at https://name.' + (st.tld || 'test') + '.')),
    h('div.np-body', {},
      h('div.np-list', { role: 'radiogroup', 'aria-label': 'Template' }, list),
      h('div.np-panel', {},
        t ? [
          h('div.np-tplhead', {}, tile(np.tpl, '.lg'), h('div', { style: 'min-width: 0' },
            h('div.dv-strong.np-tplname', {}, t.label), h('div.np-tool.dv-mono', {}, npTool(np)))),
          h('div.np-label', {}, h('label', { for: 'np-name' }, 'Name'),
            tip('Lowercase letters, digits and -, starting with a letter, at most 32. It names the folder, the site and, with - as _, its database and account.')),
          h('input.dv-input.np-field.dv-mono', { id: 'np-name', value: np.name, placeholder: 'shop', autocomplete: 'off', spellcheck: 'false',
            autocorrect: 'off', autocapitalize: 'off', writingsuggestions: 'false',
            'aria-describedby': 'np-name-h', 'aria-label': 'Name', 'data-focus': !np.drawn,
            oninput: (e) => { np.name = e.target.value.toLowerCase(); npSync(np); },
            onkeydown: (e) => { if (e.key === 'Enter') npCreate(np); } }),
          h('div.np-hint', { id: 'np-name-h' }),
          h('div.np-label', {}, 'Folder', tip(np.parked.length
            ? 'A parked folder, where the project is served by its folder’s name, or another folder you choose' + OS.inFiles + ', which Devid links.'
            : 'No folder is parked yet. Devid makes ~/Sites and parks it, unless you choose another folder' + OS.inFiles + ', which Devid links.')),
          np.parked.length ? npSelect('Folder', np.folder, folders, pickFolder)
            : h('button.dv-select.np-field', { type: 'button', 'aria-label': 'Folder', disabled: !!S.busy,
              onclick: () => { np.focus = 'Folder'; pickFolder('other'); } },
            h('span.dv-ellipsis', {}, np.folder === 'other' ? np.other : '~/Sites, made and parked'), icon('folder')),
          t.pms.length ? [h('div.np-label', { id: 'np-pm-l' }, 'Package manager',
            tip('Installs the packages and runs the dev server. Devid uses yours if you have it, else its own. The lockfile it writes tells Devid which one the project uses from then on.')),
          h('div.dv-seg', { role: 'group', 'aria-labelledby': 'np-pm-l' }, t.pms.map((pm) =>
            h('button', { type: 'button', 'aria-label': NP_PM[pm], 'aria-pressed': String(np.pm === pm), onclick: () => { np.focus = NP_PM[pm]; np.pm = pm; npDraw(); } }, NP_PM[pm])))] : null,
          opts.length ? h('div.np-opts', {}, opts) : null,
          t.valkey ? h('label.db-checkrow', {}, h('input.dv-check', { type: 'checkbox', checked: np.valkey, 'aria-label': VK_USE,
            onchange: (e) => {
              np.focus = VK_USE;
              np.valkey = e.target.checked;
              npDraw();
              // Its size, for what would be downloaded.
              if (npValkeyMissing(np)) loadDbAvailable().then(() => { if (S.np === np && np.stage === 'form') npDraw(); });
            } }), VK_USE,
          tip('Works like Redis. Devid writes its lines in .env, with names of the project’s own, so two projects never mix. Without it, Laravel keeps all three in the database.')) : null,
          h('div.np-facts', {}, npFacts(np).map((f) => {
            const warn = f[f.length - 1];
            return h('div.np-fact' + (warn ? '.is-warn' : ''), {}, icon(warn ? 'info' : 'check'), h('span.dv-grow', {}, f.slice(0, -1)));
          })),
          block ? h('div.np-note', { role: 'status' }, h('b', {}, 'Can’t make it here yet. '), capital(block)) : null,
        ] : null,
        np.error ? h('p.dv-error', { role: 'alert' }, np.error) : null)),
    h('div.np-foot', {},
      h('span.dv-sub.dv-grow.dv-ellipsis.dv-mono', {}, 'The tools’ output goes to ~/.devid/log/new-<name>.log'),
      h('button.dv-btn', { type: 'button', onclick: npClose }, 'Cancel'),
      h('button.dv-btn.primary', { id: 'np-create', type: 'button', onclick: () => npCreate(np) }, npGets(np).length || npValkeyMissing(np) ? 'Install and create' : 'Create project')),
  ];
}

/** ↑ ↓ in the template list pick the template above or below, as in a radio group. */
function npArrow(e) {
  if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
  e.preventDefault();
  const items = [...document.querySelectorAll('.np-item')];
  const at = (items.indexOf(e.currentTarget) + (e.key === 'ArrowDown' ? 1 : items.length - 1)) % items.length;
  items[at]?.click();
  document.querySelectorAll('.np-item')[at]?.focus();
}

/** Create: one job at a time in the daemon. What is missing comes first (`npGets`), or `fix`, which a failed
 *  job asked for. Its steps, its output and a download show while it runs; Hide leaves it running, and a
 *  toast says how it ended. */
async function npCreate(np, fix = null) {
  if (!(np.stage === 'form' || fix) || !np.templates) return;
  if (npNameIssue(np) || npBlock(np)) { npSync(np); $('np-name')?.focus(); return; }
  const t = npTemplate(np);
  const pre = [...npGets(np), fix].filter(Boolean).map((get) => ({ label: 'Installing ' + get.label, state: 'pending', get }));
  Object.assign(np, { stage: 'making', started: Date.now(), pre, fix: null, needs: null, steps: [], times: {}, log: '', logName: '', dl: null, error: '', engine: npEngine(np) });
  npDraw();
  let timer = 0;
  try {
    for (const step of pre) await npInstall(np, step);
    if (pre.length) Object.assign(np, npHere(await daemon({ cmd: 'new_templates' })));
    timer = setInterval(() => npPoll(np), 500);
    let parent = np.folder === 'other' ? np.other : np.folder;
    if (np.folder === 'sites') {
      parent = await invoke('sites_folder');
      await daemon({ cmd: 'park', path: parent });
    }
    np.path = parent + SEP + np.name;
    np.reply = await daemon({ cmd: 'new_project', template: np.tpl, name: np.name, path: np.path, php: np.php || null,
      db: np.db && np.db !== t.dbs[0] ? np.db : null, kit: np.kit || null, pm: t.pms.length ? np.pm : null,
      multisite: np.tpl === 'wordpress' && np.multisite ? np.multisite : null, valkey: npValkey(np) });
    np.stage = 'ready';
  } catch (e) {
    np.stage = 'failed';
    np.error = String(e);
  } finally {
    clearInterval(timer);
  }
  if (!pre.some((s) => s.state === 'failed')) await npPoll(np);
  if (np.stage === 'failed') np.fix = await npFix(np);
  refresh(true);
  if (S.np !== np) return;
  if (!np.hidden) return npDraw();
  if (np.stage === 'ready') {
    toast(np.reply.name + ' is ready', false, np.reply.url);
    S.np = null;
  } else {
    toast('Couldn’t make ' + np.name, true, 'New project… in the + menu shows what happened.');
    np.unseen = true;
  }
}

/** One of the installs before the job, with its download. */
async function npInstall(np, step) {
  const { tool, series } = step.get, time = np.times[step.label] = { start: Date.now() };
  step.state = 'running';
  np.dl = { got: 0, size: 0 };
  const show = () => { if (npLive(np)) npDraw(); };
  show();
  const stop = followNode(np.dl, tool === 'yarn' ? 'Corepack' : step.get.label, show);
  try {
    await daemon({ cmd: 'node_install', tool, series: series || null });
    step.state = 'done';
  } catch (e) {
    step.state = 'failed';
    throw e;
  } finally {
    stop();
    np.dl = null;
    time.end = Date.now();
  }
}

/** The form again, with what is here by now, after a failure that made nothing. */
async function npBack(np) {
  try { Object.assign(np, npHere(await daemon({ cmd: 'new_templates' }))); } catch { /* what was here before */ }
  Object.assign(np, { stage: 'form', error: '', focus: '' });
  if (S.np === np) npDraw();
}

/** What a failed job lacked, once Devid can install it: a Node.js that meets the framework's range, or the manager. */
async function npFix(np) {
  const { node, tool } = np.needs || {};
  if (!node && !tool) return null;
  try {
    const p = await daemon({ cmd: 'node_plan', tool: node ? 'node' : tool, range: node?.range || null });
    return { tool: node ? 'node' : tool, series: p.series, label: p.label === 'Corepack' ? 'Yarn' : p.label, size: ndMb(p.size) + ' MB' };
  } catch { return null; }
}

async function npPoll(np) {
  try {
    const p = (await daemon({ cmd: 'new_project_progress' })).progress;
    if (p && p.name === np.name) {
      np.needs = { node: p.needs_node, tool: p.needs_tool };
      const now = Date.now();
      for (const s of p.steps) {
        const t = np.times[s.label] || (np.times[s.label] = {});
        if (s.state !== 'pending' && !t.start) t.start = now;
        if ((s.state === 'done' || s.state === 'failed') && !t.end) t.end = now;
      }
      np.steps = p.steps;
      np.logName = fileName(p.log || '');
    }
    if (np.logName) {
      const r = await daemon({ cmd: 'log_read', name: np.logName, offset: null });
      // eslint-disable-next-line no-control-regex
      np.log = (r.text || '').split('\n').map((l) => l.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, '').trimEnd()).filter((l) => l.trim()).slice(-4).join('\n');
    }
    const running = np.steps.find((s) => s.state === 'running');
    np.dl = null;
    const eng = running?.label === NP_ACCOUNT_STEP ? np.engine : running?.label === NP_VALKEY_STEP ? 'valkey' : null;
    if (eng) {
      const d = (await daemon({ cmd: 'status' })).databases?.find((x) => x.engine === eng);
      np.dl = d?.download ? { ...d.download, label: d.label, series: d.series } : null;
    }
  } catch { /* the next tick asks again */ }
  if (npLive(np)) npDraw();
}

const npSecs = (np, label) => {
  const t = np.times[label];
  if (!t?.start || !t.end) return '';
  const s = (t.end - t.start) / 1000;
  return s < 1 ? '<1 s' : Math.round(s) + ' s';
};

/** The job's steps as the daemon reports them; failed: what went wrong, which says what stays. */
function npJob(np) {
  const failed = np.stage === 'failed';
  const label = (npTemplate(np)?.label || np.tpl) + (np.engine ? ' · ' + dbLabel(np.engine) : '');
  const waits = np.pre.some((s) => s.state !== 'done'), nothing = npNothing(np);
  const steps = [...np.pre, ...(np.steps.length ? np.steps : failed && waits ? [] : [{ label: 'Starting', state: waits ? 'pending' : 'running' }])];
  const elapsed = Math.round((Date.now() - (np.started || Date.now())) / 1000);
  const stepIcon = (s) => s.state === 'done' ? h('span.np-stepico.is-ok', {}, icon('check'))
    : s.state === 'running' ? h('span.np-stepico', {}, h('span.np-spin'))
      : s.state === 'failed' ? h('span.np-stepico.is-bad', {}, icon('info')) : h('span.np-stepico', {}, h('span.np-ring'));
  const dl = np.dl, pct = dl?.size ? Math.min(100, Math.round(100 * dl.got / dl.size)) : 0;
  const bar = (p, name) => h('div.np-dl', {}, h('progress.up-bar', { max: '100', value: p.pct, 'aria-label': 'Downloading ' + name }),
    h('div.up-meta', {}, h('span', {}, p.text), h('span', {}, dl.size ? p.pct + '%' : '')));
  const showLog = () => { const name = np.logName; S.np = failed ? null : S.np; npClose(); pickLog(name); go('logs'); };
  return [
    h('div.np-head', {}, h('div.np-done', {},
      failed ? h('span.np-badge.is-bad', { 'aria-hidden': 'true' }, icon('info')) : null,
      h('div.dv-grow', {}, h('h2', { id: 'np-t' }, failed ? 'Couldn’t make ' + np.name : 'Making ' + np.name + '…'),
        h('div.dv-sub', {}, label + (failed ? ' · stopped at the step marked below' : ''))),
      failed ? null : h('span.np-time', {}, elapsed + ' s'))),
    h('div.np-panel.np-jobpanel', {},
      h('ol.dv-card.np-steps', { 'aria-label': 'Steps' }, steps.map((s) => h('li.np-step.is-' + s.state, {},
        stepIcon(s),
        h('div.dv-grow', {}, h('div.np-steplabel', {}, s.label),
          s.state === 'running' && s.get && dl ? bar(ndPct(dl), s.get.label) : null,
          s.state === 'running' && [NP_ACCOUNT_STEP, NP_VALKEY_STEP].includes(s.label) && dl ? bar({ pct, text: (dl.size && dl.got >= dl.size ? 'Setting up ' : 'Downloading ') + dl.label
            + (dl.series ? ' ' + dl.series : '') + (dl.size ? ' · ' + humanSize(dl.got) + ' of ' + humanSize(dl.size) : '') }, dl.label) : null),
        h('span.np-time', {}, npSecs(np, s.label))))),
      h('div.np-sectionh', {}, h('span', { id: 'np-log-l' }, failed ? 'What went wrong' : 'Output'),
        np.logName ? h('button.dv-btn.ghost', { type: 'button', onclick: showLog }, 'Show log') : null),
      h('pre.np-log' + (failed ? '.is-err' : ''), { 'aria-labelledby': 'np-log-l' }, failed ? np.error : (np.log || 'Waiting for the first lines…')),
      failed && np.path && !nothing ? h('div.np-sectionh', {}, h('span', {}, 'The folder'),
        btn('Show in ' + OS.files, () => openTarget({ what: 'finder', path: np.path }))) : null),
    h('div.np-foot', {},
      h('span.dv-sub.dv-grow', {}, nothing ? 'Nothing was made yet.' : failed ? 'Devid keeps what the job made; the message above says what, and how to remove it.'
        : 'Devid keeps going if you hide this; Sites shows the project when it is ready.'),
      h('button.dv-btn' + (failed && !np.fix ? '.primary' : ''), { type: 'button', onclick: npClose, 'data-focus': !np.fix }, failed ? 'Close' : 'Hide'),
      nothing && !np.fix ? h('button.dv-btn', { type: 'button', onclick: () => npBack(np) }, 'Back to the form') : null,
      np.fix ? h('button.dv-btn.primary', { type: 'button', 'data-focus': true, onclick: () => npCreate(np, np.fix) },
        'Install ' + np.fix.label + ' and try again (' + np.fix.size + ')') : null),
  ];
}

/** What `new_project` made: the site, its folder, and what Devid set up. */
function npReady(np) {
  const r = np.reply, acc = r.account, tld = S.status?.tld || 'test';
  const vite = (r.commands || []).find((c) => c.name === 'vite');
  const run = (r.commands || []).find((c) => c.name === 'dev')?.run || 'npm run dev', dev = /^\S+ run \S+/.exec(run)?.[0] || run;
  const ghost = r.template === 'ghost';
  const node = r.node?.by === 'Devid' ? 'Devid’s Node.js ' + ndMajor(r.node.version) : 'your Node.js' + (r.node?.by ? ' from ' + r.node.by : '');
  const startVite = () => daemon({ cmd: 'command_start', site: r.name, cwd: '/', name: 'vite' })
    .then(() => toast('Started vite', false, 'With APP_URL=https://' + r.name + '.' + tld + ', Vite serves HTTPS with the site’s certificate.'),
      (e) => toast(String(e), true));
  const done = () => { S.np = null; closeDialog(); refresh(true); };
  const serves = r.port ? 'Node, through the proxy' : r.template === 'static' ? 'Static files' : 'PHP ' + r.php + (np.php ? ', pinned to this site' : ', Devid’s default');
  return [
    h('div.np-head', {}, h('div.np-done', {}, h('span.np-badge', { 'aria-hidden': 'true' }, icon('check')),
      h('div.dv-grow', {}, h('h2', { id: 'np-t' }, r.name + ' is ready'), h('div.np-url.dv-mono.dv-select-text', {}, r.url)))),
    h('div.np-panel', {},
      card(
        row(h('span.np-k', {}, 'Folder'), h('span.dv-grow.dv-mono.dv-ellipsis.dv-select-text', { title: r.path }, r.path),
          btn('Show in ' + OS.files, () => openTarget({ what: 'finder', path: r.path })), btn('Open in ' + OS.inTerm, () => openTarget({ what: 'terminal', path: r.path }))),
        row(h('span.np-k', {}, 'Serves'), h('span.dv-grow', {}, serves)),
        r.port ? row(h('span.np-k', {}, ghost ? 'Command' : 'Dev server'), h('span.dv-grow', {}, h('span.dv-mono', {}, dev), ' on port ' + r.port,
          tip('The site’s first visit starts it, and it stops after 10 minutes without use' + (ghost ? ', so a scheduled post waits for the next visit' : '') + '. It runs with ' + node + '.'))) : null,
        ghost ? row(h('span.np-k', {}, 'Admin'), h('span.dv-grow.dv-ellipsis', {}, h('span.dv-mono', {}, r.url + '/ghost'),
          tip('Ghost asks for your name, email address and a password on the first visit.')),
        btn('Make your account', () => openTarget({ what: 'site', name: r.name, path: '/ghost/' }))) : null,
        r.valkey ? row(h('span.np-k', {}, 'Valkey'), h('span.dv-grow', {}, 'Cache, queue and sessions',
          tip('Jobs wait until a worker runs: php artisan queue:work in the project, or as a command on the site’s page.')),
        btn('Browse', () => { S.np = null; closeDialog(); vkOpen(r.name); })) : null,
        vite ? row(h('span.np-k', {}, 'Command'), h('span.dv-grow', {}, h('span.dv-mono', {}, 'vite'), ' · ', h('span.dv-mono', {}, vite.run),
          tip('Saved for the site, for hot reload while you work. Started from Devid, Vite serves HTTPS with the site’s certificate.')),
        btn('Start', startVite)) : null),
      acc ? [h('div.np-sectionh', {}, h('span', {}, 'Database')),
        card(row(h('span.np-k', {}, acc.label), h('span.dv-grow', {}, 'Account ', h('span.dv-mono', {}, acc.name), ' with its database',
          tip('Its password is in ' + (NP_DB_FILE[r.template] || '.env') + ', and Devid keeps it: Databases lists the account with the others.')),
        btn('Copy password', () => copyDb(acc.engine, acc.name, true)),
        r.template === 'laravel' ? btn('Copy .env', () => copyDb(acc.engine, acc.name, false))
          : btn('Show in Databases', () => { S.np = null; closeDialog(); S.db.eng = acc.engine; go('databases'); })))] : null,
      r.admin ? [h('div.np-sectionh', {}, h('span', {}, 'Sign in to WordPress',
        tip('Devid does not keep this password. wp user update ' + r.admin.user + ' --user_pass=… sets a new one, and a lost-password email reaches Mail.')),
      h('span.dv-chip.warn', {}, 'Shown once')),
      card(row(h('span.np-k', {}, 'User'), h('span.dv-grow.dv-mono.dv-select-text', {}, r.admin.user)),
        row(h('span.np-k', {}, 'Password'), h('code.dv-grow.np-secret', {}, r.admin.password),
          btn('Copy', () => invoke('copy_text', { text: r.admin.password, what: 'the admin password' })
            .then((m) => { np.kept = true; toast(m, false, 'Keep it somewhere safe: Devid does not keep it.'); }, (e) => toast(String(e), true)))),
        row(h('span.np-k', {}, 'Dashboard'), h('span.dv-grow.dv-mono.dv-ellipsis', {}, r.url + '/wp-admin'),
          btn('Open', () => openTarget({ what: 'site', name: r.name, path: '/wp-admin/' }))),
        np.multisite ? row(h('span.np-k', {}, 'Network'), h('span.dv-grow', {}, h('span.dv-mono', {}, 'wp site create --slug=shop'),
          ' adds a site', tip(np.multisite === 'subdomain' ? 'At shop.' + r.url.replace('https://', '') + ', with the same certificate.' : 'At ' + r.url + '/shop.'))) : null)] : null),
    h('div.np-foot', {},
      h('span.dv-sub.dv-grow.dv-ellipsis.dv-mono', {}, 'Log: ' + r.log),
      h('button.dv-btn', { type: 'button', onclick: done }, 'Done'),
      h('button.dv-btn.primary', { type: 'button', 'data-focus': true, onclick: () => { openTarget({ what: 'site', name: r.name }); done(); } }, 'Open in browser')),
  ];
}

function sitesPage(d) {
  const st = S.status;
  const installed = st.php.map((p) => p.version);
  const ignored = d.ignored || [];
  const inside = (list, folder) => list.filter((x) => !x.linked && inFolder(x.path, folder)).length;
  const out = [];
  if (st.server_status === 'stopped')
    out.push(h('div.dv-banner.warn', { role: 'status' }, h('span.dv-dot.warn'),
      text(h('span.dv-strong', {}, 'Devid is stopped'), 'Your sites are not being served right now.'), btn('Start all', startAll, 'primary')));

  out.push(h('div.dv-head', {},
    h('div', {}, h('h2.dv-h2', {}, 'Parked folders ', h('span.dv-light', {}, '(' + d.parked.length + ')')),
      h('div.dv-sub', {}, 'Every folder inside a parked folder is served automatically at ', h('b', {}, 'folder-name'), '.' + st.tld)),
    btn([icon('plus'), 'Add folder'], parkFolder)));
  out.push(d.parked.length ? card(d.parked.map((folder) => {
    const n = inside(d.sites, folder);
    const removed = inside(ignored, folder);
    return row(h('span.dv-avatar.folder', {}, icon('folder')),
      text(h('span.dv-mono', {}, folder), (n ? plural(n, 'site') + ' served from here' : 'No sites yet') + (removed ? ' · ' + removed + ' removed' : '')),
      moreBtn('Actions for ' + folder, () => [
        { header: folder },
        { label: 'Show in ' + OS.files, run: () => openTarget({ what: 'finder', path: folder }) },
        { label: 'Open folder in ' + OS.inTerm, run: () => openTarget({ what: 'terminal', path: folder }) },
        '-',
        { label: 'Remove parked folder…', danger: true, run: async () => {
          const msg = (n ? plural(n, 'site') + ' inside it stop being served.' : 'No sites inside it are served right now.') + ' The folder and your files are not touched.';
          if (await ask('Remove ' + folder + '?', msg, 'Remove', true))
            act('Removing…', () => daemon({ cmd: 'unpark', path: folder }), 'Unparked ' + folder);
        } },
      ]));
  })) : card(h('div.dv-empty', {}, h('div.dv-strong', {}, 'No parked folders'),
    h('div.dv-sub', {}, 'Add a folder like ~/Projects and every project inside is served automatically.'))));

  // Removed parked sites (D-029) sit behind the filter on the Sites line, in the same table.
  const removed = S.siteFilter === 'removed';
  out.push(h('div.dv-head', {}, h('h2.dv-h2', {}, 'Sites'),
    dropdown('Show sites', removed ? 'removed' : 'served',
      [{ value: 'served', label: 'Served', kbd: String(d.sites.length) }, { value: 'removed', label: 'Removed', kbd: String(ignored.length) }],
      (v) => { S.siteFilter = v; renderPage(); }, (removed ? 'Removed (' + ignored.length + ')' : 'Served (' + d.sites.length + ')'))));
  const rows = removed ? ignored.map(removedRow) : d.sites.map((s) => siteRow(s, installed, d.parked));
  out.push(h('div.st-grid.st-cols', { 'aria-hidden': 'true' }, h('span'), h('span', {}, 'Site'), h('span', {}, 'Serves'), h('span', {}, 'Processes'), h('span')));
  out.push(h('div.dv-card', { role: 'list' }, rows.length ? rows : h('div.dv-empty', {},
    h('div.dv-strong', {}, removed ? 'No removed sites' : 'No sites yet'),
    h('div.dv-sub', {}, removed ? 'Sites you remove from a parked folder show up here, so you can serve them again.' : 'Park a folder, or add a site with the + button: a new project or a folder you have.'))));
  out.push(h('p.dv-sub.dv-note', {}, removed ? 'Removed sites are not served. Their folders are not touched.'
    : 'PHP sites pick their version; a change reloads only that site. Node sites are proxied to the port their dev server listens on.'));
  return out;
}

/** One line of the Sites table: the site, how it is served, its processes, then its menu and details. */
function siteRow(s, installed, parked) {
  const st = S.status;
  const host = siteHost(s);
  const running = (s.commands || []).filter((c) => c.state === 'running').length;
  const open = () => openTarget({ what: 'site', name: s.name });
  const versions = installed.includes(s.php) ? installed : [...installed, s.php];
  // The default version means following the default again; another one isolates the site.
  const usePhp = (version) => version === st.default_php
    ? act('Switching ' + s.name + '…', () => daemon({ cmd: 'unisolate', site: s.name, cwd: '/' }), host + ' uses the default PHP again')
    : act('Switching ' + s.name + '…', () => daemon({ cmd: 'isolate', version, site: s.name, cwd: '/' }), host + ' now uses PHP ' + version);
  const php = h('button.dv-select', { type: 'button', 'aria-label': 'PHP version for ' + host + ': ' + s.php, 'aria-haspopup': 'menu', 'aria-expanded': 'false', disabled: !!S.busy,
    onclick: (e) => menu(e.currentTarget, versions.map((v) => ({ label: 'PHP ' + v, kbd: v === st.default_php ? 'default' : '', checked: v === s.php,
      run: () => { if (v !== s.php || (v === st.default_php && s.isolated)) usePhp(v); } })), true) },
  h('span', {}, 'PHP ' + s.php), icon('chevron'));
  return h('div.st-grid.st-row', { role: 'listitem' },
    h('span.dv-avatar', { 'aria-hidden': 'true' }, s.name.charAt(0).toUpperCase()),
    h('div.st-site', {},
      h('div.dv-line', {},
        h('button.dv-host', { type: 'button', title: 'Open ' + s.url, onclick: open }, host),
        h('span.dv-chip.muted', {}, s.preset_label),
        s.mode === 'php' && s.isolated ? h('span.dv-chip.accent', { title: 'This site uses its own PHP version' }, 'Isolated') : null,
        s.mode !== 'php' || s.php_installed ? null : h('span.dv-chip.warn', {}, 'PHP ' + s.php + ' not installed'),
        s.share?.url ? h('span.dv-chip.accent', { title: 'Shared at ' + s.share.url }, 'Shared') : null,
        onDemandChip(s)),
      h('div.dv-sub.st-path', { title: s.path }, h('span.dv-mono.dv-ellipsis', {}, s.path), s.linked ? h('span.dv-nowrap', {}, ' · Linked') : null)),
    h('div.st-serve', {}, s.mode === 'php' ? php : h('span.st-label', {}, s.mode === 'proxy' ? ['Proxy ', h('span.dv-mono', {}, ':' + s.upstream)] : 'Static')),
    h('div.st-proc', {},
      running ? h('span.st-run', {}, h('i', { 'aria-hidden': 'true' }), running + ' running')
        : h('span.dv-sub', {}, s.on_demand?.state === 'sleeping' ? 'Sleeping' : 'Not running'),
      s.port ? h('span.dv-sub.dv-mono' + (s.port_busy ? '.st-busy' : ''), { title: s.port_busy ? 'Port ' + s.port + ' is in use by ' + s.port_busy
        : 'Also served on http://127.0.0.1:' + s.port }, 'on :' + s.port + (s.port_busy ? ' · busy' : '')) : null),
    h('div.st-acts', {},
      moreBtn('More actions for ' + host, () => [
        { header: host },
        { label: 'Open in browser', run: open },
        { label: 'Copy URL', run: () => act('Copying…', () => invoke('copy_url', { name: s.name }), (m) => m) },
        { label: 'Open folder in ' + OS.inTerm, run: () => openTarget({ what: 'terminal', path: s.path }) },
        { label: 'Details', run: () => openSite(s.name) },
        '-',
        s.linked ? { label: 'Unlink…', danger: true, run: async () => {
          if (await ask('Unlink ' + host + '?', 'The folder itself is not touched.', 'Unlink', true))
            act('Unlinking…', () => daemon({ cmd: 'unlink', name: s.name }), 'Unlinked ' + s.name);
        } } : { label: 'Remove site…', danger: true, run: async () => {
          const folder = parked.find((f) => inFolder(s.path, f)) || '';
          if (await ask('Remove ' + host + '?', 'Devid stops serving it and ignores ' + s.path + ' inside ' + folder + '; the folder itself is not touched.', 'Remove', true))
            act('Removing…', () => daemon({ cmd: 'ignore', site: s.name }), (r) => 'Removed ' + host + '; find it under Removed to serve it again');
        } },
      ]),
      h('button.dv-btn.ghost.icon', { type: 'button', title: 'Details', 'aria-label': 'Details for ' + host, onclick: () => openSite(s.name) }, icon('next'))));
}

function removedRow(i) {
  const host = i.name + '.' + S.status.tld;
  return h('div.st-grid.st-row', { role: 'listitem' },
    h('span.dv-avatar', { 'aria-hidden': 'true' }, i.name.charAt(0).toUpperCase()),
    h('div.st-site', {}, h('div', {}, host), h('div.dv-sub.dv-ellipsis', { title: i.path }, h('span.dv-mono', {}, i.path))),
    h('div.st-serve', {}, h('span.dv-sub', {}, 'Not served')), h('span'),
    h('div.st-acts', {}, moreBtn('More actions for ' + host, () => [
      { header: host },
      { label: 'Open folder in ' + OS.inTerm, run: () => openTarget({ what: 'terminal', path: i.path }) },
      { label: 'Serve again', run: () => act('Restoring…', () => daemon({ cmd: 'unignore', site: i.name }), 'Serving ' + host + ' again') },
    ])));
}

/** The status card's ⋯: the sites, Start/Stop, the default PHP, Settings and Quit, beside the card. */
async function quickMenu(anchor) {
  const st = S.status;
  let sites = [];
  try { sites = (await daemon({ cmd: 'sites' })).sites; } catch (e) { toast(String(e), true); }
  const running = st.server_status === 'running';
  menu(anchor, [
    { header: running ? st.server + ' · PHP ' + st.default_php + ' · Running' : 'Devid is stopped', dot: running ? 'ok' : 'warn' },
    sites.length && '-',
    sites.length && { header: 'Sites' },
    ...sites.map((s) => ({ label: siteHost(s), kbd: s.mode === 'php' ? 'PHP ' + s.php : s.mode === 'proxy' ? ':' + s.upstream : 'Static',
      run: () => openTarget({ what: 'site', name: s.name }) })),
    ...mailMenu(st.mail),
    ...dbMenu(st.databases),
    '-',
    ...(running ? [{ label: 'Stop all', run: stopAll }, { label: 'Restart ' + st.server, run: () => restart(st.server) }] : [{ label: 'Start all', run: startAll }]),
    '-',
    { header: 'Default PHP' },
    { row: st.php.map((p) => ({ label: p.version, checked: p.version === st.default_php,
      run: () => { if (p.version !== st.default_php) act('Switching…', () => daemon({ cmd: 'php_use', version: p.version }), 'PHP ' + p.version + ' is now the default'); } })),
    label: 'Default PHP' },
    '-',
    { label: 'Settings…', run: () => go('settings') },
    { label: 'Quit Devid', run: () => invoke('quit') },
  ], false, anchor.closest('.dv-statuscard'));
}

// ---------- Mail (Phase 9, D-049, D-051): Devid runs Mailpit; this page is its inbox ----------

const MAIL_STATES = { running: ['Running', 'ok'], starting: ['Starting', 'muted'], paused: ['Stopped', 'warn'],
  stopped: ['Stopped', 'warn'], failed: ['Failed', 'bad'] };
const mailSet = (label, fields, done) => act(label, () => daemon({ cmd: 'mail_set', ...fields }), done);
const openInbox = () => go('mail');
/** Mailpit's own page in the browser, or one message there. */
const openMailpit = (id) => openTarget({ what: 'inbox', id: id || null });
const sendTestMail = () => act('Sending…', () => daemon({ cmd: 'mail_test' }), 'Test email sent to test@example.com', 'mail-test');
const copyMailEnv = () => invoke('copy_mail_env').then((m) => toast(m), (e) => toast(String(e), true));
/** A quick inbox request: no busy state, a toast if it fails, then the list again. */
const mailDo = (req, done) => daemon(req).then(() => { if (done) toast(done); return refresh(true); }, (e) => toast(String(e), true));
/** The inbox shows while Mail runs, unless its settings are open. */
const inboxShown = () => S.status?.mail?.state === 'running' && !S.mailSettings;

function mailSub() {
  const m = S.status?.mail;
  if (!inboxShown()) return 'Catches the email your apps send. Nothing leaves ' + OS.here + '.';
  return 'SMTP 127.0.0.1:' + m.port + ' · ' + (m.total ? plural(m.total, 'message') : 'no mail yet');
}

/** Mail's state is in `status`; while the inbox shows, the list too (newest first, at most 200). */
async function loadMail() {
  const m = S.status.mail;
  if (!m || !inboxShown()) return { m };
  const I = S.inbox;
  const q = I.q.trim();
  const unread = I.filter === 'unread';
  let list;
  try { list = await daemon({ cmd: 'mail_list', query: q, unread, limit: 200 }); } catch { return { m }; } // starting, or not answering: the next poll asks again
  if (q !== I.q.trim() || unread !== (I.filter === 'unread')) return S.data.mail; // a newer search is on its way
  if (unread && I.stay && !list.messages.some((x) => x.id === I.stay.id)) {
    const at = list.messages.findIndex((x) => new Date(x.created) < new Date(I.stay.created));
    list.messages.splice(at < 0 ? list.messages.length : at, 0, I.stay);
  }
  return { m, list };
}

function mailRender(d) {
  const m = d.m;
  if (!m) return h('div.dv-empty.dv-sub', {}, 'This daemon has no Mail yet; update Devid.');
  if (S.mailDl || !m.enabled || m.state === 'not installed') return mailOff(m);
  if (inboxShown()) return !d.list ? h('div.dv-empty.dv-sub', {}, 'Waiting for Mailpit…') : d.list.total ? mailInbox(d.list) : mailEmpty(m);
  return mailSetup(m);
}

function showMailSettings(on) {
  S.mailSettings = on;
  closeMenu();
  $('page').parentElement.scrollTop = 0;
  renderChrome();
  $('page').replaceChildren();
  refresh(true);
}

/** The first time, `mail_set` waits for Mailpit's download; `status` shows how far it is meanwhile. */
async function turnOnMail() {
  if (S.busy) return;
  const first = !S.status?.mail?.installed;
  if (first) S.mailDl = { got: 0, size: 0 };
  const timer = first && setInterval(async () => {
    try { S.mailDl = (await daemon({ cmd: 'status' })).mail?.download || S.mailDl; renderPage(); } catch { /* the next tick asks again */ }
  }, 500);
  try {
    await act('Turning Mail on…', () => daemon({ cmd: 'mail_set', enabled: true }), (r) => 'Mail is on · SMTP on 127.0.0.1:' + r.mail.port, 'mail-on');
  } finally {
    clearInterval(timer);
    S.mailDl = null;
    renderPage();
  }
}

async function clearMail(m) {
  if (await ask('Delete all ' + plural(m.total, 'message') + '?', 'They are deleted from ' + S.status.home + SEP + 'mail. This can\'t be undone.', 'Delete', true))
    act('Deleting…', () => daemon({ cmd: 'mail_clear' }), () => {
      Object.assign(S.inbox, { cur: null, msg: null, extra: null, stay: null });
      return 'Deleted all mail';
    });
}

function applyMailPort(value, current) {
  const port = Number(value);
  if (port === current) { S.mailPort = null; return; }
  if (!/^\d{1,5}$/.test(value) || port < 1024 || port > 65534) {
    toast('Use a port from 1024 to 65534; the inbox takes the next one', true);
    S.mailPort = null;
    renderPage();
    return;
  }
  S.mailPort = null;
  mailSet('Changing the port…', { port }, 'SMTP port is now ' + port + '; set MAIL_PORT=' + port + ' in your apps\' .env');
}

/** The window's quick menu: what the menu-bar icon shows for Mail. */
function mailMenu(m) {
  if (!m) return [];
  if (m.state === 'running') return ['-', { header: 'Mail' + (m.unread ? ' · ' + m.unread + ' new' : '') },
    { label: 'Open inbox', run: openInbox }, { label: 'Send test email', run: sendTestMail }];
  if (m.enabled) return ['-', { header: 'Mail · Stopped' }, { label: 'Mail…', run: openInbox }];
  return ['-', { label: 'Turn on Mail…', run: openInbox }];
}

function mailTools() {
  const m = S.status?.mail;
  if (m?.state !== 'running') return [];
  const test = busyBtn('mail-test', 'Send test email', sendTestMail);
  if (S.mailSettings) return [test];
  return [test, moreBtn('More mail actions', () => [
    { label: 'Mark all as read', disabled: !m.unread, run: () => mailDo({ cmd: 'mail_read', ids: [], read: true }, 'Marked all mail as read') },
    { label: 'Open inbox in Mailpit', kbd: '↗', run: () => openMailpit() },
    { label: 'Mail settings…', run: () => showMailSettings(true) },
    '-',
    { label: 'Delete all…', danger: true, disabled: !m.total, run: () => clearMail(m) },
  ])];
}

// The inbox, as on the canvas boards "Mail · Inbox" and "Mail · Inbox, empty": the messages on the
// left, the open one on the right. Its email HTML shows in a sandboxed frame from the app's
// `mailview:` scheme, without scripts (mailview.rs). On Windows that scheme has an http address.

const MAILVIEW = WIN ? 'http://mailview.localhost/' : 'mailview://localhost/';

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const pad2 = (n) => String(n).padStart(2, '0');
const sameDay = (a, b) => a.toDateString() === b.toDateString();
const yesterday = () => new Date(Date.now() - 86400000);
/** 14:05 today, "Yesterday", else "3 Nov" (with the year when it is another one). */
function listTime(t) {
  const d = new Date(t);
  if (isNaN(d)) return '';
  if (sameDay(d, new Date())) return pad2(d.getHours()) + ':' + pad2(d.getMinutes());
  if (sameDay(d, yesterday())) return 'Yesterday';
  return d.getDate() + ' ' + MONTHS[d.getMonth()] + (d.getFullYear() === new Date().getFullYear() ? '' : ' ' + d.getFullYear());
}
function longTime(t) {
  const d = new Date(t);
  if (isNaN(d)) return '';
  const hm = pad2(d.getHours()) + ':' + pad2(d.getMinutes());
  if (sameDay(d, new Date())) return 'Today at ' + hm;
  if (sameDay(d, yesterday())) return 'Yesterday at ' + hm;
  return d.getDate() + ' ' + MONTHS[d.getMonth()] + ' ' + d.getFullYear() + ' at ' + hm;
}
const person = (p) => (p.name ? p.name + ' <' + p.address + '>' : p.address);
/** The open message's part of the page; a change redraws it, anything else only the list. */
const mailViewKey = () => JSON.stringify([S.inbox.cur, S.inbox.tab, !!S.inbox.msg, !!S.inbox.extra]);

function mailInbox(list) {
  const I = S.inbox;
  return h('div.mx-body', {},
    h('div.mx-list', {},
      h('div.mx-lhead', {},
        h('label.dv-search.dv-grow', {}, icon('search'), h('input.dv-input', { type: 'search', placeholder: 'Search mail', 'aria-label': 'Search mail',
          value: I.q, spellcheck: 'false', autocomplete: 'off', oninput: (e) => searchMail(e.target.value) })),
        h('div.dv-seg', { role: 'group', 'aria-label': 'Show' }, [['all', 'All'], ['unread', 'Unread']].map(([k, label]) =>
          h('button', { type: 'button', 'data-filter': k, 'aria-pressed': String(I.filter === k), onclick: () => filterMail(k) }, label)))),
      h('div.mx-items', { id: 'mx-items', role: 'listbox', 'aria-label': 'Messages', onkeydown: listKey }, mailItems(list))),
    mailView(list.messages.find((x) => x.id === I.cur)));
}

function mailItems(list) {
  const I = S.inbox;
  const q = I.q.trim();
  if (!list.messages.length) return [h('div.mx-none.dv-sub', {}, q ? 'No mail matches “' + q + '”.' : 'No unread mail.')];
  // One stop for Tab; the arrow keys move from there (listKey).
  const stop = list.messages.some((x) => x.id === I.cur) ? I.cur : list.messages[0].id;
  return list.messages.map((x) => {
    const from = x.from || '(no sender)';
    const subject = x.subject || '(no subject)';
    const to = x.to.join(', ');
    const when = listTime(x.created);
    return h('button.mx-item' + (x.read ? '' : '.is-unread') + (x.id === I.cur ? '.is-active' : ''), { type: 'button', role: 'option',
      'aria-selected': String(x.id === I.cur), tabindex: x.id === stop ? '0' : '-1', 'data-id': x.id,
      'aria-label': (x.read ? '' : 'Unread. ') + from + ': ' + subject + ', to ' + to + ', ' + when + (x.attachments ? ', with attachment' : ''),
      onclick: () => pickMail(x.id) },
    h('span.mx-udot', { 'aria-hidden': 'true' }), h('span.mx-from.dv-ellipsis', {}, from), h('span.mx-time', {}, when),
    h('span.mx-subj.dv-ellipsis', {}, subject),
    h('span.mx-to', {}, h('span.dv-ellipsis', {}, 'To ' + to), x.attachments ? icon('clip') : null));
  });
}

function mailView(item) {
  const I = S.inbox;
  const view = (...kids) => h('div.mx-view', { id: 'mx-view', 'data-key': mailViewKey() }, kids);
  if (!I.cur) return view(h('div.mx-pick.dv-sub', {}, 'Select a message to read it.'));
  const id = I.cur; // the buttons act on the message they show, even if a redraw waits
  const msg = I.msg?.error ? null : I.msg;
  const meta = (k, v) => h('div.mx-mrow', {}, h('span.k', {}, k), h('span.v', {}, v));
  return view(
    h('div.mx-head', {},
      h('div.mx-headtop', {},
        h('h2.mx-subject', {}, (msg || item)?.subject || '(no subject)'),
        h('div.mx-acts', {},
          h('button.dv-btn', { type: 'button', id: 'mx-read', onclick: () => toggleRead(id) }, item && !item.read ? 'Mark as read' : 'Mark as unread'),
          h('button.dv-btn.icon', { type: 'button', 'aria-label': 'Delete this message', title: 'Delete', onclick: () => deleteMail(id) }, icon('trash')))),
      msg ? h('div.mx-meta', {},
        meta('From', person(msg.from)),
        meta('To', msg.to.map(person).join(', ') || '—'),
        msg.cc.length ? meta('Cc', msg.cc.map(person).join(', ')) : null,
        meta('Date', [longTime(msg.date), humanSize(msg.size)].filter(Boolean).join(' · '))) : null),
    h('div.mx-bar', {},
      h('div.dv-seg', { role: 'group', 'aria-label': 'View' }, [['preview', 'Preview'], ['text', 'Text'], ['headers', 'Headers'], ['raw', 'Raw']].map(([k, label]) =>
        h('button', { type: 'button', 'aria-pressed': String(I.tab === k), onclick: () => pickTab(k) }, label))),
      h('span.dv-grow'),
      h('button.dv-btn.ghost', { type: 'button', onclick: () => openMailpit(id) }, 'Open in Mailpit', icon('open'))),
    mailContent(),
    // Below the message, always in view: the email itself scrolls in its frame.
    msg?.attachments.length ? h('div.mx-atts', { role: 'group', 'aria-label': plural(msg.attachments.length, 'attachment') },
      msg.attachments.map((a) => h('div.mx-att', {}, icon('file'),
        h('span.dv-strong.dv-ellipsis', {}, a.name || 'attachment'), h('span.dv-sub', {}, humanSize(a.size)),
        h('button.dv-btn.ghost.icon', { type: 'button', 'aria-label': 'Save ' + (a.name || 'the attachment') + ' to Downloads', title: 'Save to Downloads',
          onclick: () => saveAttachment(id, a) }, icon('download'))))) : null);
}

function mailContent() {
  const I = S.inbox;
  const msg = I.msg;
  const box = (...kids) => h('div.mx-content', {}, kids);
  if (!msg) return box();
  if (msg.error) return box(h('div.dv-error', { role: 'alert' }, msg.error));
  if (I.tab === 'preview') {
    // sandbox before src: the frame never runs the email's scripts, nor gets the app's origin.
    if (msg.html) return h('div.mx-content.is-frame', {}, h('iframe.mx-frame', { sandbox: 'allow-popups', title: 'Email preview',
      src: MAILVIEW + encodeURIComponent(msg.id) }));
    return box(h('div.mx-plaintext', { role: 'document', 'aria-label': 'Email preview' }, msg.text || 'This message is empty.'));
  }
  if (I.tab === 'text') return box(h('pre.mx-pre', {}, msg.text || 'This message has no text part.'));
  const x = I.extra;
  if (!x) return box();
  if (x.error) return box(h('div.dv-error', { role: 'alert' }, x.error));
  if (I.tab === 'headers') return box(Object.entries(x.headers).flatMap(([k, values]) =>
    values.map((v) => h('div.mx-hrow', {}, h('div.k', {}, k), h('div.v', {}, v)))));
  return box(h('pre.mx-pre.raw', {}, x.raw), x.cut ? h('p.dv-sub', {}, 'The source is cut at 512 KB here. Open it in Mailpit to see all of it.') : null);
}

/** No mail yet: how to send some. */
function mailEmpty(m) {
  return h('div.mx-empty', {}, h('div.mx-empty-in', {},
    h('span.ml-tile', { 'aria-hidden': 'true' }, icon('mail')),
    h('h2', {}, 'No mail yet'),
    h('p', {}, 'Send mail from your app to Devid’s SMTP server. Each message shows up here at once.'),
    h('div.mx-codebox', {}, h('pre.dv-pre.ml-code', { 'aria-label': '.env lines for Laravel' },
      'MAIL_MAILER=smtp\nMAIL_HOST=127.0.0.1\nMAIL_PORT=' + m.port), btn('Copy', copyMailEnv, 'ml-copy')),
    h('div.mx-empty-btns', {}, busyBtn('mail-test', 'Send test email', sendTestMail, 'primary'), btn('Mail settings', () => showMailSettings(true)))));
}

/** A redraw while the open message stays: only the list changes, so its frame does not reload. */
function mailPatch(d) {
  const box = $('mx-items');
  if (!box || !inboxShown() || !d.list?.total || $('mx-view')?.dataset.key !== mailViewKey()) return false;
  const focused = box.contains(document.activeElement) && document.activeElement.dataset.id;
  const top = box.scrollTop;
  box.replaceChildren(...mailItems(d.list));
  box.scrollTop = top;
  if (focused) box.querySelector('[data-id="' + CSS.escape(focused) + '"]')?.focus({ preventScroll: true });
  for (const b of document.querySelectorAll('[data-filter]')) b.setAttribute('aria-pressed', String(b.dataset.filter === S.inbox.filter));
  const item = d.list.messages.find((x) => x.id === S.inbox.cur);
  if (item && $('mx-read')) $('mx-read').textContent = item.read ? 'Mark as unread' : 'Mark as read';
  return true;
}

const focusItem = (yes) => { if (yes) $('mx-items')?.querySelector('.is-active')?.focus(); };
/** A redraw waits while the search field has focus (renderPage); picking something else ends that. */
const leaveSearch = () => { if (document.activeElement?.closest('.mx-lhead')) document.activeElement.blur(); };

/** Opens a message; Mailpit marks it read. */
async function pickMail(id, focus = false) {
  const I = S.inbox;
  if (I.cur === id) return focusItem(focus);
  leaveSearch();
  const item = S.data.mail?.list?.messages.find((x) => x.id === id);
  Object.assign(I, { cur: id, msg: null, extra: null, stay: I.filter === 'unread' && item ? { ...item, read: true } : null });
  renderPage();
  focusItem(focus);
  let msg;
  try { msg = (await daemon({ cmd: 'mail_message', id })).message; } catch (e) { msg = { error: String(e) }; }
  if (I.cur !== id) return;
  I.msg = msg;
  if (I.tab === 'headers' || I.tab === 'raw') await loadExtra();
  renderPage();
  focusItem(focus);
  refresh(true); // its unread dot and the counts, now rather than at the next poll
}

async function pickTab(tab) {
  const I = S.inbox;
  if (I.tab === tab) return;
  leaveSearch();
  I.tab = tab;
  I.extra = null;
  renderPage();
  if ((tab === 'headers' || tab === 'raw') && I.msg && !I.msg.error) { await loadExtra(); renderPage(); }
}

async function loadExtra() {
  const I = S.inbox;
  const { cur, tab } = I;
  let x;
  try { x = await daemon({ cmd: tab === 'headers' ? 'mail_headers' : 'mail_raw', id: cur }); } catch (e) { x = { error: String(e) }; }
  if (I.cur === cur && I.tab === tab) I.extra = x;
}

function toggleRead(id) {
  const item = S.data.mail?.list?.messages.find((x) => x.id === id);
  mailDo({ cmd: 'mail_read', ids: [id], read: item ? !item.read : false });
}

/** Deletes a message; the next one in the list opens, as in Mail. */
async function deleteMail(id) {
  const items = S.data.mail?.list?.messages || [];
  const i = items.findIndex((x) => x.id === id);
  const subject = items[i]?.subject || S.inbox.msg?.subject || '(no subject)';
  const next = i < 0 ? null : items[i + 1] || items[i - 1] || null;
  const focus = !!$('mx-items')?.contains(document.activeElement);
  try { await daemon({ cmd: 'mail_delete', ids: [id] }); } catch (e) { toast(String(e), true); return; }
  toast('Deleted', false, subject);
  if (S.inbox.cur === id) {
    if (next) pickMail(next.id, focus);
    else { Object.assign(S.inbox, { cur: null, msg: null, extra: null, stay: null }); renderPage(); }
  }
  refresh(true);
}

const saveAttachment = (id, a) => daemon({ cmd: 'mail_save', id, part: a.part })
  .then((r) => toast('Saved ' + fileName(r.path) + ' to Downloads'), (e) => toast(String(e), true));

function listKey(e) {
  const I = S.inbox;
  const ids = [...e.currentTarget.querySelectorAll('[data-id]')].map((b) => b.dataset.id);
  const i = ids.indexOf(I.cur);
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault();
    const next = ids[Math.min(ids.length - 1, Math.max(0, i + (e.key === 'ArrowDown' ? 1 : -1)))];
    if (next) pickMail(next, true);
  } else if ((e.key === 'Delete' || e.key === 'Backspace') && I.cur) {
    e.preventDefault();
    deleteMail(I.cur);
  }
}

let searchTimer = null;
function searchMail(q) {
  S.inbox.q = q;
  S.inbox.stay = null;
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => refresh(true), 250);
}

function filterMail(filter) {
  if (S.inbox.filter === filter) return;
  S.inbox.filter = filter;
  S.inbox.stay = null;
  refresh(true);
}

/** Mail's settings, as on the board "Mail · Setup and status"; the only view while Mail is stopped. */
function mailSetup(m) {
  const st = S.status;
  const [label, tone] = MAIL_STATES[m.state] || [capital(m.state), 'muted'];
  const port = m.port;
  const stopped = m.state === 'paused' || m.state === 'stopped';
  const counts = m.total == null ? (m.state === 'running' ? 'Asking Mailpit…' : 'Shown while Mail runs') : plural(m.total, 'message') + ' · ' + m.unread + ' unread';
  return [
    h('div.dv-card.ml-status', {},
      row(h('span.ml-tile.sm', { 'aria-hidden': 'true' }, icon('mail')),
        h('label.dv-grow', { for: 'sw-mail' }, h('div.ml-title', {}, h('span.dv-strong', {}, 'Mail catcher'), h('span.dv-chip.' + tone, {}, label)),
          h('div.dv-sub', {}, 'Mailpit ' + (m.version || '') + ' · SMTP on 127.0.0.1:' + port)),
        stopped ? btn('Start', () => act('Starting Mail…', () => daemon({ cmd: 'service_start', service: 'mail' }), 'Mail started')) : null,
        h('input.dv-switch', { type: 'checkbox', role: 'switch', id: 'sw-mail', checked: true, disabled: !!S.busy,
          onchange: () => mailSet('Turning Mail off…', { enabled: false }, 'Mail is off; apps that send mail get a connection error until it is on again') })),
      m.error ? row(h('div.dv-grow.dv-error', { role: 'alert' }, m.error)) : null,
      row(text('Inbox', counts), btn('Delete all…', () => clearMail(m), 'danger-text', { disabled: !!S.busy || !m.total }))),
    h('h2.dv-h2', {}, 'Send mail from your app'),
    card(
      row(text('Laravel', 'Add these lines to the app\'s .env. Nothing else to install.')),
      h('div.ml-env', {}, h('pre.dv-pre.ml-code', { 'aria-label': '.env lines for Laravel' },
        'MAIL_MAILER=smtp\nMAIL_HOST=127.0.0.1\nMAIL_PORT=' + port), btn('Copy', copyMailEnv, 'ml-copy')),
      row(text('Other apps', h('span.dv-mono', {}, 'SMTP 127.0.0.1:' + port + ' · any login, or none · no TLS'))),
      switchRow('sw-php-mail', 'Catch PHP\'s mail()', 'Points sendmail_path in Devid\'s PHP here, for WordPress and plain PHP.', m.php_mail,
        (on) => mailSet(on ? 'Turning on…' : 'Turning off…', { php_mail: on }, on ? 'PHP\'s mail() goes to Mail' : 'PHP\'s mail() no longer goes to Mail'))),
    h('h2.dv-h2', {}, 'Settings'),
    card(
      row(h('label.dv-grow', { for: 'mail-port' }, h('div', {}, 'SMTP port'), h('div.dv-sub', {}, 'Laravel\'s .env.example uses 2525. The inbox takes the next port.')),
        h('input.dv-input.port.dv-mono', { id: 'mail-port', type: 'text', inputmode: 'numeric', maxlength: '5', spellcheck: 'false',
          value: S.mailPort ?? String(port), disabled: !!S.busy, oninput: (e) => { S.mailPort = e.target.value; },
          onchange: (e) => applyMailPort(e.target.value.trim(), port) })),
      row(text('Keep', 'The oldest mail goes when the inbox is full.'),
        h('div.dv-seg', { role: 'group', 'aria-label': 'Messages to keep' }, [100, 500, 1000].map((n) =>
          h('button', { type: 'button', 'aria-pressed': String(m.keep === n), disabled: !!S.busy,
            onclick: () => { if (m.keep !== n) mailSet('Saving…', { keep: n }, 'Mail keeps the newest ' + n.toLocaleString('en') + ' messages'); } },
          n.toLocaleString('en'))))),
      // D-050: the first notification makes macOS ask, so turning this on posts one at once.
      switchRow('sw-mail-notify', 'Notify on new mail', OS.notify, m.notify,
        (on) => mailSet(on ? 'Turning on…' : 'Turning off…', { notify: on }, on ? OS.notifyOn : 'No notifications for new mail'))),
    h('h2.dv-h2', {}, 'Storage'),
    card(row(text('Mail folder', h('span.dv-mono', {}, st.home + SEP + 'mail')), btn('Show in ' + OS.files, () => openTarget({ what: 'finder', path: st.home + SEP + 'mail' })))),
  ];
}

/** Mail is off: what it does, and Turn on Mail; the first time, the download's progress. */
function mailOff(m) {
  const dl = S.mailDl;
  const pct = dl?.size ? Math.min(100, Math.round(100 * dl.got / dl.size)) : 0;
  return h('div.ml-hero', {},
    h('span.ml-tile', { 'aria-hidden': 'true' }, icon('mail')),
    h('h2', {}, 'Catch the email your apps send'),
    h('p.dv-sub', {}, 'Password resets, invoices and notifications land in an inbox on ' + OS.here + ' instead of real mailboxes. Devid runs Mailpit for it.'),
    h('ul.ml-points', {}, ['Works with Laravel\'s smtp mailer and PHP\'s mail()', 'Each message with its HTML, text, headers and attachments',
      'Nothing runs in the background until you turn it on'].map((t) => h('li', {}, icon('check'), t))),
    dl
      ? h('div.ml-dl', {}, h('div.dv-strong', {}, 'Downloading Mailpit'),
        h('progress.up-bar', { max: '100', value: pct, 'aria-label': 'Downloading Mailpit' }),
        h('div.up-meta', {}, h('span', {}, dl.size ? humanSize(dl.got) + ' of ' + humanSize(dl.size) : 'Starting…'), h('span', {}, dl.size ? pct + '%' : '')))
      : [h('div.ml-cta', {}, busyBtn('mail-on', 'Turn on Mail', turnOnMail, 'primary')),
        h('div.dv-sub.ml-fine', {}, m.installed
          ? 'Mailpit ' + (m.version || '') + ' is installed. The mail it caught is still in ' + S.status.home + SEP + 'mail.'
          : 'Downloads Mailpit (about 11 MB, MIT license) from Devid\'s releases.')]);
}

// ---------- Databases (Phase 14, D-061; MariaDB: D-071), with accounts ----------
// As on the canvas page "Fase 14: databases": one tab per engine, its server, its accounts, the port
// and the series, and where its data is. Explanations sit behind (?) (D-055).

const DB_ENGINES = {
  mysql: { label: 'MySQL', usual: 3306, main: 'root', clients: 'mysql · mysqldump', tile: '#2F7FB5' },
  mariadb: { label: 'MariaDB', usual: 3306, main: 'root', clients: 'mariadb · mariadb-dump', tile: '#8A5A3C' },
  postgresql: { label: 'PostgreSQL', usual: 5432, main: 'postgres', clients: 'psql · pg_dump · pg_restore', tile: '#4A67B0' },
  mongodb: { label: 'MongoDB', usual: 27017, main: 'root', clients: 'mongosh', tile: '#2F9E5B' },
  // No accounts: whoever reaches the port may use it, and each site's names start with its own (D-073).
  valkey: { label: 'Valkey', usual: 6379, clients: 'valkey-cli', tile: '#7A4FB0', icon: 'valkey',
    hero: 'It keeps your sites’ cache, queue and sessions in memory, and works with everything made for Redis.',
    points: ['See what is in it, without a single command', 'Each site’s names stay apart from the others’'] },
};
const DB_STATES = { running: ['Running', 'ok'], starting: ['Starting', 'muted'], off: ['Off', 'muted'], paused: ['Stopped', 'warn'],
  stopped: ['Stopped', 'warn'], failed: ['Failed', 'bad'], 'not installed': ['Not installed', 'bad'] };
/** What the accounts' place says while the server does not run. */
const DB_IDLE = { off: 'is off', paused: 'is stopped', stopped: 'is stopped', starting: 'is starting', failed: 'did not start',
  'not installed': 'is not installed' };
/** Account and database names Devid makes (db::check_name). */
const DB_NAME = /^[a-z_][a-z0-9_]{0,31}$/;
/** A password of the user's own (db::check_password). */
const DB_PASSWORD = /^[A-Za-z0-9._~!@#%^*+=-]{8,64}$/;
/** The status with the databases this page has a tab for; a newer daemon may run more. */
const knownDatabases = (st) => st.databases ? { ...st, databases: st.databases.filter((d) => DB_ENGINES[d.engine]) } : st;
const dbLabel = (eng) => DB_ENGINES[eng]?.label || eng;
const dbRunning = (st) => (st?.databases || []).filter((d) => d.state === 'running').length;
const copyDb = (engine, name, password) => invoke('copy_db', { engine, name, password }).then((m) => toast(m), (e) => toast(String(e), true));
const seriesOrder = (a, b) => { const x = a.split('.').map(Number), y = b.split('.').map(Number); return (x[0] - y[0]) || ((x[1] || 0) - (y[1] || 0)); };

/** The engine on screen: the one picked, else the first that runs, else MySQL. */
function dbEngine(list) {
  if (S.db.eng && list.some((d) => d.engine === S.db.eng)) return S.db.eng;
  return (list.find((d) => d.state === 'running') || list[0] || { engine: 'mysql' }).engine;
}

/** The state comes with `status`; the accounts only when the server on screen changed (each list runs its client). */
async function loadDatabases() {
  const list = S.status.databases || [];
  const eng = dbEngine(list);
  const d = list.find((x) => x.engine === eng);
  if (!S.db.avail) loadDbAvailable();
  if (!S.db.terms) loadTerminals();
  if (eng === 'valkey') {
    const V = S.vk, on = d?.state === 'running';
    if (V.shown) {
      if (!on) Object.assign(V, { list: null, error: '', item: null, value: null });
      else if (!V.list && !V.error) await vkLook();
      return { list, eng };
    }
    if (on) await loadValkey(d);
    return { list, eng, health: on ? V.health : null, sites: V.sites, builds: S.db.builds };
  }
  const key = [eng, d?.series, d?.state, d?.port].join(':');
  if (d?.state === 'running' && (S.db.usersKey !== key || S.db.stale)) {
    S.db.stale = false;
    try {
      S.db.users = await daemon({ cmd: 'db_user_list', engine: eng });
      S.db.usersErr = null;
    } catch (e) {
      S.db.users = null;
      S.db.usersErr = String(e);
    }
    S.db.usersKey = key;
  }
  const own = S.db.usersKey === key;
  return { list, eng, users: own ? S.db.users : null, usersErr: own ? S.db.usersErr : null, avail: S.db.avail };
}

/** The series Devid's database release offers here, asked once: it reads the release. Offline, the installed ones. */
let dbAvailable = null;
const loadDbAvailable = () => (dbAvailable ??= daemon({ cmd: 'db_list', available: true })
  .then((r) => { Object.assign(S.db, { avail: r.available || {}, builds: r.builds || {} }); return refresh(true); }, () => { S.db.avail = {}; }));

/** The terminal apps on this Mac (the app reads the Applications folders), asked once, and the one picked last. */
const TERM_KEY = 'devid.terminal';
let termsAsked = false;
function loadTerminals() {
  if (termsAsked) return;
  termsAsked = true;
  try { S.db.term = localStorage.getItem(TERM_KEY); } catch (e) { /* no storage: Terminal comes first */ }
  invoke('terminals').then((t) => { S.db.terms = t; refresh(true); }, () => { S.db.terms = []; });
}

const DB_CLIENT = { mysql: 'mysql', mariadb: 'mariadb', postgresql: 'psql', mongodb: 'mongosh', valkey: 'valkey-cli' };

/** Opens the engine's client, as its main account, in terminal app `t`, which the page remembers. */
function openDbClient(engine, t) {
  S.db.term = t.path;
  try { localStorage.setItem(TERM_KEY, t.path); } catch (e) { /* kept until the window closes */ }
  act('Opening ' + t.name + '…', () => invoke('open_db_client', { engine, app: t.path }), (m) => m);
}

/** Open in Terminal: the terminal app picked last (Terminal at first); ▾ lists the others. */
function dbTerminalBtn(d) {
  const terms = S.db.terms || [];
  const t = terms.find((x) => x.path === S.db.term) || terms[0];
  if (!t) return null;
  const e = DB_ENGINES[d.engine];
  const open = btn([icon('terminal'), 'Open in ' + t.name], () => openDbClient(d.engine, t), '',
    { title: 'Opens ' + DB_CLIENT[d.engine] + (e.main ? ' as ' + e.main : '') + ' in ' + t.name });
  if (terms.length < 2) return open;
  return h('div.dv-split', { role: 'group', 'aria-label': 'Open ' + DB_CLIENT[d.engine] }, open,
    h('button.dv-btn', { type: 'button', 'aria-label': 'Choose the terminal app', 'aria-haspopup': 'menu', 'aria-expanded': 'false', disabled: !!S.busy,
      onclick: (ev) => menu(ev.currentTarget, [{ header: 'Open ' + DB_CLIENT[d.engine] + ' in' },
        ...terms.map((x) => ({ label: x.name, checked: x.path === t.path, run: () => openDbClient(d.engine, x) }))], true) }, icon('chevron')));
}

function pickDb(eng) {
  if (S.db.eng === eng && !S.vk.shown) return Promise.resolve();
  Object.assign(S.vk, vkFresh());
  S.db.eng = eng;
  S.db.port = null;
  return refresh(true);
}

/** The tabs' arrow keys (the ARIA tabs pattern). */
function dbTabKey(e) {
  const order = (S.status?.databases || []).map((x) => x.engine);
  const i = order.indexOf(dbEngine(S.status?.databases || []));
  const next = e.key === 'ArrowRight' ? order[(i + 1) % order.length] : e.key === 'ArrowLeft' ? order[(i - 1 + order.length) % order.length]
    : e.key === 'Home' ? order[0] : e.key === 'End' ? order[order.length - 1] : null;
  if (!next) return;
  e.preventDefault();
  pickDb(next).then(() => $('db-tab-' + next)?.focus());
}

function dbRender(data) {
  if (!S.status.databases) return h('div.dv-empty.dv-sub', {}, 'This daemon has no databases yet; update Devid.');
  const { list, eng } = data;
  const d = list.find((x) => x.engine === eng) || { engine: eng, installed: [], state: 'off', enabled: false };
  const tabs = h('div.db-tabs', { role: 'tablist', 'aria-label': 'Database' }, list.map((x) =>
    h('button', { type: 'button', role: 'tab', id: 'db-tab-' + x.engine, 'aria-selected': String(x.engine === eng), 'aria-controls': 'db-panel',
      tabindex: x.engine === eng ? '0' : '-1', onclick: () => pickDb(x.engine), onkeydown: dbTabKey },
    h('span.db-dot' + (x.state === 'running' ? '.on' : ''), { 'aria-hidden': 'true' }), dbLabel(x.engine),
    x.state === 'running' ? h('span.db-tabport.dv-sub.dv-mono', {}, ':' + x.port) : null)));
  // The download's progress comes from startDb's own polling, so it is read here, not from the page's data.
  const dl = S.db.dl?.engine === eng ? S.db.dl : null;
  const first = !d.installed?.length && !d.enabled;
  const body = first ? dbHero(d, dl) : dl ? dbDownloading(d, dl) : dbServer(d, data);
  return [tabs, h('div', { id: 'db-panel', role: 'tabpanel', 'aria-labelledby': 'db-tab-' + eng }, body)];
}

const dbTile = (e, cls = '') => h('span.db-tile' + cls, { style: 'background: ' + e.tile, 'aria-hidden': 'true' }, icon(e.icon || 'databases'));

/** Another series on its way: its download's progress in the server's card. */
function dbDownloading(d, dl) {
  const e = DB_ENGINES[d.engine];
  const pct = dl.size ? Math.min(100, Math.round(100 * dl.got / dl.size)) : 0;
  return h('div.dv-card.db-status', {}, row(dbTile(e),
    h('div.dv-grow', {}, h('div.dv-strong', {}, (dl.size && dl.got >= dl.size ? 'Setting up ' : 'Downloading ') + e.label + (dl.series ? ' ' + dl.series : '')),
      h('progress.up-bar', { max: '100', value: pct, 'aria-label': 'Downloading ' + e.label }),
      h('div.up-meta', {}, h('span', {}, dl.size ? humanSize(dl.got) + ' of ' + humanSize(dl.size) : 'Starting…'), h('span', {}, dl.size ? pct + '%' : '')))));
}

/** Not installed yet: what Devid does, and Start; meanwhile the download's progress. */
function dbHero(d, dl) {
  const e = DB_ENGINES[d.engine], build = S.db.builds[d.engine];
  const pct = dl?.size ? Math.min(100, Math.round(100 * dl.got / dl.size)) : 0;
  return h('div.ml-hero', {},
    dbTile(e, '.lg'),
    h('h2', {}, 'Run ' + e.label + ' on ' + OS.here),
    h('p.dv-sub', {}, e.hero || 'Devid sets it up once and runs it whenever Devid runs, on a port of its own.'),
    h('ul.ml-points', {}, ['On 127.0.0.1, at port ' + e.usual + ' or the next free one', ...(e.points || ['An account and its password for each app, in one click',
      'Your data stays when you stop or uninstall Devid'])].map((t) => h('li', {}, icon('check'), t))),
    dl
      ? h('div.ml-dl', {}, h('div.dv-strong', {}, dl.size && dl.got >= dl.size ? 'Setting up ' + e.label + '…' : 'Downloading ' + e.label),
        h('progress.up-bar', { max: '100', value: pct, 'aria-label': 'Downloading ' + e.label }),
        h('div.up-meta', {}, h('span', {}, dl.size ? humanSize(dl.got) + ' of ' + humanSize(dl.size) : 'Starting…'), h('span', {}, dl.size ? pct + '%' : '')))
      : [h('div.ml-cta', {}, busyBtn('db-start', 'Start ' + e.label, () => startDb(d.engine), 'primary')),
        h('div.dv-sub.ml-fine', {}, 'Downloads ' + e.label + (d.engine === 'mongodb' ? ' and mongosh' : d.engine === 'valkey' && build ? ' ' + build.version + ' (' + humanSize(build.size) + ')' : '')
          + ' from Devid\'s releases, sha256-checked.')]);
}

/** A title with its explanation in a tooltip, over a second line. */
const titledSub = (title, about, sub) => h('div.dv-grow', {}, h('div', {}, title, tip(about)), sub);

function dbServer(d, data) {
  const e = DB_ENGINES[d.engine];
  const [label, tone] = DB_STATES[d.state] || [capital(d.state), 'muted'];
  const where = d.state === 'running' ? '127.0.0.1:' + d.port : d.port ? 'port ' + d.port : '';
  const stopped = d.state === 'paused' || d.state === 'stopped';
  return [
    h('div.dv-card.db-status', {},
      row(dbTile(e),
        h('label.dv-grow', { for: 'sw-db' }, h('div.ml-title', {}, h('span.dv-strong', {}, e.label + ' ' + (d.series || '')), h('span.dv-chip.' + tone, {}, label)),
          h('div.dv-sub.dv-mono', {}, [d.version, where].filter(Boolean).join(' · '))),
        stopped ? busyBtn('db-svc', 'Start', () => act('Starting ' + e.label + '…', () => daemon({ cmd: 'service_start', service: d.engine }), 'Started ' + e.label, 'db-svc')) : null,
        d.state === 'running' ? dbTerminalBtn(d) : null,
        h('input.dv-switch',{ type: 'checkbox', role: 'switch', id: 'sw-db', checked: !!d.enabled, disabled: !!S.busy, 'aria-label': e.label + ' on',
          onchange: (ev) => (ev.target.checked ? startDb(d.engine, d.series) : stopDb(d.engine)) }),
        moreBtn(e.label + ' actions', () => [
          { label: 'Restart ' + e.label, disabled: d.state !== 'running',
            run: () => act('Restarting ' + e.label + '…', () => daemon({ cmd: 'restart', service: d.engine }), 'Restarted ' + e.label) },
          e.main ? { label: 'Copy .env for ' + e.main, disabled: !d.enabled, run: () => copyDb(d.engine, null, false) } : null,
          '-',
          { label: 'Show log', run: () => { pickLog(d.engine + '.log'); go('logs'); } },
        ])),
      d.error ? row(h('div.dv-grow.dv-error', { role: 'alert' }, d.error)) : null),
    d.engine === 'valkey' ? vkTab(d, data.health) : [d.state === 'running' ? dbAccounts(d, data)
      : h('div.db-off.dv-sub', {}, e.label + ' ' + (DB_IDLE[d.state] || 'is off') + '. Its data and accounts stay in ',
        h('span.dv-mono', {}, d.data || S.status.home + SEP + 'data'), '.'),
    h('h2.dv-h2', {}, 'Settings'),
    card(dbPortRow(d), dbSeriesRow(d, data.avail))],
    h('h2.dv-h2', {}, 'Storage'),
    card(
      d.data ? row(titledSub('Data', (d.engine === 'valkey' ? 'Valkey works in memory and saves to this folder every five minutes and when it stops. ' : '') + 'Stopping, updating or uninstalling Devid keeps it. Only devid db remove --delete-data, or devid uninstall --purge --delete-databases, deletes it.',
        h('div.dv-sub.dv-mono.dv-ellipsis', {}, d.data)), btn('Show in ' + OS.files, () => openTarget({ what: 'finder', path: d.data }))) : null,
      row(titledSub('Terminal', (S.status.terminal?.on === false ? 'Add to PATH in Settings lets a terminal run these commands by name. They reach'
        : 'These commands come first on PATH and reach') + ' this server' + (e.main ? ' as ' + e.main : '') + ', unless you name another host or port.',
        h('div.dv-sub.dv-mono', {}, e.clients)))),
  ];
}

function dbAccounts(d, data) {
  const e = DB_ENGINES[d.engine];
  const head = h('div.db-h2row', {},
    h('h2.dv-h2', {}, 'Accounts', tip(d.engine === 'mongodb'
      ? 'Each account lives in a database of its own and reads and writes it. Devid makes the password and keeps it, so Copy .env works any time.'
      : 'Each account gets a database named after it, with every right on it, and a password Devid makes. Devid keeps the passwords, so Copy .env works any time.')),
    btn([icon('plus'), 'Add account'], () => addDbAccount(d.engine)));
  if (data.usersErr) return [head, card(row(h('div.dv-grow.dv-error', { role: 'alert' }, data.usersErr)))];
  if (!data.users) return [head, card(row(h('div.dv-grow.dv-sub', {}, 'Asking ' + e.label + '…')))];
  const users = data.users.users.slice().sort((a, b) => (a.main ? -1 : b.main ? 1 : a.name.localeCompare(b.name)));
  return [head, card(...users.map((u) => dbAccountRow(d, u)))];
}

function dbAccountRow(d, u) {
  const unknown = u.password === 'unknown';
  const pgMain = u.main && d.engine === 'postgresql';
  const sub = u.main
    ? (u.password === 'none' ? 'Main account · no password from ' + OS.here : 'Main account' + (u.database ? ' · in ' + u.database : ''))
    : (u.database ? 'Database ' + u.database : 'No database of its own') + (unknown ? ' · password not known to Devid' : '')
      + (u.create_databases ? ' · makes databases' : '');
  return h('div.dv-row', {},
    h('div.dv-grow', {}, h('div.db-name.dv-mono', {}, u.name), h('div.dv-sub', {}, sub)),
    btn('Copy .env', () => copyDb(d.engine, u.name, false), '', { disabled: !!S.busy || unknown, 'aria-label': 'Copy .env for ' + u.name,
      title: unknown ? 'Devid doesn\'t know this password; New password… sets one' : null }),
    moreBtn(u.name + ' actions', () => [
      { label: 'Copy password', disabled: u.password !== 'kept', title: u.password === 'none' ? 'No password from ' + OS.here : null,
        run: () => copyDb(d.engine, u.name, true) },
      { label: 'New password…', disabled: pgMain, title: pgMain ? 'postgres is trusted from ' + OS.here + ', so a password would never be checked' : null,
        run: () => newDbPassword(d.engine, u.name) },
      d.engine === 'mongodb' ? null : { label: u.create_databases ? 'Stop making databases…' : 'Let it make databases…', disabled: !!u.main,
        title: u.main ? 'The main account can make databases already' : null, run: () => toggleDbCreate(d.engine, u) },
      '-',
      { label: 'Remove…', danger: true, disabled: !!u.main, title: u.main ? 'The main account stays' : null, run: () => removeDbAccount(d.engine, u) },
    ]));
}

function dbPortRow(d) {
  const e = DB_ENGINES[d.engine];
  const about = !d.port ? 'Picked at the first start: ' + e.usual + ', or the next free port. It stays the same, so .env files keep working.'
    : d.port !== e.usual ? 'The usual port ' + e.usual + ' was taken, so Devid took the next free one. It stays the same, so .env files keep working.'
    : 'The usual port for ' + e.label + '. It stays the same, so .env files keep working.';
  return row(titled('Port', about, 'db-port'),
    h('input.dv-input.port.dv-mono', { id: 'db-port', type: 'text', inputmode: 'numeric', maxlength: '5', spellcheck: 'false', placeholder: String(e.usual),
      value: S.db.port ?? (d.port ? String(d.port) : ''), disabled: !!S.busy || !d.port,
      oninput: (ev) => { S.db.port = ev.target.value; }, onchange: (ev) => applyDbPort(d, ev.target.value.trim()) }));
}

function applyDbPort(d, value) {
  const e = DB_ENGINES[d.engine];
  const port = Number(value);
  S.db.port = null;
  if (port === d.port) return;
  if (!/^\d{1,5}$/.test(value) || port < 1024 || port > 65535) {
    toast('Use a port from 1024 to 65535', true);
    renderPage();
    return;
  }
  act('Moving ' + e.label + '…', () => daemon({ cmd: 'db_port', engine: d.engine, port }),
    (r) => (r.enabled ? e.label + ' runs on 127.0.0.1:' + port + ' now' : e.label + ' will use port ' + port) + '; update DB_PORT in your apps\' .env');
}

function dbSeriesRow(d, avail) {
  const e = DB_ENGINES[d.engine];
  const all = [...new Set([...(avail?.[d.engine] || []), ...(d.installed || []), d.series].filter(Boolean))].sort(seriesOrder);
  return row(titled('Series', 'Each series keeps its own data and accounts. Moving data to another series is a dump and restore.'),
    h('div.dv-seg', { role: 'group', 'aria-label': e.label + ' series' }, all.map((x) =>
      h('button', { type: 'button', 'aria-pressed': String(x === d.series), disabled: !!S.busy,
        onclick: () => { if (x !== d.series) switchDbSeries(d, x); } }, x))));
}

async function switchDbSeries(d, to) {
  const e = DB_ENGINES[d.engine];
  const fetch = (d.installed || []).includes(to) ? '' : ', downloaded first';
  const old = d.series ? ' ' + d.series + '\'s data stays in ' + (d.data || S.status.home + SEP + 'data') + '.' : '';
  if (await ask('Run ' + e.label + ' ' + to + ' instead?', e.label + ' ' + to + ' starts with data of its own' + fetch + '.' + old, 'Use ' + to))
    startDb(d.engine, to);
}

/** Starts a database (`db start`); a first start downloads it, and `status` says how far meanwhile. */
async function startDb(engine, series) {
  if (S.busy) return;
  const d = (S.status?.databases || []).find((x) => x.engine === engine);
  const e = DB_ENGINES[engine];
  const want = series || d?.series;
  const downloads = !want || !(d?.installed || []).includes(want);
  if (downloads) S.db.dl = { engine, series: series || null, got: 0, size: 0 };
  const timer = downloads && setInterval(async () => {
    try {
      const x = (await daemon({ cmd: 'status' })).databases?.find((y) => y.engine === engine);
      if (x?.download) { S.db.dl = { engine, series: series || null, ...x.download }; renderPage(); }
    } catch { /* the next tick asks again */ }
  }, 500);
  try {
    await act((downloads ? 'Downloading ' : 'Starting ') + e.label + '…', () => daemon({ cmd: 'db_start', engine, series: series || null }),
      (r) => e.label + ' ' + (r.version || '') + ' runs on 127.0.0.1:' + r.port, 'db-start');
  } finally {
    clearInterval(timer);
    S.db.dl = null;
    S.db.stale = true;
    renderPage();
  }
}

const stopDb = (engine) => act('Stopping ' + dbLabel(engine) + '…', () => daemon({ cmd: 'db_stop', engine }),
  dbLabel(engine) + (engine === 'valkey' ? ' is off; what was in it stays on ' + OS.here : ' is off; its data and accounts stay'));

/** New account: a name, a database of its own by default, and a generated password (or one typed). */
function addDbAccount(engine) {
  const e = DB_ENGINES[engine];
  const mongo = engine === 'mongodb';
  const f = { name: '', db: '', dbAuto: true, own: true, create: false, pwMode: 'gen', pw: '', error: '' };
  const unsaved = changedFrom(f, ['name', 'db', 'own', 'create', 'pwMode', 'pw']);
  const issue = () => {
    if (!DB_NAME.test(f.name)) return f.name ? 'Name: lowercase letters, digits and _, starting with a letter or _.' : 'Type a name.';
    if ((mongo || f.own) && !DB_NAME.test(f.db)) return 'Database: lowercase letters, digits and _, starting with a letter or _.';
    if (f.pwMode === 'own' && !DB_PASSWORD.test(f.pw)) return 'Password: 8 to 64 letters, digits and - _ . ~ ! @ # % ^ * + =';
    return '';
  };
  const save = async () => {
    f.error = issue();
    if (f.error) { draw(); return; }
    try {
      const own = mongo || f.own;
      const r = await daemon({ cmd: 'db_user_add', engine, name: f.name, database: own ? f.db : null,
        password: f.pwMode === 'own' ? f.pw : null, no_database: !own, create_databases: !mongo && f.create });
      S.db.stale = true;
      showDbSecret(r, true);
      refresh(true);
    } catch (err) { f.error = String(err); draw(); }
  };
  const draw = () => showDialog(h('div.dv-dialog', { role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'dba-t' },
    h('h2', { id: 'dba-t' }, 'New ' + e.label + ' account'),
    h('div.dv-form', {},
      h('label.dv-field', {}, 'Name', h('input.dv-input.dv-mono', { value: f.name, placeholder: 'shop', 'aria-label': 'Name', 'data-focus': true,
        spellcheck: 'false', autocomplete: 'off', oninput: (ev) => {
          f.name = ev.target.value.trim();
          if (f.dbAuto) { f.db = f.name; const x = $('dba-db'); if (x) x.value = f.db; }
        }, onkeydown: (ev) => { if (ev.key === 'Enter') save(); } })),
      mongo || f.own ? h('label.dv-field', {}, 'Database', h('input.dv-input.dv-mono', { id: 'dba-db', value: f.db, placeholder: 'shop', 'aria-label': 'Database',
        spellcheck: 'false', autocomplete: 'off', oninput: (ev) => { f.db = ev.target.value.trim(); f.dbAuto = false; },
        onkeydown: (ev) => { if (ev.key === 'Enter') save(); } })) : h('div')),
    mongo ? h('p.dv-sub', {}, 'The account lives in this database and reads and writes it.')
      : h('label.db-checkrow', {}, h('input.dv-check', { type: 'checkbox', checked: f.own, 'aria-label': 'A database of its own',
        onchange: (ev) => { f.own = ev.target.checked; draw(); } }), 'A database of its own, with every right on it'),
    // D-065: for an app with a database per tenant.
    mongo ? null : h('label.db-checkrow', {}, h('input.dv-check', { type: 'checkbox', checked: f.create, 'aria-label': 'May make databases',
      onchange: (ev) => { f.create = ev.target.checked; } }), 'May make databases', tip(dbCreateAbout(engine, null))),
    h('div.db-pwrow', {}, h('span.dv-sub', { id: 'dba-pw-l' }, 'Password'),
      h('div.dv-seg', { role: 'group', 'aria-labelledby': 'dba-pw-l' }, [['gen', 'Generate'], ['own', 'Choose']].map(([k, label]) =>
        h('button', { type: 'button', 'aria-pressed': String(f.pwMode === k), onclick: () => { f.pwMode = k; draw(); } }, label)))),
    f.pwMode === 'own'
      ? h('input.dv-input.dv-mono.db-pw', { value: f.pw, 'aria-label': 'Password', spellcheck: 'false', autocomplete: 'off', 'data-focus': true,
        oninput: (ev) => { f.pw = ev.target.value; }, onkeydown: (ev) => { if (ev.key === 'Enter') save(); } })
      : h('p.dv-sub', {}, '24 letters and digits. Devid keeps it, so Copy .env works any time.'),
    f.error ? h('p.dv-error', { role: 'alert' }, f.error) : null,
    h('div.dv-dialog-btns', {}, h('button.dv-btn', { type: 'button', onclick: closeDialog }, 'Cancel'),
      h('button.dv-btn.primary', { type: 'button', onclick: save }, 'Add account'))), closeDialog, unsaved);
  draw();
}

/** The password Devid just set, with the account's .env lines (`db user add` or `db user password`). */
function showDbSecret(r, added) {
  const title = added ? 'Account ' + r.name + ' is ready' : 'New password for ' + r.name;
  const sub = added
    ? (r.database ? 'With the database ' + r.database + '. ' : 'Without a database of its own. ') + 'Devid keeps the password; Copy .env on the account gives it again.'
    : 'Apps that use ' + r.name + ' need these lines in their .env.';
  showDialog(h('div.dv-dialog', { role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'dbs-t', 'aria-describedby': 'dbs-m' },
    h('h2', { id: 'dbs-t' }, title),
    h('p.dv-sub', { id: 'dbs-m' }, sub),
    h('div.db-secret', {}, h('code', { 'aria-label': 'Password' }, r.password),
      btn('Copy password', () => copyDb(r.engine, r.name, true))),
    h('div.ml-env', {}, h('pre.dv-pre.ml-code', { 'aria-label': '.env lines for ' + r.name }, (r.env || []).join('\n')),
      btn('Copy .env', () => copyDb(r.engine, r.name, false), 'ml-copy')),
    h('div.dv-dialog-btns', {}, h('button.dv-btn.primary', { type: 'button', onclick: closeDialog, 'data-focus': true }, 'Done'))), closeDialog);
}

async function newDbPassword(engine, name) {
  if (!await ask('Give ' + name + ' a new password?', 'Apps that use the old one can\'t connect until their .env has the new one.', 'New password')) return;
  try {
    const r = await daemon({ cmd: 'db_user_password', engine, name });
    S.db.stale = true;
    showDbSecret(r, false);
    refresh(true);
  } catch (e) { toast(String(e), true); }
}

/** D-065: what an account that may make databases can make; `name` is null in the New account dialog. */
const dbCreateAbout = (engine, name) => ['mysql', 'mariadb'].includes(engine)
  ? 'For an app with a database per tenant: ' + (name || 'the account') + ' may make and drop databases named ' + (name || '<account>') + '_…, and no others. '
    + 'Set the tenancy package’s database prefix to ' + (name || '<account>') + '_.'
  : 'For an app with a database per tenant: ' + (name || 'the account') + ' may make databases, and owns the ones it makes.';

async function toggleDbCreate(engine, u) {
  const on = !u.create_databases;
  const yes = on
    ? await ask('Let ' + u.name + ' make databases?', dbCreateAbout(engine, u.name), 'Allow')
    : await ask('Stop ' + u.name + ' making databases?', 'The databases it made stay, with their data.', 'Stop');
  if (!yes) return;
  S.db.stale = true;
  act('Saving…', () => daemon({ cmd: 'db_user_create_databases', engine, name: u.name, on }),
    on ? u.name + ' may make databases' : u.name + ' can no longer make databases');
}

async function removeDbAccount(engine, u) {
  const stays = u.database ? 'Its database ' + u.database + ' and the data in it stay.' : 'Its data stays.';
  if (!await ask('Remove the account ' + u.name + '?', stays, 'Remove', true)) return;
  S.db.stale = true;
  act('Removing ' + u.name + '…', () => daemon({ cmd: 'db_user_remove', engine, name: u.name }), 'Removed ' + u.name + '; ' + stays.charAt(0).toLowerCase() + stays.slice(1));
}

/** The window's quick menu: the databases that are on, as the menu-bar icon lists them. */
function dbMenu(list) {
  const on = (list || []).filter((d) => d.enabled);
  if (!on.length) return [];
  return ['-', { header: 'Databases' }, ...on.map((d) => ({ label: dbLabel(d.engine), kbd: d.state === 'running' ? ':' + d.port : 'Stopped',
    run: () => {
      if (S.page === 'databases') return pickDb(d.engine);
      S.db.eng = d.engine;
      S.db.port = null;
      go('databases');
    } }))];
}

// ---------- Valkey and what is in it (Phase 22, D-073) ----------
// As on the canvas page "Fase 22: Valkey": its tab on Databases, and the viewer, laid out as the inbox.
// The viewer asks when it opens, on Refresh, for more names and for the name that is picked; the time left
// counts down here. What Valkey holds stays in S.vk until the viewer closes.

const VK_KINDS = [['', 'All'], ['cache', 'Cache'], ['queue', 'Queues'], ['session', 'Sessions'], ['other', 'Other']];
const VK_GROUPS = ['queue', 'cache', 'session', 'other'];
const VK_USE = 'Use Valkey for the cache, the queue and sessions';
/** The viewer as it opens; closing it forgets the names and the values. */
const vkFresh = () => ({ shown: false, q: '', kind: '', site: null, list: null, error: '', item: null, value: null, rows: {}, folds: {}, det: false });
Object.assign(S.vk, vkFresh());

const thousands = (n) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ',');
const many = (n, word) => thousands(n) + ' ' + word + (n === 1 ? '' : 's');
const vkSize = (bytes) => (bytes < 1024 ? plural(bytes, 'byte') : humanSize(bytes));
const vkMb = (bytes) => Math.max(1, Math.round(bytes / 1048576));
const vkMemory = (m) => thousands(vkMb(m.used)) + ' MB of ' + thousands(m.limit) + ' MB';
const vkServer = () => (S.status?.databases || []).find((x) => x.engine === 'valkey') || { engine: 'valkey', state: 'off' };

/** "12 min", as short as a list needs. */
function vkShort(s) {
  return s < 60 ? s + ' s' : s < 3600 ? Math.round(s / 60) + ' min' : s < 86400 ? Math.round(s / 3600) + ' h' : plural(Math.round(s / 86400), 'day');
}
function vkWords(s) {
  if (s < 60) return plural(s, 'second');
  if (s < 3600) return plural(Math.round(s / 60), 'minute');
  if (s >= 86400) return plural(Math.round(s / 86400), 'day');
  const m = Math.round(s / 60);
  return Math.floor(m / 60) + ' h' + (m % 60 ? ' ' + m % 60 + ' min' : '');
}
/** What a time says now; vkTick writes it again each second. */
function vkSay(how, at) {
  const s = Math.ceil((at - Date.now()) / 1000);
  if (how === 'ago') return 'added ' + (s > -1 ? 'just now' : vkShort(-s) + ' ago');
  if (how === 'left') return s > 0 ? vkShort(s) + ' left' : 'gone';
  if (how === 'runs') return s > 0 ? 'runs in ' + vkWords(s) : 'runs once a worker is free';
  return 'Goes away by itself in ' + vkWords(Math.max(0, s));
}
const vkTime = (how, at, tag = 'span') => h(tag, { 'data-say': how, 'data-at': at }, vkSay(how, at));

// The tab.

/** How the server is doing and the sites, asked every 10 s while the tab shows. */
async function loadValkey(d) {
  const V = S.vk, key = [d.series, d.port, d.memory?.limit].join(':');
  if (V.healthKey === key && !S.db.stale && Date.now() - V.healthAt < 10000) return;
  S.db.stale = false;
  const [r, sites] = await Promise.all([daemon({ cmd: 'db_list' }), daemon({ cmd: 'sites' })]);
  const x = r.databases.find((y) => y.engine === 'valkey');
  V.sites = sites.sites.map((s) => s.name);
  if (x?.names != null) Object.assign(V, { health: { names: x.names, memory: { ...x.memory, used: vkMb(x.memory.used) * 1048576 }, warning: x.warning }, healthKey: key, healthAt: Date.now() });
}

function vkTab(d, health) {
  const on = d.state === 'running';
  return [
    on ? [h('h2.dv-h2', {}, 'What is in it', tip('The cache, waiting jobs and sessions of your sites. Devid looks only while you have the list open, so it costs nothing otherwise.')),
      health ? card(
        row(h('div.dv-grow', {}, h('div.dv-strong', {}, health.names ? many(health.names, 'item') : 'Empty'),
          h('div.vk-mem', {}, h('progress.vk-meter' + (health.memory.raise ? '.is-full' : ''), { max: String(health.memory.limit), value: vkMb(health.memory.used), 'aria-label': 'Memory in use' }),
            h('span.dv-sub', {}, vkMemory(health.memory)))),
        btn('Browse', () => vkOpen(), 'primary')),
        health.memory.raise ? h('div.dv-row.is-warn', { role: 'status' }, text(h('span.dv-strong', {}, VK_FULL),
          'Valkey never removes waiting jobs, or values without an end date. ' + VK_THEN), vkRaiseBtn(health.memory))
          : health.warning ? h('div.dv-row.is-warn', { role: 'status' }, h('div.dv-grow', {}, health.warning)) : null,
        S.vk.sites.length ? row(titled('Use it in a site', 'Each site gets names that start with its own, so one site’s worker never runs another’s jobs. '
          + 'Paste the lines in its .env, then remove the # where Valkey should take over: cache, queue or sessions.'), vkUse()) : null)
        : card(row(h('div.dv-grow.dv-sub', {}, 'Asking Valkey…')))]
      : h('div.db-off.dv-sub', {}, 'Valkey ' + (DB_IDLE[d.state] || 'is off') + '. What was in it stays in ',
        h('span.dv-mono', {}, d.data || S.status.home + SEP + 'data'), '.'),
    h('h2.dv-h2', {}, 'Settings'),
    card(
      vkNumber({ key: 'port', title: 'Port', now: d.port, min: 1024, max: 65535, wrong: 'Use a port from 1024 to 65535.', off: !d.port,
        about: !d.port ? 'Picked at the first start: 6379, or the next free port. It stays the same, so .env files keep working.'
          : d.port === 6379 ? 'The usual port, as Redis has it. It stays the same, so .env files keep working.'
          : 'Redis has 6379 as a rule; this Valkey is at ' + d.port + ', and stays there, so .env files keep working.',
        save: (port) => act('Moving Valkey…', () => daemon({ cmd: 'db_port', engine: 'valkey', port }),
          (r) => (r.enabled ? 'Valkey runs on 127.0.0.1:' + port + ' now' : 'Valkey will use port ' + port) + '; update REDIS_PORT in your sites’ .env') }),
      vkNumber({ key: 'limit', title: 'Memory limit', now: d.memory?.limit, min: 32, max: 8192, wrong: 'Use 32 to 8192 MB.', off: !d.port, unit: 'MB',
        about: 'When it is reached, Valkey removes what has an end date and was not used lately. Waiting jobs, and values that stay, are never removed by itself.',
        save: vkLimit })),
  ];
}

const VK_FULL = 'Nearly full, mostly with data that stays';
const VK_THEN = 'Once it is full, sites get errors. Run the queue’s worker, or raise the limit.';
const vkRaiseBtn = (m) => (m.raise > m.limit ? btn('Raise to ' + thousands(m.raise) + ' MB', () => vkLimit(m.raise)) : null);
const vkLimit = (megabytes) => act('Changing the limit…', async () => {
  await daemon({ cmd: 'db_memory', engine: 'valkey', megabytes });
  if (S.vk.list) S.vk.list.memory = { ...S.vk.list.memory, limit: megabytes, raise: null };
}, 'The limit is ' + thousands(megabytes) + ' MB now').then(() => { if (S.vk.shown) vkDraw(); });

/** The site whose .env lines are copied. */
function vkUse(cls = '') {
  const V = S.vk, site = V.sites.includes(V.use) ? V.use : V.sites[0];
  return [dropdown('Site for the .env lines', site, V.sites.map((s) => ({ value: s, label: s })), (s) => { V.use = s; renderPage(); }),
    btn('Copy .env', () => copyDb('valkey', site, false), cls)];
}

/** A number that Apply saves; Apply shows once the field has another one. */
function vkNumber({ key, title, about, now, min, max, wrong, unit = '', off, save }) {
  const id = 'vk-' + key, typed = S.vk.typed;
  const state = () => {
    const v = typed[key], bad = v != null && !(/^\d{1,5}$/.test(v) && +v >= min && +v <= max);
    return { bad, changed: v != null && !bad && +v !== now };
  };
  const sync = () => {
    const s = state();
    $(id + '-err').textContent = s.bad ? wrong : '';
    $(id + '-go').hidden = !s.changed;
    $(id).setAttribute('aria-invalid', String(s.bad));
  };
  const apply = () => {
    if (!state().changed) return;
    const n = Number(typed[key]);
    delete typed[key];
    document.activeElement?.blur();
    save(n);
  };
  const s = state();
  return row(h('div.dv-grow', {}, h('label', { for: id }, title), tip(about), h('p.dv-error.vk-err', { id: id + '-err', role: 'status' }, s.bad ? wrong : '')),
    // The field keeps the focus until the click is done: a redraw that waits for it would take the button away.
    btn('Apply', apply, 'primary', { id: id + '-go', hidden: !s.changed, 'aria-label': 'Apply the ' + title.toLowerCase(), onmousedown: (e) => e.preventDefault() }),
    h('input.dv-input.port.dv-mono', { id, type: 'text', inputmode: 'numeric', maxlength: '5', spellcheck: 'false', autocomplete: 'off',
      value: typed[key] ?? String(now ?? ''), disabled: !!S.busy || off, 'aria-invalid': String(s.bad), 'aria-describedby': id + '-err',
      oninput: (e) => { typed[key] = e.target.value.trim(); sync(); }, onkeydown: (e) => { if (e.key === 'Enter') apply(); } }),
    h('span.vk-unit', { 'aria-hidden': unit ? null : 'true' }, unit));
}

// The viewer: its list.

/** Opens the viewer, from any page; `site` lists only what that site keeps. */
function vkOpen(site = null) {
  S.db.eng = 'valkey';
  if (S.page !== 'databases') go('databases');
  Object.assign(S.vk, vkFresh(), { shown: true, site });
  $('page').parentElement.scrollTop = 0;
  refresh(true);
}
function vkClose() {
  Object.assign(S.vk, vkFresh(), { healthAt: 0 });
  $('page').parentElement.scrollTop = 0;
  refresh(true);
}

/** One step of the list, about 200 names, or `more` of it. */
async function vkLook(more = false) {
  const V = S.vk, n = ++V.asked, had = more ? V.list : null;
  const search = { text: V.q.trim(), kind: V.kind || null, site: V.site };
  let r;
  try {
    // Opened from a new project, the tab has not asked for the sites.
    if (!V.sites.length) V.sites = (await daemon({ cmd: 'sites' })).sites.map((s) => s.name);
    r = await daemon({ cmd: 'valkey_browse', ...search, from: had?.next || null });
  } catch (e) {
    if (n !== V.asked || !V.shown) return;
    if (more) return toast(String(e), true);
    Object.assign(V, { list: null, error: String(e) });
    return vkDraw();
  }
  if (n !== V.asked || !V.shown) return;
  // Valkey may name one twice, and a queue's names may be in two steps.
  const seen = new Set(had?.items.map((x) => x.key));
  const items = r.items.map((x) => ({ ...x, key: x.db + ':' + x.id, ends: x.left == null ? null : Date.now() + x.left * 1000 }))
    .filter((x) => !seen.has(x.key))
    .sort((a, b) => !a.site - !b.site || (a.site || '').localeCompare(b.site || '') || a.name.localeCompare(b.name, undefined, { numeric: true }));
  V.error = '';
  V.list = { items: [...had?.items || [], ...items], next: r.next, looked: (had?.looked || 0) + r.looked, names: r.names, memory: r.memory };
  // The sites that keep something here are known once the whole list is.
  if (!search.text && !search.kind && search.site === null) V.have = r.next ? null : [...new Set(V.list.items.map((x) => x.site).filter(Boolean))].sort();
  if (more) return vkDraw();
  const list = vkListed(), same = list.find((x) => x.key === V.item?.key);
  if (!same) return vkPick(list[0] || null);
  V.item = same;
  vkDraw();
  return vkRead();
}

/** The list as it shows: by kind, with Laravel's coded names and Horizon's own folded, unless one looks for them. */
function vkGroups() {
  const V = S.vk, q = V.q.trim();
  return VK_GROUPS.map((kind) => {
    const mine = V.list.items.filter((x) => x.kind === kind);
    return { kind, label: VK_KINDS.find((k) => k[0] === kind)[1], items: mine.filter((x) => q || !x.helper), folded: q ? [] : mine.filter((x) => x.helper), open: !!V.folds[kind] };
  }).filter((g) => g.items.length || g.folded.length);
}
const vkListed = () => vkGroups().flatMap((g) => [...g.items, ...(g.open ? g.folded : [])]);
/** A name may be of any bytes, and even empty. */
const vkName = (x) => x.name || x.full || '(no name)';
const vkTitle = (x) => (x.kind === 'session' ? x.name.slice(0, 4) + '…' + x.name.slice(-4) : vkName(x));

function vkRow(x, stop) {
  const q = S.vk.q.trim(), on = x.key === S.vk.item?.key;
  const name = q ? vkName(x) : x.helper ? x.name.replace(/[0-9a-f]{32,40}/, (code) => code.slice(0, 8) + '…') : vkTitle(x);
  const at = q ? name.toLowerCase().indexOf(q.toLowerCase()) : -1;
  const jobs = x.jobs && [thousands(x.jobs.waiting) + ' waiting', x.jobs.later && thousands(x.jobs.later) + ' later', x.jobs.running && thousands(x.jobs.running) + ' running'].filter(Boolean).join(', ');
  return h('button.vk-item' + (on ? '.is-active' : ''), { type: 'button', role: 'option', 'aria-selected': String(on), tabindex: x.key === stop ? '0' : '-1',
    'data-key': x.key, title: x.full, onclick: () => vkPick(x, true) },
  h('span.dv-ellipsis', {}, at < 0 ? name : [name.slice(0, at), h('span.vk-hit', {}, name.slice(at, at + q.length)), name.slice(at + q.length)]),
  h('span.t', {}, x.jobs ? '' : x.ends ? vkTime('left', x.ends) : 'stays'),
  h('span.s.dv-ellipsis', {}, [x.site || 'no site', jobs].filter(Boolean).join(' · ')));
}

function vkItems() {
  const V = S.vk, groups = vkGroups(), list = vkListed();
  if (!groups.length) return [vkNone()];
  // One stop for Tab; the arrow keys move from there (vkKey).
  const stop = (list.find((x) => x.key === V.item?.key) || list[0])?.key;
  return groups.map((g) => [
    V.kind ? null : h('div.vk-group', {}, g.label),
    g.items.map((x) => vkRow(x, stop)),
    g.folded.length ? [h('button.vk-fold', { type: 'button', 'aria-expanded': String(g.open), 'data-key': 'fold-' + g.kind, onclick: () => { V.folds[g.kind] = !g.open; vkDraw(); } }, twist(),
      g.kind === 'cache' ? thousands(g.folded.length) + ' with coded names' : 'Horizon’s own data, ' + many(g.folded.length, 'name')),
    g.open ? [h('div.vk-why', {}, g.kind === 'cache' ? 'Laravel names its rate limits, tags and locks like this.' : 'The numbers on Horizon’s dashboard. It keeps them up to date by itself.'),
      g.folded.map((x) => vkRow(x, stop))] : null] : null,
  ]).flat(Infinity).filter(Boolean);
}
/** `next`'s arrow, which turns down while its button is open. */
const twist = () => { const i = icon('next'); i.classList.add('vk-tw'); return i; };

function vkNone() {
  const V = S.vk, q = V.q.trim(), where = V.site === null ? '' : V.site ? ' in ' + V.site : ' without a site';
  return h('div.mx-none', {}, h('div.dv-strong', {}, V.list.next ? 'Nothing found yet' : 'Nothing found'),
    h('div.dv-sub.vk-none', {}, (q ? 'No name has “' + q + '” in it' : V.kind ? 'Nothing of this kind' : 'Nothing') + where + (V.list.next ? ' so far.' : '.')),
    btn('Show all', () => { Object.assign(V, { q: '', kind: '', site: null }); if ($('vk-q')) $('vk-q').value = ''; vkLook(); }));
}

/** Below the list, while there are more names. */
function vkMore() {
  const V = S.vk, l = V.list, searching = !!(V.q.trim() || V.kind || V.site !== null);
  if (!l.next) return [];
  const far = thousands(Math.min(l.looked, l.names)) + ' of ' + thousands(l.names) + ' names';
  return [h('div.vk-more', {}, h('span.dv-grow', {}, (searching ? 'Looked through ' : '') + far),
    h('button.dv-btn.tiny', { type: 'button', 'data-key': 'more', onclick: () => vkLook(true) }, searching ? 'Look further' : 'Show 200 more'))];
}

function vkBar() {
  const V = S.vk;
  // The sites that keep something here, or all of them while the whole list is not known.
  const sites = [...new Set([...(V.have || V.sites), V.site].filter(Boolean))].sort();
  return h('div.vk-bar', { id: 'vk-bar' },
    h('label.dv-search', {}, icon('search'), h('input.dv-input', { id: 'vk-q', type: 'search', placeholder: 'Search by name', 'aria-label': 'Search by name',
      value: V.q, spellcheck: 'false', autocomplete: 'off', oninput: (e) => vkSearch(e.target.value) })),
    h('div.dv-seg', { role: 'group', 'aria-label': 'Kind' }, VK_KINDS.map(([k, label]) =>
      h('button', { type: 'button', 'data-kind': k, 'aria-pressed': String(V.kind === k), onclick: () => { if (V.kind !== k) { V.kind = k; vkLook(); } } }, label))),
    h('div', { id: 'vk-site' }, dropdown('Site', V.site, [{ value: null, label: 'All sites' }, ...sites.map((s) => ({ value: s, label: s })), { value: '', label: 'No site' }],
      (s) => { V.site = s; vkLook(); })));
}
let vkTimer = null;
function vkSearch(q) {
  S.vk.q = q;
  clearTimeout(vkTimer);
  vkTimer = setTimeout(vkLook, 250);
}

function vkKey(e) {
  const V = S.vk, list = vkListed(), at = list.findIndex((x) => x.key === V.item?.key);
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault();
    const next = list[at + (e.key === 'ArrowDown' ? 1 : -1)];
    if (next) vkPick(next, true);
  } else if ((e.key === 'Delete' || e.key === 'Backspace') && V.item && !V.item.jobs && !V.value?.gone) {
    e.preventDefault();
    vkDelete(V.item);
  }
}

// The viewer: one name.

/** Shows what a name holds. */
async function vkPick(x, focus = false) {
  const V = S.vk, same = x && x.key === V.item?.key;
  if (!same) Object.assign(V, { item: x, value: null, rows: {}, det: false });
  vkDraw();
  if (focus) $('vk-items')?.querySelector('.is-active')?.focus();
  if (!same || V.value?.gone) await vkRead();
}
async function vkRead() {
  const V = S.vk, x = V.item, n = ++V.reads;
  if (!x) return;
  let v;
  try { v = await daemon({ cmd: 'valkey_read', db: x.db, id: x.id }); } catch (e) { v = { error: String(e) }; }
  if (n !== V.reads || !V.shown) return;
  if (v.queue) {
    x.jobs = { waiting: v.queue.waiting.total, later: v.queue.later.total, running: v.queue.running.total };
    if (!x.jobs.waiting && !x.jobs.later && !x.jobs.running) v = { gone: true };
  } else if (!v.gone && !v.error) x.ends = v.left == null ? null : Date.now() + v.left * 1000;
  V.value = v;
  vkDraw();
}

const VK_OF = { cache: 'Cache', session: 'Session', other: 'Other data' };
const VK_FORMAT = { number: 'A number', text: 'Text', json: 'JSON', php: 'PHP’s own format', 'php text': 'PHP’s own format, a text', odd: 'Not text',
  list: 'A list', scores: 'Scores', set: 'A set', fields: 'Fields' };

function vkView() {
  const V = S.vk, x = V.item, v = V.value;
  const view = (...kids) => h('div.mx-view', { id: 'vk-view', 'data-of': x?.key }, kids);
  if (!x) return view(h('div.vk-mid.dv-sub', {}, 'Pick a name to see what is in it.'));
  if (v?.gone) return view(h('div.vk-mid', {}, h('h2', {}, x.jobs ? 'The queue is empty' : 'It is gone'),
    h('p', {}, x.jobs ? 'Its jobs ran, or were deleted.' : 'Its time was over, or the site removed it.'), btn('Refresh', () => vkLook())));
  const n = x.jobs && x.jobs.waiting + x.jobs.later + x.jobs.running;
  const what = x.jobs ? ['Queue', many(n, 'job')] : [VK_OF[x.kind] || 'Queue', v?.bytes == null ? '' : vkSize(v.bytes)];
  return view(
    h('div.mx-head', {},
      h('div.mx-headtop', {}, h('h2.mx-subject', {}, vkTitle(x)), x.jobs ? null : h('div.mx-acts', {}, btn('Delete…', () => vkDelete(x)))),
      h('div.vk-line', {}, [what[0] + (x.site ? ' of ' + x.site : ', of no site Devid can name'), what[1]].filter(Boolean).join(' · ')),
      h('div.vk-line', {}, x.jobs ? 'Each job stays until a worker runs it' : x.ends ? vkTime('line', x.ends) : 'Stays until it is deleted')),
    h('div.mx-content', { id: 'vk-content' }, !v ? null : v.error ? h('div.dv-error', { role: 'alert' }, v.error) : [v.queue ? vkQueue(x, v.queue) : vkValue(v),
      h('button.vk-det', { type: 'button', 'aria-expanded': String(V.det), 'data-f': 'det', onclick: () => { V.det = !V.det; vkDraw(); } }, twist(), 'Details'),
      V.det ? h('div.vk-dett', {}, (v.queue ? [['Names', v.queue.names.join('\n')], ['Type', 'list']]
        : [['Name', x.full], ['Type', v.type], ['Written as', VK_FORMAT[v.format] + (v.class ? ', ' + aOrAn(v.class) + ' object' : '')]])
        .concat([['Database', String(x.db)]]).map(([k, t]) => vkTr('', k, t))) : null]));
}

const vkTr = (cls, k, v, faint = false) => h('div.vk-tr' + cls, {}, h('span.k', {}, k), h('span.v' + (faint ? '.is-faint' : ''), {}, v));
const vkOdd = (bytes) => 'Data that cannot be shown as text, ' + vkSize(bytes);
/** A value beside its name: [what it says, whether that is Devid's word and not the value's]. */
function vkCell(node) {
  if (node === null) return ['null', true];
  if (typeof node === 'string') return node ? [node, false] : ['empty', true];
  if (node.odd != null) return [vkOdd(node.odd), true];
  return [node.total ? many(node.total, node.list ? 'row' : 'field') : 'empty', true];
}

/** A table's rows; one that holds more opens and closes. Only a short one is open from the start. */
function vkRows(t, path, depth = 0, cls = '') {
  const rows = t.rows.flatMap(([k, node], i) => {
    const here = path + '/' + i, deep = !!node?.rows?.length, open = deep && (S.vk.rows[here] ?? (!depth && node.total <= 4));
    const name = t.list ? String(Number(k) + 1) : k, [shown, faint] = vkCell(node);
    const line = vkTr(cls, deep ? h('button.vk-twist', { type: 'button', 'aria-expanded': String(open), 'data-f': here, onclick: () => { S.vk.rows[here] = !open; vkDraw(); } }, twist(), name) : name, shown, faint);
    if (depth) line.firstElementChild.style.paddingLeft = depth * 16 + 'px';
    return open ? [line, ...vkRows(node, here, depth + 1)] : [line];
  });
  return t.total > t.rows.length ? [...rows, vkCut(t.rows.length, t.total, 'row')] : rows;
}
const vkCut = (shown, total, word) => h('div.vk-cut', {}, 'The first ' + thousands(shown) + ' of ' + many(total, word) + '.');

function vkValue(v) {
  const table = (rows) => h('div.vk-table', {}, rows);
  const part = v.cut && !(v.value?.total > v.value?.rows?.length) ? h('div.vk-cut', {}, 'Only the first ' + vkSize(v.cut) + ' of ' + vkSize(v.bytes) + '.') : null;
  const cut = v.total > (v.value?.length ?? 0) && Array.isArray(v.value) ? vkCut(v.value.length, v.total, 'row') : null;
  if (v.as === 'odd') return h('div.vk-odd', {}, vkOdd(v.cut ? v.bytes : v.value?.odd ?? v.bytes));
  if (v.as === 'table') return [table(vkRows(v.value, '')), part];
  if (v.as === 'list') return [table(vkRows({ list: true, total: v.value.length, rows: v.value.map((x, i) => [i, x]) }, '', 0, '.is-num')), cut];
  if (v.as === 'set') return [table(v.value.map((x) => vkTr('.is-set', vkCell(x)[0], ''))), cut];
  if (v.as === 'scores') return [table([vkTr('.is-score.is-head', 'Name', 'Score'), v.value.map(([name, score]) => vkTr('.is-score', name, vkCell(score)[0]))]), cut];
  if (v.as === 'fields') return [table(vkRows({ total: v.value.length, rows: v.value }, '')), cut];
  const [shown, faint] = vkCell(v.value);
  return [faint ? h('div.dv-sub', {}, shown) : h('pre.mx-pre', {}, shown), part];
}

function vkQueue(x, q) {
  const part = (key, label, word, about) => !q[key].total ? [] : [
    h('div.vk-jobh', {}, label, h('span.n', {}, thousands(q[key].total)), about ? tip(about) : null),
    q[key].jobs.map((j, i) => vkJob(x, j, key, key === 'waiting' && !i)),
    q[key].total > q[key].jobs.length ? vkCut(q[key].jobs.length, q[key].total, word) : null];
  return [part('running', 'Running', 'running job'),
    part('waiting', 'Waiting', 'waiting job', 'They run once a worker does: php artisan queue:work in the project, or as a command on the site’s page.'),
    part('later', 'Later', 'later job')];
}

const aOrAn = (word) => (/^[aeiou]/i.test(word) ? 'an ' : 'a ') + word;
const vkJobName = (j) => (j.name ? j.name + ' job' : 'job');
function vkJob(x, j, key, first) {
  const open = S.vk.rows[j.id] ?? first, added = j.added ? vkTime('ago', j.added * 1000) : null;
  const sub = key === 'later' ? vkTime('runs', j.due * 1000) : key === 'waiting' ? added || 'waiting' : [j.tries ? 'try ' + j.tries : 'running', added ? [' · ', added] : null];
  return [
    h('div.vk-job', {},
      h('button.vk-jobt', { type: 'button', 'aria-expanded': String(open), 'data-f': j.id, onclick: () => { S.vk.rows[j.id] = !open; vkDraw(); } }, twist(),
        h('span.dv-grow', {}, h('span.vk-name.dv-strong', {}, j.name || 'A job'), h('span.vk-name.dv-sub', {}, sub))),
      // A worker has the running ones already.
      key === 'running' ? null : h('button.dv-btn.ghost.small-icon', { type: 'button', 'aria-label': 'Delete this ' + vkJobName(j) + '…', title: 'Delete this job…',
        onclick: () => vkDeleteJob(x, j, key) }, icon('trash'))),
    open ? h('div.vk-jobd.vk-table', {}, j.data?.rows?.length ? vkRows(j.data, j.id) : h('div.dv-sub', {}, typeof j.data === 'string' && j.data ? j.data : j.data?.odd ? vkOdd(j.data.odd) : 'It carries no data of its own.')) : null];
}

/** Asks, deletes one name, and shows the next one. */
async function vkDelete(x) {
  const V = S.vk, title = vkTitle(x), name = title.length > 60 ? title.slice(0, 59) + '…' : title;
  const [question, effect] = x.kind === 'session' ? ['Delete this session?', 'Whoever uses this session is signed out' + (x.site ? ' of ' + x.site : '') + '.']
    : ['Delete ' + name + '?', x.kind === 'cache' ? (x.site || 'The site') + ' makes it again when it needs it.'
      : 'Devid cannot tell what ' + (x.site || 'your site') + ' uses it for, and it cannot be brought back.'];
  const focus = () => $('vk-items')?.querySelector('.is-active')?.focus();
  if (!await ask(question, effect, 'Delete', true)) return focus();
  let r;
  try { r = await daemon({ cmd: 'valkey_delete', db: x.db, id: x.id }); } catch (e) { toast(String(e), true); return; }
  toast(r.deleted ? 'Deleted ' + name : name + ' was gone already');
  if (!V.list) return;
  const list = vkListed(), at = list.findIndex((y) => y.key === x.key);
  vkDrop([x.key]);
  if (!V.list.items.length) return vkLook();
  vkPick(list[at + 1] || list[at - 1] || null, true);
}
const vkDrop = (keys) => {
  const l = S.vk.list, left = l.items.filter((x) => !keys.includes(x.key));
  l.names = Math.max(left.length, l.names - (l.items.length - left.length));
  l.items = left;
};

async function vkDeleteJob(x, j, key) {
  const when = key === 'later' ? (j.due * 1000 > Date.now() ? 'Due in ' + vkWords(Math.ceil(j.due - Date.now() / 1000)) + '. ' : '') : j.added ? capital(vkSay('ago', j.added * 1000)) + '. ' : '';
  if (!await ask('Delete this ' + vkJobName(j) + '?', when + 'This job will not run.', 'Delete', true)) return;
  try {
    const r = await daemon({ cmd: 'valkey_delete', db: x.db, id: x.id, job: j.id });
    if (r.deleted) toast('Deleted ' + aOrAn(vkJobName(j)), false, 'It will not run.');
    else toast('That job is gone already', false, 'A worker may have taken it.');
  } catch (e) { toast(String(e), true); }
  if (S.vk.item === x) vkRead();
}

// The viewer: drawing it.

const vkSub = () => {
  const l = vkServer().state === 'running' && S.vk.list;
  return !l ? '' : (l.names ? many(l.names, 'item') + ' · ' : '') + vkMemory(l.memory);
};

/** Whether the list shows, and not a word on why there is none. */
const vkHasList = () => vkServer().state === 'running' && !!S.vk.list?.names;

function vkPage() {
  const V = S.vk, d = vkServer(), mid = (title, sub, ...kids) => h('div.vk-mid', {}, h('h2', {}, title), h('p', {}, sub), kids);
  if (d.state !== 'running') {
    const start = () => (d.state === 'off' || d.state === 'not installed' ? startDb('valkey', d.series)
      : act('Starting Valkey…', () => daemon({ cmd: 'service_start', service: 'valkey' }), 'Started Valkey', 'db-start'));
    return mid('Valkey ' + (DB_IDLE[d.state] || 'is off'), d.error || 'What was in it stays on ' + OS.here + '.', d.state === 'starting' ? null : busyBtn('db-start', 'Start Valkey', start, 'primary'));
  }
  if (V.error) return mid('Valkey did not answer', V.error, btn('Try again', () => vkLook()));
  if (!V.list) return h('div.vk-mid.dv-sub', {}, 'Asking Valkey…');
  if (!V.list.names) return mid('Nothing in Valkey yet', 'Once a site uses it, its cache, waiting jobs and sessions are listed here.', V.sites.length ? h('div.vk-env', {}, vkUse('primary')) : null);
  return [h('div', { id: 'vk-warn' }, vkWarn()), vkBar(),
    h('div.mx-body', {},
      h('div.vk-list', {}, h('div.vk-items', { id: 'vk-items', role: 'listbox', 'aria-label': 'What is in Valkey', onkeydown: vkKey }, vkItems()),
        h('div', { id: 'vk-more' }, vkMore())),
      vkView())];
}
const vkWarn = () => {
  const m = S.vk.list.memory;
  return m.raise ? [h('div.vk-warn', { role: 'status' }, h('div.dv-grow', {}, h('b', {}, VK_FULL + '.'), ' ' + VK_THEN), vkRaiseBtn(m))] : [];
};

/** Draws the viewer's parts where they are, so the search field keeps its caret and the list its place. */
function vkDraw() {
  const V = S.vk, box = $('vk-items');
  renderChrome();
  if (!V.shown || S.page !== 'databases') return;
  if (!box || !vkHasList()) return renderPage();
  hideTip();
  const active = document.activeElement, key = active?.dataset?.key, f = active?.dataset?.f;
  const at = box.scrollTop, view = $('vk-view'), read = view.dataset.of === V.item?.key ? $('vk-content')?.scrollTop : 0;
  box.replaceChildren(...vkItems());
  box.scrollTop = at;
  $('vk-more').replaceChildren(...vkMore());
  $('vk-warn').replaceChildren(...vkWarn());
  for (const b of $('vk-bar').querySelectorAll('[data-kind]')) b.setAttribute('aria-pressed', String(b.dataset.kind === V.kind));
  if (!menuOpen) $('vk-site').replaceWith(vkBar().querySelector('#vk-site'));
  view.replaceWith(vkView());
  if (read && $('vk-content')) $('vk-content').scrollTop = read;
  // What had the focus is a new element now.
  const again = (attr, value) => [...document.querySelectorAll('#page [data-' + attr + ']')].find((el) => el.dataset[attr] === value)?.focus({ preventScroll: true });
  if (key) again('key', key);
  else if (f) again('f', f);
}

/** Each second while the viewer shows: the times, and what is over by them. */
function vkTick() {
  const V = S.vk, now = Date.now(), over = (x) => x.ends && x.ends <= now;
  if (!V.list || !vkHasList()) return;
  for (const el of document.querySelectorAll('#page [data-say]')) {
    const say = vkSay(el.dataset.say, Number(el.dataset.at));
    if (el.textContent !== say) el.textContent = say;
  }
  const gone = V.list.items.filter((x) => over(x) && x.key !== V.item?.key).map((x) => x.key);
  const mine = V.item && over(V.item) && V.value && !V.value.gone && !V.value.error;
  if (mine) V.value = { gone: true };
  if (gone.length) vkDrop(gone);
  if (mine || gone.length) vkDraw();
}

// ---------- site detail (Phase 8 A5: app type D-035, local port D-037, commands D-036) ----------

const siteHost = (s) => new URL(s.url).hostname;
const presetLabel = (key) => (PRESETS.find((p) => p[0] === key) || [key, key])[1];
/** The open site detail's site from the last `sites` reply; a site that is gone closes it. */
function openedSite() {
  const s = S.site && S.data.sites?.sites.find((x) => x.name === S.site);
  if (S.site && S.data.sites && !s) S.site = null;
  return s || null;
}

function openSite(name) {
  S.site = name;
  S.logPanel = null;
  if (name) forgetNode();
  closeMenu();
  $('page').parentElement.scrollTop = 0;
  renderChrome();
  renderPage();
}

/** A text field that saves on Enter or when it loses focus. */
function field(id, value, save, cls = '', extra = {}) {
  return h('input.dv-input' + (cls ? '.' + cls : ''), { id, value: value ?? '', spellcheck: 'false', autocomplete: 'off', disabled: !!S.busy,
    onchange: (e) => save(e.target.value.trim()), onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); }, ...extra });
}

const label = (id, title, sub) => h('label.dv-grow', { for: id }, h('div', {}, title), h('div.dv-sub', {}, sub));

function asPort(v, run) {
  const n = Number(v);
  if (Number.isInteger(n) && n > 0 && n < 65536) run(n);
  else { toast(v + ' is not a port (1 to 65535)', true); renderPage(); }
}

function siteDetail(s) {
  const st = S.status;
  const host = siteHost(s);
  const site = { site: s.name, cwd: '/' };
  const set = (fields, done) => act('Saving…', () => daemon({ cmd: 'app_set', ...site, ...fields }), done);
  const rel = s.docroot === s.path ? '.' : inFolder(s.docroot, s.path) ? s.docroot.slice(s.path.length + 1) : s.docroot;
  const typeSet = !!s.app?.preset;
  const installed = st.php.map((p) => p.version);
  const versions = installed.includes(s.php) ? installed : [...installed, s.php];
  const port = (p, busy, done) => act(busy, () => daemon({ cmd: 'app_port', ...site, port: p }), done);

  const node = siteNode(s, host, site);

  // Explanations sit in tooltips (the owner, 2026-11-22); what needs action, such as a missing PHP
  // or a busy port, stays on the page.
  const app = card(
    // D-065: said once, here; how to use them is in the tooltip.
    s.subdomains ? row(titled('Subdomains', 'One level of subdomains, such as shop.' + host + ', reaches this site too, with the same certificate. '
      + 'Laravel’s Route::domain(), WordPress networks and tenancy packages use them; the app sees the name in the Host header.'),
    h('span.dv-mono.dv-select-text', {}, s.subdomains.replace('https://', ''))) : null,
    row(titled('Type', typeSet ? 'Set by you' + (s.detected ? '; detected: ' + presetLabel(s.detected) + '.' : '; nothing detected.')
      : s.detected ? 'Detected from the project files.' : 'Nothing detected; served as PHP, as before.'),
    typeSet ? btn('Use detected', () => act('Saving…', () => daemon({ cmd: 'app_reset', ...site }), host + ' follows detection again'), 'ghost') : null,
    dropdown('Type', s.preset, PRESETS.map(([key, name]) => ({ value: key, label: name + (key === s.detected ? ' (detected)' : '') })),
      (v) => set({ preset: v }, host + ' is now ' + presetLabel(v)))),
    row(titled('Serve as', { php: '.php files go to ' + OS.fpm + '; other files are served as they are.',
      static: 'Files only, from the web root; no PHP runs.',
      proxy: 'Every request goes to the dev server, WebSockets included.' }[s.mode] +
      ' In every mode, https://' + host + ' keeps its certificate from the Devid CA.'),
    h('div.dv-seg', { role: 'group', 'aria-label': 'Serve as' }, Object.entries(MODES).map(([m, name]) =>
      h('button', { type: 'button', 'aria-pressed': String(s.mode === m), disabled: !!S.busy,
        onclick: () => { if (s.mode !== m) set({ mode: m }, host + ' is served as ' + name); } }, name)))),
    s.mode === 'php' && row(s.php_installed ? titled('PHP version', s.isolated ? 'This site\'s own version.' : 'The default version.')
      : text('PHP version', 'PHP ' + s.php + ' is not installed; install it on the PHP page.'),
      dropdown('PHP version for ' + host, s.php, versions.map((v) => ({ value: v, label: 'PHP ' + v + (v === st.default_php ? ' (default)' : '') })),
        (version) => act('Switching…', () => daemon({ cmd: 'isolate', version, ...site }), host + ' now uses PHP ' + version))),
    s.mode !== 'proxy' && row(titled('Web root', 'Inside the project folder; "." is the folder itself.', 'app-root'),
      field('app-root', rel, (v) => { if (v && v !== rel) set({ root: v }, 'Web root: ' + v); }, 'dv-mono')),
    s.mode === 'static' && row(titled('Single-page app', 'Paths with no file load index.html, for client-side routing.', 'app-spa'),
      h('input.dv-switch', { id: 'app-spa', type: 'checkbox', role: 'switch', checked: !!s.spa, disabled: !!S.busy,
        onchange: (e) => set({ spa: e.target.checked }, e.target.checked ? 'Single-page app on' : 'Single-page app off') })),
    s.mode === 'proxy' && row(titled('Forward to', 'The port the dev server listens on. Commands get it as PORT.', 'app-up'), h('span.dv-sub.dv-mono', {}, 'localhost:'),
      field('app-up', String(s.upstream), (v) => asPort(v, (n) => { if (n !== s.upstream) set({ upstream: n }, 'Forwarding to localhost:' + n); }),
        'dv-mono.port', { inputmode: 'numeric' })),
    node.rows);

  const local = card(
    row(titled('Also serve on a local port', 'Plain HTTP on 127.0.0.1, for a tunnel or a tool that needs a fixed port.', 'app-porton'),
      h('input.dv-switch', { id: 'app-porton', type: 'checkbox', role: 'switch', checked: !!s.port, disabled: !!S.busy,
        onchange: (e) => port(e.target.checked ? null : 0, 'Saving…', (r) => r.port ? host + ' is also served on 127.0.0.1:' + r.port : 'Local port off') })),
    s.port && row(titled('Port', 'http://127.0.0.1:' + s.port, 'app-port'),
      s.port_busy ? h('span.dv-chip.warn', {}, 'In use') : h('span.dv-chip.ok', {}, 'Serving'),
      field('app-port', String(s.port), (v) => asPort(v, (n) => { if (n !== s.port) port(n, 'Saving…', host + ' is also served on 127.0.0.1:' + n); }),
        'dv-mono.port', { inputmode: 'numeric' })),
    s.port_busy && row(h('div.dv-grow.dv-sub', { role: 'status' }, 'In use by ' + s.port_busy + '. Devid serves it once the port is free.'),
      btn('Check again', () => port(null, 'Checking…', 'Checked port ' + s.port))));

  const cmds = s.commands || [];
  const running = cmds.filter((c) => c.state === 'running').length;
  const req = (cmd, name) => daemon({ cmd, ...site, name: name ?? null });
  const started = (r) => {
    if (r.warning) toast(r.warning, true);
    const bad = r.results.filter((x) => !x.ok);
    if (bad.length) toast(bad.map((x) => x.name + ': ' + x.error).join('; '), true);
    const ok = r.results.filter((x) => x.ok).map((x) => x.name);
    return ok.length ? 'Started ' + andList(ok) : '';
  };
  const panel = S.logPanel && cmds.find((c) => c.name === S.logPanel);
  let box = null;
  if (panel) {
    if (S.log.name !== panel.log) pickLog(panel.log, false);
    box = h('div.dv-log.is-panel', { id: 'logbox', role: 'log', tabindex: '0', 'aria-label': 'Log of ' + panel.name });
    fillLog(box);
  }
  return [
    h('h2.dv-h2', {}, 'App'), app,
    h('h2.dv-h2', {}, 'Local port'), local,
    h('div.dv-head', {}, h('h2.dv-h2', {}, 'Commands ', h('span.dv-light', {}, '(' + cmds.length + ')'),
      tip('Commands run in ' + s.path + ' with ' + OS.path + '. They start when you press Start' +
        (s.on_demand ? ', or with a visit when on demand,' : '') + ' and never at login. A command that asks a question stops with an error; its log says why.' +
        (s.vite?.tls === 'devid' ? ' Vite started here gets this site\'s certificate, so it serves HTTPS and Safari loads it.' : ''))),
      h('div.dv-tools', {},
        cmds.length ? btn([icon('play'), 'Start all'], () => act('Starting…', () => req('command_start'), started), '', { disabled: !!S.busy || running === cmds.length }) : null,
        cmds.length ? btn([icon('stop'), 'Stop all'], () => act('Stopping…', () => req('command_stop'),
          (r) => r.stopped.length ? 'Stopped ' + andList(r.stopped) + sleepsNote(r, host) : 'Nothing was running'), '', { disabled: !!S.busy || !running }) : null,
        btn([icon('plus'), 'Add command'], () => addCommand(s), 'primary'))),
    card(cmds.length ? [...cmds.map((c) => commandRow(c, req, s.on_demand, host, ndOld(c, node.version))), viteNote(s)] : h('div.dv-empty', {}, h('div.dv-strong', {}, 'No commands yet'),
      h('div.dv-sub', {}, 'Add the commands you run in ' + OS.term + ' for this project, such as a dev server or a queue worker.'))),
    panel && h('div.dv-logbar', {}, h('span.dv-strong', {}, 'Log'),
      h('span.dv-sub.dv-mono.dv-grow.dv-ellipsis', {}, [st.home || '~/.devid', 'log', panel.log].join(SEP)),
      btn('Hide', () => { S.logPanel = null; renderPage(); }, 'ghost')),
    box,
    ...(s.mode === 'proxy' ? [
      h('h2.dv-h2', {}, 'On demand', tip('Devid starts a command when someone opens ' + host + ' and stops it when the site has been idle; ' +
        'while it sleeps it uses no memory. A page still waiting after 5 s shows a Starting page with the log. With nginx, Caddy and Apache.')),
      onDemandCard(s, host, set, cmds),
    ] : []),
    h('h2.dv-h2', {}, 'Share', tip('Uses the cloudflared already on ' + OS.here + '; your own Cloudflare tunnel is never touched. ' +
      'Links the app builds from APP_URL still point at ' + host + '.')),
    shareCard(s, host),
  ];
}

/** D-056: a Laravel site's Vite stays on plain HTTP, which Safari blocks, until APP_URL names the site.
 *  It needs action, so it stays on the page (D-055). */
function viteNote(s) {
  if (s.vite?.tls !== 'app_url') return null;
  const now = s.vite.app_url ? 'it is ' + s.vite.app_url : 'it is not set';
  return row(h('div.dv-grow.dv-sub', { role: 'status' }, 'Vite runs on plain HTTP, which Safari blocks. Set ',
    h('span.dv-mono', {}, 'APP_URL=' + s.vite.want), ' in .env (' + now + '), then restart Vite.'));
}

// ---------- dev servers on demand (Phase 10 O5, D-054) ----------

/** The idle times offered for an on-demand command, in minutes; 0 never stops it. */
const IDLE_STOPS = [[5, 'After 5 min'], [10, 'After 10 min'], [15, 'After 15 min'], [30, 'After 30 min'], [60, 'After 1 hour'], [0, 'Never']];

const onDemandTitle = (od) => od.command + ' starts with the first visit' + (od.idle_stop ? ' and stops after ' + od.idle_stop + ' min idle' : '');

/** The Sites table's chip: "Sleeping" while the command waits for a visit, "On demand" while it runs. */
function onDemandChip(s) {
  const od = s.on_demand;
  if (!od) return null;
  const title = onDemandTitle(od);
  return od.state === 'sleeping' ? h('span.dv-chip.muted', { title }, 'Sleeping')
    : od.state === 'failed' ? h('span.dv-chip.warn', { title: od.command + ' exited; the next visit starts it again' }, 'On demand')
    : h('span.dv-chip.accent', { title }, 'On demand');
}

/** "; dev sleeps until the next visit to x.test" for the on-demand commands a stop put to sleep. */
const sleepsNote = (r, host) => r.sleeping?.length ? '; ' + andList(r.sleeping) + ' sleeps until the next visit to ' + host : '';

/** The site detail's On demand card (the board "Devid — Dev servers on demand (Phase 10 O5)"): a switch,
 *  then which command and how long it may be idle. The command's own row says whether it sleeps or
 *  runs, and the heading's tooltip says what on demand does, so the card does not repeat either. */
function onDemandCard(s, host, set, cmds) {
  const od = s.on_demand;
  const starts = (name, minutes) => name + ' starts with the first visit to ' + host + (minutes ? ' and stops after ' + minutes + ' min idle' : ' and keeps running');
  const toggle = h('input.dv-switch', { id: 'od-on', type: 'checkbox', role: 'switch', checked: !!od, disabled: !!S.busy || !cmds.length,
    onchange: (e) => e.target.checked
      ? set({ on_demand: cmds[0].name, idle_stop: 10 }, starts(cmds[0].name, 10))
      : set({ on_demand: '' }, host + ' is not on demand; its commands start when you press Start') });
  // Without a command the switch is off and disabled, so the reason stays on the page.
  const sw = row(cmds.length ? titled('Start on the first visit', null, 'od-on')
    : h('div.dv-grow', {}, h('label', { for: 'od-on' }, 'Start on the first visit'), h('div.dv-sub', {}, 'Add the command that starts the dev server first.')), toggle);
  if (!od) return card(sw);
  // A time set from the CLI that is not in the list still shows, before Never.
  const stops = IDLE_STOPS.some(([m]) => m === od.idle_stop) ? IDLE_STOPS
    : [...IDLE_STOPS.slice(0, -1), [od.idle_stop, 'After ' + od.idle_stop + ' min'], IDLE_STOPS[IDLE_STOPS.length - 1]];
  return card(sw,
    row(titled('Command', 'The first request waits for it; later ones go straight to the dev server.'),
      h('div.dv-seg', { role: 'group', 'aria-label': 'Command that starts with the first visit' }, cmds.map((x) =>
        h('button.dv-mono', { type: 'button', 'aria-pressed': String(x.name === od.command), disabled: !!S.busy,
          onclick: () => { if (x.name !== od.command) set({ on_demand: x.name, idle_stop: od.idle_stop }, starts(x.name, od.idle_stop)); } }, x.name)))),
    row(titled('Stop when idle', 'No requests and no open tab; a tab\'s hot reload counts as one.'),
      dropdown('Stop ' + od.command + ' when idle', String(od.idle_stop), stops.map(([m, l]) => ({ value: String(m), label: l })),
        (v) => set({ on_demand: od.command, idle_stop: Number(v) }, starts(od.command, Number(v))))));
}

/** Share (D-037): a temporary trycloudflare.com link to the site, until Stop sharing. */
function shareCard(s, host) {
  const sh = s.share;
  const on = sh && (sh.state === 'running' || sh.state === 'starting');
  const req = (cmd) => daemon({ cmd, site: s.name, cwd: '/' });
  return card(
    row(titled('Share on the internet', 'A temporary trycloudflare.com link to ' + host + '; anyone with it can open the site until you stop sharing.'),
      sh?.state === 'starting' ? h('span.dv-sub', { role: 'status' }, 'Connecting…') : null,
      on ? btn('Stop sharing', () => act('Stopping…', () => req('share_stop'), 'Stopped sharing ' + host))
        : busyBtn('share', 'Share', () => act('Starting cloudflared…', () => req('share_start'),
          (r) => r.url ? 'Shared at ' + r.url : 'cloudflared is still connecting; the link shows here', 'share'))),
    sh?.url && row(h('span.dv-dot.ok', { 'aria-hidden': 'true' }), h('div.dv-grow.dv-mono.dv-ellipsis.dv-select-text', {}, sh.url),
      btn('Copy', () => act('Copying…', () => invoke('copy_url', { name: s.name, share: true }), (m) => m))),
    sh?.state === 'exited' && row(h('div.dv-grow.dv-sub', { role: 'alert' }, 'cloudflared stopped. Its log, ' + sh.log + ', is on the Logs page.'),
      busyBtn('share', 'Share again', () => act('Starting cloudflared…', () => req('share_start'),
        (r) => r.url ? 'Shared at ' + r.url : 'cloudflared is still connecting; the link shows here', 'share'))));
}

/** `od` is the site's `on_demand` (D-054): its command sleeps when stopped and shows how long it is idle.
 *  `old`: it still runs on the Node.js the site had before (D-072). */
function commandRow(c, req, od, host, old) {
  const on = c.state === 'running';
  const failed = c.state === 'exited' && c.code !== 0;
  const isOd = od?.command === c.name;
  const idle = isOd && on && od.idle_for != null ? ' · idle ' + Math.floor(od.idle_for / 60) + ' min' : '';
  // On demand, "starting" means it runs but its port does not accept yet; the chip's tooltip says when it starts and stops.
  const state = on ? (isOd && od.state === 'starting' ? 'Starting' : 'Running') + ' · pid ' + c.pid + idle
    : c.state === 'exited' ? (c.code != null ? 'Exited with code ' + c.code : 'Ended by signal ' + c.signal)
    : isOd ? 'Sleeping' : 'Stopped';
  const logOpen = S.logPanel === c.name;
  const toggleLog = () => { S.logPanel = logOpen ? null : c.name; renderPage(); };
  const start = () => act('Starting ' + c.name + '…', () => req('command_start', c.name), (r) => {
    if (r.warning) toast(r.warning, true);
    return 'Started ' + c.name;
  });
  const stop = () => act('Stopping ' + c.name + '…', () => req('command_stop', c.name), (r) => 'Stopped ' + c.name + sleepsNote(r, host));
  const again = () => act('Restarting ' + c.name + '…', async () => {
    await req('command_stop', c.name);
    return req('command_start', c.name);
  }, 'Restarted ' + c.name);
  return row(h('span.dv-dot' + (on ? '.ok' : failed ? '.bad' : ''), { 'aria-hidden': 'true' }),
    h('div.dv-grow', {},
      h('div.dv-line', {}, h('span.dv-mono.dv-strong', {}, c.name),
        isOd ? h('span.dv-chip.accent', { title: onDemandTitle(od) }, 'On demand') : null,
        old ? h('span.dv-chip.warn', { title: 'Node.js ' + c.node }, 'Runs on the old Node.js') : null,
        h('span.dv-sub', { role: 'status' }, state)),
      h('div.dv-sub.dv-mono.dv-ellipsis', {}, c.run)),
    old ? btn('Restart', again, '', { 'aria-label': 'Restart ' + c.name }) : null,
    on ? btn([icon('stop'), 'Stop'], stop, '', { 'aria-label': 'Stop ' + c.name })
      : btn([icon('play'), 'Start'], start, '', { 'aria-label': 'Start ' + c.name }),
    h('button.dv-btn.ghost.icon', { type: 'button', 'aria-pressed': String(logOpen), 'aria-label': 'Log of ' + c.name, title: 'Log', onclick: toggleLog }, icon('logs')),
    moreBtn('More for ' + c.name, () => [
      { header: c.name },
      on && { label: 'Restart', run: again },
      { label: logOpen ? 'Hide log' : 'Show log', run: toggleLog },
      '-',
      { label: 'Remove…', danger: true, run: async () => {
        if (await ask('Remove ' + c.name + '?', (on ? 'It is stopped first. ' : '') + 'Devid forgets the command; its log stays as ' + c.log + '.', 'Remove', true))
          act('Removing…', () => req('command_remove', c.name), 'Removed ' + c.name);
      } },
    ]));
}

/** The prototype's "Add a command" dialog: a name, a shell line, and the site's suggestions. */
function addCommand(s) {
  const f = { name: '', run: '', error: '' };
  const unsaved = changedFrom(f, ['name', 'run']);
  const save = async () => {
    const name = f.name.trim();
    const run = f.run.trim();
    if (!name || !run) { f.error = 'Fill in a name and a command.'; draw(); return; }
    try {
      await daemon({ cmd: 'command_add', site: s.name, cwd: '/', name, run });
      closeDialog();
      toast('Added ' + name + '; press Start to run it');
      refresh(true);
    } catch (e) { f.error = String(e); draw(); }
  };
  const draw = () => showDialog(h('div.dv-dialog', { role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'add-t' },
    h('h2', { id: 'add-t' }, 'Add a command to ' + siteHost(s)),
    h('p.dv-sub', {}, 'It runs in ' + s.path + ' and stays stopped until you press Start.'),
    h('div.dv-form', {},
      h('label.dv-field', {}, 'Name', h('input.dv-input.dv-mono', { value: f.name, placeholder: 'dev', 'aria-label': 'Name', 'data-focus': true,
        spellcheck: 'false', autocomplete: 'off', oninput: (e) => { f.name = e.target.value; } })),
      h('label.dv-field', {}, 'Command', h('input.dv-input.dv-mono', { value: f.run, placeholder: 'npm run dev', 'aria-label': 'Command',
        spellcheck: 'false', autocomplete: 'off', oninput: (e) => { f.run = e.target.value; }, onkeydown: (e) => { if (e.key === 'Enter') save(); } }))),
    s.suggestions?.length ? h('div.dv-sugg', {}, h('div.dv-sub', {}, 'Suggestions from this project'),
      h('div.dv-sugg-list', {}, s.suggestions.map((x) => h('button.dv-btn' + (f.run === x.run ? '.primary' : ''), { type: 'button',
        'aria-pressed': String(f.run === x.run), 'aria-label': 'Use ' + x.run, title: x.run,
        onclick: () => { Object.assign(f, { name: x.name, run: x.run, error: '' }); draw(); } }, x.name)))) : null,
    f.error ? h('p.dv-error', { role: 'alert' }, f.error) : null,
    h('div.dv-dialog-btns', {}, h('button.dv-btn', { type: 'button', onclick: closeDialog }, 'Cancel'),
      h('button.dv-btn.primary', { type: 'button', onclick: save }, 'Add command'))), closeDialog, unsaved);
  draw();
}

function phpPage(d) {
  const st = S.status;
  const installed = d.php.map((p) => p.version);
  const def = dropdown('Default PHP version', st.default_php, installed.map((v) => ({ value: v, label: 'PHP ' + v })), (version) =>
    act('Switching…', () => daemon({ cmd: 'php_use', version }), 'PHP ' + version + ' is now the default'));
  return [
    h('h2.dv-h2', {}, 'Default version'),
    card(row(text('Default PHP version', ['Used by sites that are not isolated, and by ', h('span.dv-mono', {}, 'php'), ' in ' + OS.term]), def)),
    h('h2.dv-h2', {}, 'Versions'),
    card(SUPPORTED_PHP.map((v) => {
      const p = d.php.find((x) => x.version === v);
      if (!p)
        return row(h('span.dv-vbadge.off', {}, v), text(h('span.dv-strong', {}, 'PHP ' + v), 'Not installed'),
          busyBtn('php-' + v, 'Install', () => act('Installing…', () => daemon({ cmd: 'php_install', version: v, from: null }), 'PHP ' + v + ' installed', 'php-' + v), 'primary'));
      const service = 'php-' + v;
      return row(h('span.dv-vbadge', {}, v),
        h('div.dv-grow', {}, h('div.dv-line', {}, h('span.dv-strong', {}, 'PHP ' + v),
          p.default ? h('span.dv-chip.accent', {}, 'Default') : null,
          p.status === 'failed' ? h('span.dv-chip.bad', {}, OS.fpm + ' failed') : null),
        h('div.dv-sub', {}, OS.fpm + ' ' + p.status + (p.pid ? ' (pid ' + p.pid + ')' : ''))),
        btn('Extensions', () => openExtensions(v)),
        btn('php.ini', () => act('Opening…', () => invoke('open', { target: { what: 'php_ini', version: v } }),
          (m) => { toast(m, false, 'Restart ' + OS.fpm + ' ' + v + ' after you save it.'); })),
        btn('Restart', () => restart(service)));
    })),
    h('p.dv-sub.dv-note', {}, OS.builds + ' Updates are in Settings.'),
  ];
}

// ---------- Node.js (D-072, Phase 21 N4) ----------

const ND_TOOLS = { bun: ['Bun', 'B'], pnpm: ['pnpm', 'P'], yarn: ['Yarn', 'Y'] };
const ND_MANAGERS = ['nvm', 'fnm', 'Volta', 'asdf', 'mise', 'nodenv'];
const ndLabel = (tool, series) => tool === 'node' ? 'Node.js ' + series : ND_TOOLS[tool][0];
const ndMajor = (version) => String(version || '').split('.')[0];
/** Whole megabytes, as `devid node install` says them. */
const ndMb = (bytes) => Math.max(1, Math.round(bytes / 1e6));

/** `node_list` starts a shell to read what a new terminal finds, so it is asked when the page or a site opens
 *  and after a change (`nodeKey`), not on every poll. */
const nodeKey = () => JSON.stringify([S.status?.node && { ...S.status.node, download: null }, S.status?.terminal?.on]);
function askNode() {
  const nd = S.nd, key = nodeKey();
  if (nd.asking && nd.askingKey === key) return nd.asking;
  nd.askingKey = key;
  const asking = nd.asking = daemon({ cmd: 'node_list' }).then((list) => {
    if (nd.asking === asking) Object.assign(nd, { list, key, at: Date.now() });
    return list;
  }, (e) => {
    if (nd.asking === asking) nd.asking = null;
    throw e;
  });
  return asking;
}
/** The list at hand, if nothing changed since; `later` runs once a newer one is here. */
function nodeNow(later) {
  const had = S.nd.key === nodeKey() ? S.nd.list : null;
  askNode().then((list) => { if (list !== had) later(); }, () => {});
  return had;
}
const forgetNode = () => { S.nd.asking = null; };
/** After a change: the new list, before the page draws it. */
async function nodeChanged(reply) {
  try {
    S.status = knownDatabases(await daemon({ cmd: 'status' }));
    await askNode();
  } catch { /* the page's own load asks again */ }
  return reply;
}

/** The newest builds in Devid's release and their sizes, asked once. Offline, the rows go without them. */
function loadNodeAvailable() {
  return S.nd.availAsking ||= daemon({ cmd: 'node_available' }).then((a) => { S.nd.avail = a; refresh(true); }, () => {});
}

async function loadNode() {
  if (!S.status.node) return {}; // an older daemon, which versionBanner tells about
  if (!S.nd.avail) loadNodeAvailable();
  return { list: nodeNow(refresh) || await askNode(), avail: S.nd.avail, dl: S.status.node.download };
}

const ndMine = (list, tool, series) => list.installed.find((i) => tool === 'yarn' ? i.tool === 'corepack' : i.tool === tool && (tool !== 'node' || i.series === series));
const ndOwn = (list, tool, series) => list.own.filter((o) => o.tool === tool && (tool !== 'node' || ndMajor(o.version) === series));
/** "24.24.0 (nvm)", "Corepack’s launcher". */
const ndOwnText = (o) => o.launcher ? (o.by || 'a') + (o.by ? '’s' : '') + ' launcher' + (o.version ? ' ' + o.version : '')
  : [o.version, '(' + (o.by || homeTilde(o.path)) + ')'].filter(Boolean).join(' ');
/** What a new terminal runs, from a reply's `terminal`: "yours, 24.24.0 (nvm)", "Devid’s, 26.15.1", or ''. */
function ndRuns(t) {
  if (t.runs === 'nothing') return '';
  if (t.runs === 'devid') return 'Devid’s, ' + t.text.replace(/^Devid's (Node\.js )?/, '');
  const own = S.nd.list?.own.find((o) => o.path === t.path);
  return 'yours, ' + (own ? ndOwnText(own) : t.text.replace(/^Node\.js /, ''));
}
/** What a site gets, from a choice in `node_list`: "Devid’s 26.15.1", "yours, 24.24.0 (nvm)"; '' for none. */
function ndGets(c, list) {
  if (c.version) return c.by === 'Devid' ? 'Devid’s ' + c.version : 'yours, ' + c.version + (c.by ? ' (' + c.by + ')' : '');
  return list.terminal.node.runs === 'own' ? ndRuns(list.terminal.node) : '';
}
const ndIsDevids = (value) => !!value && value !== 'own';
/** The default's series, for the sidebar and the Default chip: Devid's, or the one of the user's own. */
function ndDefault(node, list) {
  if (ndIsDevids(node?.default)) return node.default;
  const t = list?.terminal.node;
  const own = t?.runs === 'own' && list.own.find((o) => o.path === t.path);
  return ndMajor((own || (list?.usual.by !== 'Devid' && list?.usual))?.version);
}
/** The Node.js series that are here, Devid's or the user's, the newest first. */
const ndHere = (list) => [...new Set([...list.installed.filter((i) => i.tool === 'node').map((i) => i.series),
  ...list.own.filter((o) => o.tool === 'node').map((o) => ndMajor(o.version))])].filter(Boolean).sort((a, b) => b - a);

const ndPct = (dl) => ({ pct: dl.size ? Math.min(100, Math.round(100 * dl.got / dl.size)) : 0,
  text: !dl.size ? 'Starting…' : dl.got >= dl.size ? 'Setting up…' : 'Downloading · ' + Math.round(dl.got / 1e6) + ' of ' + ndMb(dl.size) + ' MB' });
/** An install's or an update's download, as its row shows it: this window's, or one from the CLI. */
function ndProgress(tool, series, theirs) {
  const own = S.nd.dl?.key === tool + (series || '') ? S.nd.dl : null;
  const dl = own || (theirs?.what === (tool === 'yarn' ? 'Corepack' : ndLabel(tool, series)) ? theirs : null);
  if (!dl) return null;
  return ndPct(dl);
}
const ndBar = (label, p) => h('div.dv-grow', {}, h('div.dv-strong', {}, label),
  h('progress.up-bar.nd-bar', { max: '100', value: p.pct, 'aria-label': 'Downloading ' + label }),
  h('div.up-meta.nd-meta', {}, h('span', {}, p.text), h('span', {}, p.pct + '%')));

/** Follows the daemon's download of `what` ("Node.js 26") until `stop`; once it is down, the rest is setting up. */
function followNode(dl, what, show) {
  const timer = setInterval(async () => {
    try {
      const x = (await daemon({ cmd: 'status' })).node?.download;
      if (x?.what === what) Object.assign(dl, { got: x.got, size: x.size });
      else if (dl.size) dl.got = dl.size;
      show();
    } catch { /* the next tick asks again */ }
  }, 500);
  return () => clearInterval(timer);
}

/** Whether new terminals miss Devid's commands and its PATH line is not there yet, so Add to PATH helps. */
const ndOffPath = (list) => !list.terminal.node.on_path && S.status.terminal?.on === false;
/** When a terminal finds Devid's copy, from a reply's `terminal`. */
const ndFinds = (t) => t.on_path ? 'Open a new terminal to use it.'
  : ndOffPath(S.nd.list) ? 'Add to PATH in its menu lets a terminal find it.' : 'A terminal finds it once Devid’s commands are on your PATH.';

/** Installs Devid's copy; where the user's own does the same job, asks first. */
async function installNode(tool, series) {
  if (S.busy || !S.nd.list) return;
  const label = ndLabel(tool, series), [own] = ndOwn(S.nd.list, tool, series), size = ndSize(tool, series);
  if (own && !await ask('You have ' + label + ' already', 'Yours is ' + ndOwnText(own) + ', and your sites can use it as it is. Devid’s own copy is another '
    + (size || 'one') + ' to download.', 'Install anyway', false, 'Devid’s copy gets Devid’s updates; yours keeps the version you gave it.')) return;
  if (S.busy) return;
  const dl = S.nd.dl = { key: tool + (series || ''), got: 0, size: 0 };
  const stop = followNode(dl, tool === 'yarn' ? 'Corepack' : label, renderPage);
  try {
    await act('Installing ' + label + '…', () => daemon({ cmd: 'node_install', tool, series: series || null }).then(nodeChanged), (r) => {
      toast('Installed ' + (tool === 'node' ? 'Node.js ' + r.version : tool === 'yarn' ? 'Yarn (Corepack ' + r.version + ')' : label + ' ' + r.version), false,
        r.own ? (tool === 'node' ? 'Your own stays the default; node' + series + ' runs this one.' : 'Your own ' + label + ' stays the default.')
          : !r.first ? '' : (tool === 'node' ? 'It is the default. ' : '') + ndFinds(r.terminal));
    });
  } finally {
    stop();
    S.nd.dl = null;
    renderPage();
  }
}

/** The download's size in words, with the Corepack that comes with the first Node.js; '' while it is not known. */
function ndSize(tool, series) {
  const a = S.nd.avail, build = tool === 'node' ? a?.node[series] : a?.[tool];
  if (!build?.size) return '';
  const corepack = tool === 'node' && !S.status.node?.installed.some((i) => i.tool === 'corepack') ? a.yarn.size || 0 : 0;
  return ndMb(build.size + corepack) + ' MB';
}

/** The default Node.js: a series of Devid's, or "own". Moving a terminal off the user's own asks first. */
async function useNode(to) {
  const use = (yes) => daemon({ cmd: 'node_use', tool: 'node', to, yes });
  const done = (r) => {
    if (r.ask) return;
    if (to === 'own') toast('Your own Node.js is the default', false, 'Devid’s stays installed.');
    else toast('Devid’s Node.js ' + to + ' is the default', false, r.terminal.runs === 'devid' ? 'Open a new terminal to use it.' : 'For your sites; the terminal needs one more step.');
  };
  let r = null;
  await act('Switching…', async () => { r = await use(false); return r.ask ? r : nodeChanged(r); }, done);
  if (!r?.ask) return;
  const mine = 'Devid’s ' + ndMine(S.nd.list, 'node', to)?.version, now = ndRuns(r.now), by = ndOwnBy(r.now);
  const message = r.then.runs === 'devid'
    ? (now ? 'A new terminal runs ' + now + '.' : 'A new terminal finds no Node.js.') + ' After this it runs ' + mine + ', also for npm and npx.'
    : 'A new terminal ' + (now ? 'runs ' + now + ', and still will: ' : 'still finds none: ')
      + (r.then.on_path ? ndOrder(by).why : 'Devid’s commands are not on your PATH.') + ' Your sites change to ' + mine + '.';
  if (await ask('Use Devid’s Node.js ' + to + ' in your terminal too?', message, 'Use Devid’s', false,
    (by || S.nd.list.own.find((o) => o.tool === 'node')?.by || 'Your own') + ' stays as it is, and so do the packages you installed with npm install -g. You can switch back here at any time.'))
    act('Switching…', () => use(true).then(nodeChanged), done);
}

const useTool = (tool, to) => act('Switching…', () => daemon({ cmd: 'node_use', tool, to, yes: true }).then(nodeChanged),
  (r) => { toast('The terminal uses ' + (to === 'own' ? 'your own ' : 'Devid’s ') + ndLabel(tool), false, to === 'own' ? 'Open a new terminal to use it.' : ndFinds(r.terminal)); });

async function removeNode(tool, series) {
  const list = S.nd.list, label = ndLabel(tool, series), tld = S.status.tld;
  const sites = tool === 'node' ? Object.keys(list.sites).filter((n) => list.sites[n] === series).map((n) => n + '.' + tld) : [];
  const ownAny = list.own.find((o) => o.tool === 'node'), [ownSame] = ndOwn(list, tool, series);
  const next = list.installed.filter((i) => i.tool === 'node' && i.series !== series).map((i) => i.series).sort((a, b) => b - a)[0];
  const said = [
    tool === 'node' && list.default === series && 'It is the default. ' + (ownAny ? 'Your own takes over, ' + ndOwnText(ownAny) + '.'
      : next ? 'Node.js ' + next + ' takes over.' : 'Sites that need Node.js stop working until you install one.'),
    sites.length && andList(sites) + (sites.length > 1 ? ' are' : ' is') + ' set to it, and ' + (ownSame ? (sites.length > 1 ? 'get' : 'gets') + ' yours instead, ' + ndOwnText(ownSame) + '.'
      : (sites.length > 1 ? 'go by their' : 'goes by its') + ' own files again.'),
  ].filter(Boolean);
  if (await ask('Remove Devid’s ' + label + '?', said.join(' ') || 'You can install it again here.', 'Remove', true,
    tool === 'node' ? 'Packages you added with npm install -g stay in ' + homeTilde(S.status.home || '~/.devid') + '.' : ''))
    act('Removing…', () => daemon({ cmd: 'node_remove', tool, series: series || null, yes: true }).then(nodeChanged), 'Removed Devid’s ' + label);
}

/** Whose the Node.js is that a reply's `terminal` runs: "nvm", or '' for one Devid cannot name. */
const ndOwnBy = (t) => S.nd.list?.own.find((o) => o.path === t.path)?.by || '';
/** Why a terminal runs the user's own first though Devid's is the default, what to do about it, and in which file. */
function ndOrder(by) {
  const file = (S.status.terminal?.files || []).filter((f) => f.has_line).pop()?.file || '';
  const name = homeTilde(file), manager = ND_MANAGERS.includes(by);
  if (WIN) return { why: 'Windows puts the system’s Path before yours.', fix: 'Take ' + (by ? by + '’s' : 'the other Node.js’s') + ' folder out of the system’s Path, then open a new terminal.' };
  if (/\.fish$/.test(file)) return { why: 'in fish, ' + (by || 'your own') + ' always comes first.', fix: 'To run Devid’s, use its name, such as node' + (S.status.node.default || '26') + '.' };
  return { file, why: manager ? by + '’s line comes after Devid’s in ' + (name || 'your shell’s startup file') + '.' : (by ? by + '’s' : 'its') + ' folder comes before Devid’s on your PATH.',
    fix: 'Move Devid’s line ' + (manager ? 'below it' : 'to the end of ' + (name || 'your shell’s startup file')) + ', then open a new terminal.' };
}
const openStartup = (file) => act('Opening…', () => invoke('open', { target: { what: 'startup_file', path: file } }),
  () => { toast('Opened ' + homeTilde(file), false, 'In your text editor.'); });
const warnRow = (title, sub, ...action) => h('div.dv-row.is-warn', { role: 'status' }, h('div.dv-grow', {}, h('div.dv-strong', {}, title), h('div.dv-sub', {}, sub)), action);

/** One version or tool: Devid's copy and the user's, side by side. */
function ndRow(d, tool, series) {
  const { list } = d, label = ndLabel(tool, series), mine = ndMine(list, tool, series), own = ndOwn(list, tool, series);
  const badge = h('span.nd-badge' + (mine || own.length ? '' : '.off'), { 'aria-hidden': 'true' }, tool === 'node' ? series : ND_TOOLS[tool][1]);
  const p = ndProgress(tool, series, d.dl);
  if (p) return row(badge, ndBar(label, p));
  // The user's copies by whose they are: "24.24.0, 24.22.3 (nvm)".
  const groups = new Map();
  for (const o of own) groups.set(o.by, (groups.get(o.by) || new Set()).add(o.version || ''));
  const yours = [...groups].map(([by, versions]) => [[...versions].filter(Boolean).join(', '), by && '(' + by + ')'].filter(Boolean).join(' ')).join(', ');
  const copy = (who, what, path) => h('span', { title: path }, h('span.nd-who', {}, who), ' ' + what);
  const offer = tool === 'node' ? d.avail?.node[series] : d.avail?.[tool], size = ndSize(tool, series);
  const offered = tool !== 'node' || list.series.includes(series);
  // Devid's `bun` is there only while it is the terminal's; `node26` always is.
  const offPath = mine && (tool === 'node' || mine.default) && ndOffPath(list);
  const actions = mine ? [
    offPath && { label: 'Add to PATH', title: 'Lets a terminal run ' + (tool !== 'node' ? tool : list.default === series ? 'node' : 'node' + series)
      + ', like Devid’s other commands. Adds one line to ' + pathFiles(S.status.terminal) + '.', run: () => setShellPath(true) },
    tool === 'node' && { label: 'Make default', disabled: list.default === series, run: () => useNode(series) },
    tool !== 'node' && !mine.default && { label: 'Use Devid’s in the terminal', run: () => useTool(tool, 'devid') },
    tool !== 'node' && mine.default && own.length && { label: 'Use yours in the terminal', run: () => useTool(tool, 'own') },
    // Devid's Node.js needs its Corepack: Yarn goes with the last one.
    !(tool === 'yarn' && list.installed.some((i) => i.tool === 'node')) && { label: 'Remove…', danger: true, run: () => removeNode(tool, series) },
  ].filter(Boolean) : [];
  return row(badge,
    h('div.dv-grow', {}, h('div.dv-line', {}, h('span.dv-strong', {}, label),
      tool === 'node' && ndDefault(list, list) === series ? h('span.dv-chip.accent', {}, 'Default') : null),
    h('div.dv-sub.nd-copies', {},
      // With Devid's Node.js as the default, the Default card says it for all of them (ndTerminalRows).
      mine ? copy('Devid’s', (tool === 'yarn' ? '· the version each project names' : mine.version) + (offPath && !ndIsDevids(list.default) ? ' · not on PATH' : ''), homeTilde(mine.dir)) : null,
      own.length ? copy('Yours', yours, [...new Set(own.map((o) => homeTilde(o.path)))].join('\n')) : null,
      mine || own.length ? null : h('span', {}, 'Not installed' + (offer?.problem ? ' · ' + offer.problem : size ? ' · ' + size : '')))),
    !mine && offered && !offer?.problem ? btn('Install', () => installNode(tool, series), '', { 'aria-label': 'Install ' + label + (size ? ', ' + size : '') }) : null,
    actions.length ? moreBtn(label + ' actions', () => actions) : null);
}

/** A site that is set to a version, or whose files ask for one. */
function ndSiteRow(d, c) {
  const host = c.site + '.' + S.status.tld, p = c.offer && ndProgress('node', c.offer, d.dl);
  return row(h('div.dv-grow', {}, h('button.dv-host', { type: 'button', onclick: () => { go('sites'); openSite(c.site); } }, host),
    h('div.dv-sub', {}, (c.set ? 'Set to ' + c.set : c.asked.file + ' asks for ' + c.asked.text) + (c.problem && !c.offer ? ', which Devid does not have' : ''))),
  c.problem ? [h('span.dv-chip.warn', { title: 'Until it is here, the site runs on ' + (ndGets(c, d.list) || 'no Node.js') + '.' }, 'Not here'),
    p ? h('span.dv-sub', {}, p.text) : c.offer ? btn('Install ' + c.offer, () => installNode('node', c.offer), '', { 'aria-label': 'Install Node.js ' + c.offer + ' for ' + host }) : null]
    : h('span.dv-sub', {}, capital(ndGets(c, d.list))));
}

/** What keeps a terminal from Devid's Node.js, though it is the default. */
function ndTerminalRows(list) {
  const t = list.terminal.node, out = [];
  if (list.note) out.push(warnRow('Your own Node.js may be missing here', 'Devid ' + list.note + '.'));
  if (!ndIsDevids(list.default)) return out;
  if (!t.on_path) {
    out.push(warnRow('Devid’s commands are not on your PATH', 'Your sites use Devid’s Node.js already. A terminal finds it once they are.',
      S.status.terminal?.on ? null : busyBtn('path', 'Add to PATH', () => setShellPath(true))));
  } else if (t.runs === 'own') {
    const by = ndOwnBy(t), { why, fix, file } = ndOrder(by);
    out.push(warnRow('Your terminal still runs your own', (by && why.startsWith(by) ? why : capital(why)) + ' ' + fix + ' Your sites use Devid’s already.', file ? btn('Open ' + fileName(file), () => openStartup(file)) : null));
  }
  return out;
}

function nodePage(d) {
  const { list } = d;
  if (!list) return null;
  const own = list.own.filter((o) => o.tool === 'node'), t = list.terminal.node, runs = ndRuns(t);
  const mine = list.installed.filter((i) => i.tool === 'node').sort((a, b) => b.series - a.series);
  const first = d.avail?.suggested || list.series[list.series.length - 1];
  const usual = own.find((o) => o.path === t.path) || own.find((o) => o.on_path) || own[0];
  const series = [...new Set([...list.series, ...own.map((o) => ndMajor(o.version))])].filter(Boolean).sort((a, b) => b - a);
  const options = (own.length ? [{ value: 'own', label: 'Yours', kbd: ndOwnText(usual) }] : [])
    .concat(mine.map((i) => ({ value: i.series, label: 'Devid’s Node.js ' + i.series, kbd: i.version })));
  return [
    !own.length && !mine.length && !S.nd.dl && !d.dl ? h('div.dv-card.nd-first', {}, h('span.nd-badge', { 'aria-hidden': 'true' }, icon('node')),
      text(h('span.dv-strong', {}, 'No Node.js on ' + OS.here + ' yet'), 'Vite, Next.js and Laravel’s starter kits need one.'),
      btn('Install Node.js ' + first, () => installNode('node', first), 'primary')) : null,
    ...(own.length || mine.length ? [
      h('h2.dv-h2', {}, 'Default', tip('What node, npm and npx are in a new terminal, and what a site gets when neither its settings nor its files ask for a version. '
        + 'Devid’s versions are always there as ' + andList([...list.series].reverse().map((s) => 'node' + s)) + '.')),
      card(row(h('div.dv-grow', {}, h('div.dv-strong', {}, 'Default Node.js'), h('div.dv-sub', {}, runs ? 'A new terminal runs ' + runs + '.' : 'A new terminal finds no Node.js.')),
        dropdown('Default Node.js', list.default || 'own', options, useNode, ndIsDevids(list.default) ? 'Devid’s Node.js ' + list.default : 'Yours')), ndTerminalRows(list)),
    ] : []),
    h('h2.dv-h2', {}, 'Node.js versions', tip('Devid keeps the newest build of each line Node.js still supports, and updates its own in Settings. '
      + 'A site that asks for 24.11 gets yours if you have exactly that, else the newest 24.')),
    card(series.map((s) => ndRow(d, 'node', s))),
    h('h2.dv-h2', {}, 'Bun and package managers', tip('npm comes with Node.js. Devid’s Yarn comes with its Node.js, or on its own: each project gets the Yarn it names in package.json, and 1.22 when it names none.')),
    card(Object.keys(ND_TOOLS).map((tool) => ndRow(d, tool))),
    ...(list.choices.length ? [
      h('h2.dv-h2', {}, 'Sites with a version of their own', tip('Set on the site’s page, or asked for by its .nvmrc, .node-version or package.json. Every other site uses the default.')),
      card(list.choices.map((c) => ndSiteRow(d, c))),
    ] : []),
  ];
}

/** Whether a command still runs on another Node.js than its site gets now. */
const ndOld = (c, version) => c.state === 'running' && !!c.node && !!version && c.node !== version && !/^(php|composer)\b/.test(c.run);

/** The site's Node.js: `rows` for the App card, and the `version` its commands get. */
function siteNode(s, host, site) {
  const st = S.status, none = { rows: [], version: null };
  if (!st.node || (s.mode !== 'proxy' && !s.commands?.length && !st.node.sites[s.name] && !S.nd.list?.choices.some((c) => c.site === s.name))) return none;
  const title = titled('Node.js', 'What this site’s commands run on. The project’s own choice comes from .nvmrc, .node-version or package.json; a version you pick here goes before it. '
    + 'In a terminal, node in this folder follows it too while Devid’s Node.js is the default.');
  const list = nodeNow(renderPage) || S.nd.list;
  if (!list) return { rows: [row(title, h('span.dv-sub', { role: 'status' }, 'Looking…'))], version: null };
  const c = list.choices.find((x) => x.site === s.name) || { ...list.usual, set: null, asked: null }, here = ndHere(list), gets = ndGets(c, list);
  if (!here.length && !gets && !c.problem)
    return { rows: [row(title, h('span.dv-sub', {}, 'None on ' + OS.here), btn('Get Node.js', () => go('node')))], version: null };
  const pick = (v) => act('Switching…', () => daemon({ cmd: 'node_site', ...site, series: v || null }).then(nodeChanged), (r) => {
    const old = (s.commands || []).filter((x) => ndOld(x, r.node.version)).map((x) => x.name);
    toast(v ? host + ' now runs on Node.js ' + v : host + (c.asked ? ' goes by its ' + c.asked.file + ' again' : ' uses the default again'), false,
      old.length ? andList(old) + (old.length > 1 ? ' keep the old one until they restart.' : ' keeps the old one until it restarts.') : '');
  });
  const usual = ndMajor(list.usual.version);
  const options = [c.asked ? { value: '', label: 'What the project asks for', kbd: c.asked.text + ' (' + c.asked.file + ')' } : { value: '', label: 'The default', kbd: ndGets(list.usual, list) },
    ...here.map((v) => ({ value: v, label: 'Node.js ' + v, kbd: ndMine(list, 'node', v) ? 'Devid’s ' + ndMine(list, 'node', v).version : 'yours, ' + ndOwnText(ndOwn(list, 'node', v)[0]) }))];
  const shown = c.set ? 'Node.js ' + c.set : c.asked ? (c.asked.text.length > 14 ? 'Project’s choice' : 'Project: ' + c.asked.text) : 'Default' + (usual ? ' (' + usual + ')' : '');
  const rows = [row(title, c.problem ? null : h('span.dv-sub', {}, capital(gets)), dropdown('Node.js for ' + host, c.set || '', options, pick, shown))];
  if (c.problem) {
    const want = c.set || c.offer || c.asked.text, p = c.offer && ndProgress('node', c.offer, st.node.download);
    rows.push(p ? h('div.dv-row.is-warn', {}, ndBar('Node.js ' + c.offer, p)) : warnRow('Node.js ' + want + ' is not here',
      (c.set ? 'This site is set to it.' : c.asked.file + ' asks for ' + (want === c.asked.text || c.offer ? 'it' : c.asked.text) + '.')
      + (c.offer ? '' : ' Devid has ' + andList(list.series) + '; ' + (WIN ? 'nvm-windows, fnm or Volta' : 'nvm, fnm or Volta') + ' can install it.')
      + (gets ? ' Until then the site runs on ' + gets + '.' : ''),
      c.offer ? btn('Install ' + c.offer, () => installNode('node', c.offer), '', { 'aria-label': 'Install Node.js ' + c.offer }) : null));
  }
  return { rows, version: c.version };
}

function serverPage(d) {
  const st = S.status;
  const active = d.servers.find((s) => s.active) || {};
  const label = (k) => SERVERS[k]?.label || k;
  const running = active.status === 'running';
  const ports = portsText(st);
  return [
    h('div.dv-card', {}, row(
      h('span.dv-dot.' + (running ? 'ok' : active.status === 'failed' ? 'bad' : 'warn')),
      text(h('span.dv-strong', {}, label(active.server) + ' ' + (active.version || '')), capital(active.status || 'unknown')),
      btn('Restart', () => restart(active.server)),
      active.paused
        ? btn('Start', () => act('Starting ' + active.server + '…', () => daemon({ cmd: 'service_start', service: active.server }), 'Started ' + active.server, 'card'))
        : btn('Stop', () => act('Stopping ' + active.server + '…', () => daemon({ cmd: 'service_stop', service: active.server }),
          'Stopped ' + active.server + ' (sites are down until you start it)', 'card')))),
    h('h2.dv-h2', {}, 'Web server'),
    h('div.dv-choice', {}, d.servers.map((s) => h('div.dv-choice-card' + (s.active ? '.is-selected' : ''), {},
      h('div.dv-line', {}, h('b', {}, label(s.server)), h('span.dv-sub.dv-mono', {}, s.version || ''),
        SERVERS[s.server]?.recommended ? h('span.dv-chip.accent', {}, 'Recommended') : null),
      h('div.dv-sub', {}, SERVERS[s.server]?.hint || ''),
      h('div.dv-foot', {},
        s.active ? h('span.dv-chip.ok', {}, '● Active') :
        s.installed ? btn('Use', async () => {
          if (await ask('Switch to ' + label(s.server) + '?', 'All ' + plural(st.sites, 'site') + ' restart on ' + label(s.server) + '.', 'Switch to ' + label(s.server)))
            act('Switching to ' + label(s.server) + '…', () => daemon({ cmd: 'server_use', server: s.server }), 'Now serving with ' + s.server, 'card');
        }) :
        busyBtn('server-' + s.server, s.server === 'apache' ? 'Use macOS httpd' : 'Install', () =>
          act('Installing…', () => daemon({ cmd: 'server_install', server: s.server, from: null }), s.server + ' installed', 'server-' + s.server)))))),
    h('h2.dv-h2', {}, 'Health'),
    card(
      row(text('Ports'), h('span.dv-sub.dv-mono', {}, ports)),
      row(text('DNS *.' + st.tld, 'Answers every .' + st.tld + ' domain with 127.0.0.1'),
        h('span.dv-chip.' + (st.dns.startsWith('listening') ? 'ok' : 'bad'), {}, capital(st.dns)))),
    h('h2.dv-h2', {}, 'Configuration'),
    card(row(text('Main config', [h('span.dv-mono', {}, active.config || ''), h('br'), 'Devid rewrites this file on every change.']),
      btn('View config', () => viewConfig(active.server)))),
  ];
}

async function viewConfig(server) {
  let c;
  try { c = await invoke('server_config', { server }); } catch (e) { return toast(String(e), true); }
  const label = SERVERS[server]?.label || server;
  showDialog(h('div.dv-dialog.wide', { role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'cf-t' },
    h('h2', { id: 'cf-t' }, label + ' config'),
    h('p.dv-sub.dv-mono', {}, c.path),
    h('p.dv-sub', {}, 'Read-only. Devid rewrites this file on every change.'),
    h('pre.dv-pre', {}, c.text),
    h('div.dv-dialog-btns', {},
      h('button.dv-btn', { type: 'button', onclick: () => openTarget({ what: 'finder', path: c.path }) }, 'Show in ' + OS.files),
      h('button.dv-btn.primary', { type: 'button', 'data-focus': true, onclick: closeDialog }, 'Close'))), closeDialog);
}

// ---------- Logs: sources on the left, the open log on the right ----------

/** Log names, the sites' commands and what is running. Sizes only feed the badges: in the page's
 * key they would redraw it on every poll. */
async function loadLogs() {
  const [list, sites] = await Promise.all([daemon({ cmd: 'logs' }), daemon({ cmd: 'sites' })]);
  await countErrors(list.logs);
  const st = S.status;
  return {
    logs: list.logs.map((l) => l.name),
    sites: sites.sites.map((s) => ({ name: s.name, share: s.share?.state || null,
      commands: (s.commands || []).map((c) => ({ name: c.name, log: c.log, on: c.state === 'running' })) })),
    running: [st.server, st.server_status, st.php.map((p) => p.version + ' ' + p.status)],
    errors: { ...S.log.errors },
  };
}

/** Reads what the other logs gained since the last poll and counts its error lines. */
async function countErrors(list) {
  const L = S.log;
  for (const { name, size } of list) {
    const seen = L.seen[name];
    if (seen === undefined || name === L.name) { L.seen[name] = size; delete L.errors[name]; continue; }
    if (size === seen) continue;
    let r;
    try { r = await daemon({ cmd: 'log_read', name, offset: size < seen ? 0 : seen }); } catch { continue; }
    const n = r.text.split('\n').filter((t) => lineLevel(t) === 'error').length;
    if (n) L.errors[name] = (L.errors[name] || 0) + n;
    L.seen[name] = r.offset;
  }
}

const lineLevel = (t) => /error|crit|fatal|emerg|alert/i.test(t) || /\bFAIL\b/.test(t) ? 'error' : /warn/i.test(t) ? 'warning' : '';
/** A line as a terminal leaves it: a progress bar (cargo, npm) redraws it after each \r. A final
 * \r stays, since the \n of a \r\n may come with the next read. */
const redraw = (t) => t.slice(t.lastIndexOf('\r', t.length - 2) + 1);

/** Every log as a source: Devid, the web server, PHP, each site's commands and share, then the rest. */
function logSources(d) {
  const st = S.status;
  const left = new Set(d.logs);
  const take = (name) => left.delete(name);
  const groups = [{ label: 'Devid', items: [] }, { label: 'Web server', items: [] }, { label: 'PHP', items: [] }, { label: 'Mail', items: [] }];
  if (take('daemon.log')) groups[0].items.push({ name: 'daemon.log', label: 'Daemon', on: true });
  if (take('mailpit.log')) groups[3].items.push({ name: 'mailpit.log', label: 'Mailpit', on: st.mail?.state === 'running' });
  for (const name of d.logs) {
    const web = /^(nginx|caddy|apache)-(\w+)\.log$/.exec(name);
    if (web && take(name)) groups[1].items.push({ name, label: (SERVERS[web[1]]?.label || web[1]) + ' · ' + (web[2] === 'error' ? 'errors' : web[2]),
      on: st.server === web[1] && st.server_status === 'running' });
    const php = /^php(\d)(\d+)-(?:fpm|cgi)\.log$/.exec(name);
    if (php && take(name)) {
      const version = php[1] + '.' + php[2];
      groups[2].items.unshift({ name, label: 'PHP ' + version + ' · ' + OS.fpm, on: st.php.some((p) => p.version === version && p.status === 'running') });
    }
  }
  const sites = d.sites.map((s) => {
    const items = s.commands.filter((c) => take(c.log)).map((c) => ({ name: c.log, label: c.name, on: c.on, site: s.name }));
    return { name: s.name, items, share: 'share-' + s.name + '.log' };
  });
  // Logs of removed commands: the longest site name wins, since names may contain "-".
  for (const name of [...left].filter((n) => n.startsWith('app-'))) {
    const s = sites.filter((x) => name.startsWith('app-' + x.name + '-')).sort((a, b) => b.name.length - a.name.length)[0];
    if (s && take(name)) s.items.push({ name, label: name.slice(5 + s.name.length, -4), on: false, site: s.name });
  }
  for (const s of sites) {
    const share = d.sites.find((x) => x.name === s.name).share;
    if (take(s.share)) s.items.push({ name: s.share, label: 'share', on: share === 'running' || share === 'starting', site: s.name });
  }
  groups.push({ label: 'Other', items: [...left].map((name) => ({ name, label: name })) });
  return { groups: groups.filter((g) => g.items.length), sites: sites.filter((s) => s.items.length) };
}

function logsPage(d) {
  const L = S.log;
  if (!d.logs.includes(L.name)) {
    const php = OS.fpm.replace('php', 'php' + (S.status.default_php || '').replace('.', '')) + '.log';
    pickLog(d.logs.includes(php) ? php : d.logs[0] || null, false);
  }
  if (!L.name) return [card(h('div.dv-empty.dv-sub', {}, 'No log files yet.'))];
  const src = logSources(d);
  const cur = [...src.groups, ...src.sites].flatMap((g) => g.items).find((x) => x.name === L.name) || { name: L.name, label: L.name };
  const title = cur.site ? cur.site + ' · ' + cur.label : cur.label;
  const path = [S.status.home || '~/.devid', 'log', L.name].join(SEP);
  const box = h('div.dv-log.lg-log', { id: 'logbox', role: 'log', tabindex: '0', 'aria-label': title, onscroll: (e) => {
    const el = e.currentTarget;
    if (!el.isConnected) return; // a redraw replaced it; all its sizes read 0
    const atEnd = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
    if (atEnd !== L.follow) { L.follow = atEnd; if (atEnd) L.newBelow = 0; syncFollow(); }
  } });
  fillLog(box);
  return h('div.lg-body', {},
    h('div.lg-src', {},
      h('label.dv-search.lg-src-search', {}, icon('search'), h('input.dv-input', { type: 'search', placeholder: 'Filter sources', 'aria-label': 'Filter log sources',
        value: L.srcQuery, spellcheck: 'false', autocomplete: 'off', oninput: (e) => { L.srcQuery = e.target.value; $('lg-list').replaceChildren(...sourceList(src)); } })),
      h('nav.lg-list', { id: 'lg-list', 'aria-label': 'Log sources' }, sourceList(src))),
    h('div.lg-view', {},
      h('div.lg-bar', {},
        h('div.dv-grow', {}, h('div.dv-strong.dv-ellipsis', {}, title),
          h('div.dv-sub.dv-mono.dv-ellipsis', { title: path }, path + ('on' in cur ? ' · ' + (cur.on ? 'running' : 'stopped') : ''))),
        moreBtn('More actions for this log', () => [
          { label: 'Show in ' + OS.files, run: () => openTarget({ what: 'finder', path }) },
          { label: 'Copy path', run: () => act('Copying…', () => invoke('copy_log_path', { name: L.name }), (m) => m) },
          '-',
          { label: 'Clear log…', danger: true, run: async () => {
            const name = L.name;
            if (await ask('Clear ' + name + '?', 'Its contents are deleted.', 'Clear', true))
              act('Clearing…', () => daemon({ cmd: 'log_clear', name }), () => { pickLog(name, false); return 'Cleared ' + name; });
          } },
        ])),
      h('div.lg-tools', {},
        h('div.dv-seg', { role: 'group', 'aria-label': 'Level' }, [['all', 'All'], ['warn', 'Warnings'], ['error', 'Errors']].map(([k, name]) =>
          h('button', { type: 'button', 'aria-pressed': String(L.level === k), onclick: () => { L.level = k; renderPage(); } }, name))),
        h('label.dv-search.dv-grow', {}, icon('search'), h('input.dv-input', { type: 'search', placeholder: 'Search in this log', 'aria-label': 'Search in this log',
          value: L.query, spellcheck: 'false', autocomplete: 'off', oninput: (e) => { L.query = e.target.value; fillLog($('logbox')); } }),
        h('span.dv-sub.dv-nowrap', { id: 'lg-count', 'aria-live': 'polite' })),
        h('label.dv-label', {}, 'Follow', h('input.dv-switch', { id: 'lg-follow', type: 'checkbox', role: 'switch', checked: L.follow,
          onchange: (e) => { L.follow = e.target.checked; L.newBelow = 0; syncFollow(); } }))),
      box,
      h('button.lg-jump', { type: 'button', id: 'lg-jump', hidden: L.follow, onclick: () => { L.follow = true; L.newBelow = 0; syncFollow(); } }, jumpText())));
}

function sourceList(src) {
  const L = S.log;
  const q = L.srcQuery.trim().toLowerCase();
  const match = (x) => !q || (x.label + ' ' + (x.site || '') + ' ' + x.name).toLowerCase().includes(q);
  const badge = (n) => n ? h('span.lg-badge', { 'aria-label': plural(n, 'new error') }, String(n)) : null;
  const item = (x, inSite) => h('button.lg-item' + (inSite ? '.in-site' : '') + (x.name === L.name ? '.is-active' : ''), { type: 'button', title: x.name,
    'aria-current': x.name === L.name ? 'true' : null, onclick: () => pickLog(x.name, true) },
  h('span.lg-sdot' + (x.on ? '.on' : ''), { 'aria-hidden': 'true' }), h('span.dv-grow.dv-ellipsis', {}, x.label), badge(L.errors[x.name]));
  const out = [];
  for (const g of src.groups) {
    const items = g.items.filter(match);
    if (items.length) out.push(h('div.lg-group', {}, g.label), items.map((x) => item(x, false)));
  }
  const sites = src.sites.map((s) => ({ ...s, shown: s.items.filter((x) => match({ ...x, site: s.name })) })).filter((s) => s.shown.length);
  if (sites.length) out.push(h('div.lg-group', {}, 'Sites'));
  for (const s of sites) {
    const open = q ? true : L.open[s.name] ?? s.items.some((x) => x.name === L.name);
    const running = s.items.filter((x) => x.on).length;
    const caret = icon('next');
    caret.classList.add('lg-caret');
    if (open) caret.classList.add('is-open');
    out.push(h('button.lg-site', { type: 'button', 'aria-expanded': String(open), onclick: () => { L.open[s.name] = !open; $('lg-list').replaceChildren(...sourceList(src)); } },
      caret, h('span.dv-grow.dv-ellipsis', {}, s.name), open ? null : h('span.dv-sub', {}, running ? running + ' running' : 'stopped'),
      open ? null : badge(s.items.reduce((n, x) => n + (L.errors[x.name] || 0), 0))));
    if (open) out.push(s.shown.map((x) => item(x, true)));
  }
  if (!out.length) out.push(h('div.lg-none.dv-sub', {}, 'No sources match “' + L.srcQuery.trim() + '”.'));
  return out.flat();
}

const jumpText = () => '↓ Jump to latest' + (S.log.newBelow ? ' · ' + S.log.newBelow + ' new' : '');

/** Follow on: the log stays at its end. Off (by the switch or by scrolling up): new lines are counted. */
function syncFollow() {
  const L = S.log;
  if ($('lg-follow')) $('lg-follow').checked = L.follow;
  if ($('lg-jump')) { $('lg-jump').hidden = L.follow; $('lg-jump').textContent = jumpText(); }
  const box = $('logbox');
  if (box && L.follow) box.scrollTop = box.scrollHeight;
}

function pickLog(name, render) {
  Object.assign(S.log, { name, offset: null, lines: [], tail: '', follow: true, newBelow: 0, tags: {}, query: '' });
  if (name) delete S.log.errors[name];
  if (render) renderPage();
  if (name) readLog();
}

async function readLog() {
  const L = S.log;
  const name = L.name;
  let r;
  try { r = await daemon({ cmd: 'log_read', name, offset: L.offset }); } catch { return; }
  if (name !== L.name) return;
  if (L.offset !== null && r.offset < L.offset) { L.lines = []; L.tail = ''; } // the file was cleared or rotated
  L.offset = r.offset;
  if (!r.text) return;
  const parts = (L.tail + r.text).split('\n');
  L.tail = redraw(parts.pop());
  const fresh = parts.map((t) => redraw(t).replace(/\r$/, ''));
  if (!L.follow) L.newBelow += fresh.length;
  L.lines = L.lines.concat(fresh).slice(-2000);
  const box = $('logbox');
  if (box) fillLog(box);
  syncFollow();
}

function fillLog(box) {
  const L = S.log;
  const all = L.tail ? L.lines.concat(L.tail.replace(/\r$/, '')) : L.lines;
  // The level and the search belong to the Logs page; a site's log panel shows every line.
  const page = S.page === 'logs';
  const q = page ? L.query.trim().toLowerCase() : '';
  const level = page ? L.level : 'all';
  const shown = all.filter((t) => (level === 'all' || (level === 'warn' ? lineLevel(t) : lineLevel(t) === 'error')) && (!q || t.toLowerCase().includes(q)));
  box.replaceChildren(...(shown.length ? shown.map((t) => {
    // concurrently's [name] prefixes, one color each, in the order they first appear.
    const tag = /^\[[A-Za-z][\w:.-]{0,23}\] /.exec(t)?.[0];
    if (tag && !(tag in L.tags)) L.tags[tag] = Object.keys(L.tags).length % 2 ? 'b' : 'a';
    return h('div.dv-ln' + (lineLevel(t) ? '.' + lineLevel(t) : ''), {}, tag ? [h('span.lg-tag.' + L.tags[tag], {}, tag), t.slice(tag.length)] : t);
  }) : [h('div.dv-sub.dv-empty', {}, all.length ? 'No lines match this filter.' : L.name + ' is empty.')]));
  if ($('lg-count')) $('lg-count').textContent = q ? shown.length + (shown.length === 1 ? ' match' : ' matches') : '';
  if (L.follow || S.logPanel) box.scrollTop = box.scrollHeight;
}

/** What the daemon's automatic check found (D-028): a newer devid and the binary changes. */
function autoUpdates(st) {
  const u = st?.updates;
  if (!u?.checked_at) return null;
  const changes = u.changes || [];
  return { devid: u.devid || null, changes, count: changes.length + (u.devid ? 1 : 0), checkedAt: u.checked_at };
}

/** A switch row; `label` and `sub` describe it, `change` gets the new state. */
function switchRow(id, label, sub, on, change) {
  return row(h('label.dv-grow', { for: id }, h('div', {}, label), h('div.dv-sub', {}, sub)),
    h('input.dv-switch', { type: 'checkbox', role: 'switch', id, checked: on, disabled: !!S.busy, onchange: (e) => change(e.target.checked) }));
}

const setShellPath = (on) => act(on ? 'Adding…' : 'Removing…', () => daemon({ cmd: 'shell_path', enabled: on }),
  on ? 'Devid\'s commands are on PATH. Open a new terminal window to use them.' : 'Removed from PATH. New terminal windows no longer find Devid\'s commands.', 'path');

/** The startup files Add to PATH writes its line to, one line each. */
const pathFiles = (t) => t.files.map((f) => homeTilde(f.file)).join(' and ');
/** D-053: Devid's commands on PATH for new terminals. */
function terminalRows(t) {
  const files = pathFiles(t);
  return [
    row(text('Devid\'s commands in ' + OS.term, t.on
      ? 'On PATH in ' + files + '. A terminal window opened before this needs reopening.'
      : 'Lets a terminal run them by name. Adds one line to ' + files + '.'),
    t.on ? busyBtn('path', 'Remove from PATH', () => setShellPath(false)) : busyBtn('path', 'Add to PATH', () => setShellPath(true), 'primary')),
    row(h('span.dv-sub.dv-mono', {}, t.commands.join('  '))),
  ];
}

// ---------- AI Agents (D-067) ----------

/** The agents' official marks: Claude's for Claude Code, OpenAI's for Codex (path data from Simple Icons 15.0.0, CC0). */
const AG_LOGOS = {
  claude: 'm4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z',
  codex: 'M22.2819 9.8211a5.9847 5.9847 0 0 0-.5157-4.9108 6.0462 6.0462 0 0 0-6.5098-2.9A6.0651 6.0651 0 0 0 4.9807 4.1818a5.9847 5.9847 0 0 0-3.9977 2.9 6.0462 6.0462 0 0 0 .7427 7.0966 5.98 5.98 0 0 0 .511 4.9107 6.051 6.051 0 0 0 6.5146 2.9001A5.9847 5.9847 0 0 0 13.2599 24a6.0557 6.0557 0 0 0 5.7718-4.2058 5.9894 5.9894 0 0 0 3.9977-2.9001 6.0557 6.0557 0 0 0-.7475-7.0729zm-9.022 12.6081a4.4755 4.4755 0 0 1-2.8764-1.0408l.1419-.0804 4.7783-2.7582a.7948.7948 0 0 0 .3927-.6813v-6.7369l2.02 1.1686a.071.071 0 0 1 .038.052v5.5826a4.504 4.504 0 0 1-4.4945 4.4944zm-9.6607-4.1254a4.4708 4.4708 0 0 1-.5346-3.0137l.142.0852 4.783 2.7582a.7712.7712 0 0 0 .7806 0l5.8428-3.3685v2.3324a.0804.0804 0 0 1-.0332.0615L9.74 19.9502a4.4992 4.4992 0 0 1-6.1408-1.6464zM2.3408 7.8956a4.485 4.485 0 0 1 2.3655-1.9728V11.6a.7664.7664 0 0 0 .3879.6765l5.8144 3.3543-2.0201 1.1685a.0757.0757 0 0 1-.071 0l-4.8303-2.7865A4.504 4.504 0 0 1 2.3408 7.872zm16.5963 3.8558L13.1038 8.364 15.1192 7.2a.0757.0757 0 0 1 .071 0l4.8303 2.7913a4.4944 4.4944 0 0 1-.6765 8.1042v-5.6772a.79.79 0 0 0-.407-.667zm2.0107-3.0231l-.142-.0852-4.7735-2.7818a.7759.7759 0 0 0-.7854 0L9.409 9.2297V6.8974a.0662.0662 0 0 1 .0284-.0615l4.8303-2.7866a4.4992 4.4992 0 0 1 6.6802 4.66zM8.3065 12.863l-2.02-1.1638a.0804.0804 0 0 1-.038-.0567V6.0742a4.4992 4.4992 0 0 1 7.3757-3.4537l-.142.0805L8.704 5.459a.7948.7948 0 0 0-.3927.6813zm1.0976-2.3654l2.602-1.4998 2.6069 1.4998v2.9994l-2.5974 1.4997-2.6067-1.4997Z',
};

function agentLogo(agent) {
  const t = document.createElement('template');
  t.innerHTML = '<svg viewBox="0 0 24 24"><path d="' + AG_LOGOS[agent] + '"/></svg>'; // constant markup, never data
  return t.content.firstElementChild;
}
const AG_PASTE = {
  cursor: 'Paste it into ~/.cursor/mcp.json, then restart Cursor.',
  vscode: 'Paste it into .vscode/mcp.json in your project.',
  claude_desktop: 'Paste it into claude_desktop_config.json, then restart Claude Desktop.',
};

/** The list runs `devid mcp agents` in a login shell, so it is asked for when the page opens and
 *  after a change, then once a minute at most, not on every poll. */
async function loadAgents() {
  if (S.ag.data && Date.now() - S.ag.at < 60000) return S.ag.data;
  S.ag.at = Date.now();
  try {
    S.ag.data = await invoke('mcp_agents');
    const added = S.ag.data.agents.filter((a) => a.added);
    if (added.length) S.ag.allow = added.some((a) => a.allow_changes);
  } catch (e) {
    S.ag.data = { error: String(e) };
  }
  return S.ag.data;
}

function agentsPage(d) {
  if (d.error) return card(row(h('div.dv-grow.dv-error', { role: 'alert' }, d.error)));
  const allow = S.ag.allow;
  return [
    h('div.dv-card.ag-first', {}, row(
      h('div.dv-grow', {}, h('label', { for: 'ag-allow' }, 'Allow changes'),
        tip('Off, an agent only reads. On, it can also serve a folder, pin a site’s PHP, turn Xdebug or PCOV on, start dev servers and databases, add databases and accounts, and create projects. It can never remove a site, a database or an account. Switching re-adds Devid to the agents it was added to.'),
        h('div.dv-sub', {}, S.busyAt === 'ag-allow' ? S.busy : allow ? 'Agents can also change things, never remove them.' : 'Agents only read.')),
      h('input.dv-switch', { type: 'checkbox', role: 'switch', id: 'ag-allow', checked: allow, disabled: !!S.busy,
        onchange: (e) => setAgentsAllow(e.target.checked) }))),
    h('h2.dv-h2', {}, 'Agents', tip('Add runs the agent’s own command, such as claude mcp add, and never edits its files. The agent gets Devid in every project and works on the site of the folder you open it in. Start a new session of the agent to use it.')),
    h('div.dv-card', { role: 'list' }, d.agents.map(agentRow)),
    h('h2.dv-h2', {}, 'Other apps', tip('These apps read a JSON file you edit and have no command Devid could run. Paste the entry in, then restart the app. Devid does not edit their files.')),
    agentsJson(d.json_clients, allow),
  ];
}

function agentRow(a) {
  const sub = !a.command ? 'Not installed: ' + a.agent + ' isn’t on your PATH.'
    : a.added ? (a.allow_changes ? 'Its tools may change things.' : 'Its tools only read.') : homeTilde(a.command);
  const key = 'ag-' + a.agent;
  return h('div.dv-row', { role: 'listitem' },
    h('span.ag-tile.' + a.agent + (a.command ? '' : '.is-none'), { 'aria-hidden': 'true' }, AG_LOGOS[a.agent] ? agentLogo(a.agent) : a.label[0]),
    h('div.dv-grow', {}, h('div.ag-title', {}, h('span.dv-strong', {}, a.label), a.added ? h('span.dv-chip.ok', {}, 'Added') : null),
      h('div.dv-sub.dv-ellipsis', {}, sub)),
    a.added ? busyBtn(key, 'Remove', () => removeAgent(a), 'ag-btn')
      : a.command ? busyBtn(key, 'Add', () => addAgent(a), 'ag-btn') : null);
}

/** A command as code. Its options stay whole where a line wraps: a browser may break one after its hyphens. */
const ranCode = (cmd) => h('code.ag-ran', {}, '$', cmd.split(' ').map((w) => [' ', w.startsWith('-') ? h('span.dv-nowrap', {}, w) : w]));

/** `devid mcp add|remove`'s reply as a toast: the command it ran, or why it failed, in the agent's own words. */
function agentToast(r, done, failed, next = '') {
  S.ag.at = 0;
  if (!r.ok) return toast(failed, true, [r.error, ...r.said].filter(Boolean).join('\n'));
  toast(done, false, h('span', {}, next, r.ran ? ranCode(r.ran) : null));
}

const addAgent = (a) => act('Adding…', () => invoke('mcp_add', { agent: a.agent, allowChanges: S.ag.allow }),
  (r) => agentToast(r, 'Added Devid to ' + a.label, 'Couldn’t add Devid to ' + a.label, 'Start a new ' + a.label + ' session to use it.'), 'ag-' + a.agent);

const removeAgent = (a) => act('Removing…', () => invoke('mcp_remove', { agent: a.agent }),
  (r) => agentToast(r, r.result ? capital(r.result) : 'Removed Devid from ' + a.label, 'Couldn’t remove Devid from ' + a.label), 'ag-' + a.agent);

/** The switch adds Devid again to each agent it was added to, with or without --allow-changes. With
 *  none added, it only changes what Add and the JSON below carry. */
function setAgentsAllow(on) {
  const added = (S.ag.data?.agents || []).filter((a) => a.added);
  S.ag.allow = on;
  if (!added.length) return renderPage();
  act(on ? 'Adding again with changes allowed…' : 'Adding again, read only…', async () => {
    const replies = [];
    for (const a of added) replies.push([a, await invoke('mcp_add', { agent: a.agent, allowChanges: on })]);
    return replies;
  }, (replies) => {
    const bad = replies.find(([, r]) => !r.ok);
    if (bad) return agentToast(bad[1], '', 'Couldn’t add Devid to ' + bad[0].label + ' again');
    S.ag.at = 0;
    toast(on ? 'Changes allowed' : 'Read only again', false, h('span', {}, 'Added Devid to ' + andList(replies.map(([a]) => a.label)) + ' again, '
      + (on ? 'with ' : 'without '), h('span.dv-nowrap', {}, '--allow-changes'), '. New sessions get it.'));
  }, 'ag-allow');
}

function agentsJson(clients, allow) {
  const c = clients.find((x) => x.client === S.ag.client) || clients[0];
  if (!c) return null;
  // The entry as the clients' own docs write it: command before args, each list on one line.
  const json = {};
  for (const [key, servers] of Object.entries(c.json)) {
    json[key] = {};
    for (const [name, { type, command, args, ...rest }] of Object.entries(servers))
      json[key][name] = { type, command, args: allow ? [...args, '--allow-changes'] : args, ...rest };
  }
  const textJson = JSON.stringify(json, null, 2).replace(/\[\n\s+([^\]]*?)\n\s+\]/g, (_, items) => '[' + items.split(/,\n\s+/).join(', ') + ']');
  const copy = () => invoke('copy_text', { text: textJson, what: 'the JSON for ' + c.label })
    .then((m) => toast(m, false, AG_PASTE[c.client] || ''), (e) => toast(String(e), true));
  return card(
    row(h('div.dv-seg', { role: 'group', 'aria-label': 'App' }, clients.map((x) =>
      h('button', { type: 'button', 'aria-pressed': String(x.client === c.client), onclick: () => { S.ag.client = x.client; renderPage(); } }, x.label))),
    h('span.dv-grow'), btn('Copy', copy, '', { 'aria-label': 'Copy the JSON for ' + c.label })),
    h('div.dv-row.ag-file', {}, h('span.ag-k', {}, 'File'), h('span.dv-sub.dv-grow', {}, c.file)),
    h('pre.dv-pre.ag-json', { 'aria-label': 'JSON for ' + c.label }, textJson));
}

function settingsPage() {
  const st = S.status;
  const ports = portsText(st);
  const doc = S.doctor;
  const auto = autoUpdates(st);
  const minutes = st.update_check_minutes;
  return [
    // D-031: two settings, because the sites and the app start separately.
    h('h2.dv-h2', {}, 'Login'),
    card(
      switchRow('sw-autostart', 'Serve sites at login', 'nginx and PHP start in the background when you log in. Off: they wait until you press Start all.',
        st.autostart !== false, (on) => act(on ? 'Turning on…' : 'Turning off…', () => daemon({ cmd: 'autostart', enabled: on }),
          on ? 'Sites are served at login' : 'After login, nginx and PHP wait for Start all')),
      OS.icon && switchRow('sw-login', 'Open Devid at login', 'Shows the Devid icon in ' + OS.iconIn + '. Your sites don\'t need it.',
        !!st.login_item, (on) => act(on ? 'Turning on…' : 'Turning off…', () => invoke('login_item', { enabled: on }),
          (r) => r.login_item ? 'Devid opens at login' : 'Devid no longer opens at login'))),
    LINUX && h('p.dv-sub.dv-note', {}, 'Your sites and databases keep running when you close this window.'),
    ...(st.terminal ? [h('h2.dv-h2', {}, 'Terminal'), card(...terminalRows(st.terminal))] : []),
    h('h2.dv-h2', {}, 'Domains'),
    card(row(text('Top-level domain', 'Every site is served over HTTPS with a local certificate'), h('span.dv-mono.dv-strong', {}, '.' + st.tld)),
      row(text('Ports'), h('span.dv-sub.dv-mono', {}, ports))),
    h('h2.dv-h2', {}, 'Storage'),
    card(row(text('Data folder', h('span.dv-mono', {}, st.home)), btn('Show in ' + OS.files, () => openTarget({ what: 'finder', path: st.home })))),
    h('h2.dv-h2', {}, 'Updates'),
    card(devidItem(st, auto), runtimeItem(auto)),
    h('p.dv-sub.dv-note', {}, minutes
      ? 'Devid checks every ' + plural(minutes, 'minute') + (auto ? ', last ' + Math.max(0, Math.round((Date.now() / 1000 - auto.checkedAt) / 60)) + ' min ago' : '') +
        '.' + (OS.icon ? ' The ' + OS.icon + ' shows a dot when something is new.' : '')
      : 'Automatic checks are off (update_check_minutes = 0 in config.toml).'),
    h('h2.dv-h2', {}, 'Health check'),
    card(
      row(text('Health check', doc?.error || (doc?.checks ? (doc.checks.filter((c) => !c.ok).length ? plural(doc.checks.filter((c) => !c.ok).length, 'problem') + ' found' : 'All good') :
        'Checks services, ports, DNS, certificates and ' + OS.fpm + '.')),
      busyBtn('doctor', doc?.checks ? 'Check again' : 'Check now', () => act('Checking…', async () => {
        try { S.doctor = { checks: await invoke('doctor') }; } catch (e) { S.doctor = { error: String(e) }; }
      }, null, 'doctor'))),
      (doc?.checks || []).map((c) => h('div.dv-row', {},
        h('span.dv-chip.' + (c.ok ? 'ok' : 'bad'), {}, c.ok ? 'OK' : 'Problem'),
        text(c.what, c.fix ? 'Fix: ' + c.fix : '')))),
    h('h2.dv-h2', {}, 'Setup'),
    card(
      row(text('Setup', 'Runs devid setup in ' + OS.term + ': system pieces, PHP and the web server'),
        btn('Run setup…', () => act('Opening ' + OS.term + '…', () => invoke('in_terminal', { action: 'setup' }), (m) => m))),
      row(text('Uninstall Devid', 'Sites stop and the system setup is undone. Your data in ' + (st.home || '~/.devid') + ' is kept.'),
        btn('Uninstall…', async () => {
          if (await ask('Uninstall Devid?', OS.Term + ' opens and runs devid uninstall. Sites stop and the system setup is undone (' + OS.admin + '). Your data in ' + (st.home || '~/.devid') + ' is kept.', 'Uninstall', true))
            act('Opening ' + OS.term + '…', () => invoke('in_terminal', { action: 'uninstall' }), (m) => m);
        }, 'danger-text'))),
  ];
}

// ---------- Settings: updates with their progress (the v0.12.x "Settings · Update progress" board) ----------

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const isPhp = (c) => c.what.startsWith('php ');
/** What a change is of: "PHP", "Node.js", "nginx". */
const changeOf = (c) => isPhp(c) ? 'PHP' : c.what.startsWith('node ') ? 'Node.js' : ({ bun: 'Bun', corepack: 'Corepack (Yarn)' })[c.what] || c.what;
/** A change as its step is named: "PHP 8.4.27 → 8.4.28", "nginx 1.30.6 → 1.30.7". */
const changeName = (c) => changeOf(c) + ' ' + c.from + ' → ' + c.to;
/** "PHP 8.4.28", "nginx 1.30.7". */
const changeShort = (c) => changeOf(c) + ' ' + c.to;
const sizeOf = (list) => list.reduce((n, c) => n + (c.size || 0), 0);
const are = (list) => list.join(', ') + (list.length > 1 ? ' are' : ' is');
const were = (list) => list.join(', ') + (list.length > 1 ? ' were' : ' was');

/** Keeps the bytes of the last few seconds, for the speed. */
function sample(u, bytes) {
  const now = Date.now();
  u.samples = (u.samples || []).filter((x) => now - x.t < 4000).concat({ t: now, bytes });
}

/** " · 3.1 MB/s · about 12 s left" from the samples, once a second of them shows a speed. */
function pace(u, left) {
  const [a, b] = [u.samples?.[0], u.samples?.[u.samples.length - 1]];
  const rate = a && b.t - a.t > 900 ? (b.bytes - a.bytes) * 1000 / (b.t - a.t) : 0;
  if (rate <= 0) return '';
  const s = left / rate;
  return ' · ' + humanSize(rate) + '/s · about ' + (s < 60 ? Math.max(1, Math.ceil(s)) + ' s' : Math.ceil(s / 60) + ' min') + ' left';
}

/**
 * Runs `job` while `progress` is read into `u` every 400 ms. The rest of the app waits, as with
 * act(). Resolves to [reply, error].
 */
async function follow(u, key, job, progress) {
  S.busy = 'Updating…';
  S.busyAt = key;
  renderChrome();
  renderPage();
  let done = false;
  const settled = job.then((r) => [r, ''], (e) => [null, String(e)]).finally(() => { done = true; });
  while (!done) {
    await sleep(400);
    const p = await progress().catch(() => null);
    if (p && !done) { Object.assign(u, p); renderChrome(); renderPage(); }
  }
  const result = await settled;
  S.busy = '';
  S.busyAt = '';
  await refresh(true);
  return result;
}

/** One update item: icon, title, chip, what it says, its percent and buttons; while it runs or after
 * it failed, the bar, a line under it, the steps and the error; then "Updated just now" for a while. */
function updateItem(o) {
  const running = o.state === 'running', failed = o.state === 'failed';
  return h('div.up-item' + (running ? '.is-running' : failed ? '.is-failed' : ''), {},
    h('div.up-head', {}, o.icon,
      h('div.dv-grow', {}, h('div.up-title', {}, o.title, o.chip ? h('span.dv-chip.' + o.chipCls, {}, o.chip) : null),
        h('div.dv-sub', { 'aria-live': 'polite' }, o.sub)),
      running || failed ? h('span.up-pct' + (failed ? '.bad' : ''), { 'aria-hidden': 'true' }, o.pct + '%') : null,
      running ? null : h('div.up-actions', {}, o.actions)),
    running || failed ? h('div.up-body', {},
      h('progress.up-bar' + (failed ? '.bad' : ''), { max: '100', value: o.pct, 'aria-label': o.title + ' update, ' + o.pct + '%' }),
      h('div.up-meta', {}, h('span', {}, o.metaLeft), h('span', {}, o.metaRight)),
      h('ol.up-steps', { 'aria-label': 'Steps' }, o.steps.map((x) => h('li.up-step.is-' + x.cls, {},
        h('span.up-sico', { 'aria-hidden': 'true' }, { done: '✓', bad: '✕' }[x.cls] || ''), h('span.up-sname', {}, x.name), h('span.up-sstate', {}, x.state)))),
      failed ? h('div.up-err', { role: 'alert' }, h('div', {}, h('b', {}, o.errTitle), ' ' + o.error), h('div.up-errmsg', {}, o.errMsg)) : null) : null,
    o.done ? h('div.up-done' + (o.done === 'fading' ? '.is-fading' : ''), { role: 'status' }, h('span.up-sico', { 'aria-hidden': 'true' }, '✓'), 'Updated just now') : null,
    o.wait ? h('div.dv-sub.up-wait', {}, o.wait) : null);
}

const LOGO = '<svg viewBox="0 0 100 100"><rect width="100" height="100" rx="22" fill="#16151F"/><path d="M37 46 V37 A13 13 0 0 1 63 37 V46" fill="none" stroke="#34C77B" stroke-width="10" stroke-linecap="round"/><rect x="24" y="44" width="52" height="38" rx="9" fill="#F4F4FA"/><path d="M37 56 L45 63 L37 70" fill="none" stroke="#16151F" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"/><path d="M52 70 H62" fill="none" stroke="#16151F" stroke-width="7" stroke-linecap="round"/></svg>';
function logo() {
  const t = document.createElement('template');
  t.innerHTML = LOGO; // constant markup, never data
  const svg = t.content.firstElementChild;
  svg.setAttribute('class', 'up-icon');
  svg.setAttribute('aria-hidden', 'true');
  return svg;
}

/** The newer devid, from a check in this window or the daemon's own (D-028); null if none or unknown. */
const devidTarget = (auto) => S.devid ? (S.devid.available ? (/devid (\S+) is available/.exec(S.devid.text) || [])[1] || null : null) : auto?.devid || null;

/** Devid's steps take fixed parts of the bar; within a download its part follows the bytes. */
function devidPercent(u) {
  const part = (from, to) => from + Math.floor((to - from) * (u.size ? Math.min(1, (u.got || 0) / u.size) : 0));
  return { devid: part(0, 45), install: 50, app: part(55, 90), open: 100 }[u.step] ?? 0;
}

function devidItem(st, auto) {
  const u = S.upd.dv;
  const to = u?.to || devidTarget(auto);
  const state = u?.state || (S.busyAt === 'devid-check' ? 'checking' : '');
  const running = state === 'running', failed = state === 'failed';
  // Only this window's own check says "newest": the daemon's leaves devid empty also when its check failed.
  const latest = !to && S.devid && !S.devid.available;
  const step = failed ? u.failedStep : u?.step;
  const line = step === 'app' || step === 'open' ? 1 : 0; // devid and install are the first line
  const complete = u?.size && u.got >= u.size;
  const bytes = () => humanSize(u.got || 0) + (u.size ? ' of ' + humanSize(u.size) : '');
  const steps = !(running || failed) ? [] : [['devid ' + to, { devid: complete ? 'Checking sha256…' : bytes(), install: 'Installing · the daemon restarts' }],
    [OS.app + ' ' + to, { app: complete ? 'Replacing ' + OS.theApp : bytes(), open: 'Installed' }]].map(([name, now], i) =>
    i < line || step === 'open' ? { name, cls: 'done', state: 'Installed' }
      : i > line ? { name, cls: failed ? 'skip' : 'pending', state: failed ? 'Not updated' : 'Waiting' }
      : failed ? { name, cls: 'bad', state: 'Failed' } : { name, cls: 'now', state: now[step] || 'Starting…' });
  if (running && (step === 'devid' || step === 'app') && !complete) sample(u, u.got || 0);
  return updateItem({
    state, icon: logo(), title: 'Devid',
    chip: running || failed || to ? st.version + ' → ' + to : latest ? 'Up to date' : st.version,
    chipCls: failed ? 'bad' : latest ? 'ok' : to ? 'accent' : 'muted',
    sub: state === 'checking' ? 'Checking for updates…'
      : running ? 'Updating Devid. This window reopens in the new version when it is done.'
      : failed ? 'The update stopped.'
      : to ? 'devid and ' + OS.theApp + ' ' + to : latest ? 'You have the newest version.' : 'Updates devid and this app',
    pct: u ? devidPercent(u) : 0,
    metaLeft: step === 'open' ? 'Opening Devid ' + to + '…' : (failed ? 'Stopped at step ' : 'Step ') + (line + 1) + ' of 2',
    metaRight: !running || step === 'open' ? '' : step === 'install' ? 'Sites pause for a few seconds'
      : complete ? 'Verifying the download' : bytes() + (u.size ? pace(u, u.size - (u.got || 0)) : ''),
    steps,
    errTitle: (step === 'app' ? OS.app : 'devid') + ' ' + to + ' failed:',
    error: u?.error || '',
    errMsg: step === 'devid' ? 'Devid ' + st.version + ' is still installed and running.'
      : step === 'app' ? 'devid ' + to + ' is installed; ' + OS.theApp + ' was not updated. Try again.'
      : 'Try again, or run devid setup in ' + OS.term + ' to see each step.',
    actions: failed ? [busyBtn('devid-update', 'Try again', () => updateDevid(true), 'primary')] : [
      busyBtn('devid-check', 'Check for updates', () => act('Checking…', async () => {
        const text = await invoke('devid_check');
        S.devid = { text, available: / is available /.test(text) };
      }, null, 'devid-check')),
      to ? busyBtn('devid-update', 'Update Devid…', () => updateDevid(), 'primary') : null],
    wait: S.upd.rt?.state === 'running' && (to || failed) ? 'Available after PHP and the web server finish updating.' : '',
  });
}

function runtimeItem(auto) {
  const u = S.upd.rt;
  const known = S.updates || (auto ? { text: '', changes: auto.changes } : null);
  const changes = known?.changes || [];
  const state = u?.state === 'done' ? '' : u?.state || (S.busyAt === 'updates-check' ? 'checking' : '');
  const running = state === 'running', failed = state === 'failed';
  const items = running || failed ? u.items : changes;
  const shorts = items.map(changeShort);
  const restarts = (c) => isPhp(c) ? OS.fpm + ' ' + c.what.slice(4) : ['nginx', 'caddy'].includes(c.what) ? c.what : '';
  const now = (c) => ({
    downloading: u.size ? humanSize(u.got || 0) + ' of ' + humanSize(u.size) : humanSize(u.got || 0),
    checking: 'Checking sha256…',
    installing: 'Installing' + (restarts(c) ? ' · ' + restarts(c) + ' restarts' : '…'),
    restarting: 'Restarting ' + OS.fpm + ' ' + c.what.split(' ').pop(),
  })[u.phase] || 'Starting…';
  const steps = !(running || failed) ? [] : items.map((c, i) => {
    const name = changeName(c);
    if (i < u.index) return { name, cls: 'done', state: c.to.startsWith('removed') ? 'Removed' : 'Installed' };
    if (failed) return i === u.index && u.index >= 0 ? { name, cls: 'bad', state: 'Failed' } : { name, cls: 'skip', state: 'Not updated' };
    if (i === u.index) return { name, cls: 'now', state: now(c) };
    return { name, cls: 'pending', state: 'Waiting' + (c.size ? ' · ' + humanSize(c.size) : '') };
  });
  const bytes = running ? (u.done_bytes || 0) + (u.got || 0) : 0;
  if (running && u.phase === 'downloading') sample(u, bytes);
  const installed = failed ? items.slice(0, Math.max(0, u.index)).map(changeShort) : [];
  const skipped = failed ? items.slice(Math.max(0, u.index) + 1).map(changeShort) : [];
  const recent = u?.state === 'done' ? Date.now() - u.doneAt : Infinity;
  return updateItem({
    state, icon: h('span.up-icon.rt', { 'aria-hidden': 'true' }, icon('php')),
    title: S.status.node?.installed.length ? 'PHP, Node.js, web server and extensions' : 'PHP, web server and extensions',
    chip: running ? Math.max(0, u.index) + ' of ' + items.length + ' installed' : failed ? 'Failed'
      : changes.length ? plural(changes.length, 'update') : known ? 'Up to date' : '',
    chipCls: running || changes.length ? 'accent' : failed ? 'bad' : 'ok',
    sub: state === 'checking' ? 'Checking for updates…'
      : running ? 'Updating one at a time. Each restart pauses the sites that use it for a second or two.'
      : failed ? 'The update stopped. Nothing that was already installed is undone.'
      : u?.state === 'done' ? 'Last updated today at ' + new Date(u.doneAt).toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' }) + ' · ' + u.items.map(changeShort).join(', ')
      : changes.length ? shorts.join(', ') + (sizeOf(changes) ? ' · ' + humanSize(sizeOf(changes)) + ' download' : '') + (known.unknown?.length ? ' · version unknown, skipped: ' + known.unknown.join(', ') : '')
      : known?.text || 'Newer builds from Devid\'s release',
    pct: u?.percent || 0,
    metaLeft: (failed ? 'Stopped at step ' : 'Step ') + (Math.max(0, u?.index ?? 0) + 1) + ' of ' + items.length,
    metaRight: !running ? '' : u.phase === 'downloading' && u.total_bytes ? humanSize(bytes) + ' of ' + humanSize(u.total_bytes) + pace(u, u.total_bytes - bytes)
      : u.phase === 'checking' ? 'Verifying the download' : '',
    steps,
    errTitle: items[u?.index] ? changeShort(items[u.index]) + ' failed:' : 'The update failed:',
    error: u?.error || '',
    errMsg: u?.index < 0 ? 'Nothing was installed.'
      : (installed.length ? are(installed) + ' installed. ' : '') + (skipped.length ? were(skipped) + ' not updated. ' : '') + 'Try again picks up from ' + changeShort(items[u?.index] || items[0] || { what: '', to: '' }) + '.',
    actions: failed ? [busyBtn('updates-apply', 'Try again', () => updateBinaries(true), 'primary')] : [
      busyBtn('updates-check', 'Check for updates', () => act('Checking…', async () => {
        S.updates = updateSummary(await daemon({ cmd: 'update', check: true }), true);
        S.upd.rt = null;
      }, null, 'updates-check')),
      changes.length ? busyBtn('updates-apply', 'Update…', () => updateBinaries(), 'primary') : null],
    done: recent < 4600 ? 'shown' : recent < 5000 ? 'fading' : '',
    wait: S.upd.dv?.state === 'running' && (changes.length || failed) ? 'Available after the Devid update finishes.' : '',
  });
}

/**
 * Updates devid, its daemon and this app in the background (sha256-checked), with each step and its
 * download shown, then opens the new version's window on Settings. Sites are down for a few seconds
 * while the daemon restarts. Only a system setup step that needs the password goes to Terminal.
 */
async function updateDevid(again = false) {
  const to = devidTarget(autoUpdates(S.status));
  if (!again && !await ask('Update Devid' + (to ? ' to ' + to : '') + '?', 'Downloads devid and ' + OS.theApp + ' (sha256-checked) and restarts the daemon, ' +
    'so your sites pause for a few seconds; this window then reopens in the new version.', 'Update'))
    return;
  const u = S.upd.dv = { state: 'running', to, step: 'devid', got: 0, size: 0 };
  const [reply, error] = await follow(u, 'devid-update', invoke('self_update'), async () => {
    const p = await invoke('self_update_progress');
    if (p && p.step !== u.step) u.samples = [];
    return p && { ...p, got: p.got || 0, size: p.size || 0 };
  });
  if (reply?.installed) {
    Object.assign(u, { step: 'open', to: reply.installed });
    S.busy = 'Opening…'; // until this window is replaced by the new version's
    renderChrome();
    renderPage();
    toast('Devid ' + reply.installed + ' is installed; opening it…');
    setTimeout(() => invoke('relaunch', { page: 'settings' }), 600);
  } else if (reply) {
    S.upd.dv = null;
    S.devid = { text: reply.text, available: false };
    toast(reply.text);
  } else if (/needs (your password|an administrator)/.test(error)) {
    S.upd.dv = null;
    if (await ask('Finish in ' + OS.term + '?', error.replace(/`/g, '') + '.', 'Open ' + OS.term))
      act('Opening ' + OS.term + '…', () => invoke('in_terminal', { action: 'setup' }), (m) => m);
  } else {
    Object.assign(u, { state: 'failed', failedStep: u.step, error });
    toast(error, true);
  }
  renderChrome();
  renderPage();
}

/** Installs what is newer in the release, one at a time, following the daemon's progress. */
async function updateBinaries(again = false) {
  const failed = S.upd.rt?.state === 'failed' ? S.upd.rt : null;
  const changes = (failed ? failed.items.slice(Math.max(0, failed.index)) : (S.updates || autoUpdates(S.status))?.changes) || [];
  const kinds = [...new Set(changes.map((c) => c.what.includes(' for php ') ? 'extensions' : changeOf(c)))];
  if (!again && !await ask('Update ' + andList(kinds) + '?', 'Downloads ' + changes.map(changeShort).join(', ') +
    (sizeOf(changes) ? ' (' + humanSize(sizeOf(changes)) + ', sha256-checked)' : ' (sha256-checked)') + ' and installs them one at a time.', 'Update'))
    return;
  const u = S.upd.rt = { state: 'running', items: changes, index: 0, phase: 'starting', percent: 0, got: 0, size: 0, done_bytes: 0, total_bytes: sizeOf(changes) };
  // Only this update's progress: the last one's end stays in the daemon until this one starts.
  const progress = async () => { const p = (await daemon({ cmd: 'update_progress' })).progress; return p?.state === 'running' ? p : null; };
  const [reply, error] = await follow(u, 'updates-apply', daemon({ cmd: 'update', check: false }), progress);
  const end = (await daemon({ cmd: 'update_progress' }).catch(() => null))?.progress;
  if (reply) {
    S.updates = updateSummary(reply, false);
    Object.assign(u, { state: 'done', percent: 100, doneAt: Date.now(), items: reply.changes || u.items });
    toast(S.updates.text);
    setTimeout(renderPage, 4700);
    setTimeout(renderPage, 5100);
  } else {
    Object.assign(u, end?.state === 'failed' ? end : { index: -1 }, { state: 'failed', error });
    toast(error, true);
  }
  renderChrome();
  renderPage();
}

/** The TUI's summary of an `update` reply (crates/cli/src/tui/mod.rs), with its changes. */
function updateSummary(v, check) {
  const changes = v.changes || [];
  const unknown = v.unknown || [];
  let text = !changes.length ? (unknown.length ? 'No updates found' : 'Everything is up to date (release ' + v.release + ')')
    : (check ? 'Available: ' : 'Updated: ') + changes.map((c) => c.what + ' ' + c.from + '→' + c.to).join(', ');
  if (unknown.length) text += ' · version unknown, skipped: ' + unknown.join(', ') + ' (try again)';
  return { text, changes: check ? changes : [], unknown };
}

// ---------- Extensions dialog (Phase 6 catalog) ----------

async function openExtensions(version) {
  S.ext = { version, tab: 'installed', list: null, catalog: null, catalogError: '', selected: new Set(), ask: null, job: '', result: null, removing: '' };
  await loadExtensions();
}

async function loadExtensions() {
  const x = S.ext;
  try { x.list = await daemon({ cmd: 'php_ext_list', version: x.version }); } catch (e) { S.ext = null; return toast(String(e), true); }
  try { x.catalog = await daemon({ cmd: 'php_ext_catalog', version: x.version }); x.catalogError = ''; } catch (e) { x.catalogError = String(e); }
  renderExt();
}

function renderExt() {
  const x = S.ext;
  if (!x) return;
  const v = x.version;
  const locked = !!x.job || !!x.removing;
  const tabs = h('div.dv-seg', { role: 'group', 'aria-label': 'Extension view' }, [['installed', 'Installed'], ['catalog', 'From the catalog']].map(([k, l]) =>
    h('button', { type: 'button', 'aria-pressed': String(x.tab === k), 'data-focus': x.tab === k && !x.ask, onclick: () => { x.tab = k; x.ask = null; renderExt(); } }, l)));
  const body = x.tab === 'installed' ? extInstalled(x, locked) : extCatalog(x, locked);
  showDialog(h('div.dv-dialog.wide', { role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'ext-t' },
    h('h2', { id: 'ext-t' }, 'PHP ' + v + ' extensions'),
    h('p.dv-sub', {}, 'Built-in extensions are always on. Add more from the Devid catalog.'),
    h('div.dv-tabs-row', {}, tabs),
    body,
    h('p.dv-sub', {}, 'Built for PHP ' + v + ' on ' + OS.extFor + ', from Devid\'s catalog only. Nothing is compiled on ' + OS.here + '.'),
    h('div.dv-dialog-btns', {}, h('button.dv-btn.primary', { type: 'button', onclick: closeDialog, disabled: locked }, 'Done'))),
  locked ? null : closeDialog,
  () => x.selected.size ? ['Discard your selection?', 'The extensions you selected are not installed yet.', 'Discard'] : null);
}

function extInstalled(x, locked) {
  const v = x.version;
  const shipped = Object.entries(x.list.shipped || {});
  const catalog = x.list.catalog || [];
  return [
    h('div.dv-section', {}, 'Built-in ', h('span.dv-sub.dv-light', {}, '· compiled into PHP ' + v + ', always on')),
    h('div.dv-card', {}, h('div.dv-chips', {}, (x.list.bundled || []).map((n) => h('span.dv-chip.muted.dv-mono', {}, n)))),
    h('div.dv-section', {}, 'Shipped with PHP'),
    card(shipped.map(([name, on]) => row(text(h('span.dv-mono', {}, name), EXT_INFO[name] || ''),
      h('input.dv-switch', { type: 'checkbox', role: 'switch', 'aria-label': name, checked: on, disabled: locked,
        onchange: (e) => extRun('Turning ' + name + ' ' + (e.target.checked ? 'on' : 'off') + '…',
          () => daemon({ cmd: 'php_ext', version: v, ext: name, enabled: e.target.checked }),
          name + ' ' + (e.target.checked ? 'on' : 'off') + ' for PHP ' + v + ' (' + OS.fpm + ' restarted)') })))),
    h('div.dv-section', {}, 'From the catalog'),
    card(catalog.length ? catalog.map((e) => {
      if (x.removing === e.name) return row(h('div.dv-status-line.dv-grow', { role: 'status' }, 'Removing ' + e.name + '…'));
      if (x.ask?.remove === e.name)
        return h('div.dv-row.is-asking', { role: 'alertdialog', 'aria-labelledby': 'rm-t' },
          text(h('span.dv-strong', { id: 'rm-t' }, 'Remove ' + e.name + ' ' + e.version + ' from PHP ' + v + '?'), OS.fpm + ' ' + v + ' restarts; code that uses it stops working.'),
          h('button.dv-btn', { type: 'button', onclick: () => { x.ask = null; renderExt(); } }, 'Cancel'),
          h('button.dv-btn.danger', { type: 'button', 'data-focus': true, onclick: () => {
            x.ask = null; x.removing = e.name;
            extRun('', () => daemon({ cmd: 'php_ext_remove', version: v, name: e.name }), e.name + ' removed from PHP ' + v + ' (' + OS.fpm + ' restarted)');
          } }, 'Remove'));
      return row(text([h('span.dv-mono', {}, e.name), ' ', h('span.dv-sub.dv-mono', {}, e.version)], EXT_INFO[e.name] || ''),
        h('button.dv-btn.danger-text', { type: 'button', disabled: locked, onclick: () => { x.ask = { remove: e.name }; renderExt(); } }, 'Remove'));
    }) : h('div.dv-empty.dv-sub', {}, 'No catalog extensions installed yet.')),
  ];
}

function extCatalog(x, locked) {
  const v = x.version;
  if (x.catalogError) return [h('div.dv-banner', { role: 'status' }, text(h('span.dv-strong', {}, 'The catalog is not available'), x.catalogError))];
  const list = x.catalog.extensions || [];
  const chosen = list.filter((e) => x.selected.has(e.name));
  const names = chosen.map((e) => e.name + ' ' + e.version);
  const size = chosen.reduce((n, e) => n + (e.size || 0), 0);
  const bar = x.ask === 'install'
    ? h('div.dv-row.is-asking.go', { role: 'alertdialog', 'aria-labelledby': 'inst-t' },
      text(h('span.dv-strong', { id: 'inst-t' }, 'Install ' + andList(names) + ' for PHP ' + v + '?'),
        'About ' + humanSize(size) + ' from Devid\'s releases (sha256-checked). ' + OS.fpm + ' ' + v + ' restarts once, so its sites pause for a second or two.'),
      h('button.dv-btn', { type: 'button', onclick: () => { x.ask = null; renderExt(); } }, 'Cancel'),
      h('button.dv-btn.primary', { type: 'button', 'data-focus': true, onclick: () => installExtensions(chosen.map((e) => e.name)) }, 'Install'))
    : h('div.dv-bar', {},
      h('div.dv-grow', {}, x.job ? h('div.dv-status-line', { role: 'status' }, x.job) :
        x.result ? h('div.dv-status-line', { role: 'status' }, x.result.text) : null),
      h('button.dv-btn.primary', { type: 'button', disabled: locked || !chosen.length, onclick: () => { x.ask = 'install'; renderExt(); } },
        'Install selected (' + chosen.length + ')'));
  return [
    h('div.dv-card', {}, list.length ? list.map((e) => {
      const fresh = e.installed !== e.version; // not installed, or an update
      return h('label.dv-row', {},
        fresh ? h('input.dv-check', { type: 'checkbox', 'aria-label': 'Select ' + e.name, checked: x.selected.has(e.name), disabled: locked,
          onchange: (ev) => { ev.target.checked ? x.selected.add(e.name) : x.selected.delete(e.name); x.ask = null; renderExt(); } }) : null,
        text([h('span.dv-mono', {}, e.name), ' ', h('span.dv-sub.dv-mono', {}, e.version), h('span.dv-sub', {}, ' · ' + e.license + ' · ' + humanSize(e.size || 0))],
          EXT_INFO[e.name] || ''),
        e.installed === e.version ? h('span.dv-chip.ok', {}, '✓ Installed') : e.installed ? h('span.dv-chip.muted', {}, 'Installed ' + e.installed) : null);
    }) : h('div.dv-empty.dv-sub', {}, 'Nothing for PHP ' + v + ' in this release.')),
    bar,
  ];
}

/** An action inside the Extensions dialog; its result goes to a toast, then the dialog reloads. */
async function extRun(label, run, done) {
  const x = S.ext;
  if (label) { x.job = label; renderExt(); }
  try { await run(); toast(done); } catch (e) { toast(String(e), true); }
  if (S.ext !== x) return;
  x.job = ''; x.removing = '';
  await loadExtensions();
}

/** Installs with the CLI's progress line, polling the daemon every 200 ms (as the TUI does). */
async function installExtensions(names) {
  const x = S.ext;
  x.ask = null; x.result = null; x.job = 'Starting…';
  renderExt();
  const install = daemon({ cmd: 'php_ext_install', version: x.version, names });
  let finished = false;
  install.catch(() => {}).finally(() => { finished = true; }); // the result is read below
  while (!finished) {
    await new Promise((r) => setTimeout(r, 200));
    const p = await daemon({ cmd: 'php_ext_progress' }).catch(() => null);
    if (!finished && p?.progress && S.ext === x) { x.job = progressText(p.progress); renderExt(); }
  }
  try {
    x.result = installSummary(await install);
    toast(x.result.text, x.result.failed);
  } catch (e) {
    x.result = { text: String(e), failed: true };
    toast(String(e), true);
  }
  x.selected.clear();
  x.job = '';
  if (S.ext === x) await loadExtensions();
}

/** `ext_progress_text` in crates/cli/src/main.rs. */
function progressText(p) {
  const n = p.index + '/' + p.total;
  switch (p.phase) {
    case 'downloading': return 'Installing ' + n + ' ' + p.name + '… ' + p.percent + '%';
    case 'checking': return 'Checking ' + n + ' ' + p.name + '… ' + p.percent + '%';
    case 'restarting': return 'Restarting ' + OS.fpm + ' ' + p.version + '… ' + p.percent + '%';
    default: return 'Starting… ' + p.percent + '%';
  }
}

/** `ext_install_summary` in crates/cli/src/main.rs. */
function installSummary(reply) {
  const results = reply.results || [];
  const ok = results.filter((r) => r.ok).map((r) => r.name + ' ' + (r.installed || ''));
  const failed = results.filter((r) => !r.ok).map((r) => r.name + ' (' + String(r.error || '?').split('\n')[0] + ')');
  const parts = [];
  if (ok.length) parts.push('Installed ' + ok.join(', '));
  if (reply.restarted) parts.push(OS.fpm + ' ' + reply.version + ' restarted');
  if (failed.length) parts.push((parts.length ? 'failed: ' : 'Failed: ') + failed.join(', '));
  return { text: parts.join(' · '), failed: failed.length > 0 };
}

// ---------- chrome and refresh ----------

let chromeKey = '';
function renderChrome() {
  const st = S.status;
  // Redraw only on a change, so keyboard focus in the sidebar survives the polling.
  const cardBusy = S.busyAt === 'card' ? S.busy : '';
  const heading = PAGES[S.page].heading?.() || PAGES[S.page].title;
  const upd = [S.upd.dv, S.upd.rt].find((u) => u?.state === 'running');
  const pct = upd && (upd === S.upd.dv ? devidPercent(upd) : upd.percent || 0);
  const node = st?.node && ndDefault(st.node, S.nd.list);
  const key = JSON.stringify([S.page, S.site, heading, node, PAGES[S.page].sub(), !!S.busy, cardBusy, autoUpdates(st)?.count, pct,
    st && [st.sites, st.default_php, st.server, st.server_status, st.php.map((p) => p.status), st.mail?.state, st.mail?.unread,
      st.databases?.map((d) => d.state)]]);
  if (key === chromeKey) return;
  chromeKey = key;
  $('nav').replaceChildren(...Object.entries(PAGES).map(([key, p]) =>
    h('button.dv-nav' + (key === S.page ? '.is-active' : '') + (key === 'databases' ? '.is-db' : '.is-' + key), { type: 'button', 'aria-current': key === S.page ? 'page' : null,
      onclick: () => go(key) }, icon(key), h('span.dv-grow', {}, p.title),
    key === 'sites' && st ? h('span.dv-chip', {}, String(st.sites)) : key === 'php' && st ? h('span.dv-chip', {}, st.default_php) :
      key === 'node' && node ? h('span.dv-chip', {}, node) :
      key === 'mail' && st?.mail?.unread ? h('span.dv-chip', { 'aria-label': plural(st.mail.unread, 'unread message') }, String(st.mail.unread)) :
      key === 'databases' && dbRunning(st) ? h('span.dv-chip', { 'aria-label': plural(dbRunning(st), 'database') + ' running' }, String(dbRunning(st))) :
      key === 'settings' && upd ? h('span.dv-navpct', { 'aria-label': 'Updating, ' + pct + '%' }, pct + '%') :
      key === 'settings' && autoUpdates(st)?.count ? h('span.dv-navdot', { title: 'Updates available', 'aria-label': 'Updates available' }) : null)));
  $('title').textContent = heading;
  if (PAGES[S.page].about) $('title').append(tip(PAGES[S.page].about));
  const back = (label, run) => [h('button.dv-btn.ghost.icon', { type: 'button', 'aria-label': label, title: label, onclick: run }, icon('back'))];
  $('lead').replaceChildren(...(S.page === 'sites' && S.site ? back('Back to Sites', () => openSite(null))
    : S.page === 'mail' && S.mailSettings && st?.mail?.state === 'running' ? back('Back to Inbox', () => showMailSettings(false))
    : S.page === 'databases' && S.vk.shown ? back('Back to Databases', vkClose) : []));
  $('subtitle').textContent = PAGES[S.page].sub();
  $('tools').replaceChildren(...(PAGES[S.page].tools?.() || []));

  if (!st) {
    $('status-dot').className = 'dv-dot bad';
    $('status-server').textContent = 'Devid';
    $('status-line').textContent = 'Not running';
    $('status-btns').replaceChildren();
    $('status-more').replaceChildren();
    return;
  }
  const failed = st.php.filter((p) => p.status === 'failed').length + (st.server_status === 'failed' ? 1 : 0);
  const running = st.server_status === 'running';
  $('status-dot').className = 'dv-dot ' + (failed ? 'bad' : running ? 'ok' : 'warn');
  $('status-server').textContent = st.server;
  $('status-line').textContent = cardBusy || ((failed ? plural(failed, 'service') + ' failed' : capital(st.server_status)) + ' · PHP ' + st.default_php);
  $('status-more').replaceChildren(h('button.dv-btn.ghost.icon', { type: 'button', 'aria-label': 'Devid menu', 'aria-haspopup': 'menu',
    'aria-expanded': 'false', onclick: (e) => quickMenu(e.currentTarget) }, icon('more')));
  $('status-btns').replaceChildren(...(running
    ? [btn('Restart', () => restart(st.server)), btn('Stop all', stopAll)]
    : [btn('Start all', startAll, 'primary')]));
}

/** What the page shows from the status, whatever its own data: the error, or the notes at its top. */
const statusText = () => S.status ? [versionBanner(), portsBanner()].map((b) => b?.textContent || '').join('\n') : 'error ' + S.error;
let shownStatus = null; // statusText() when the page was last drawn

function renderPage() {
  const status = statusText();
  // A page that can update in place does: the inbox keeps its open email's frame.
  if (S.status && S.data[S.page] && status === shownStatus && PAGES[S.page].patch?.(S.data[S.page])) return;
  if (menuOpen || tipOpen || (!$('overlay').hidden && !S.ext)) { S.dirty = true; return; }
  // Typing in a field: redraw once it loses focus, so a poll never undoes what is typed.
  if (document.activeElement?.matches('#page input.dv-input')) { S.dirty = true; return; }
  S.dirty = false;
  const page = $('page');
  page.parentElement.classList.toggle('is-panes', !!S.status && (S.page === 'logs' || (S.page === 'mail' && inboxShown() && !!S.data.mail?.list)
    || (S.page === 'databases' && S.vk.shown)));
  const data = S.data[S.page];
  if (S.status && !data) return;
  shownStatus = status;
  if (!S.status) {
    page.replaceChildren(h('div.dv-banner', { role: 'status' }, h('span.dv-dot.bad'),
      text(h('span.dv-strong', {}, 'Devid is not running'), S.error || '')));
    return;
  }
  const scroll = page.parentElement.scrollTop;
  const kept = ['lg-list', 'logbox', 'mx-items'].map((id) => [id, $(id)?.scrollTop]);
  page.replaceChildren(...[versionBanner(), portsBanner(), PAGES[S.page].render(data)].flat().filter(Boolean));
  page.parentElement.scrollTop = scroll;
  for (const [id, top] of kept) if (top != null && $(id)) $(id).scrollTop = top;
  const box = $('logbox');
  if (box && (S.log.follow || S.logPanel)) box.scrollTop = box.scrollHeight;
}

/** Whether version `a` came before `b`: 0.26.0-rc.1, 0.26.0-rc.2, 0.26.0, 0.26.1. */
function older(a, b) {
  const parts = (v) => { const [release, rc] = v.split('-rc.'); return [...release.split('.'), rc || Infinity].map(Number); };
  const x = parts(a), y = parts(b), i = x.findIndex((n, k) => n !== y[k]);
  return i >= 0 && x[i] < y[i];
}

/** G4: the app and the daemon come from the same release; say what to do when they differ. */
function versionBanner() {
  const app = window.DEVID_APP_VERSION;
  const daemon = S.status?.version;
  if (!app || !daemon || app === daemon) return null;
  const [title, sub] = older(app, daemon)
    ? ['Devid ' + daemon + ' is installed', 'This window is still ' + app + '. Close it' + (OS.icon ? ', and the ' + OS.icon + ' restarts as the new version.' : ' and open Devid again.')]
    : ['The Devid daemon is ' + daemon, 'This app is ' + app + '. Update the daemon with devid self-update in ' + OS.term + '.'];
  return h('div.dv-banner.warn', { role: 'status' }, h('span.dv-dot.warn'), text(h('span.dv-strong', {}, title), sub));
}

/** D-047: another app switched pf off on loopback, so no site answers on 80/443. */
function portsBanner() {
  if (S.status?.standard_ports_ok !== false) return null;
  return h('div.dv-banner.warn', { role: 'status' }, h('span.dv-dot.warn'),
    text(h('span.dv-strong', {}, 'Sites do not answer on ports 80 and 443'),
      OS.portsLost));
}

function go(key) {
  if (S.page === key && !S.site && !S.mailSettings && !S.vk.shown) return;
  S.page = key;
  Object.assign(S.vk, vkFresh());
  S.site = null;
  S.mailSettings = false;
  S.logPanel = null;
  if (key === 'agents') S.ag.at = 0; // asked again each time the page opens
  if (key === 'node') {
    forgetNode();
    if (!S.nd.avail) S.nd.availAsking = null;
  }
  closeMenu();
  $('page').parentElement.scrollTop = 0;
  renderChrome();
  $('page').replaceChildren();
  refresh(true);
}

async function refresh(force = false) {
  try {
    S.status = knownDatabases(await daemon({ cmd: 'status' }));
    S.error = null;
  } catch (e) {
    S.status = null;
    S.error = String(e); // the daemon client's own wording (D-026)
  }
  renderChrome();
  // The sidebar shows the default's series: Devid's is in the status, the user's own is in the list.
  if (S.status?.node?.default === 'own' && !S.nd.list) askNode().then(renderChrome, () => {});
  const key = S.page;
  if (S.status) {
    try {
      const data = await PAGES[key].load();
      const json = JSON.stringify(data);
      if (key !== S.page || (!force && json === S.keys[key] && statusText() === shownStatus)) return;
      S.keys[key] = json;
      S.data[key] = data;
      renderChrome(); // the title may come from the data (a site's detail)
    } catch (e) {
      toast(String(e), true);
    }
  }
  if (key === S.page) renderPage();
}

// Status every 2 s and the followed log every second, only while the window is visible.
// A closed window is destroyed with its web view (D-027).
let ticks = 0;
let timer = null;
function poll() {
  clearInterval(timer);
  timer = null;
  if (document.hidden) return;
  timer = setInterval(() => {
    ticks++;
    if (S.log.name && (S.page === 'logs' || (S.page === 'sites' && S.logPanel))) readLog();
    if (S.vk.shown) vkTick();
    if (ticks % 2 === 0 && !S.busy) refresh();
  }, 1000);
  refresh(true);
}
document.addEventListener('visibilitychange', poll);
// Back from a terminal or the text editor, where a Node.js or a startup file may have changed.
window.addEventListener('focus', () => {
  if (S.page !== 'node' || S.busy || Date.now() - S.nd.at < 3000) return;
  forgetNode();
  refresh();
});
document.addEventListener('focusout', (e) => {
  // After the field's own change handler, which may have started an action.
  if (e.target.matches?.('#page input.dv-input')) setTimeout(() => { if (S.dirty && !S.busy) renderPage(); });
});
document.addEventListener('mousedown', (e) => { if (menuOpen && !menuOpen.m.contains(e.target) && !menuOpen.anchor.contains(e.target)) closeMenu(); });
document.addEventListener('keydown', (e) => {
  if (!menuOpen) {
    // Wherever the focus is: WebKit gives none to a button that is clicked.
    if (e.key === 'Escape' && !e.repeat && !e.isComposing) answerOver ? answerOver(false) : leaveDialog();
    return;
  }
  const items = [...menuOpen.m.querySelectorAll('button:not(:disabled)')];
  const i = items.indexOf(document.activeElement);
  if (e.key === 'Escape') { menuOpen.anchor.focus(); closeMenu(); }
  else if (e.key === 'ArrowDown') { e.preventDefault(); items[(i + 1) % items.length]?.focus(); }
  else if (e.key === 'ArrowUp') { e.preventDefault(); items[(i - 1 + items.length) % items.length]?.focus(); }
});
// ⌘N (Ctrl+N on Windows and Linux): a new project (D-063), from any page, unless a menu or a dialog is open.
document.addEventListener('keydown', (e) => {
  const [key, other] = OS.key === 'Ctrl+' ? [e.ctrlKey, e.metaKey] : [e.metaKey, e.ctrlKey];
  if (!key || e.shiftKey || e.altKey || other || e.key.toLowerCase() !== 'n') return;
  if (menuOpen || !$('overlay').hidden || !S.status) return;
  e.preventDefault();
  newProject();
});
// The menu bar's "Settings…" opens a new window on that page (main.rs sets this first).
if (PAGES[window.DEVID_START_PAGE]) S.page = window.DEVID_START_PAGE;
poll();
