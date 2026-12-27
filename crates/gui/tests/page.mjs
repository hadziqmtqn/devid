// What the page redraws as the daemon's answers change (page.rs runs this). It runs the real
// ui/app.js; only the document and the daemon are stand-ins, with no more of the DOM than
// renderChrome and renderPage use. How the pages look and the focus are for a real web view.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

class Element {
  constructor() { this.kids = []; this.dataset = {}; this.style = {}; this.attrs = {}; this.scrollTop = 0; this.classList = { toggle() {}, add() {} }; }
  setAttribute(k, v) { this.attrs[k] = v; }
  addEventListener() {}
  append(...kids) { this.kids.push(...kids); }
  replaceChildren(...kids) { this.kids = kids; }
  remove() { this.removed = true; }
  focus() {}
  matches() { return false; }
  getBoundingClientRect() { return {}; }
  querySelector() { return null; }
  querySelectorAll() { return []; }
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
const daemon = async (cmd, { req }) => {
  if (down) throw 'the daemon is not running';
  return req.cmd === 'status' ? { ...status } : { sites: ['shop'] };
};

const page = vm.createContext({
  document: { getElementById: (id) => ids[id] || null, createElement: () => new Element(), documentElement: new Element(), body: new Element(),
    activeElement: null, hidden: false, addEventListener() {} },
  addEventListener() {}, setInterval() {}, clearInterval() {}, setTimeout() {}, clearTimeout() {},
  innerWidth: 1080, innerHeight: 680,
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

// Every database engine the daemon runs (page.rs names them), since its page reads both tables.
for (const engine of process.argv.slice(2))
  assert(run(`DB_ENGINES['${engine}']?.label && DB_CLIENT['${engine}']`), engine + ' has no entry in app.js');
