// The ghost strip, its button and its keys (src/ui/ghostStrip.js, topbar.js, keys.js) over a fake ghost on a small stand-in DOM.
import { test } from 'node:test';
import assert from 'node:assert/strict';

class Element {
  constructor(tag) {
    this.tagName = tag.toUpperCase();
    this.childNodes = [];
    this.parentNode = null;
    this.className = '';
    this.dataset = {};
    this.hidden = false;
    this.disabled = false;
    this.scrollLeft = 0;
    this.attrs = new Map();
    this.listeners = new Map();
    this.props = new Map();
    this.style = { setProperty: (k, v) => { this.props.set(k, v); } };

    const names = () => this.className.split(' ').filter(Boolean);

    this.classList = {
      contains: c => names().includes(c),
      add: c => { if (!names().includes(c)) this.className = [...names(), c].join(' '); },
      remove: (...cs) => { this.className = names().filter(c => !cs.includes(c)).join(' '); },
      toggle: (c, on) => { on ? this.classList.add(c) : this.classList.remove(c); },
    };
  }

  get nodeType() { return 1; }
  get children() { return this.childNodes.filter(c => c.nodeType === 1); }
  get offsetLeft() { return this.parentNode.children.indexOf(this) * 50; }
  get offsetWidth() { return 50; }
  get clientWidth() { return 150; }

  get textContent() { return this.childNodes.map(c => c.textContent).join(''); }
  set textContent(v) { this.replaceChildren(...(v === '' ? [] : [document.createTextNode(String(v))])); }

  setAttribute(k, v) { this.attrs.set(k, String(v)); }
  getAttribute(k) { return this.attrs.has(k) ? this.attrs.get(k) : null; }
  removeAttribute(k) { this.attrs.delete(k); }

  addEventListener(type, fn) { this.listeners.set(type, fn); }
  click(detail = 1) { this.listeners.get('click')({ type: 'click', detail, target: this, currentTarget: this }); }

  appendChild(c) {
    c.remove && c.remove();
    this.childNodes.push(c);
    c.parentNode = this;
    return c;
  }

  append(...cs) { for (const c of cs) this.appendChild(c); }

  replaceChildren(...cs) {
    this.childNodes = [];
    this.append(...cs);
  }

  remove() {
    if (this.parentNode) this.parentNode.childNodes = this.parentNode.childNodes.filter(c => c !== this);
    this.parentNode = null;
  }

  closest() { return null; }
  focus() { document.activeElement = this; }
  blur() { if (document.activeElement === this) document.activeElement = null; }
}

const keyListeners = new Set();

globalThis.Element = Element;
globalThis.window = {
  innerWidth: 1000, innerHeight: 800,
  addEventListener: (type, fn) => { if (type === 'keydown') keyListeners.add(fn); },
  removeEventListener: (type, fn) => { keyListeners.delete(fn); },
};
globalThis.document = {
  activeElement: null,
  createElement: tag => new Element(tag),
  createTextNode: text => ({ nodeType: 3, textContent: String(text), parentNode: null }),
  addEventListener() {}, removeEventListener() {},
};
document.body = new Element('body');

const { createGhostStrip, numberMoves } = await import('../src/ui/ghostStrip.js');
const { createTopbar } = await import('../src/ui/topbar.js');
const { installKeys } = await import('../src/ui/keys.js');
const { openMenu, isMenuOpen } = await import('../src/ui/layout.js');
const { createStore } = await import('../src/core/store.js');

const FEN = 'rnbqkbnr/pp2pppp/2p5/8/3PN3/8/PPP2PPP/R1BQKBNR b KQkq - 0 4';

const LINES = [
  { color: '#B89CFF', label: '4…Bf5', san: ['Bf5', 'Ng3', 'Bg6', 'h4', 'h6'], score: { cp: 35 } },
  { color: '#F08CC0', label: '4…Nd7', san: ['Nd7', 'Ng5'], score: { mate: -3 } },
];

function fakeGhost(start = {}) {
  let state = { on: true, waiting: false, unavailable: false, lines: LINES, line: 0, step: 1, ...start };
  const subs = new Set();
  const calls = [];

  const ghost = {
    calls,
    set(next) {
      state = { ...state, ...next };
      for (const fn of subs) fn();
    },
    state: () => state,
    fen: () => FEN,
    uciSoFar: () => ['c8f5', 'e4g3'].slice(0, state.step),
    onChange(fn) {
      subs.add(fn);
      return () => subs.delete(fn);
    },
  };

  for (const name of ['toggle', 'open', 'close', 'pick', 'go', 'next', 'prev', 'nextLine', 'prevLine']) ghost[name] = (...args) => { calls.push([name, ...args]); };
  return ghost;
}

const walk = node => [node, ...(node.childNodes || []).flatMap(walk)];
const byClass = (root, cls) => walk(root).filter(n => n.classList && n.classList.contains(cls));
const one = (root, cls) => byClass(root, cls)[0];

function mounted(start) {
  const ghost = fakeGhost(start);
  const stage = new Element('div');
  const strip = createGhostStrip({ ghost, stage });
  return { ghost, stage, strip, el: strip.el };
}

test('moves are numbered from the position the line starts at', () => {
  assert.deepEqual(numberMoves(FEN, ['Bf5', 'Ng3', 'Bg6']), ['4…Bf5', '5.Ng3', '5…Bg6']);
  assert.deepEqual(numberMoves('8/8/8/8/8/8/8/8 w - - 0 1', ['e4', 'e5', 'Nf3']), ['1.e4', '1…e5', '2.Nf3']);
});

test('the strip is in the stage while off, and shows the line, the step and the evaluation when on', () => {
  const { ghost, stage, el } = mounted({ on: false, lines: [] });
  assert.equal(stage.children[0], el);
  assert.equal(el.hidden, true);

  ghost.set({ on: true, lines: LINES, step: 2 });
  assert.equal(el.hidden, false);
  assert.deepEqual(byClass(el, 'ghost-chip').map(c => [c.textContent, c.getAttribute('aria-pressed'), c.props.get('--c')]),
    [['4…Bf5', 'true', '#B89CFF'], ['4…Nd7', 'false', '#F08CC0']]);

  const tokens = byClass(el, 'ghost-tok');
  assert.deepEqual(tokens.map(t => t.textContent), ['4…Bf5', '5.Ng3', '5…Bg6', '6.h4', '6…h6']);
  assert.deepEqual(tokens.map(t => t.getAttribute('aria-current')), [null, 'step', null, null, null]);
  assert.deepEqual(tokens.map(t => t.classList.contains('past')), [true, false, false, false, false]);
  assert.deepEqual(one(el, 'ghost-note').children.map(n => n.textContent), ['5.Ng3', '+0.35']);

  ghost.set({ line: 1, step: 1 });
  assert.deepEqual(byClass(el, 'ghost-tok').map(t => t.textContent), ['4…Nd7', '5.Ng5']);
  assert.deepEqual(one(el, 'ghost-note').children.map(n => n.textContent), ['4…Nd7', '#-3']);
  assert.equal(el.props.get('--c'), '#F08CC0');

  ghost.set({ step: 0 });
  assert.equal(one(el, 'ghost-note').textContent, '');
});

test('waiting keeps the rows, and without an engine only the message shows', () => {
  const { ghost, el } = mounted({ waiting: true, lines: [] });
  assert.equal(one(el, 'ghost-msg').textContent, 'Thinking…');
  assert.ok(el.classList.contains('waiting'));
  assert.equal(one(el, 'ghost-steps').hidden, false);

  ghost.set({ waiting: false, unavailable: true });
  assert.equal(one(el, 'ghost-msg').textContent, 'Stockfish is not available.');
  assert.equal(one(el, 'ghost-steps').hidden, true);
  assert.equal(one(el, 'ghost-note').hidden, true);

  ghost.set({ unavailable: false, lines: LINES });
  assert.equal(one(el, 'ghost-msg').hidden, true);
  assert.equal(one(el, 'ghost-steps').hidden, false);
  assert.ok(!el.classList.contains('waiting'));
});

test('an update keeps every button, so a press is not lost, and a click gives focus back', () => {
  const { ghost, el } = mounted();
  const before = [...byClass(el, 'ghost-chip'), ...byClass(el, 'ghost-tok'), ...byClass(el, 'ghost-nav')];

  ghost.set({ step: 4 });
  ghost.set({ line: 0 });
  assert.deepEqual([...byClass(el, 'ghost-chip'), ...byClass(el, 'ghost-tok'), ...byClass(el, 'ghost-nav')].every((n, i) => n === before[i]), true);

  const token = byClass(el, 'ghost-tok')[2];
  token.focus();
  token.click();
  assert.equal(document.activeElement, null);

  token.focus();
  token.click(0);
  assert.equal(document.activeElement, token, 'pressed from the keyboard, it keeps focus');

  byClass(el, 'ghost-chip')[1].click();
  for (const b of byClass(el, 'ghost-nav')) b.click();
  assert.deepEqual(ghost.calls, [['go', 3], ['go', 3], ['pick', 1], ['close'], ['prev'], ['next']]);
});

test('the current step is scrolled into sight', () => {
  const { ghost, el } = mounted();
  ghost.set({ step: 5 });
  assert.equal(one(el, 'ghost-tokens').scrollLeft, 100);

  ghost.set({ step: 1 });
  assert.equal(one(el, 'ghost-tokens').scrollLeft, 0);
});

test('Copy shows only with the program, and hands over the line up to the step', () => {
  const { ghost, strip, el } = mounted({ step: 2 });
  const copy = one(el, 'ghost-copy');
  assert.equal(copy.hidden, true);

  const copied = [];
  strip.setRemote({ copyLine: line => copied.push(line) });
  assert.equal(copy.hidden, false);

  copy.click();
  assert.deepEqual(copied, [{ fen: FEN, moves: ['c8f5', 'e4g3'] }]);

  ghost.set({ waiting: true, lines: [] });
  assert.equal(copy.hidden, true);

  strip.dispose();
  assert.equal(el.parentNode, null);
});

test('the topbar has a Ghost button only when there is a ghost', () => {
  const store = createStore({ storage: null });
  const bar = ghost => {
    const topbar = createTopbar({ store, actions: store.actions, stage: new Element('div'), ghost });
    topbar.update();
    return { topbar, button: one(topbar.el, 'tb-ghost') };
  };

  assert.equal(bar(undefined).button, undefined);

  const ghost = fakeGhost({ on: false });
  const { topbar, button } = bar(ghost);
  assert.equal(button.textContent, 'Ghost');
  assert.equal(button.getAttribute('aria-pressed'), 'false');

  button.click();
  assert.deepEqual(ghost.calls, [['toggle']]);

  ghost.set({ on: true });
  topbar.update();
  assert.equal(button.getAttribute('aria-pressed'), 'true');

  store.actions.setMode('setup');
  topbar.update();
  assert.equal(button.disabled, true);

  store.dispose();
});

function keyboard(ghost) {
  const did = [];
  const actions = new Proxy({}, { get: (_, name) => (...args) => { did.push([name, ...args]); } });
  const store = { state: { mode: 'play', settings: { engine: {} } } };
  const dialogs = { open: false, isOpen: () => dialogs.open };
  const off = installKeys({ store, actions, dialogs, ghost });

  const press = key => {
    const e = { key, target: null, defaultPrevented: false, preventDefault() { e.defaultPrevented = true; } };
    for (const fn of keyListeners) fn(e);
    return e.defaultPrevented;
  };

  return { did, press, off, store, dialogs };
}

const OWN_KEYS = ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Escape'];

test('the arrow keys and Esc belong to ghost mode only while it is on', () => {
  const ghost = fakeGhost({ on: false });
  const k = keyboard(ghost);

  for (const key of OWN_KEYS) assert.equal(k.press(key), true);
  assert.deepEqual(k.did, [['back'], ['forward'], ['prevVariation'], ['nextVariation'], ['select', null]]);
  assert.deepEqual(ghost.calls, []);

  ghost.set({ on: true });
  for (const key of OWN_KEYS) assert.equal(k.press(key), true);
  assert.deepEqual(ghost.calls, [['prev'], ['next'], ['prevLine'], ['nextLine'], ['close']]);
  assert.equal(k.did.length, 5);

  k.press('f');
  assert.deepEqual(k.did[5], ['flip'], 'other keys work as before');
  k.off();
});

test('G opens ghost mode, but not in setup, and does nothing without a ghost', () => {
  const ghost = fakeGhost({ on: false });
  const k = keyboard(ghost);

  assert.equal(k.press('g'), true);
  k.store.state.mode = 'setup';
  assert.equal(k.press('G'), false);
  assert.deepEqual(ghost.calls, [['toggle']]);
  k.off();

  const plain = keyboard(undefined);
  assert.equal(plain.press('g'), false);
  plain.press('ArrowLeft');
  assert.deepEqual(plain.did, [['back']]);
  plain.off();
});

test('an open menu or dialog gets Esc before ghost mode', () => {
  const ghost = fakeGhost();
  const k = keyboard(ghost);

  openMenu([{ label: 'One' }], { x: 0, y: 0 });
  k.press('Escape');
  assert.equal(isMenuOpen(), false);
  assert.deepEqual(ghost.calls, []);

  k.dialogs.open = true;
  k.press('Escape');
  assert.deepEqual(ghost.calls, []);

  k.dialogs.open = false;
  k.press('Escape');
  assert.deepEqual(ghost.calls, [['close']]);
  k.off();
});
