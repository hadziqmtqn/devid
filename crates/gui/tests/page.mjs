// What the page redraws as the daemon's answers change (page.rs runs this). It runs the real
// ui/app.js; only the document and the daemon are stand-ins, with no more of the DOM than
// renderChrome and renderPage use. How the pages look and the focus are for a real web view.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

class Element {
  constructor() { this.kids = []; this.dataset = {}; this.style = {}; this.attrs = {}; this.scrollTop = 0; this.classList = { toggle() {}, add() {} }; }
  setAttribute(k, v) { this.attrs[k] = v; }
  getAttribute(k) { return this.attrs[k] ?? null; }
  addEventListener(on, run) { this['on' + on] = run; }
  append(...kids) { this.kids.push(...kids); }
  prepend(...kids) { this.kids.unshift(...kids); }
  contains(el) { return el === this || this.kids.flat(Infinity).some((k) => k instanceof Element && k.contains(el)); }
  replaceChildren(...kids) { this.kids = kids; }
  remove() { this.removed = true; }
  focus() {}
  matches() { return false; }
  getBoundingClientRect() { return {}; }
  querySelector() { return null; }
  querySelectorAll() { return []; }
  get firstElementChild() { return this.kids.find((k) => k instanceof Element) || null; }
  get content() { return { firstElementChild: new Element() }; } // icon()'s template
  get textContent() { return this.kids.map((k) => k instanceof Element ? k.textContent : String(k)).join(''); }
  set textContent(text) { this.kids = [text]; }
}

const ids = {};
for (const id of ['nav', 'title', 'subtitle', 'lead', 'tools', 'page', 'overlay', 'toasts', 'status-dot', 'status-server', 'status-line', 'status-btns', 'status-more'])
  ids[id] = new Element();
ids.page.parentElement = new Element();
ids.overlay.hidden = true;

let status = { version: '0.26.0', standard_ports_ok: true, tld: 'test', server: 'nginx', server_status: 'running', default_php: '8.5', sites: 1, php: [] };
let down = false;
const replies = {}, sent = []; // replies of the requests a check is about, and the requests that came
const daemon = async (cmd, { req, target }) => {
  if (down) throw 'the daemon is not running';
  sent.push(req || target);
  if (req && replies[req.cmd]) return replies[req.cmd](req);
  return req?.cmd === 'status' ? { ...status } : { sites: ['shop'] };
};

const keys = []; // the page's keydown handlers
const page = vm.createContext({
  document: { getElementById: (id) => ids[id] || null, createElement: () => new Element(), documentElement: new Element(), body: new Element(),
    activeElement: null, hidden: false, addEventListener(on, run) { if (on === 'keydown') keys.push(run); }, querySelector: () => null, querySelectorAll: () => [] },
  addEventListener() {}, setInterval() {}, clearInterval() {}, setTimeout() {}, clearTimeout() {},
  innerWidth: 1080, innerHeight: 680, URL,
  DEVID_APP_VERSION: '0.26.0', DEVID_PLATFORM: 'macos', __TAURI__: { core: { invoke: daemon } },
});
page.window = page;
const run = (code) => vm.runInContext(code, page);
run(readFileSync(new URL('../ui/app.js', import.meta.url), 'utf8'));
// The Sites page's own content is not what is checked here.
run(`PAGES.sites.render = (d) => [h('p', {}, 'Sites: ' + d.sites)]`);

const poll = () => run('refresh()');
const shows = (text) => ids.page.textContent.includes(text);
/** Whether a poll draws the page again. */
async function redraws() {
  const before = ids.page.kids;
  await poll();
  return ids.page.kids !== before;
}

await run('refresh(true)');
assert(shows('Sites: shop'));
assert(!await redraws(), 'a poll with nothing new leaves the page alone');

// The daemon restarts, and what it says about the page is what it said before.
down = true;
await poll();
assert(shows('Devid is not running') && shows('the daemon is not running') && !shows('Sites: shop'));
down = false;
await poll();
assert(shows('Sites: shop') && !shows('Devid is not running'), 'the error goes with the next answer');
assert(!await redraws());

// The notes at the top come from the status alone.
for (const [change, note] of [[{ version: '0.26.1' }, 'Devid 0.26.1 is installed'], [{ standard_ports_ok: false }, 'Sites do not answer on ports 80 and 443']]) {
  const usual = status;
  status = { ...status, ...change };
  await poll();
  assert(shows(note) && shows('Sites: shop'), note);
  assert(!await redraws(), 'a note that stays does not redraw the page');
  status = usual;
  await poll();
  assert(!shows(note) && shows('Sites: shop'), note + ', gone again');
}

// A menu that is open through a restart stays, and the page is right once it closes.
run(`menu(h('button', {}), [{ label: 'Details', run() {} }])`);
const drawn = ids.page.kids;
down = true;
await poll();
down = false;
await poll();
assert(run('!!menuOpen') && ids.page.kids === drawn, 'nothing is drawn under an open menu');
run('closeMenu()');
assert(shows('Sites: shop') && !shows('Devid is not running'));

// A page that updates in place, as the inbox does, still gets the notes.
run(`PAGES.sites.patch = () => true`);
status = { ...status, version: '0.26.1' };
await poll();
assert(shows('Devid 0.26.1 is installed'));
assert(!await redraws());

// Versions in the order they were released.
const versions = ['0.9.1', '0.10.0', '0.26.0-rc.1', '0.26.0-rc.2', '0.26.0-rc.10', '0.26.0', '0.26.1', '0.27.0-rc.1', '1.0.0'];
versions.forEach((a, i) => versions.forEach((b, j) => assert.equal(run(`older('${a}', '${b}')`), i < j, a + ' < ' + b)));

// Every database engine the daemon runs has its entries, and every database a template offers is on
// one of those engines (page.rs passes both, as the daemon has them).
const engines = process.argv[2].split(','), templates = JSON.parse(process.argv[3]);
// Valkey's tab comes with its viewer (D-073, C4); until then the page leaves the server out.
const withTab = engines.filter((engine) => engine !== 'valkey');
for (const engine of withTab)
  assert(run(`DB_ENGINES['${engine}']?.label && DB_CLIENT['${engine}']`), engine + ' has no entry in app.js');
for (const { template, dbs } of templates) {
  page.np = { tpl: template, kit: '', templates };
  for (const db of dbs) {
    page.np.db = db;
    const engine = run('npEngine(np)');
    assert(db === 'sqlite' ? engine === null : engines.includes(engine), template + ' on ' + db + ' is on ' + engine);
  }
}

// Every template has its place and its look in the sheet, and every app type its entry in a site's Type.
assert.deepEqual([...run('NP_ORDER')].sort(), templates.map((t) => t.template).sort());
for (const { template } of templates) assert(run(`NP_TPL['${template}'] && NP_LOGO['${template}']`), template);
assert.equal(run('PRESETS.map((p) => p.join("=")).join(",")'), process.argv[5]);

// The Databases page: a tab per engine, with the port of a server that runs.
status = { ...status, databases: engines.map((engine, i) => ({ engine, state: i < 2 ? 'running' : 'off', port: 3306 + i, installed: [] })) };
page.fresh = status;
const [tabs] = run(`S.status = knownDatabases(fresh); dbRender({ list: S.status.databases, eng: 'mariadb' })`);
assert.deepEqual(tabs.kids.map((t) => t.textContent), ['MySQL:3306', 'MariaDB:3307', 'PostgreSQL', 'MongoDB']);
assert.deepEqual(tabs.kids.filter((t) => t.attrs['aria-selected'] === 'true').map((t) => t.textContent), ['MariaDB:3307']);

// ---------- Node.js (D-072) ----------

const tick = () => new Promise((r) => setImmediate(r));
/** Every element under `el` that `pick` takes. */
const all = (el, pick) => (el?.kids || []).flat(Infinity).flatMap((k) => k instanceof Element ? [...(pick(k) ? [k] : []), ...all(k, pick)] : []);
const labels = (el) => all(el, (k) => k.attrs['aria-label']).map((k) => k.attrs['aria-label']);
const button = (el, label) => all(el, (k) => k.onclick && (k.attrs['aria-label'] || k.textContent) === label)[0];
const drawnNode = (list, more = {}) => { page.d = { list, avail, ...more }; return Object.assign(new Element(), { kids: run('nodePage(d)').filter(Boolean) }); };

// What the daemon says with nothing installed; this computer may have a Node.js where every user's would be.
const nothing = JSON.parse(process.argv[4]);
Object.assign(nothing, { own: [], usual: { ...nothing.usual, version: null, by: null } });
const MB = 1e6;
const avail = { node: { 26: { version: '26.15.1', size: 31 * MB }, 24: { version: '24.24.0', size: 28 * MB }, 22: { problem: 'Node.js 22 needs macOS 99 or newer' } },
  bun: { version: '1.5.0', size: 68 * MB }, pnpm: { version: '12.31.0', size: 26 * MB }, yarn: { version: '0.37.0', size: 0.6 * MB }, suggested: '26' };
const nvm = (version) => ({ tool: 'node', version, by: 'nvm', path: '/Users/me/.nvm/v' + version + '/bin/node', on_path: version === '24.24.0', launcher: false });
const devids = (series, version) => ({ tool: 'node', series, label: 'Node.js ' + series, version, default: false, dir: '/Users/me/.devid/node/' + series });
const corepack = { tool: 'corepack', series: null, label: 'Corepack', version: '0.37.0', default: true, dir: '/Users/me/.devid/corepack' };
const terminal = (runs, text, path = null) => ({ runs, text, path, on_path: true, note: null });
const own = { ...nothing, own: [nvm('24.24.0'), nvm('24.22.3'), { ...nvm('x'), tool: 'pnpm', version: null, by: 'Corepack', launcher: true }],
  terminal: { ...nothing.terminal, node: terminal('own', 'Node.js 24.24.0 (nvm)', nvm('24.24.0').path) },
  usual: { ...nothing.usual, version: '24.24.0', by: 'nvm' } };
const both = { ...own, installed: [devids('26', '26.15.1'), corepack], default: 'own' };
const switched = { ...both, default: '26', usual: { ...nothing.usual, version: '26.15.1', by: 'Devid', series: '26' } };

status = { ...status, home: '/Users/me/.devid', node: { installed: [], default: '', sites: {}, download: null },
  terminal: { on: true, files: [{ file: '/Users/me/.zshenv', has_line: true }, { file: '/Users/me/.zshrc', has_line: true }] } };
page.fresh = status;
page.avail = avail;
run('S.status = fresh; S.nd.avail = avail');

// Nothing here yet: one card to start with, and what each would download.
let shown = drawnNode(nothing);
assert.match(shown.textContent, /No Node\.js on this Mac yet/);
assert(button(shown, 'Install Node.js 26') && labels(shown).includes('Install Bun, 68 MB'), labels(shown).join());
assert(!shown.textContent.includes('Default Node.js') && !shown.textContent.includes('Sites with a version'));
// A build that does not run on this computer says why, and is not offered. The first Node.js brings Corepack.
assert(shown.textContent.includes('Not installed · Node.js 22 needs macOS 99 or newer') && !labels(shown).some((l) => l.startsWith('Install Node.js 22')));
assert(labels(shown).includes('Install Node.js 24, 29 MB'));

// The user's nvm: both of its versions in one row, theirs the default, and nothing of Devid's.
page.list = own;
run('S.nd.list = list');
shown = drawnNode(own);
assert(shown.textContent.includes('A new terminal runs yours, 24.24.0 (nvm).') && shown.textContent.includes('Node.js 24DefaultYours 24.24.0, 24.22.3 (nvm)'), shown.textContent);
assert(shown.textContent.includes('pnpmYours (Corepack)'), shown.textContent);

// Devid's is the default, but nvm's line in .zshrc comes later: the page says what to move.
page.list = switched;
run('S.nd.list = list; S.status.node = { ...S.status.node, default: "26" }');
shown = drawnNode(switched);
assert(shown.textContent.includes('nvm’s line comes after Devid’s in ~/.zshrc.') && button(shown, 'Open .zshrc'), shown.textContent);
assert(shown.textContent.includes('Node.js 26DefaultDevid’s 26.15.1') && !shown.textContent.includes('24DefaultYours'));
assert(!labels(shown).includes('Yarn actions') && labels(shown).includes('Node.js 26 actions'), 'Yarn goes with Devid’s last Node.js');
assert(drawnNode({ ...switched, terminal: { ...own.terminal, node: { ...own.terminal.node, on_path: false } } }).textContent.includes('Devid’s commands are not on your PATH'));

// Devid's commands off PATH: each copy of Devid's that a terminal would find by them offers Add to PATH, and says
// so unless the page already does. One line in the startup files is not there yet, or it would not help.
const bun = { tool: 'bun', series: null, label: 'Bun', version: '1.5.0', default: true, dir: '/Users/me/.devid/bun' };
const pnpm = { ...bun, tool: 'pnpm', label: 'pnpm', version: '12.31.0', default: false, dir: '/Users/me/.devid/pnpm' };
const offPath = (list) => ({ ...list, terminal: { ...list.terminal, node: { ...list.terminal.node, on_path: false } } });
const tools = { ...both, installed: [devids('26', '26.15.1'), bun, pnpm, corepack] };
/** The entries of the ⋯ menu of `label`'s row; entry('Bun', …) is the one with that name. */
const entries = (el, label) => { button(el, label + ' actions').onclick({ currentTarget: new Element() }); const m = run('menuOpen.m'); run('closeMenu()'); return all(m, (k) => k.attrs.role === 'menuitem'); };
const entry = (el, label, name) => entries(el, label).find((k) => k.textContent === name);
run('fresh.terminal.on = false; S.nd.list = { ...list }; S.status = { ...S.status, terminal: fresh.terminal, node: { ...S.status.node, default: "own" } }');
shown = drawnNode(offPath(tools));
assert(shown.textContent.includes('Devid’s 26.15.1 · not on PATH') && shown.textContent.includes('Devid’s 1.5.0 · not on PATH'), shown.textContent);
assert.equal(entry(shown, 'Bun', 'Add to PATH').dataset.hint, 'Lets a terminal run bun, like Devid’s other commands. Adds one line to ~/.zshenv and ~/.zshrc.');
assert.match(entry(shown, 'Node.js 26', 'Add to PATH').dataset.hint, /run node26, /);
assert(!entry(shown, 'pnpm', 'Add to PATH') && entry(shown, 'pnpm', 'Use Devid’s in the terminal') && !shown.textContent.includes('12.31.0 · not on PATH'),
  'the terminal’s pnpm is the user’s own, on PATH or not');
shown = drawnNode({ ...offPath(tools), default: '26' });
assert(shown.textContent.includes('Devid’s commands are not on your PATH') && !shown.textContent.includes('· not on PATH') && entry(shown, 'Bun', 'Add to PATH'), 'said once');
assert.match(entry(shown, 'Node.js 26', 'Add to PATH').dataset.hint, /run node, /);
assert(!entry(drawnNode(tools), 'Bun', 'Add to PATH'), 'on PATH already');
run('fresh.terminal.on = true');
assert(!entry(drawnNode(offPath(tools)), 'Bun', 'Add to PATH') && !drawnNode(offPath(tools)).textContent.includes('· not on PATH'), 'the line is there: adding it again changes nothing');
run('S.nd.list = list; S.status = { ...S.status, node: { ...S.status.node, default: "26" } }');

// The sites that ask: what each gets, or what to install; none is offered where Devid has none.
const site = (name, more) => ({ ...nothing.usual, site: name, set: null, version: '26.15.1', by: 'Devid', ...more });
const missing = { file: '.nvmrc', text: '22' };
const asking = { ...switched, choices: [site('blog', { set: '26' }), site('shop', { asked: missing, problem: 'not here', offer: '22' }),
  site('old', { asked: { file: '.nvmrc', text: '18' }, problem: 'not here' })] };
shown = drawnNode(asking);
assert(shown.textContent.includes('blog.testSet to 26Devid’s 26.15.1') && shown.textContent.includes('shop.test.nvmrc asks for 22Not hereInstall 22'), shown.textContent);
assert(shown.textContent.includes('old.test.nvmrc asks for 18, which Devid does not haveNot here'));

// A download from the CLI, or an update's, shows on its row.
assert(drawnNode(both, { dl: { what: 'pnpm', got: 13 * MB, size: 26 * MB } }).textContent.includes('Downloading · 13 of 26 MB50%'));

// Installing: having one already is asked about first; then the page has the new list, and the toast says whose is
// the default. `yes` and `no` answer the dialog that is open.
let list = own, now = { ...status, node: { ...status.node, default: 'own' } };
const toasts = () => ids.toasts.kids.map((t) => t.textContent);
const dialog = () => ids.overlay.hidden ? '' : ids.overlay.textContent;
const settle = async (n = 40) => { for (let i = 0; i < n; i++) await tick(); };
const answer = async (label) => { button(ids.overlay, label).onclick(); await settle(); };
const start = (code) => { sent.length = ids.toasts.kids.length = 0; run('void ' + code); return settle(); };
const asked = (cmd) => sent.filter((r) => r.cmd === cmd).map(({ cmd: _, ...r }) => ({ ...r }));
Object.assign(replies, {
  status: () => now, node_list: () => list, node_available: () => avail,
  node_install: ({ tool, series }) => {
    list = both;
    now = { ...now, node: { ...now.node, installed: both.installed } };
    return { version: tool === 'corepack' || tool === 'yarn' ? '0.37.0' : '26.15.1', own: true, first: true, series, terminal: own.terminal.node };
  },
});
run('S.nd.asking = null; S.page = "node"');
await run('refresh(true)');
assert(shows('Default Node.js') && ids.nav.textContent.includes('Node.js24'), 'the sidebar has the series of the user’s own: ' + ids.nav.textContent);
await start('installNode("node", "24")');
assert.match(dialog(), /You have Node\.js 24 alreadyYours is 24\.24\.0 \(nvm\), and your sites can use it as it is\. Devid’s own copy is another 29 MB to download\./);
await answer('Cancel');
assert.deepEqual(asked('node_install'), []);
await start('installNode("node", "26")');
assert.equal(dialog(), '', 'no question for a series that is not here');
assert.deepEqual(asked('node_install'), [{ tool: 'node', series: '26' }]);
assert.deepEqual(toasts(), ['Installed Node.js 26.15.1Your own stays the default; node26 runs this one.']);
assert(shows('Devid’s 26.15.1') && !run('S.nd.dl'));

// One shell for one change: polls that follow ask the daemon's status only.
sent.length = 0;
await run('refresh()');
await run('refresh()');
assert.deepEqual(asked('node_list'), []);

// Moving the terminal to Devid's asks first; what it says comes from the daemon's answer.
replies.node_use = ({ to, yes }) => {
  if (!yes) return { ask: true, tool: 'node', to, now: own.terminal.node, then: terminal('devid', "Devid's Node.js 26.15.1"), own: both.own };
  list = { ...switched, terminal: { ...own.terminal, node: terminal('devid', "Devid's Node.js 26.15.1") } };
  now = { ...now, node: { ...now.node, default: '26' } };
  return { default: '26', terminal: terminal('devid', "Devid's Node.js 26.15.1") };
};
await start('useNode("26")');
assert.match(dialog(), /Use Devid’s Node\.js 26 in your terminal too\?A new terminal runs yours, 24\.24\.0 \(nvm\)\. After this it runs Devid’s 26\.15\.1, also for npm and npx\.nvm stays as it is/);
await answer('Use Devid’s');
assert.deepEqual(asked('node_use').map((r) => r.yes), [false, true]);
assert.deepEqual(toasts(), ['Devid’s Node.js 26 is the defaultOpen a new terminal to use it.']);
assert(shows('A new terminal runs Devid’s, 26.15.1.') && ids.nav.textContent.includes('Node.js26'));

// Add to PATH, from Bun's menu: the daemon writes the line, and the page asks what a terminal finds now.
const [wasList, wasNow] = [list, now];
list = offPath({ ...tools, default: 'own' });
now = { ...now, terminal: { ...status.terminal, on: false }, node: { ...now.node, default: 'own' } };
replies.shell_path = ({ enabled }) => {
  now = { ...now, terminal: { ...now.terminal, on: enabled } };
  list = tools;
  return { changed: ['/Users/me/.zshrc'], terminal: now.terminal };
};
await run('refresh(true)');
assert(shows('Devid’s 1.5.0 · not on PATH'));
sent.length = ids.toasts.kids.length = 0;
entry(ids.page, 'Bun', 'Add to PATH').onclick();
await settle();
assert.deepEqual(asked('shell_path'), [{ enabled: true }]);
assert.deepEqual(toasts(), ['Devid\'s commands are on PATH. Open a new terminal window to use them.']);
assert(shows('Devid’s 1.5.0') && !shows('not on PATH') && !entry(ids.page, 'Bun', 'Add to PATH'));
// Installing it, or choosing it for the terminal, while Devid's commands are off PATH points there.
for (const [cmd, code, says] of [['node_install', 'installNode("bun")', 'Installed Bun 1.5.0'], ['node_use', 'useTool("bun", "devid")', 'The terminal uses Devid’s Bun']]) {
  const had = replies[cmd];
  now = { ...now, terminal: { ...now.terminal, on: false } };
  list = offPath(tools);
  replies[cmd] = () => ({ version: '1.5.0', own: false, first: true, terminal: { ...terminal('nothing', ''), on_path: false } });
  await start(code);
  assert.deepEqual(toasts(), [says + 'Add to PATH in its menu lets a terminal find it.']);
  replies[cmd] = had;
}
[list, now] = [wasList, wasNow];
await run('refresh(true)');

// Removing the default says what takes over, and which sites were set to it.
page.list = { ...list, sites: { shop: '26' } };
run('S.nd.list = list');
await start('removeNode("node", "26")');
assert.match(dialog(), /Remove Devid’s Node\.js 26\?It is the default\. Your own takes over, 24\.24\.0 \(nvm\)\. shop\.test is set to it, and goes by its own files again\.Packages you added with npm install -g stay in ~\/\.devid\./);
await answer('Cancel');
assert.deepEqual(asked('node_remove'), []);

// The site's row: what the project asks for, what the site gets, and the commands that still run on the old one.
list = { ...list, choices: [site('shop', { asked: missing, problem: 'not here', offer: '22' })] };
run('S.nd.asking = null');
await run('askNode()');
const siteRow = (s) => { page.s = s; const r = run('siteNode(s, "shop.test", { site: s.name, cwd: null })'); return { ...r, text: r.rows.map((x) => x.textContent).join('|') }; };
let one = siteRow({ name: 'shop', mode: 'proxy', commands: [] });
assert.match(one.text, /Project: 22\|Node\.js 22 is not here\.nvmrc asks for it\. Until then the site runs on Devid’s 26\.15\.1\.Install 22/);
one = siteRow({ name: 'blog', mode: 'proxy', commands: [] });
assert(one.version === '26.15.1' && /Devid’s 26\.15\.1Default \(26\)$/.test(one.text), one.text);
assert.equal(siteRow({ name: 'wiki', mode: 'php', commands: [] }).text, '', 'a PHP site without commands has no Node.js row');
assert(run('ndOld({ state: "running", node: "24.24.0", run: "npm run dev" }, "26.15.1")') && !run('ndOld({ state: "running", node: "24.24.0", run: "php artisan queue:work" }, "26.15.1")')
  && !run('ndOld({ state: "running", node: "26.15.1", run: "npm run dev" }, "26.15.1")') && !run('ndOld({ state: "off", node: "24.24.0", run: "npm run dev" }, "26.15.1")'));

// ---------- New project with a package manager ----------

const here = (more) => ({ templates, node: null, kits_node: null, pms: ['npm'], ...more });
const theirs = { version: '24.24.0', by: 'nvm' };
const wizard = (tpl, more, here_) => { page.reply = here_; page.more = more; return run('S.np = { ...npHere(reply), stage: "form", tpl: "' + tpl + '", name: "web", dir: "/s", parked: [], sites: [], kit: "", db: "", pm: "npm", pre: [], ...more }'); };
const gets = () => run('npGets(S.np).map((g) => g.label + " " + g.size)').join(', ');
const facts = () => run('npNodeFacts(S.np).map(([text, warn]) => (warn ? "! " : "") + text)').join(' | ');
now = { ...now, node: { ...now.node, installed: [] } };
page.now = now;
run('S.status = now');
wizard('react', { pm: 'bun' }, here({}));
assert.equal(facts(), '! No Node.js on this Mac: Devid installs its own 26 first (32 MB) | ! No Bun here: Devid installs Bun 1.5.0 first (68 MB)');
wizard('react', { pm: 'yarn' }, here({}));
assert.equal(gets(), 'Node.js 26 32 MB', 'Yarn comes with Devid’s Node.js');
wizard('react', { pm: 'yarn' }, here({ node: theirs }));
assert.equal(facts(), 'Your Node.js 24.24.0 (nvm) | ! No Yarn here: Devid installs its own first (1 MB)');
wizard('react', { pm: 'pnpm' }, here({ node: theirs, pms: ['npm', 'pnpm'] }));
assert.equal(facts(), 'Your Node.js 24.24.0 (nvm) and pnpm');
assert.equal(run('npTool(S.np)'), 'npm create vite@latest -- --template react-ts');
wizard('next', { pm: 'pnpm' }, here({ node: theirs, pms: ['npm', 'pnpm'] }));
assert.match(run('npTool(S.np)'), / --use-pnpm$/);
wizard('laravel', { kit: 'react' }, here({ node: { version: '20.1.0', by: 'nvm' } }));
assert.equal(facts(), '! No fitting Node.js: Devid installs its own 26 first (32 MB)');
wizard('laravel', {}, here({}));
assert.equal(gets(), '', 'Laravel without a kit needs no Node.js');
wizard('php', { pm: 'bun' }, here({}));
assert.equal(gets(), '');

// Ghost's installer takes pnpm, whatever was chosen for another template.
wizard('ghost', { pm: 'bun' }, here({}));
assert.equal(gets(), 'Node.js 26 32 MB, pnpm 1 MB'.replace('1 MB', run('ndSize("pnpm")')));
assert.equal(run('npTool(S.np)'), 'npx ghost-cli@latest install local');
wizard('ghost', { pm: 'bun', users: {} }, here({ node: theirs, pms: ['npm', 'pnpm'] }));
assert.equal(facts(), 'Your Node.js 24.24.0 (nvm) and pnpm');
const all_facts = () => run('npFacts(S.np).map((f) => f.slice(0, -1).map((x) => x.textContent ?? x).join("")).join(" | ")');
run('S.status = { ...now, tld: "test", databases: [{ engine: "mysql", state: "running", series: "8.4", port: 3307, installed: ["8.4"] }], mail: { state: "running", port: 2525 } }');
assert.equal(all_facts(), 'Your Node.js 24.24.0 (nvm) and pnpm | Runs on a free port from 2368, started by the site’s first visit | '
  + 'SQLite in the project, no server to run | You make your account at /ghost, once it runs | Mail goes to Devid’s inbox (127.0.0.1:2525)');
run('S.np.db = "mysql"');
assert(all_facts().includes('MySQL 8.4 runs on port 3307 | A MySQL account and database web'), all_facts());
// The form offers no manager, and says why a MySQL that Ghost does not run on is not to be had.
run('npDraw()');
assert(!dialog().includes('Package manager') && dialog().includes('Database'), dialog());
assert(all(ids.overlay, (k) => k.attrs['aria-label']?.includes('writes them to config.development.json')).length === 1);
const old_mysql = templates.map((t) => t.template === 'ghost' ? { ...t, dbs: ['sqlite'], no_dbs: { mysql: 'needs MySQL 8.4; Devid’s is 9.7' } } : t);
wizard('ghost', { users: {} }, here({ templates: old_mysql, node: theirs, pms: ['npm', 'pnpm'] }));
run('S.status = { ...now, tld: "test" }; npDraw()');
assert(!dialog().includes('Can’t make it here') && button(ids.overlay, 'Create project'), dialog());
all(ids.overlay, (k) => k.attrs['aria-label'] === 'Database')[0].onclick({ currentTarget: all(ids.overlay, (k) => k.attrs['aria-label'] === 'Database')[0] });
const no = all(run('menuOpen.m'), (k) => k.onclick && k.textContent === 'MySQL')[0];
assert.deepEqual([no?.disabled, no?.dataset.hint], [true, 'Ghost needs MySQL 8.4; Devid’s is 9.7.']);
run('closeMenu()');
// What it made: its admin, where the account is made, and its command as it is.
replies.new_project = () => ({ name: 'web', url: 'https://web.test', path: '/s/web', port: 2368, template: 'ghost', log: '/l', node: theirs,
  account: { engine: 'mysql', name: 'web', label: 'MySQL' }, commands: [{ name: 'dev', run: 'node current/index.js' }] });
replies.new_project_progress = () => ({ progress: null });
replies.new_templates = () => here({ node: theirs, pms: ['npm', 'pnpm'] });
sent.length = 0;
wizard('ghost', { pm: 'bun', db: 'mysql', users: {} }, here({ node: theirs, pms: ['npm', 'pnpm'] }));
await start('npCreate(S.np)');
assert.deepEqual(asked('new_project').map((r) => [r.template, r.db, r.pm]), [['ghost', 'mysql', null]]);
assert(dialog().includes('node current/index.js on port 2368') && dialog().includes('https://web.test/ghost') && button(ids.overlay, 'Make your account'), dialog());
assert(all(ids.overlay, (k) => k.attrs['aria-label']?.includes('Its password is in config.development.json')).length === 1);
run('S.np = null; closeDialog(); S.status = now');
sent.length = 0;

// Create installs what is missing first, then makes the project with the chosen manager.
replies.node_install = ({ tool }) => ({ version: '1', first: true, own: false, terminal: own.terminal.node, tool });
replies.new_templates = () => here({ node: { version: '26.15.1', by: 'Devid' }, pms: ['npm', 'bun'] });
replies.new_project_progress = () => ({ progress: null });
replies.new_project = () => ({ host: 'web.test', path: '/s/web', port: 5173, commands: [{ name: 'dev', run: 'bun run dev -- --port 5173' }], node: { version: '26.15.1', by: 'Devid' } });
wizard('react', { pm: 'bun' }, here({}));
await start('npCreate(S.np)');
assert.deepEqual(sent.filter((r) => /^(node_install|new_project)$/.test(r.cmd)).map((r) => [r.cmd, r.tool || r.pm, r.series]),
  [['node_install', 'node', '26'], ['node_install', 'bun', null], ['new_project', 'bun', undefined]]);
assert(run('S.np.stage') === 'ready' && dialog().includes('bun run dev on port 5173'), run('S.np.stage + " " + S.np.error') + dialog());
assert(ids.overlay.kids.length && all(ids.overlay, (k) => k.attrs['aria-label']?.includes('It runs with Devid’s Node.js 26.')).length === 1);

// A framework that wants a newer Node.js than the one here: the failed job offers the one that fits.
replies.new_project = () => { throw 'this template needs Node.js >=24'; };
replies.new_project_progress = () => ({ progress: { name: 'web', path: '/s/web', log: '/l', steps: [{ label: 'Creating', state: 'failed' }], done: true, error: 'x', needs_node: { range: '>=24', found: '22.1.0' }, needs_tool: null } });
replies.node_plan = () => ({ tool: 'node', series: '26', label: 'Node.js 26', version: '26.15.1', size: 31 * MB });
wizard('react', {}, here({ node: { version: '22.1.0', by: 'nvm' } }));
await start('npCreate(S.np)');
assert(dialog().includes('Nothing was made yet.') && button(ids.overlay, 'Install Node.js 26 and try again (31 MB)'), dialog());
sent.length = 0;
await answer('Install Node.js 26 and try again (31 MB)');
assert.deepEqual(sent.filter((r) => /^(node_install|new_project)$/.test(r.cmd)).map((r) => r.cmd), ['node_install', 'new_project']);

// An install that fails stops there: nothing was made, and the daemon has no job to show.
replies.node_install = () => { throw 'no connection'; };
wizard('react', { pm: 'bun' }, here({ node: theirs }));
await start('npCreate(S.np)');
assert(asked('new_project').length === 0 && run('S.np.stage') === 'failed' && dialog().includes('no connection') && dialog().includes('Nothing was made yet.'), dialog());
await answer('Back to the form');
assert(run('S.np.stage') === 'form' && run('S.np.pms').includes('bun') && button(ids.overlay, 'Create project'), 'what was installed meanwhile counts');

// ---------- Closing a dialog ----------

// X, Esc and a click outside close a dialog; one that would lose something asks first, over it.
const over = () => page.document.body.kids.filter((k) => k instanceof Element && !k.removed && all(k, (x) => x.attrs.role === 'alertdialog').length).at(-1);
const says = () => over()?.textContent || '';
const esc = async (more = {}) => { for (const run of keys) run({ key: 'Escape', target: ids.overlay, preventDefault() {}, ...more }); await settle(); };
const press = async (el, from = el) => { el.onmousedown({ target: from, preventDefault() {} }); el.onclick({ target: el }); await settle(); };
const outside = () => press(ids.overlay);
const x = async (el = ids.overlay) => { button(el, 'Close').onclick(); await settle(); };
const reply = async (label) => { button(over(), label).onclick(); await settle(); };
const field = (label, value) => all(ids.overlay, (k) => k.attrs['aria-label'] === label)[0].oninput({ target: { value } });
page.site = { name: 'shop', url: 'https://shop.test', path: '/s/shop', suggestions: [] };
const ways = { x, esc, outside };

for (const [way, leave] of Object.entries(ways)) {
  // Nothing filled in: it closes at once.
  run('addCommand(site)');
  assert(dialog().includes('Add a command'));
  await leave();
  assert(!dialog() && !over(), way + ' closes an untouched form');

  // Something filled in: the question comes over the form, which keeps what was typed when they stay.
  run('addCommand(site)');
  field('Name', 'dev');
  await leave();
  assert.match(says(), /Discard your changes\?What you filled in is not saved yet\.Keep openDiscard/, way);
  assert(dialog().includes('Add a command') && ids.overlay.inert, 'the form is still there, out of reach');
  await reply('Keep open');
  assert(!over() && !ids.overlay.inert && dialog().includes('Add a command'));
  // The question itself closes the same three ways, and that is to stay.
  for (const back of [() => x(over()), esc, () => press(over())]) {
    await leave();
    assert(says());
    await back();
    assert(!over() && dialog().includes('Add a command'), 'leaving the question keeps the form');
  }
  await leave();
  await reply('Discard');
  assert(!over() && !dialog(), way + ' then Discard closes it');

  // A confirmation has nothing to lose: every way out is its Cancel.
  const answered = run('ask("Stop?", "It stops.", "Stop")');
  await leave();
  assert.equal(await answered, false);
  assert(!dialog() && !over());
}

// Typed and taken back is no change, and the form's own Cancel does not ask.
run('addCommand(site)');
field('Name', 'dev');
field('Name', '');
await outside();
assert(!dialog() && !over());
run('addCommand(site)');
field('Name', 'dev');
await answer('Cancel');
assert(!dialog() && !over());

// A press that began in the dialog, a held-down Esc and one that ends a composition leave it open.
run('addCommand(site)');
await press(ids.overlay, ids.overlay.firstElementChild);
await esc({ repeat: true });
await esc({ isComposing: true });
assert(dialog().includes('Add a command'));
// With a menu open, both belong to the menu.
run(`menu(h('button', {}), [{ label: 'One', run() {} }])`);
await outside();
assert(dialog().includes('Add a command'));
run(`menu(h('button', {}), [{ label: 'One', run() {} }])`);
await esc();
assert(dialog().includes('Add a command') && !run('menuOpen'));

// A save that ends while the question is up takes both away.
field('Name', 'dev');
field('Command', 'npm run dev');
let saved;
replies.command_add = () => new Promise((done) => { saved = done; });
button(ids.overlay, 'Add command').onclick();
await esc();
assert(says());
saved({});
await settle();
assert(!over() && !dialog() && !ids.overlay.inert);

// Extensions: what is selected and not installed asks; while an install runs, nothing closes it.
replies.php_ext_list = () => ({ bundled: [], shipped: {}, catalog: [] });
replies.php_ext_catalog = () => ({ extensions: [{ name: 'redis', version: '6', license: 'PHP', size: 1 }] });
await run('openExtensions("8.5")');
run('S.ext.selected.add("redis"); renderExt()');
await outside();
assert.match(says(), /Discard your selection\?The extensions you selected are not installed yet\./);
await reply('Keep open');
run('S.ext.job = "Downloading"; renderExt()');
assert(button(ids.overlay, 'Close').disabled);
for (const leave of [esc, outside]) { await leave(); assert(dialog().includes('PHP 8.5 extensions') && !over()); }
run('S.ext.job = ""; S.ext.selected.clear(); renderExt()');
await x();
assert(!dialog());

// New project: any change to the form asks, also behind a job that made nothing. A running job hides.
replies.new_templates = () => here({ node: theirs });
replies.sites = () => ({ parked: ['/s'], sites: [] });
await run('newProject()');
await esc();
assert(!dialog() && !over() && !run('S.np'), 'an untouched form');
await run('newProject()');
run('S.np.tpl = "react"; npDraw()');
await esc();
assert(says().includes('Discard your changes?'));
await reply('Keep open');
run('S.np.name = "web"');
await start('npCreate(S.np)');
await settle();
assert(run('S.np.stage') === 'failed' && dialog().includes('Nothing was made yet.'), dialog());
await outside();
assert(says().includes('Discard your changes?'));
await reply('Discard');
assert(!dialog() && !run('S.np'));
await run('newProject()');
run('Object.assign(S.np, { name: "web", stage: "making", steps: [{ label: "Creating", state: "running" }] }); npDraw()');
await outside();
assert(!dialog() && !over() && run('S.np.hidden'), 'the job goes on, hidden');

// WordPress's password shows once, so the sheet asks until it is copied.
run(`S.np = { stage: 'ready', tpl: 'wordpress', name: 'blog', reply: { name: 'blog', url: 'https://blog.test', path: '/s/blog', php: '8.5', template: 'wordpress',
  log: '/l', commands: [], admin: { user: 'admin', password: 'secret' } } }; npDraw()`);
await esc();
assert.match(says(), /Close without the password\?You have not copied the WordPress password, and Devid does not keep it\./);
await reply('Keep open');
button(ids.overlay, 'Copy').onclick();
await settle();
await esc();
assert(!dialog() && !over() && !run('S.np'));
