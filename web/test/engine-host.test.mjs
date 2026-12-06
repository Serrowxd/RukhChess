// src/engine/engineHost.js against a fake socket and a fake worker: no engine, no network.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createEngineHost, jobCommands, readJob, WORKER_PATH } from '../src/engine/engineHost.js';

const START = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1';
const C960 = 'bqnbrkrn/pppppppp/8/8/8/8/PPPPPPPP/BQNBRKRN w GEge - 0 1';

// Recorded lines, as in uci.test.mjs.
const L = {
  mp1: 'info depth 8 seldepth 12 multipv 1 score cp -25 nodes 16754 nps 598357 hashfull 5 time 28 pv e7e6 d2d4 d7d5 b1c3 d5e4 c3e4',
  mp2: 'info depth 8 seldepth 10 multipv 2 score cp -28 nodes 16754 nps 598357 hashfull 5 time 28 pv c7c5 b1c3 e7e6 g1f3 b8c6 d2d4 c5d4 f3d4',
  mp3: 'info depth 8 seldepth 16 multipv 3 score cp -44 nodes 16754 nps 598357 hashfull 5 time 28 pv e7e5 g1f3 b8c6 d2d4 e5d4 f3d4 g8f6 b1c3 f8b4 c1g5',
  d10: 'info depth 10 seldepth 12 multipv 1 score cp 31 nodes 9492 nps 431454 hashfull 2 time 22 pv e2e4 c7c5 g1f3 b8c6 b1c3 e7e6 d2d4 c5d4 f3d4',
  mate1: 'info depth 7 seldepth 2 multipv 1 score mate 1 nodes 1625 nps 1625000 hashfull 0 time 1 pv h5f7',
  bound: 'info depth 16 seldepth 17 multipv 1 score cp 32 lowerbound nodes 269541 nps 816790 hashfull 86 time 330 pv e2e4 e7e5',
  str1: 'info string NNUE evaluation using nn-61e7af4bb97d.nnue (1MiB, (768, 1024, 32, 32, 1))',
  currmove: 'info depth 12 currmove e2e4 currmovenumber 2',
  critical: 'info string CRITICAL ERROR: Illegal move: e2e5',
  bm: 'bestmove e2e4 ponder c7c5',
};

class FakeSocket {
  constructor(url) {
    this.url = url;
    this.readyState = 0;
    this.sent = [];
    FakeSocket.all.push(this);
  }

  send(text) {
    this.sent.push(JSON.parse(text));
  }

  close() {
    this.readyState = 3;
  }

  open() {
    this.readyState = 1;
    this.onopen();
  }

  receive(body) {
    this.onmessage({ data: JSON.stringify(body) });
  }

  drop() {
    this.readyState = 3;
    this.onclose();
  }
}

FakeSocket.all = [];

class FakeWorker {
  constructor() {
    this.posted = [];
    this.terminated = false;
  }

  postMessage(cmd) {
    this.posted.push(cmd);
  }

  terminate() {
    this.terminated = true;
  }

  say(...lines) {
    for (const line of lines) this.onmessage({ data: line });
  }
}

function fakeDocument() {
  const listeners = new Map();

  return {
    visibilityState: 'visible',
    getElementById: () => null,
    addEventListener: (type, fn) => listeners.set(type, fn),
    removeEventListener: (type) => listeners.delete(type),
    fire: (type) => listeners.get(type) && listeners.get(type)({ type }),
    listeners,
  };
}

function setup({ kind = 'board', href = 'http://127.0.0.1:8080/coach/', tz = -360 } = {}) {
  FakeSocket.all = [];

  const clock = { t: 1000 };
  const doc = fakeDocument();
  const workers = [];

  const host = createEngineHost({
    kind,
    location: new URL(href),
    WebSocket: FakeSocket,
    document: doc,
    createWorker: () => {
      const w = new FakeWorker();
      workers.push(w);
      return w;
    },
    now: () => clock.t,
    tzOffsetMin: tz,
  });

  const sock = FakeSocket.all[0];
  sock.open();

  const worker = () => workers[workers.length - 1];

  // Brings the worker through `uci`, then answers the job's `isready`.
  const boot = () => worker().say('uciok');
  const ready = () => worker().say('readyok');

  return { host, sock, doc, clock, workers, worker, boot, ready };
}

const job = (fields = {}) => ({ t: 'job', id: 412, fen: START, moves: ['e2e4', 'e7e5'], chess960: false, multipv: 3, nodes: 100000, ...fields });

const fromIsReady = (posted) => posted.slice(posted.indexOf('ucinewgame'));

test('hello on open: kind, visibility, time zone, engine and hash; socket on /api/coach/engine', () => {
  const { sock } = setup({ kind: 'coach', href: 'https://example.test/coach/#games' });

  assert.equal(sock.url, 'wss://example.test/api/coach/engine');
  assert.deepEqual(sock.sent, [{ t: 'hello', page: 'coach', visible: true, tz_offset_min: -360, engine: 'Stockfish 19 lite single', hash_mb: 32 }]);
});

test('ws on plain http, and no host off http(s) or in the single-file build', () => {
  const { sock } = setup({ href: 'http://127.0.0.1:8080/' });
  assert.equal(sock.url, 'ws://127.0.0.1:8080/api/coach/engine');

  assert.equal(createEngineHost({ kind: 'board', location: new URL('file:///C:/x/chessboard.html'), WebSocket: FakeSocket }), null);

  const doc = { ...fakeDocument(), getElementById: id => (id === 'sf-wasm' ? {} : null) };
  assert.equal(createEngineHost({ kind: 'board', location: new URL('http://127.0.0.1/'), WebSocket: FakeSocket, document: doc }), null);
});

test('pong carries n, visibility and the time since the last key or pointer input', () => {
  const { sock, doc, clock } = setup();

  clock.t = 5000;
  doc.fire('keydown');
  clock.t = 9200;
  sock.receive({ t: 'ping', n: 17 });

  doc.visibilityState = 'hidden';
  doc.fire('pointerdown');
  clock.t = 9300;
  sock.receive({ t: 'ping', n: 18 });

  assert.deepEqual(sock.sent.slice(1), [
    { t: 'pong', n: 17, visible: true, idle_ms: 4200 },
    { t: 'pong', n: 18, visible: false, idle_ms: 100 },
  ]);
});

test('the worker starts only with the first job, with Threads 1 and Hash 32 once', () => {
  const { host, sock, workers, worker, boot } = setup();

  sock.receive({ t: 'ping', n: 1 });
  assert.equal(workers.length, 0);
  assert.equal(host.state().worker, false);

  sock.receive(job());
  assert.equal(workers.length, 1);
  assert.deepEqual(worker().posted, ['uci']);

  boot();
  assert.deepEqual(worker().posted, ['uci', 'setoption name Threads value 1', 'setoption name Hash value 32', 'ucinewgame', 'isready']);
});

test('worker path is from the site root', () => {
  assert.equal(new URL(WORKER_PATH, 'http://127.0.0.1:8080/coach/').href, 'http://127.0.0.1:8080/vendor/stockfish-19-lite-single.js');
});

test('a standard job: ucinewgame first, then isready, options, position and go nodes', () => {
  const { sock, worker, boot, ready } = setup();

  sock.receive(job());
  boot();

  assert.deepEqual(fromIsReady(worker().posted), ['ucinewgame', 'isready']);

  ready();

  assert.deepEqual(fromIsReady(worker().posted), [
    'ucinewgame',
    'isready',
    'setoption name UCI_Chess960 value false',
    'setoption name MultiPV value 3',
    'position fen ' + START + ' moves e2e4 e7e5',
    'go nodes 100000',
  ]);
});

test('command lists: Chess960, searchmoves, no moves, depth', () => {
  const c960 = jobCommands(readJob(job({ fen: C960, moves: ['e1g1'], chess960: true, multipv: 2 })));
  assert.deepEqual(c960, ['setoption name UCI_Chess960 value true', 'setoption name MultiPV value 2', 'position fen ' + C960 + ' moves e1g1', 'go nodes 100000']);

  const sm = jobCommands(readJob(job({ multipv: 2, nodes: 33000, searchmoves: ['d2d4', 'b1c3'] })));
  assert.equal(sm[3], 'go nodes 33000 searchmoves d2d4 b1c3');

  const bare = jobCommands(readJob(job({ moves: [] })));
  assert.equal(bare[2], 'position fen ' + START);

  const deep = jobCommands(readJob({ ...job({ depth: 3 }), nodes: undefined }));
  assert.equal(deep[3], 'go depth 3');
});

test('malformed jobs are ignored', () => {
  assert.equal(readJob(job({ depth: 3 })), null);
  assert.equal(readJob({ ...job(), nodes: undefined }), null);
  assert.equal(readJob(job({ moves: ['e2e4\nquit'] })), null);
  assert.equal(readJob(job({ fen: START + '\nquit' })), null);
  assert.equal(readJob(job({ multipv: 0 })), null);
  assert.equal(readJob(job({ id: 'x' })), null);
});

test('recorded info lines become the result: last info per line, scores as given', () => {
  const { sock, worker, boot, ready } = setup();

  sock.receive(job({ id: 7 }));
  boot();
  ready();

  worker().say(L.str1, L.d10, L.currmove, L.mp1, L.mp2, L.mp3, L.bm);

  assert.deepEqual(sock.sent.at(-1), {
    t: 'result', id: 7, nodes: 16754, depth: 8, ms: 28,
    lines: [
      { pv: ['e7e6', 'd2d4', 'd7d5', 'b1c3', 'd5e4', 'c3e4'], cp: -25 },
      { pv: ['c7c5', 'b1c3', 'e7e6', 'g1f3', 'b8c6', 'd2d4', 'c5d4', 'f3d4'], cp: -28 },
      { pv: ['e7e5', 'g1f3', 'b8c6', 'd2d4', 'e5d4', 'f3d4', 'g8f6', 'b1c3', 'f8b4', 'c1g5'], cp: -44 },
    ],
  });
});

test('a mate line carries mate, and a bound line still counts as the last info', () => {
  const { sock, worker, boot, ready } = setup();

  sock.receive(job({ id: 8, multipv: 1 }));
  boot();
  ready();
  worker().say(L.mate1, L.bm);

  assert.deepEqual(sock.sent.at(-1), { t: 'result', id: 8, nodes: 1625, depth: 7, ms: 1, lines: [{ pv: ['h5f7'], mate: 1 }] });

  sock.receive(job({ id: 9, multipv: 1 }));
  ready();
  worker().say(L.bound, L.bm);

  assert.deepEqual(sock.sent.at(-1).lines, [{ pv: ['e2e4', 'e7e5'], cp: 32 }]);
});

test('a CRITICAL ERROR line fails the job and no result is sent', () => {
  const { sock, worker, boot, ready } = setup();

  sock.receive(job({ id: 413, moves: ['e2e5'] }));
  boot();
  ready();
  worker().say(L.critical, L.mp1, L.bm);

  const replies = sock.sent.filter(m => m.t === 'result' || m.t === 'failed');
  assert.deepEqual(replies, [{ t: 'failed', id: 413, why: 'illegal move' }]);
  assert.equal(worker().posted.at(-1), 'stop');
});

test('one job at a time; a later job waits for the bestmove', () => {
  const { host, sock, worker, boot, ready } = setup();

  sock.receive(job({ id: 1 }));
  sock.receive(job({ id: 2, nodes: 200000 }));
  boot();
  ready();

  assert.equal(worker().posted.filter(c => c.startsWith('go')).length, 1);
  assert.deepEqual(host.state(), { connected: true, worker: true, running: 1, queued: 1 });

  worker().say(L.mp1, L.bm);
  assert.equal(worker().posted.at(-1), 'isready');

  ready();
  assert.equal(worker().posted.at(-1), 'go nodes 200000');
  assert.equal(host.state().running, 2);
});

test('cancel of the running job sends stop and nothing for it', () => {
  const { host, sock, worker, boot, ready } = setup();

  sock.receive(job({ id: 5 }));
  boot();
  ready();
  sock.receive({ t: 'cancel', id: 5 });

  assert.equal(worker().posted.at(-1), 'stop');

  worker().say(L.mp1, L.bm);
  assert.equal(sock.sent.filter(m => m.t === 'result' || m.t === 'failed').length, 0);
  assert.equal(host.state().running, null);
});

test('cancel before readyok sends no go', () => {
  const { sock, worker, boot, ready } = setup();

  sock.receive(job({ id: 5 }));
  boot();
  sock.receive({ t: 'cancel', id: 5 });
  ready();

  assert.equal(worker().posted.some(c => c.startsWith('go')), false);
});

test('cancel of a queued job drops it', () => {
  const { host, sock, worker, boot, ready } = setup();

  sock.receive(job({ id: 1 }));
  sock.receive(job({ id: 2, nodes: 222 }));
  sock.receive(job({ id: 3, nodes: 333 }));
  boot();
  ready();
  sock.receive({ t: 'cancel', id: 2 });
  assert.equal(host.state().queued, 1);

  worker().say(L.mp1, L.bm);
  ready();

  assert.equal(worker().posted.at(-1), 'go nodes 333');
  assert.equal(worker().posted.includes('go nodes 222'), false);
});

test('bench: one-second search from the start position, answered with nps', () => {
  const { sock, workers, worker, boot, ready } = setup();

  sock.receive({ t: 'bench' });
  assert.equal(workers.length, 1);

  boot();
  ready();

  assert.deepEqual(fromIsReady(worker().posted), [
    'ucinewgame',
    'isready',
    'setoption name UCI_Chess960 value false',
    'setoption name MultiPV value 1',
    'position startpos',
    'go movetime 1000',
  ]);

  worker().say(L.d10, L.bound, L.bm);
  assert.deepEqual(sock.sent.at(-1), { t: 'benched', nps: 816790 });
});

test('a closed socket drops the queue and silences the running job', () => {
  const { host, sock, worker, boot, ready } = setup();

  sock.receive(job({ id: 1 }));
  sock.receive(job({ id: 2 }));
  boot();
  ready();
  sock.drop();

  assert.equal(worker().posted.at(-1), 'stop');
  assert.equal(host.state().queued, 0);

  worker().say(L.mp1, L.bm);
  assert.equal(host.state().running, null);
});

test('reconnects on input after a close, at most once per five seconds', () => {
  const { doc, clock, sock } = setup();

  sock.drop();
  doc.fire('keydown');
  assert.equal(FakeSocket.all.length, 1);

  clock.t += 5000;
  doc.fire('pointerdown');
  assert.equal(FakeSocket.all.length, 2);

  FakeSocket.all[1].open();
  assert.equal(FakeSocket.all[1].sent[0].t, 'hello');
});

test('dispose closes the socket, ends the worker and removes listeners', () => {
  const { host, sock, doc, worker, boot } = setup();

  sock.receive(job());
  boot();
  host.dispose();

  assert.equal(sock.readyState, 3);
  assert.equal(worker().terminated, true);
  assert.equal(doc.listeners.size, 0);
});

test('the module runs no timers', () => {
  const src = readFileSync(new URL('../src/engine/engineHost.js', import.meta.url), 'utf8');

  assert.equal(/setInterval|setTimeout/.test(src), false);
});
