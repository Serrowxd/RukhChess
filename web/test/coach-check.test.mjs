import { test } from 'node:test';
import assert from 'node:assert/strict';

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
    this.className = '';
    this.hidden = false;
    this.disabled = false;
    this.style = {};
    this.dataset = {};
    this.attrs = new Map();
    this.listeners = new Map();

    const names = () => String(this.getAttribute('class') ?? this.className).split(' ').filter(Boolean);
    this.classList = { contains: c => names().includes(c) };
  }

  get nodeType() { return 1; }
  get children() { return this.childNodes.filter(c => c.nodeType === 1); }

  get textContent() { return this.childNodes.map(c => c.textContent).join(''); }
  set textContent(v) { this.childNodes = v === '' ? [] : [new Text(v)]; }

  set innerHTML(_) { throw new Error('innerHTML is not used on the check page'); }

  setAttribute(k, v) { this.attrs.set(k, String(v)); }
  getAttribute(k) { return this.attrs.has(k) ? this.attrs.get(k) : null; }

  addEventListener(type, fn) { this.listeners.set(type, fn); }
  click() { return this.listeners.get('click')({ type: 'click', target: this }); }

  append(...cs) { for (const c of cs) this.childNodes.push(typeof c === 'string' ? new Text(c) : c); }
  replaceChildren(...cs) { this.childNodes = []; this.append(...cs); }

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
const { squares, uciSquares, sanSquares, momentView, nextUnchecked } = await import('../src/coach/check/model.js');
const { diagram } = await import('../src/coach/check/view.js');
const { createCheck } = await import('../src/coach/check/page.js');

const START = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1';
const CASTLE = 'r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1';
const BLACK_TO_MOVE = 'rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1';

const MISTAKES = ['took_bait', 'missed_sacrifice', 'missed_threat', 'hung_piece', 'missed_tactic', 'missed_mate', 'endgame', 'other'];
const GOOD = ['bait_left', 'only_move'];


function moment(over = {}) {
  return {
    id: 'g0012@37', game: 'g0012', ply: 37, fen: BLACK_TO_MOVE, move: 'Nf6', uci: 'g8f6',
    kind: 'took_bait', good: false, better: 'd5', bait: null, you: 'black', verdict: null,
    ...over,
  };
}

function fakeApi(moments, { done = 0, total = moments.length, failVerdict = false } = {}) {
  const sent = [];
  let n = done;

  return {
    sent,
    check: async () => ({ ok: true, body: { moments, done, total } }),
    verdict: async (id, verdict) => {
      sent.push({ id, verdict });
      if (failVerdict) return { ok: false, error: { code: 'http_500', message: '' } };

      n += 1;
      return { ok: true, body: { done: n, total } };
    },
  };
}

const text = node => node.textContent;
const byClass = (root, cls) => root.find(cls).map(text);


test('the board from white: a1 bottom left, white pieces at the bottom', () => {
  const list = squares(START, 'white');
  const sq = name => list.find(s => s.sq === name);

  assert.equal(list.length, 64);
  assert.deepEqual([sq('a1').x, sq('a1').y], [0, 7]);
  assert.deepEqual([sq('h8').x, sq('h8').y], [7, 0]);
  assert.equal(sq('a1').light, false);
  assert.equal(sq('h1').light, true);
  assert.deepEqual(sq('e1').piece, { colour: 'w', role: 'k' });
  assert.deepEqual(sq('d8').piece, { colour: 'b', role: 'q' });
  assert.equal(sq('e4').piece, null);
});

test('the board from black: h1 top left, a8 bottom right', () => {
  const list = squares(START, 'black');
  const sq = name => list.find(s => s.sq === name);

  assert.deepEqual([sq('h1').x, sq('h1').y], [0, 0]);
  assert.deepEqual([sq('a8').x, sq('a8').y], [7, 7]);
  assert.deepEqual([sq('a1').x, sq('a1').y], [7, 0]);
});

test('arrows from uci and from SAN, castling points at the king square', () => {
  assert.deepEqual(uciSquares(START, 'e2e4'), { from: 'e2', to: 'e4' });
  assert.deepEqual(uciSquares(START, 'e7e8q'), { from: 'e7', to: 'e8' });
  assert.equal(uciSquares(START, ''), null);

  assert.deepEqual(sanSquares(START, 'Nf3'), { from: 'g1', to: 'f3' });
  assert.deepEqual(sanSquares(BLACK_TO_MOVE, 'd5'), { from: 'd7', to: 'd5' });
  assert.equal(sanSquares(START, 'Qxh7'), null);
  assert.equal(sanSquares('not a fen', 'e4'), null);

  assert.deepEqual(sanSquares(CASTLE, 'O-O'), { from: 'e1', to: 'g1' });
  assert.deepEqual(sanSquares(CASTLE, 'O-O-O'), { from: 'e1', to: 'c1' });
  assert.deepEqual(uciSquares(CASTLE, 'e1h1'), { from: 'e1', to: 'g1' });
  assert.deepEqual(uciSquares(CASTLE, 'e1g1'), { from: 'e1', to: 'g1' });
});

test('a mistake: her move in red, the better move in gold, drawn from her side', () => {
  const view = momentView(moment());

  assert.equal(view.you, 'black');
  assert.equal(view.label, words.check.kinds.took_bait);
  assert.equal(view.move, 'Nf6');
  assert.equal(view.extra, words.check.better('d5'));
  assert.deepEqual(view.arrows.map(a => [a.cls, a.from, a.to]), [['bad', 'g8', 'f6'], ['alt', 'd7', 'd5']]);

  const [x, y] = view.arrows[0].line.from;
  assert.deepEqual([x, y], [1.5, 7.5]);

  const box = diagram(view);
  const cells = box.find('sq');
  assert.equal(cells.length, 64);

  const g8 = cells.find(c => c.dataset.sq === 'g8');
  assert.deepEqual([g8.style.left, g8.style.top], ['12.5%', '87.5%']);
  assert.equal(g8.childNodes[0].textContent, words.check.pieces.n);
  assert.ok(g8.childNodes[0].classList.contains('b'));

  const groups = box.tags('g');
  assert.deepEqual(groups.map(g => g.getAttribute('class')), ['arrow bad', 'arrow alt']);
  assert.equal(groups[0].tags('line').length, 1);
  assert.equal(groups[0].tags('polygon').length, 1);
});

test('a good moment: her move in green, the bait in gold', () => {
  const view = momentView(moment({ kind: 'bait_left', good: true, better: null, bait: 'Nxe4', fen: 'rnbqkb1r/pppppppp/5n2/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1', move: 'd6', uci: 'd7d6' }));

  assert.equal(view.label, words.check.kinds.bait_left);
  assert.equal(view.extra, words.check.bait('Nxe4'));
  assert.deepEqual(view.arrows.map(a => [a.cls, a.from, a.to]), [['good', 'd7', 'd6'], ['alt', 'f6', 'e4']]);

  const only = momentView(moment({ kind: 'only_move', good: true, better: null, bait: null, you: 'white', fen: START, move: 'e4', uci: 'e2e4' }));
  assert.equal(only.label, words.check.kinds.only_move);
  assert.equal(only.extra, null);
  assert.deepEqual(only.arrows.map(a => a.cls), ['good']);
});

test('every kind has its label, and an unknown mistake reads Other', () => {
  for (const kind of MISTAKES) assert.equal(momentView(moment({ kind })).label, words.check.kinds[kind]);
  for (const kind of GOOD) assert.equal(momentView(moment({ kind, good: true })).label, words.check.kinds[kind]);

  assert.equal(momentView(moment({ kind: 'something_new' })).label, words.check.kinds.other);
  assert.equal(new Set([...MISTAKES, ...GOOD].map(k => words.check.kinds[k])).size, 10);
});

test('the next moment is the first with no verdict', () => {
  const list = [moment({ id: 'a', verdict: 'right' }), moment({ id: 'b' }), moment({ id: 'c' })];

  assert.equal(nextUnchecked(list).id, 'b');
  assert.equal(nextUnchecked([moment({ verdict: 'wrong' })]), null);
});


test('the page: title, progress, a moment, then the next one after a verdict', async () => {
  const moments = [moment({ id: 'a', verdict: 'right' }), moment({ id: 'b', move: 'Nf6' }), moment({ id: 'c', kind: 'only_move', good: true, move: 'e5', uci: 'e7e5', better: null })];
  const api = fakeApi(moments, { done: 1, total: 3 });
  const root = new Element('main');

  const page = createCheck({ api, root });
  await page.load();

  assert.equal(text(root.tags('h1')[0]), words.check.title);
  assert.deepEqual(byClass(root, 'progress'), [words.check.progress(1, 3)]);
  assert.deepEqual(byClass(root, 'label'), [words.check.kinds.took_bait]);

  const buttons = root.tags('button');
  assert.deepEqual(buttons.map(text), [words.check.verdicts.right, words.check.verdicts.wrong, words.check.verdicts.unsure]);

  await buttons[1].click();

  assert.deepEqual(api.sent, [{ id: 'b', verdict: 'wrong' }]);
  assert.deepEqual(byClass(root, 'progress'), [words.check.progress(2, 3)]);
  assert.deepEqual(byClass(root, 'label'), [words.check.kinds.only_move]);
  assert.equal(root.find('arrow')[0].getAttribute('class'), 'arrow good');

  await root.tags('button')[2].click();

  assert.deepEqual(api.sent[1], { id: 'c', verdict: 'unsure' });
  assert.deepEqual(byClass(root, 'progress'), [words.check.progress(3, 3)]);
  assert.deepEqual(byClass(root, 'end'), [words.check.done]);
  assert.equal(root.find('moment').length, 0);
});

test('the page: a failed verdict keeps the same moment', async () => {
  const api = fakeApi([moment({ id: 'a' })], { failVerdict: true });
  const root = new Element('main');

  const page = createCheck({ api, root });
  await page.load();
  await root.tags('button')[0].click();

  assert.equal(api.sent.length, 1);
  assert.deepEqual(byClass(root, 'progress'), [words.check.progress(0, 1)]);
  assert.equal(root.find('moment').length, 1);
  assert.equal(root.tags('button')[0].disabled, false);
});

test('the page: all checked already shows the end line', async () => {
  const root = new Element('main');

  await createCheck({ api: fakeApi([moment({ verdict: 'right' })], { done: 1, total: 1 }), root }).load();

  assert.deepEqual(byClass(root, 'end'), [words.check.done]);
});

test('the page: server text stays text', async () => {
  const markup = '<img src=x onerror=alert(1)>';
  const root = new Element('main');

  await createCheck({ api: fakeApi([moment({ move: markup, better: markup, uci: '' })]), root }).load();

  assert.equal(byClass(root, 'bad')[0], markup);
  assert.equal(byClass(root, 'extra')[0], words.check.better(markup));
});
