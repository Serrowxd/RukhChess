import { el, icon, button, fmtEval } from './layout.js';
import { revealTab } from './boardTabs.js';

/** '4…Bf5' / '5.Ng3' for each move of a line played from `fen`. */
export function numberMoves(fen, san) {
  const fields = String(fen || '').split(' ');
  const first = fields[1] === 'b' ? 1 : 0;
  const full = parseInt(fields[5], 10) || 1;

  return (san || []).map((move, i) => {
    const ply = first + i;
    return `${full + Math.floor(ply / 2)}${ply % 2 ? '…' : '.'}${move}`;
  });
}

/** What the strip says in place of its lines, or null. */
export function stripMessage(state) {
  if (state.unavailable) return 'Stockfish is not available.';
  if (state.waiting) return 'Thinking…';
  return state.lines.length ? null : 'No lines yet.';
}

const setText = (node, text) => {
  if (node.textContent !== text) node.textContent = text;
};

/** Mounts the ghost strip into `stage`. Returns { el, update, setRemote, dispose }. */
export function createGhostStrip({ ghost, stage }) {
  let remote = null;
  let shownAt = '';

  // A clicked button gives focus back, as a clicked board tab does.
  const clicked = fn => e => {
    fn();
    if (e && e.detail > 0 && e.currentTarget && typeof e.currentTarget.blur === 'function') e.currentTarget.blur();
  };

  const navButton = (name, title, fn) => el('button', { type: 'button', class: 'ghost-nav', title, 'aria-label': title, onclick: clicked(fn) }, icon(name));

  const message = el('span', { class: 'ghost-msg', role: 'status' });
  const chips = el('div', { class: 'ghost-lines' });
  const copy = button('Copy to new board', clicked(copyLine), { small: true, class: 'ghost-copy' });
  const close = navButton('close', 'Close (Esc)', () => ghost.close());
  close.classList.add('ghost-close');

  const tokens = el('div', { class: 'ghost-tokens' });

  const steps = el('div', { class: 'ghost-steps' },
    navButton('left', 'Previous move (←)', () => ghost.prev()),
    tokens,
    navButton('right', 'Next move (→)', () => ghost.next()),
  );

  const noteMove = el('b');
  const noteEval = el('span');
  const note = el('div', { class: 'ghost-note' }, noteMove, noteEval);

  const root = el('div', { class: 'ghost-strip', role: 'group', 'aria-label': 'Ghost lines', hidden: true }, message, chips, copy, close, steps, note);
  stage.appendChild(root);

  function copyLine() {
    if (remote) remote.copyLine({ fen: ghost.fen(), moves: ghost.uciSoFar() });
  }

  /** Grows or shrinks a row of buttons; the ones that stay are the same elements, so a press is never lost. */
  function fit(row, count, make) {
    while (row.children.length > count) row.children[row.children.length - 1].remove();
    while (row.children.length < count) row.appendChild(make(row.children.length));
    return Array.from(row.children);
  }

  function newChip(i) {
    return el('button', { type: 'button', class: 'ghost-chip', title: '↑ ↓', onclick: clicked(() => ghost.pick(i)) },
      el('i', { 'aria-hidden': 'true' }),
      el('span'),
    );
  }

  const newToken = i => el('button', { type: 'button', class: 'ghost-tok', onclick: clicked(() => ghost.go(i + 1)) });

  function drawLines(state) {
    fit(chips, state.lines.length, newChip).forEach((chip, i) => {
      const line = state.lines[i];
      chip.style.setProperty('--c', line.color);
      chip.setAttribute('aria-pressed', String(i === state.line));
      setText(chip.children[1], line.label);
    });
  }

  function drawSteps(state, line) {
    const moves = line ? numberMoves(ghost.fen(), line.san) : [];

    fit(tokens, moves.length, newToken).forEach((token, i) => {
      token.className = i + 1 < state.step ? 'ghost-tok past' : 'ghost-tok';
      if (i + 1 === state.step) token.setAttribute('aria-current', 'step');
      else token.removeAttribute('aria-current');

      setText(token, moves[i]);
    });

    const move = moves[state.step - 1] || '';
    setText(noteMove, move);
    setText(noteEval, move ? fmtEval(line.score) : '');
  }

  function reveal(state) {
    const at = `${state.line}.${state.step}.${state.lines.length}`;
    if (at === shownAt) return;
    shownAt = at;

    const chip = chips.children[state.line];
    const token = tokens.children[Math.max(0, state.step - 1)];
    if (chip) revealTab(chips, chip);
    if (token) revealTab(tokens, token);
  }

  function update() {
    const state = ghost.state();
    root.hidden = !state.on;

    if (!state.on) {
      shownAt = '';
      return;
    }

    const text = stripMessage(state);
    const line = text ? null : state.lines[state.line];

    setText(message, text || '');
    message.hidden = !text;
    chips.hidden = !line;
    copy.hidden = !line || !remote;

    // While waiting, the rows keep their room so the strip does not change height.
    root.classList.toggle('waiting', !line && !!state.waiting && !state.unavailable);
    steps.hidden = !line && !root.classList.contains('waiting');
    note.hidden = steps.hidden;

    if (line) {
      root.style.setProperty('--c', line.color);
      drawLines(state);
    }

    drawSteps(state, line);
    if (line) reveal(state);
  }

  const off = ghost.onChange(update);
  update();

  return {
    el: root,
    update,

    /** The program's connection, which can hold a copied line; null takes Copy away. */
    setRemote(next) {
      remote = next && typeof next.copyLine === 'function' ? next : null;
      update();
    },

    dispose() {
      off();
      root.remove();
    },
  };
}
