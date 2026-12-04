import { attacks, kingCastlesTo, makeSquare, parseSquare } from 'chessops';
import { castlingSide } from 'chessops/chess';
import { makeSanAndPlay } from 'chessops/san';
import { rookCastlesTo } from 'chessops/util';
import { Game } from './game.js';

const describe = (piece, square) => ({ square, role: piece.role, color: piece.color });

function boundaryUci(game, pos, move) {
  const m = game._boundaryMove(pos, move);
  return m.from + m.to + (m.promotion || '');
}

/** The squares a move changes: one leg, or king and rook when castling; the main piece first. */
function legsOf(pos, move) {
  const side = castlingSide(pos, move);
  if (!side) return [{ from: makeSquare(move.from), to: makeSquare(move.to) }];

  const king = { from: makeSquare(move.from), to: makeSquare(kingCastlesTo(pos.turn, side)) };
  const rook = { from: makeSquare(pos.castles.rook[pos.turn][side]), to: makeSquare(rookCastlesTo(pos.turn, side)) };

  // In Chess960 one of the two may already stand where it lands.
  return [king, rook].filter(leg => leg.from !== leg.to);
}

function controlsOf(pos, square, piece) {
  const out = [];

  for (const target of attacks(piece, square, pos.board.occupied)) {
    const there = pos.board.get(target);
    if (there && (there.color === piece.color || there.role === 'king')) continue;

    out.push({ square: makeSquare(target), hit: !!there });
  }

  return out;
}

function emptyFrame() {
  return { ghosts: [], departed: null, captured: null, faded: [], hidden: [], trails: [], arrow: null, controls: [], check: null };
}

/** A line from the current position as drawable steps; stops at the first illegal move. */
export function buildLine(game, uciList) {
  const pos = game.position().clone();
  const standing = new Map();
  const uci = [];
  const san = [];
  const frames = [emptyFrame()];

  for (const [square, piece] of pos.board) {
    const name = makeSquare(square);
    standing.set(name, { home: name, role: piece.role, color: piece.color, moved: false });
  }

  const originals = [...standing.values()];
  let trails = [];

  for (const text of uciList || []) {
    const move = game._parseMove(text, pos);
    if (!move || !pos.isLegal(move)) break;

    const legs = legsOf(pos, move).map(leg => ({ ...leg, piece: standing.get(leg.from), knight: Game.isKnightJump(leg.from, leg.to) }));
    const main = legs[0];

    const departed = main.piece.moved && main.from !== main.piece.home ? describe(main.piece, main.from) : null;

    const enPassant = main.piece.role === 'pawn' && main.from[0] !== main.to[0] && !standing.has(main.to);
    const takenSquare = enPassant ? main.to[0] + main.from[1] : main.to;
    const taken = castlingSide(pos, move) ? null : standing.get(takenSquare);
    const captured = taken ? describe(taken, takenSquare) : null;

    if (taken) {
      standing.delete(takenSquare);
      taken.taken = true;
      trails = trails.filter(leg => leg.piece !== taken);
    }

    for (const leg of legs) standing.delete(leg.from);

    for (const leg of legs) {
      standing.set(leg.to, leg.piece);
      leg.piece.moved = true;
    }

    if (move.promotion) main.piece.role = move.promotion;
    trails = [...trails, ...legs];

    uci.push(boundaryUci(game, pos, move));
    san.push(makeSanAndPlay(pos, move));

    const ghosts = [];

    for (const [square, piece] of standing) {
      if (piece.moved) ghosts.push({ ...describe(piece, square), last: legs.some(leg => leg.piece === piece) });
    }

    const ghostSquares = new Set(ghosts.map(g => g.square));
    const gone = originals.filter(p => p.moved || p.taken).map(p => p.home);
    const king = pos.isCheck() ? pos.board.kingOf(pos.turn) : undefined;

    frames.push({
      ghosts,
      departed,
      captured,
      faded: gone.filter(square => !ghostSquares.has(square)),
      hidden: gone.filter(square => ghostSquares.has(square)),
      trails: trails.map(({ from, to, knight }) => ({ from, to, knight })),
      arrow: { from: main.from, to: main.to, knight: main.knight },
      controls: controlsOf(pos, parseSquare(main.to), main.piece),
      check: king === undefined ? null : makeSquare(king),
    });
  }

  return { uci, san, frames };
}
