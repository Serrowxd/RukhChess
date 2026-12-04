// src/core/ghostMode.js against the real store and the real engine module, with a scripted worker.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createStore } from '../src/core/store.js';
import { createEngine } from '../src/engine/stockfish.js';
import { createGhostMode } from '../src/core/ghostMode.js';

const START_LINES = ['e2e4 e7e5 g1f3 b8c6', 'd2d4 d7d5 c2c4', 'g1f3 d7d5'];
const BLACK_LINES = ['e7e5 g1f3', 'c7c5 g1f3', 'e7e6 d2d4'];
const tick = (ms = 0) => new Promise(r => setTimeout(r, ms));

/** Past the engine's 150 ms debounce and its 60 ms push. */
const settle = () => tick(260);

async function make({ engine: engineSettings = {}, boot = true } = {}) {
  const store = createStore({ storage: null });
  const { actions } = store;
  Object.assign(store.state.settings.engine, engineSettings);

  const sent = [];

  const worker = {
    terminate() {},
    postMessage(cmd) {
      sent.push(cmd);

      if (cmd === 'uci' && boot) reply('uciok');
      if (cmd === 'isready') reply('readyok');
      if (cmd === 'stop') reply('bestmove e2e4');
    },
  };

  const reply = text => setTimeout(() => worker.onmessage && worker.onmessage({ data: text }), 0);
  const say = text => worker.onmessage({ data: text });

  const info = (depth, pvs) => pvs.forEach((pv, i) => {
    say(`info depth ${depth} seldepth ${depth} multipv ${i + 1} score cp ${30 - i * 10} nodes 1000 nps 1000 time 5 pv ${pv}`);
  });

  const engine = createEngine(store, actions, { createWorker: () => worker });
  const ghost = createGhostMode({ store, actions });
  let changes = 0;
  ghost.onChange(() => { changes += 1; });

  await tick(40);

  return {
    store, actions, engine, ghost, info, say,
    searches: () => sent.filter(c => c.startsWith('go ')).length,
    changes: () => changes,
    done() {
      ghost.dispose();
      engine.dispose();
      store.dispose();
    },
  };
}

async function shown(opts) {
  const h = await make(opts);
  h.ghost.open();
  await settle();
  h.info(14, START_LINES);
  await tick(80);
  assert.equal(h.ghost.state().lines.length, 3);
  return h;
}

test('opening turns the engine on, waits for depth 14, then stays still; closing turns it off', async () => {
  const h = await make({ engine: { autoAnalyse: false } });

  h.ghost.open();
  assert.deepEqual(h.ghost.state(), { on: true, waiting: true, unavailable: false, lines: [], line: 0, step: 1 });
  assert.equal(h.store.state.settings.engine.enabled, true);
  assert.equal(h.ghost.frame(), null);

  await settle();
  assert.equal(h.searches(), 1);

  h.info(13, START_LINES);
  await tick(80);
  assert.equal(h.ghost.state().waiting, true);

  h.info(14, START_LINES);
  await tick(80);

  const state = h.ghost.state();
  assert.equal(state.waiting, false);
  assert.deepEqual(state.lines.map(l => l.label), ['1.e4', '1.d4', '1.Nf3']);
  assert.deepEqual(state.lines.map(l => l.color), ['#B89CFF', '#F08CC0', '#7FD6C2']);
  assert.deepEqual(state.lines[0].san, ['e4', 'e5', 'Nf3', 'Nc6']);
  assert.deepEqual(state.lines[0].score, { cp: 30 });
  assert.equal(h.ghost.frame().arrow.to, 'e4');

  h.info(15, [...START_LINES].reverse());
  await tick(80);
  assert.deepEqual(h.ghost.state(), state);

  h.ghost.close();
  assert.equal(h.store.state.settings.engine.enabled, false);
  assert.equal(h.ghost.frame(), null);
  assert.equal(h.ghost.fen(), null);
  h.done();
});

test('a search that ends early gives its final lines, not the ones pushed before', async () => {
  const h = await make({ engine: { depth: 9 } });

  h.ghost.open();
  await settle();
  h.info(5, START_LINES);
  await tick(80);
  h.info(9, [START_LINES[1], START_LINES[0], START_LINES[2]]);
  h.say('bestmove d2d4');

  assert.deepEqual(h.ghost.state().lines.map(l => l.label), ['1.d4', '1.e4', '1.Nf3']);
  h.done();
});

test('an engine already on: lines at hand are used at once, and closing leaves it on', async () => {
  const h = await make({ engine: { enabled: true } });

  await settle();
  h.info(16, START_LINES);
  await tick(80);

  h.ghost.toggle();
  assert.equal(h.ghost.state().waiting, false);
  assert.equal(h.searches(), 1);

  h.ghost.toggle();
  assert.equal(h.store.state.settings.engine.enabled, true);
  h.done();
});

test('an engine that is on but idle is asked to analyse', async () => {
  const h = await make({ engine: { enabled: true, autoAnalyse: false } });

  await settle();
  h.info(16, START_LINES);
  h.say('bestmove e2e4');

  h.actions.playMove('e2e4');
  await settle();
  const before = h.searches();

  h.ghost.open();
  assert.equal(h.ghost.state().waiting, true);

  await settle();
  assert.equal(h.searches(), before + 1);

  h.info(14, BLACK_LINES);
  await tick(80);
  assert.deepEqual(h.ghost.state().lines.map(l => l.label), ['1…e5', '1…c5', '1…e6']);

  h.ghost.close();
  assert.equal(h.store.state.settings.engine.enabled, true);
  h.done();
});

test('lines of an earlier position are never shown, even legal ones', async () => {
  const h = await make({ engine: { enabled: true } });

  await settle();
  h.info(16, ['g1f3 g8f6', 'b1c3 b8c6', 'e2e4 e7e5']);
  await tick(80);

  // The earliest listener there is: the store has the new position but still the old lines.
  let early = null;

  h.store.on('game:change', ({ reason }) => {
    if (reason !== 'move') return;
    assert.ok(h.store.state.engine.lines.length);
    h.ghost.open();
    early = h.ghost.state();
  });

  h.actions.playMove('e2e4');
  assert.equal(early.waiting, true);
  assert.deepEqual(h.ghost.state().lines, []);

  // The old search is still talking.
  h.info(18, ['g1f3 g8f6', 'b1c3 b8c6', 'e2e4 e7e5']);
  await tick(80);
  assert.deepEqual(h.ghost.state().lines, []);
  h.done();
});

test('a saved evaluation is not taken for a fresh analysis', async () => {
  const h = await make();
  const root = h.store.state.game.current;

  h.store.state.game.setEval(root.id, { cp: 20, depth: 22, pv: ['e2e4', 'e7e5'] });
  h.actions.playMove('d2d4');
  h.actions.back();
  assert.equal(h.store.state.engine.lines.length, 1);

  h.ghost.open();
  assert.equal(h.ghost.state().waiting, true);
  h.done();
});

test('a move, navigation, a new game, another position and setup close it', async () => {
  const closers = {
    move: h => h.actions.playMove('e2e4'),
    load: h => h.actions.loadFen('4k3/8/8/8/8/8/8/R3K3 w - - 0 1'),
    new: h => h.actions.newGame(),
    setup: h => h.actions.setMode('setup'),
  };

  for (const [name, run] of Object.entries(closers)) {
    const h = await shown();
    run(h);
    assert.equal(h.ghost.state().on, false, name);
    assert.equal(h.store.state.settings.engine.enabled, false, name);
    h.done();
  }

  const h = await make();
  h.actions.playMove('e2e4');
  h.ghost.open();
  h.actions.back();
  assert.equal(h.ghost.state().on, false, 'navigation');
  h.done();
});

test('a note, an arrow, a flip and the same position sent again leave it open', async () => {
  const h = await shown();
  const frame = h.ghost.frame();

  h.actions.setNote('hello');
  h.actions.setNag('!');
  h.actions.toggleArrow({ from: 'e2', to: 'e4' });
  h.actions.toggleHighlight('e4', 'red');
  h.actions.flip();
  h.actions.loadFen(h.store.state.game.fen());

  assert.equal(h.ghost.state().on, true);
  assert.equal(h.ghost.frame(), frame);
  h.done();
});

test('the same position sent again while waiting does not leave it waiting for ever', async () => {
  const h = await make({ engine: { autoAnalyse: false } });

  h.ghost.open();
  await tick(20);
  h.actions.loadFen(h.store.state.game.fen());
  await settle();
  assert.equal(h.searches(), 1);

  h.info(14, START_LINES);
  await tick(80);
  assert.equal(h.ghost.state().lines.length, 3);

  h.ghost.close();
  assert.equal(h.store.state.settings.engine.enabled, false);
  h.done();
});

test('an engine switched by hand meanwhile is left alone', async () => {
  const h = await shown();

  h.actions.setSetting('engine.enabled', false);
  assert.equal(h.ghost.state().on, true);

  h.actions.setSetting('engine.enabled', true);
  h.ghost.close();
  assert.equal(h.store.state.settings.engine.enabled, true);

  h.actions.setSetting('engine.enabled', false);
  h.ghost.open();
  h.actions.setSetting('engine.enabled', false);
  assert.equal(h.ghost.state().on, false);
  h.done();
});

test('without an engine it says so, and recovers when one arrives', async () => {
  const h = await make({ boot: false });

  h.ghost.open();
  assert.equal(h.ghost.state().unavailable, true);
  assert.equal(h.ghost.state().waiting, false);

  const before = h.changes();
  h.say('uciok');
  await tick(20);
  assert.ok(h.changes() > before);
  assert.equal(h.ghost.state().unavailable, false);
  assert.equal(h.ghost.state().waiting, true);
  h.done();
});

test('stepping stops at both ends, lines wrap and start at their first move', async () => {
  const h = await shown();
  const { ghost } = h;

  assert.deepEqual(ghost.uciSoFar(), ['e2e4']);
  ghost.next();
  assert.deepEqual(ghost.uciSoFar(), ['e2e4', 'e7e5']);

  ghost.go(99);
  assert.equal(ghost.state().step, 4);
  ghost.go(0);
  ghost.prev();
  assert.equal(ghost.state().step, 0);
  assert.deepEqual(ghost.frame().ghosts, []);

  ghost.prevLine();
  assert.deepEqual([ghost.state().line, ghost.state().step], [2, 1]);
  assert.equal(ghost.color(), '#7FD6C2');
  ghost.nextLine();
  assert.equal(ghost.state().line, 0);

  ghost.pick(7);
  assert.equal(ghost.state().line, 0);
  h.done();
});

test('nothing opens in setup or when the game is over', async () => {
  const h = await make();

  h.actions.setMode('setup');
  h.ghost.open();
  assert.equal(h.ghost.state().on, false);
  h.actions.setMode('play');

  h.actions.loadFen('7k/5Q2/6K1/8/8/8/8/8 b - - 0 1');
  h.ghost.open();
  assert.equal(h.ghost.state().on, false);
  assert.equal(h.store.state.settings.engine.enabled, false);
  h.done();
});
