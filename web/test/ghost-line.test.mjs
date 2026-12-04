// src/core/ghostLine.js: a line of moves as drawable steps.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Game } from '../src/core/game.js';
import { buildLine } from '../src/core/ghostLine.js';

const at = (frame, square) => frame.ghosts.find(g => g.square === square);
const squares = list => list.map(x => x.square || x).sort();
const legs = frame => frame.trails.map(t => t.from + t.to);

/** Ghosts plus untouched real pieces must be exactly the position after the moves. */
function assertFramesMatchGame(fen, opts, uci) {
  const game = Game.fromFen(fen, opts);
  const before = game.pieces();
  const line = buildLine(game, uci);
  assert.equal(game.fen(), Game.fromFen(fen, opts).fen(), 'the game is untouched');

  const key = (square, role, color) => `${square}:${color}:${role}`;

  line.uci.forEach((move, i) => {
    game.play(move);
    const frame = line.frames[i + 1];
    const off = new Set([...frame.faded, ...frame.hidden]);

    const shown = [
      ...before.filter(p => !off.has(p.square)).map(p => key(p.square, p.piece.role, p.piece.color)),
      ...frame.ghosts.map(g => key(g.square, g.role, g.color)),
    ];

    assert.deepEqual(shown.sort(), game.pieces().map(p => key(p.square, p.piece.role, p.piece.color)).sort(), `step ${i + 1}`);
  });

  return line;
}

test('frame 0 draws nothing and an illegal move ends the line', () => {
  const line = buildLine(Game.standard(), ['e2e4', 'e7e5', 'e4e5', 'g1f3']);

  assert.deepEqual(line.uci, ['e2e4', 'e7e5']);
  assert.deepEqual(line.san, ['e4', 'e5']);
  assert.equal(line.frames.length, 3);
  assert.deepEqual(line.frames[0], { ghosts: [], departed: null, captured: null, faded: [], hidden: [], trails: [], arrow: null, controls: [], check: null });
  assert.equal(buildLine(Game.standard(), ['nonsense']).frames.length, 1);
  assert.equal(buildLine(Game.standard(), null).frames.length, 1);
});

test('a piece that moves twice leaves a departed ghost and keeps both legs', () => {
  const line = assertFramesMatchGame(Game.standard().fen(), {}, ['g1f3', 'd7d5', 'f3e5', 'b8c6']);
  const [, first, second, third, fourth] = line.frames;

  assert.equal(first.departed, null);
  assert.deepEqual(first.arrow, { from: 'g1', to: 'f3', knight: true });
  assert.deepEqual(first.faded, ['g1']);

  assert.equal(at(second, 'f3').last, false);
  assert.equal(at(second, 'd5').last, true);

  assert.deepEqual(third.departed, { square: 'f3', role: 'knight', color: 'white' });
  assert.deepEqual(legs(third), ['g1f3', 'd7d5', 'f3e5']);
  assert.equal(fourth.departed, null);
});

test('a piece back on its own square hides the real one, and leaves no departed ghost there', () => {
  const line = assertFramesMatchGame(Game.standard().fen(), {}, ['g1f3', 'g8f6', 'f3g1', 'f6g8', 'g1h3']);

  assert.deepEqual(line.frames[3].hidden, ['g1']);
  assert.deepEqual(line.frames[3].departed, { square: 'f3', role: 'knight', color: 'white' });
  assert.equal(line.frames[5].departed, null);
  assert.deepEqual(line.frames[5].faded, ['g1']);
});

test('a piece taken after it moved goes with its trail; its own square stays faded', () => {
  const line = assertFramesMatchGame(Game.standard().fen(), {}, ['e2e4', 'd7d5', 'e4d5', 'd8d5']);
  const [, , , third, fourth] = line.frames;

  assert.deepEqual(third.captured, { square: 'd5', role: 'pawn', color: 'black' });
  assert.deepEqual(legs(third), ['e2e4', 'e4d5']);
  assert.deepEqual(squares(third.faded), ['d7', 'e2']);

  assert.deepEqual(fourth.captured, { square: 'd5', role: 'pawn', color: 'white' });
  assert.deepEqual(legs(fourth), ['d8d5']);
  assert.deepEqual(squares(fourth.ghosts), ['d5']);
});

test('a capturer covers the real piece it took, then uncovers it faded when it moves on', () => {
  const line = assertFramesMatchGame('4k3/8/8/3p4/8/4N3/8/4K3 w - - 0 1', {}, ['e3d5', 'e8d7', 'd5f4']);

  assert.deepEqual(line.frames[1].hidden, ['d5']);
  assert.deepEqual(line.frames[1].faded, ['e3']);
  assert.deepEqual(line.frames[3].hidden, []);
  assert.deepEqual(squares(line.frames[3].faded), ['d5', 'e3', 'e8']);
  assert.equal(line.frames[3].captured, null);
});

test('castling moves both pieces, either side and colour', () => {
  const fen = 'r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1';
  const line = assertFramesMatchGame(fen, {}, ['e1g1', 'e8c8']);

  assert.deepEqual(line.san, ['O-O', 'O-O-O']);
  assert.deepEqual(line.uci, ['e1g1', 'e8c8']);
  assert.deepEqual(legs(line.frames[1]), ['e1g1', 'h1f1']);
  assert.deepEqual(line.frames[1].arrow, { from: 'e1', to: 'g1', knight: false });
  assert.deepEqual(line.frames[1].ghosts.map(g => g.last), [true, true]);
  assert.equal(line.frames[1].captured, null);
  assert.deepEqual(legs(line.frames[2]), ['e1g1', 'h1f1', 'e8c8', 'a8d8']);

  assertFramesMatchGame(fen, {}, ['e1c1', 'e8g8']);
});

test('Chess960 castling: swapped squares, a king that stays, and two rooks near the king', () => {
  const opts = { variant: 'chess960' };

  const swap = assertFramesMatchGame('4k3/8/8/8/8/8/8/5KR1 w G - 0 1', opts, ['f1g1']);
  assert.deepEqual(swap.san, ['O-O']);
  assert.deepEqual(squares(swap.frames[1].hidden), ['f1', 'g1']);
  assert.deepEqual(swap.frames[1].faded, []);

  const still = assertFramesMatchGame('4k3/8/8/8/8/8/8/6KR w H - 0 1', opts, ['g1h1']);
  assert.deepEqual(still.san, ['O-O']);
  assert.deepEqual(still.frames[1].arrow, { from: 'h1', to: 'f1', knight: false });
  assert.deepEqual(squares(still.frames[1].ghosts), ['f1']);

  const near = assertFramesMatchGame('4k3/8/8/8/8/8/8/RKR5 w CA - 0 1', opts, ['b1c1']);
  assert.deepEqual(near.san, ['O-O']);
});

test('en passant takes the pawn beside the square', () => {
  const line = assertFramesMatchGame('4k3/3p4/8/4P3/8/8/8/4K3 b - - 0 1', {}, ['d7d5', 'e5d6']);

  assert.deepEqual(line.frames[2].captured, { square: 'd5', role: 'pawn', color: 'black' });
  assert.deepEqual(legs(line.frames[2]), ['e5d6']);
  assert.deepEqual(squares(line.frames[2].faded), ['d7', 'e5']);

  const real = assertFramesMatchGame('4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1', {}, ['e5d6']);
  assert.deepEqual(squares(real.frames[1].faded), ['d5', 'e5']);
});

test('promotion changes the ghost, to any piece, and a check names the king', () => {
  const queen = assertFramesMatchGame('4k3/P7/8/8/8/8/8/4K3 w - - 0 1', {}, ['a7a8q']);
  assert.deepEqual(queen.frames[1].ghosts, [{ square: 'a8', role: 'queen', color: 'white', last: true }]);
  assert.equal(queen.frames[1].check, 'e8');
  assert.ok(!queen.frames[1].controls.some(c => c.square === 'e8'));

  const knight = assertFramesMatchGame('1r2k3/P7/8/8/8/8/8/4K3 w - - 0 1', {}, ['a7b8n', 'e8e7', 'b8c6']);
  assert.deepEqual(knight.san, ['axb8=N', 'Ke7', 'Nc6+']);
  assert.deepEqual(knight.frames[3].departed, { square: 'b8', role: 'knight', color: 'white' });
  assert.equal(knight.frames[3].check, 'e7');
});

test('controls are what the mover attacks: empty squares and enemies, not its own side', () => {
  const line = buildLine(Game.fromFen('4k3/8/2p5/8/8/4P3/8/1N2K3 w - - 0 1'), ['b1d2', 'e8e7', 'd2e4', 'e7e6', 'e4c5']);
  assert.deepEqual(squares(line.frames[1].controls), ['b1', 'b3', 'c4', 'e4', 'f1', 'f3']);
  assert.ok(line.frames[1].controls.every(c => !c.hit));

  const hit = buildLine(Game.fromFen('4k3/8/2p5/8/8/8/4P3/4K1R1 w - - 0 1'), ['g1g6']);
  assert.deepEqual(hit.frames[1].controls.filter(c => c.hit), [{ square: 'c6', hit: true }]);
});
