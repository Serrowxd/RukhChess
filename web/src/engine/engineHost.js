import { parseInfo, parseBestMove } from './uci.js';

export const ENGINE_NAME = 'Stockfish 19 lite single';
export const HASH_MB = 32;
export const WORKER_PATH = '/vendor/stockfish-19-lite-single.js';

const SOCKET_PATH = '/api/coach/engine';
const BENCH_MS = 1000;
const RECONNECT_GAP_MS = 5000;
const MAX_MULTIPV = 16;
const UCI_MOVE = /^[a-h][1-8][a-h][1-8][qrbn]?$/;
const FEN_TEXT = /^[0-9a-zA-Z/\- ]{10,100}$/;

const isObject = v => v !== null && typeof v === 'object' && !Array.isArray(v);
const isPositiveInt = v => Number.isInteger(v) && v > 0;
const isMoveList = v => Array.isArray(v) && v.every(m => typeof m === 'string' && UCI_MOVE.test(m));

/** A job message into the host's own job, or null when any field is missing or unsafe. */
export function readJob(msg) {
  if (!isObject(msg) || !Number.isInteger(msg.id)) return null;
  if (typeof msg.fen !== 'string' || !FEN_TEXT.test(msg.fen)) return null;

  const moves = msg.moves === undefined ? [] : msg.moves;
  if (!isMoveList(moves)) return null;

  if (!isPositiveInt(msg.multipv) || msg.multipv > MAX_MULTIPV) return null;

  const hasNodes = msg.nodes !== undefined;
  const hasDepth = msg.depth !== undefined;
  if (hasNodes === hasDepth) return null;
  if (hasNodes && !isPositiveInt(msg.nodes)) return null;
  if (hasDepth && !isPositiveInt(msg.depth)) return null;

  const searchmoves = msg.searchmoves === undefined ? [] : msg.searchmoves;
  if (!isMoveList(searchmoves)) return null;

  return {
    id: msg.id,
    fen: msg.fen.trim(),
    moves: moves.slice(),
    chess960: msg.chess960 === true,
    multipv: msg.multipv,
    nodes: hasNodes ? msg.nodes : null,
    depth: hasDepth ? msg.depth : null,
    searchmoves: searchmoves.slice(),
  };
}

/** The UCI lines sent after `readyok`, in order. */
export function jobCommands(job) {
  const position = 'position fen ' + job.fen + (job.moves.length ? ' moves ' + job.moves.join(' ') : '');
  const limit = job.nodes !== null ? 'go nodes ' + job.nodes : 'go depth ' + job.depth;
  const go = limit + (job.searchmoves.length ? ' searchmoves ' + job.searchmoves.join(' ') : '');

  return [
    'setoption name UCI_Chess960 value ' + (job.chess960 ? 'true' : 'false'),
    'setoption name MultiPV value ' + job.multipv,
    position,
    go,
  ];
}

export const BENCH_COMMANDS = [
  'setoption name UCI_Chess960 value false',
  'setoption name MultiPV value 1',
  'position startpos',
  'go movetime ' + BENCH_MS,
];

/** The `result` body from the last info per multipv line. */
export function buildResult(id, infos, multipv) {
  const lines = [];
  let nodes = 0, depth = 0, ms = 0;

  for (let k = 1; k <= multipv; k++) {
    const inf = infos.get(k);
    if (!inf || !inf.score) continue;

    const line = { pv: inf.pv.slice() };
    if (typeof inf.score.mate === 'number') line.mate = inf.score.mate;
    else line.cp = inf.score.cp;

    lines.push(line);
  }

  for (const inf of infos.values()) {
    nodes = Math.max(nodes, inf.nodes);
    ms = Math.max(ms, inf.time);
  }

  const first = infos.get(1);
  if (first) depth = first.depth;

  return { t: 'result', id, nodes, depth, ms, lines };
}

function defaultCreateWorker(location) {
  return new Worker(new URL(WORKER_PATH, location.origin).href);
}

function defaultNow() {
  return typeof performance !== 'undefined' ? performance.now() : Date.now();
}

/** Hosts engine jobs for the program over /api/coach/engine; null when the page is not served over http(s) or is the single-file build. */
export function createEngineHost({
  kind,
  location = globalThis.location,
  WebSocket: WS = globalThis.WebSocket,
  document: doc = globalThis.document,
  createWorker = () => defaultCreateWorker(location),
  now = defaultNow,
  tzOffsetMin = 0 - new Date().getTimezoneOffset(),
} = {}) {
  if (kind !== 'board' && kind !== 'coach') throw new Error('engine host: kind must be "board" or "coach"');
  if (!location || (location.protocol !== 'http:' && location.protocol !== 'https:')) return null;
  if (typeof WS !== 'function') return null;
  if (doc && typeof doc.getElementById === 'function' && doc.getElementById('sf-wasm')) return null;

  let sock = null;
  let disposed = false;
  let lastConnectAt = -Infinity;
  let lastInputAt = now();

  let worker = null;
  let engineReady = false;
  const queue = [];
  let running = null;

  // Socket

  const isOpen = () => sock && sock.readyState === 1;
  const isVisible = () => !doc || doc.visibilityState === undefined || doc.visibilityState === 'visible';

  function sendMessage(body) {
    if (!isOpen()) return;

    try {
      sock.send(JSON.stringify(body));
    } catch (e) {}
  }

  function connect() {
    if (disposed) return;

    lastConnectAt = now();

    const url = new URL(SOCKET_PATH, location.href);
    url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:';

    let s;

    try {
      s = new WS(url.href);
    } catch (e) {
      return;
    }

    sock = s;

    s.onopen = () => {
      if (sock !== s) return;

      sendMessage({ t: 'hello', page: kind, visible: isVisible(), tz_offset_min: tzOffsetMin, engine: ENGINE_NAME, hash_mb: HASH_MB });
    };

    s.onmessage = (e) => {
      if (sock !== s || typeof (e && e.data) !== 'string') return;

      let msg;

      try {
        msg = JSON.parse(e.data);
      } catch (err) {
        return;
      }

      if (isObject(msg)) onMessage(msg);
    };

    s.onclose = () => {
      if (sock !== s) return;

      sock = null;
      dropAllWork();
    };

    s.onerror = () => {};
  }

  // Reconnects ride on the person's own input, since this module runs no timer.
  function maybeReconnect() {
    if (disposed || sock) return;
    if (now() - lastConnectAt < RECONNECT_GAP_MS) return;

    connect();
  }

  function onMessage(msg) {
    if (msg.t === 'ping') {
      const idle = Math.max(0, Math.round(now() - lastInputAt));
      sendMessage({ t: 'pong', n: msg.n, visible: isVisible(), idle_ms: idle });
      return;
    }

    if (msg.t === 'job') {
      const job = readJob(msg);
      if (!job) return;

      queue.push({ kind: 'job', job });
      pump();
      return;
    }

    if (msg.t === 'cancel') {
      if (Number.isInteger(msg.id)) cancel(msg.id);
      return;
    }

    if (msg.t === 'bench') {
      queue.push({ kind: 'bench' });
      pump();
    }
  }

  // Input

  function onInput() {
    lastInputAt = now();
    maybeReconnect();
  }

  function onVisibility() {
    maybeReconnect();
  }

  if (doc && typeof doc.addEventListener === 'function') {
    doc.addEventListener('keydown', onInput, true);
    doc.addEventListener('pointerdown', onInput, true);
    doc.addEventListener('visibilitychange', onVisibility);
  }

  // Worker

  function post(cmd) {
    if (!worker) return;

    try {
      worker.postMessage(cmd);
    } catch (e) {}
  }

  function startWorker() {
    try {
      worker = createWorker();
    } catch (e) {
      worker = null;
      return false;
    }

    engineReady = false;

    worker.onmessage = (e) => {
      const line = e && e.data;
      if (typeof line === 'string') onLine(line.trim());
    };

    worker.onerror = () => {
      stopWorker();
      queue.length = 0;
    };

    post('uci');
    return true;
  }

  // A dead worker loses its job quietly; the program's timeout re-queues it.
  function stopWorker() {
    if (worker) {
      try {
        worker.terminate();
      } catch (e) {}
    }

    worker = null;
    engineReady = false;
    running = null;
  }

  function onLine(line) {
    if (!engineReady) {
      if (line === 'uciok') {
        engineReady = true;
        post('setoption name Threads value 1');
        post('setoption name Hash value ' + HASH_MB);
        pump();
      }
      return;
    }

    if (!running) return;

    if (line === 'readyok') {
      onReadyOk();
      return;
    }

    if (line.startsWith('info string CRITICAL ERROR')) {
      onCriticalError();
      return;
    }

    if (line.startsWith('info')) {
      const inf = parseInfo(line);
      if (inf && running.phase === 'searching') running.infos.set(inf.multipv, inf);
      return;
    }

    if (line.startsWith('bestmove') && parseBestMove(line)) onBestMove();
  }

  // Jobs

  function pump() {
    if (disposed || running || queue.length === 0) return;

    if (!worker) {
      if (!startWorker()) {
        queue.length = 0;
        return;
      }
    }

    if (!engineReady) return;

    const item = queue.shift();
    running = { ...item, phase: 'waiting', infos: new Map(), silent: false };

    post('ucinewgame');
    post('isready');
  }

  function onReadyOk() {
    if (running.phase !== 'waiting') return;

    if (running.silent) {
      finish();
      return;
    }

    running.phase = 'searching';

    const commands = running.kind === 'bench' ? BENCH_COMMANDS : jobCommands(running.job);
    for (const cmd of commands) post(cmd);
  }

  function onCriticalError() {
    if (running.kind !== 'job' || running.silent) return;

    sendMessage({ t: 'failed', id: running.job.id, why: 'illegal move' });
    running.silent = true;

    if (running.phase === 'searching') post('stop');
  }

  function onBestMove() {
    if (running.phase !== 'searching') return;

    if (!running.silent) {
      if (running.kind === 'bench') sendMessage({ t: 'benched', nps: benchSpeed(running.infos) });
      else sendMessage(buildResult(running.job.id, running.infos, running.job.multipv));
    }

    finish();
  }

  function finish() {
    running = null;
    pump();
  }

  function cancel(id) {
    const at = queue.findIndex(item => item.kind === 'job' && item.job.id === id);

    if (at !== -1) {
      queue.splice(at, 1);
      return;
    }

    if (running && running.kind === 'job' && running.job.id === id) silenceRunning();
  }

  function silenceRunning() {
    if (!running || running.silent) return;

    running.silent = true;
    if (running.phase === 'searching') post('stop');
  }

  function dropAllWork() {
    queue.length = 0;
    silenceRunning();
  }

  connect();

  return {
    dispose() {
      if (disposed) return;

      disposed = true;
      queue.length = 0;

      if (doc && typeof doc.removeEventListener === 'function') {
        doc.removeEventListener('keydown', onInput, true);
        doc.removeEventListener('pointerdown', onInput, true);
        doc.removeEventListener('visibilitychange', onVisibility);
      }

      const s = sock;
      sock = null;

      if (s) {
        try {
          s.close();
        } catch (e) {}
      }

      stopWorker();
    },

    state() {
      return {
        connected: !!isOpen(),
        worker: !!worker,
        running: running ? (running.kind === 'bench' ? 'bench' : running.job.id) : null,
        queued: queue.length,
      };
    },
  };
}

function benchSpeed(infos) {
  let best = null;

  for (const inf of infos.values()) if (!best || inf.nodes >= best.nodes) best = inf;
  if (!best) return 0;

  if (best.nps > 0) return Math.round(best.nps);
  return best.time > 0 ? Math.round(best.nodes * 1000 / best.time) : 0;
}
