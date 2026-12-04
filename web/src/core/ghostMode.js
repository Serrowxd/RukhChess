import { buildLine } from './ghostLine.js';

const LINE_COLORS = ['#B89CFF', '#F08CC0', '#7FD6C2'];
const MAX_MOVES = 12;
const READY_DEPTH = 14;

function labelOf(fen, san) {
  const fields = fen.split(' ');
  return `${fields[5]}${fields[1] === 'b' ? '…' : '.'}${san}`;
}

/** A line laid over the live game, never played on it. */
export function createGhostMode({ store, actions }) {
  const listeners = new Set();

  let on = false;
  let pending = false;
  let startFen = null;
  let lines = [];
  let line = 0;
  let step = 1;

  let startedEngine = false;
  let settingEngine = false;

  // Which node the engine's lines arrived for: between a move and its first analysis they can be old.
  let seenLines = store.state.engine.lines;
  let seenNode = store.state.game.current;
  let seenAvailable = store.state.engine.available;

  const engineOn = () => !!store.state.settings.engine.enabled;

  function notify() {
    for (const fn of [...listeners]) {
      try {
        fn();
      } catch (e) {
        console.error('chessboard: ghost listener threw', e);
      }
    }
  }

  function setEngine(value) {
    settingEngine = true;

    try {
      actions.setSetting('engine.enabled', value);
    } finally {
      settingEngine = false;
    }
  }

  /** Switching on an engine that is already on still analyses the board, whatever autoAnalyse says. */
  function requestAnalysis() {
    if (!engineOn()) startedEngine = true;
    setEngine(true);
  }

  /** The engine's current lines for this position; a saved evaluation has no node count and is not one. */
  function engineLines() {
    if (seenLines !== store.state.engine.lines || seenNode !== store.state.game.current) return [];
    return seenLines.filter(l => Number.isFinite(l.nodes) && l.pv && l.pv.length).slice(0, LINE_COLORS.length);
  }

  function takeLines() {
    const found = engineLines();

    // Halfway through a depth, two lines can briefly start with the same move.
    const distinct = found.filter((l, i) => found.findIndex(x => x.pv[0] === l.pv[0]) === i);
    const deep = distinct.length === found.length && found.every(l => l.depth >= READY_DEPTH);
    if (!found.length || (store.state.engine.thinking && !deep)) return false;

    const built = distinct
      .map(l => ({ ...buildLine(store.state.game, l.pv.slice(0, MAX_MOVES)), score: l.score }))
      .filter(l => l.san.length);

    if (!built.length) return false;

    lines = built.map((l, i) => ({ ...l, color: LINE_COLORS[i], label: labelOf(startFen, l.san[0]) }));
    pending = false;
    return true;
  }

  function open() {
    const { game, mode } = store.state;
    if (on || mode !== 'play' || !game.legalMoves().length) return;

    on = true;
    pending = true;
    startFen = game.fen();
    lines = [];
    line = 0;
    step = 1;

    if (!takeLines() && !(store.state.engine.thinking && engineLines().length)) requestAnalysis();
    notify();
  }

  function close() {
    if (!on) return;

    const stopEngine = startedEngine;

    on = false;
    pending = false;
    startedEngine = false;
    startFen = null;
    lines = [];
    line = 0;
    step = 1;

    if (stopEngine) setEngine(false);
    notify();
  }

  function pick(i) {
    if (!lines[i]) return;

    line = i;
    step = 1;
    notify();
  }

  function go(to) {
    if (!lines.length || !Number.isInteger(to)) return;

    const next = Math.max(0, Math.min(lines[line].san.length, to));
    if (next === step) return;

    step = next;
    notify();
  }

  function turnLine(by) {
    if (lines.length > 1) pick((line + by + lines.length) % lines.length);
  }

  function onEngineUpdate({ engine }) {
    const arrived = engine.lines !== seenLines;
    const switched = engine.available !== seenAvailable;

    if (arrived) {
      seenLines = engine.lines;
      seenNode = store.state.game.current;
    }

    seenAvailable = engine.available;
    if (!pending) return;

    // Only on arrival: the engine reports a finished search just before it hands over the last lines.
    if ((arrived && takeLines()) || switched) notify();
  }

  function onGameChange({ game, reason }) {
    if (!on || reason === 'note') return;

    if (reason === 'new' || game.fen() !== startFen) {
      close();
      return;
    }

    // The same position loaded again can cancel the search; ask again once every listener has run.
    if (pending) {
      queueMicrotask(() => {
        if (pending) requestAnalysis();
      });
    }
  }

  function onModeChange({ mode }) {
    if (mode === 'setup') close();
  }

  function onSettingsChange({ path }) {
    if (settingEngine || (path !== 'engine' && path !== 'engine.enabled')) return;

    startedEngine = false;
    if (pending && !engineOn()) close();
  }

  const unsubs = [
    store.on('engine:update', onEngineUpdate),
    store.on('game:change', onGameChange),
    store.on('mode:change', onModeChange),
    store.on('settings:change', onSettingsChange),
  ];

  return {
    state() {
      const available = !!store.state.engine.available;

      return {
        on,
        waiting: pending && available,
        unavailable: pending && !available,
        lines: lines.map(({ color, label, san, score }) => ({ color, label, san, score })),
        line,
        step,
      };
    },

    frame: () => (lines.length ? lines[line].frames[step] : null),
    color: () => (lines.length ? lines[line].color : null),
    uciSoFar: () => (lines.length ? lines[line].uci.slice(0, step) : []),
    fen: () => startFen,

    toggle: () => (on ? close() : open()),
    open,
    close,
    pick,
    go,
    next: () => go(step + 1),
    prev: () => go(step - 1),
    nextLine: () => turnLine(1),
    prevLine: () => turnLine(-1),

    onChange(fn) {
      listeners.add(fn);
      return () => listeners.delete(fn);
    },

    dispose() {
      close();
      for (const off of unsubs.splice(0)) off();
      listeners.clear();
    },
  };
}
