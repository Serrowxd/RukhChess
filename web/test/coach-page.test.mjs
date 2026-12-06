import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

class Text {
  constructor(text) {
    this.nodeType = 3;
    this.textContent = String(text);
  }
}

class Element {
  constructor(tag) {
    this.tagName = tag.toUpperCase();
    this.childNodes = [];
    this.parentNode = null;
    this.className = '';
    this.hidden = false;
    this.attrs = new Map();
    this.listeners = new Map();

    const names = () => this.className.split(' ').filter(Boolean);

    this.classList = {
      contains: c => names().includes(c),
      add: c => { if (!names().includes(c)) this.className = [...names(), c].join(' '); },
      remove: c => { this.className = names().filter(x => x !== c).join(' '); },
      toggle: (c, on) => { on ? this.classList.add(c) : this.classList.remove(c); },
    };
  }

  get nodeType() { return 1; }
  get children() { return this.childNodes.filter(c => c.nodeType === 1); }
  get childElementCount() { return this.children.length; }
  get clientWidth() { return 600; }

  get textContent() { return this.childNodes.map(c => c.textContent).join(''); }
  set textContent(v) { this.childNodes = v === '' ? [] : [new Text(v)]; }

  set innerHTML(_) { throw new Error('innerHTML is not used on the Coach page'); }

  setAttribute(k, v) { this.attrs.set(k, String(v)); }
  getAttribute(k) { return this.attrs.has(k) ? this.attrs.get(k) : null; }
  removeAttribute(k) { this.attrs.delete(k); }

  addEventListener(type, fn) { this.listeners.set(type, fn); }
  click() { this.listeners.get('click')({ type: 'click', target: this }); }

  append(...cs) {
    for (const c of cs) {
      const node = typeof c === 'string' ? new Text(c) : c;
      node.parentNode = this;
      this.childNodes.push(node);
    }
  }

  replaceChildren(...cs) {
    this.childNodes = [];
    this.append(...cs);
  }

  all(pred, out = []) {
    for (const c of this.children) {
      if (pred(c)) out.push(c);
      c.all(pred, out);
    }

    return out;
  }

  find(cls) { return this.all(c => c.classList.contains(cls)); }
  tags(tag) { return this.all(c => c.tagName === tag.toUpperCase()); }
}

globalThis.document = {
  createElement: tag => new Element(tag),
  createElementNS: (_, tag) => new Element(tag),
  createTextNode: text => new Text(text),
};

const { words } = await import('../src/coach/words.js');
const { renderGames } = await import('../src/coach/games.js');
const { renderToday } = await import('../src/coach/today.js');
const { renderProgress } = await import('../src/coach/progress.js');
const { createApi } = await import('../src/coach/api.js');
const { readTheme, applyTheme } = await import('../src/coach/theme.js');
const { renderStrip } = await import('../src/coach/strip.js');
const { stripView } = await import('../src/coach/model.js');

const NOW = new Date(2026, 11, 6, 15, 0).getTime();
const MARKUP = '<b onclick=x>Perrin</b>';

function game(over = {}) {
  const you = over.you === undefined ? 'white' : over.you;
  const white = { bot: false, name: 'Wren Halloway', rating: 1500 };
  const black = { bot: false, name: 'quill_fox', rating: 1480 };

  return {
    id: 'g0001', date: '2026-12-05', site: 'lichess', speed: 'blitz', tc: { base_s: 180, inc_s: 2 },
    you, you_rating: you ? 1500 : null, opponent: you ? { name: 'quill_fox', rating: 1480, type: 'person' } : null,
    white, black, result: '1-0', reason: 'resign', plies: 40, batch: 'b0001',
    ...over,
  };
}

const noop = () => {};
const handlers = { onText: noop, onFile: noop, onUndo: noop, onAdd: noop, onRemove: noop, onMore: noop, onMoreRows: noop, onToggleBox: noop };
const ui = { boxOpen: false, shown: 50, allNames: false };
const importState = { busy: false, result: null };

function data(games, choose = [], names = []) {
  return { games, choose, names };
}


test('Games: an unknown side shows both names and the score, markup stays text', () => {
  const section = new Element('section');
  const unknown = game({ you: null, white: { bot: false, name: MARKUP, rating: null } });

  renderGames(section, { data: data([unknown], [{ name: MARKUP, games: 1 }]), ui, importState, handlers });

  const row = section.tags('tr')[1];
  assert.equal(row.find('opp')[0].textContent, words.games.versus(MARKUP, 'quill_fox'));
  assert.equal(row.find('outcome')[0].textContent, words.games.score('1-0'));

  const picker = section.find('who')[0];
  assert.ok(picker.textContent.startsWith(words.import.whichPlayer));
  assert.ok(picker.textContent.includes(MARKUP));
});

test('Games: headers, summary, More after 50 rows', () => {
  const section = new Element('section');
  const games = Array.from({ length: 51 }, () => game());

  renderGames(section, { data: data(games), ui, importState, handlers });

  assert.deepEqual(section.tags('th').map(t => t.textContent), Object.values(words.games.columns));
  assert.equal(section.find('games-head')[0].tags('p')[0].textContent, words.games.summary(51, words.games.from.lichess));
  assert.equal(section.tags('tr').length, 51);
  assert.equal(section.find('more')[0].textContent, words.games.more);
  assert.equal(section.find('who').length, 0);
});

test('Games: accuracy and grade cells, a pill per grade, empty when not analysed', () => {
  const section = new Element('section');
  const games = [
    game({ accuracy: 88.2, grade: 'great' }),
    game({ accuracy: 79, grade: 'good' }),
    game({ accuracy: 64.5, grade: 'okay' }),
    game({ accuracy: 41.9, grade: 'tough' }),
    game({ accuracy: null, grade: null }),
  ];

  renderGames(section, { data: data(games), ui, importState, handlers });

  const ths = section.tags('th');
  assert.equal(ths.at(-2).textContent, words.games.columns.accuracy);
  assert.equal(ths.at(-1).textContent, words.games.columns.grade);

  assert.deepEqual(section.find('acc').map(td => td.textContent), ['88', '79', '65', '42', '']);

  const pills = section.find('pill');
  assert.deepEqual(pills.map(p => p.className), ['pill great', 'pill good', 'pill okay', 'pill tough']);
  assert.deepEqual(pills.map(p => p.textContent), [words.grades.great, words.grades.good, words.grades.okay, words.grades.tough]);

  const last = section.find('grade').at(-1);
  assert.equal(last.childNodes.length, 0);
});

test('the strip shows the line and its button, and hides when there is nothing to say', () => {
  const node = new Element('div');
  let acted = null;

  renderStrip(node, stripView({ ok: true, body: { done: 3, total: 9, paused: false, running: true } }), a => { acted = a; });

  assert.equal(node.hidden, false);
  assert.equal(node.tags('p')[0].textContent, words.strip.running(3, 9));
  node.tags('button')[0].click();
  assert.equal(acted, 'pause');

  renderStrip(node, stripView({ ok: true, body: { done: 3, total: 9, paused: true, running: false } }), a => { acted = a; });
  assert.equal(node.tags('p')[0].textContent, words.strip.paused(3, 9));
  assert.equal(node.tags('button')[0].textContent, words.strip.continue);
  node.tags('button')[0].click();
  assert.equal(acted, 'continue');

  renderStrip(node, stripView({ ok: true, body: { done: 9, total: 9, paused: false, running: true } }), () => {});
  assert.equal(node.hidden, true);
  assert.equal(node.childNodes.length, 0);
});

test('the api calls the analysis and check routes', async () => {
  const calls = [];
  const fake = async (url, init = {}) => {
    calls.push({ url, method: init.method || 'GET', header: init.headers && init.headers['X-Rukh'], body: init.body });
    return { ok: true, status: 200, json: async () => ({ done: 1, total: 2 }) };
  };

  const api = createApi(fake);
  await api.analysis();
  await api.pause();
  await api.resume();
  await api.check();
  await api.verdict('g0012@37', 'unsure');

  assert.deepEqual(calls.map(c => [c.method, c.url, c.header]), [
    ['GET', '/api/coach/analysis', '1'],
    ['POST', '/api/coach/analysis/pause', '1'],
    ['POST', '/api/coach/analysis/continue', '1'],
    ['GET', '/api/coach/check', '1'],
    ['POST', '/api/coach/check', '1'],
  ]);

  assert.deepEqual(JSON.parse(calls[4].body), { id: 'g0012@37', verdict: 'unsure' });
});

test('Games with no games opens the drop box', () => {
  const section = new Element('section');
  renderGames(section, { data: data([]), ui, importState, handlers });

  assert.equal(section.find('drop')[0].placeholder, words.import.placeholder);
  assert.equal(section.tags('table').length, 0);
});

test('the result line shows added, the rest and undo', () => {
  const section = new Element('section');
  let undone = null;
  const result = { kind: 'added', added: words.import.added(3), rest: words.import.alreadyHere(1), batch: 'b0002' };

  renderGames(section, { data: data([game()]), ui: { ...ui, boxOpen: true }, importState: { busy: false, result }, handlers: { ...handlers, onUndo: b => { undone = b; } } });

  const line = section.find('result')[0];
  assert.equal(line.tags('p')[0].textContent, words.import.added(3) + ' ' + words.import.alreadyHere(1));

  const undo = line.tags('button')[0];
  assert.equal(undo.textContent, words.import.undo);
  undo.click();
  assert.equal(undone, 'b0002');
});


test('Today with no games: the coach card, its lines and the drop box', () => {
  const section = new Element('section');
  renderToday(section, { data: data([]), now: NOW, importState, handlers });

  const text = section.textContent;
  assert.ok(text.includes(words.today.empty));
  assert.ok(text.includes(words.today.emptyHow));
  assert.equal(section.find('drop').length, 1);
});

test('Today with games: coach line, rating, this week, last games', () => {
  const section = new Element('section');
  renderToday(section, { data: data([game(), game({ date: '2026-10-01', you_rating: 1450 })]), now: NOW, importState, handlers });

  const text = section.textContent;
  assert.ok(text.includes(words.today.rating(words.speeds.blitz)));
  assert.ok(text.includes(words.today.up(50)));
  assert.ok(text.includes(words.today.thisWeek));
  assert.ok(text.includes(words.today.lastGames));
  assert.ok(text.includes(words.today.ended(words.outcomes.won, words.how.resign)));
  assert.equal(section.find('drop').length, 0);
});


test('Progress: empty, no side, and a chart', () => {
  const section = new Element('section');
  const render = games => renderProgress(section, { data: data(games), now: NOW, pick: {}, onPick: noop });

  render([]);
  assert.equal(section.textContent, words.progress.empty + words.progress.emptyHow);

  render([game({ you: null })]);
  assert.equal(section.textContent, words.progress.noSide);

  render([game(), game({ date: '2026-07-01', you_rating: 1400 })]);
  assert.ok(section.textContent.startsWith(words.progress.up(words.speeds.blitz, 100, words.monthNames[6])));
  assert.equal(section.tags('svg').length, 1);
  assert.deepEqual(section.find('speeds')[0].tags('button').map(b => b.textContent), [words.speeds.blitz]);
});


test('the api sends the header, the content types and the body as it is', async () => {
  const calls = [];
  const fetch = async (url, init = {}) => {
    calls.push({ url, init });
    return { ok: true, status: 200, json: async () => ({ games: [], choose: [], names: [] }) };
  };

  const api = createApi(fetch);
  await api.games();
  await api.importText('[Event "x"]');
  await api.importFile({ size: 3 });
  await api.undo('b0001');
  await api.names({ names: ['Wren Halloway'] });

  assert.equal(calls[0].url, '/api/coach/games');
  assert.ok(calls.every(c => c.init.headers['X-Rukh'] === '1'));
  assert.equal(calls[1].init.headers['Content-Type'], 'text/plain');
  assert.equal(calls[1].init.body, '[Event "x"]');
  assert.equal(calls[2].init.headers['Content-Type'], 'application/octet-stream');
  assert.equal(calls[3].init.body, '{"batch":"b0001"}');
  assert.equal(calls[4].url, '/api/coach/names');
});

test('the api passes a refusal through', async () => {
  const api = createApi(async () => ({ ok: false, status: 422, json: async () => ({ error: { code: 'no_games', message: 'm' } }) }));
  assert.deepEqual(await api.importText('x'), { ok: false, error: { code: 'no_games', message: 'm' } });

  const down = createApi(async () => { throw new Error('offline'); });
  assert.equal((await down.games()).error.code, 'network');
});


test('the page follows the board theme setting', () => {
  const storage = value => ({ getItem: () => value });

  assert.equal(readTheme(storage(JSON.stringify({ uiTheme: 'dark' }))), 'dark');
  assert.equal(readTheme(storage(JSON.stringify({ uiTheme: 'light' }))), 'light');
  assert.equal(readTheme(storage(null)), 'auto');
  assert.equal(readTheme(storage('{broken')), 'auto');

  const root = new Element('html');
  applyTheme(root, 'dark');
  assert.equal(root.getAttribute('data-theme'), 'dark');
  applyTheme(root, 'auto');
  assert.equal(root.getAttribute('data-theme'), null);
});


test('no visible words outside words.js, and no innerHTML', () => {
  const dir = join(dirname(fileURLToPath(import.meta.url)), '..', 'src', 'coach');
  const walk = sub => readdirSync(join(dir, sub)).flatMap(f => statSync(join(dir, sub, f)).isDirectory() ? walk(join(sub, f)) : [join(sub, f)]);
  const files = walk('').filter(f => f.endsWith('.js') && f !== 'words.js');

  assert.ok(files.some(f => f.includes('check')));

  for (const f of files) {
    const src = readFileSync(join(dir, f), 'utf8');

    assert.ok(!/innerHTML|insertAdjacentHTML|outerHTML/.test(src), f + ' uses HTML strings');
    assert.ok(!/(textContent|placeholder|title)\s*=\s*['"`][^'"`]*[A-Za-z]/.test(src), f + ' sets a visible literal');
    assert.ok(!/\bel\([^)]*,\s*[^,)]*,\s*['"`][^'"`]*[A-Za-z]/.test(src), f + ' builds an element with a visible literal');
  }
});
