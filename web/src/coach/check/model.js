import { Chess, makeSquare } from 'chessops';
import { parseFen } from 'chessops/fen';
import { parseSan } from 'chessops/san';
import { words } from '../words.js';

const FILES = 'abcdefgh';


export function placement(fen) {
  const pieces = new Map();
  const rows = String(fen || '').split(' ')[0].split('/');

  if (rows.length !== 8) return pieces;

  rows.forEach((row, i) => {
    const rank = 8 - i;
    let file = 0;

    for (const ch of row) {
      if (/\d/.test(ch)) {
        file += +ch;
        continue;
      }

      if (file < 8) {
        const colour = ch === ch.toUpperCase() ? 'w' : 'b';
        pieces.set(FILES[file] + rank, { colour, role: ch.toLowerCase() });
      }

      file++;
    }
  });

  return pieces;
}


export function sideOf(you) {
  return you === 'black' ? 'black' : 'white';
}

export function at(square, you) {
  const file = FILES.indexOf(square[0]);
  const rank = +square[1];

  return sideOf(you) === 'black' ? [7 - file, rank - 1] : [file, 8 - rank];
}

export function squares(fen, you) {
  const pieces = placement(fen);
  const list = [];

  for (let rank = 8; rank >= 1; rank--) {
    for (let f = 0; f < 8; f++) {
      const sq = FILES[f] + rank;
      const [x, y] = at(sq, you);
      const piece = pieces.get(sq) || null;

      list.push({ sq, x, y, light: (f + rank) % 2 === 0, piece });
    }
  }

  return list;
}


// A king "taking" its own rook is castling: point at the square the king lands on.
function kingLanding(pieces, from, to) {
  const piece = pieces.get(from);
  const target = pieces.get(to);

  if (!piece || piece.role !== 'k' || !target || target.role !== 'r' || target.colour !== piece.colour) return { from, to };

  const file = FILES.indexOf(to[0]) > FILES.indexOf(from[0]) ? 'g' : 'c';
  return { from, to: file + from[1] };
}

export function uciSquares(fen, uci) {
  const m = /^([a-h][1-8])([a-h][1-8])/.exec(String(uci || ''));
  if (!m) return null;

  return kingLanding(placement(fen), m[1], m[2]);
}

export function sanSquares(fen, san) {
  if (!san) return null;

  try {
    const pos = Chess.fromSetup(parseFen(fen).unwrap()).unwrap();
    const move = parseSan(pos, san);
    if (!move || move.from == null) return null;

    return kingLanding(placement(fen), makeSquare(move.from), makeSquare(move.to));
  } catch (_) {
    return null;
  }
}


export function arrowLine(squaresOf, you) {
  const [ax, ay] = at(squaresOf.from, you);
  const [bx, by] = at(squaresOf.to, you);

  const dx = bx - ax;
  const dy = by - ay;
  const len = Math.hypot(dx, dy) || 1;
  const ux = dx / len;
  const uy = dy / len;

  const tip = [bx + .5 - ux * .12, by + .5 - uy * .12];
  const base = [tip[0] - ux * .36, tip[1] - uy * .36];
  const side = [-uy * .2, ux * .2];

  return {
    from: [ax + .5, ay + .5],
    to: base,
    head: [tip, [base[0] + side[0], base[1] + side[1]], [base[0] - side[0], base[1] - side[1]]],
  };
}


export function momentView(m) {
  const you = sideOf(m.you);
  const good = !!m.good;
  const kinds = words.check.kinds;

  const label = kinds[m.kind] || (good ? '' : kinds.other);

  const second = good ? m.bait : m.better;
  const extra = !second ? null : good ? words.check.bait(second) : words.check.better(second);

  const arrows = [];
  const own = uciSquares(m.fen, m.uci) || sanSquares(m.fen, m.move);
  if (own) arrows.push({ ...own, cls: good ? 'good' : 'bad' });

  const other = sanSquares(m.fen, second);
  if (other) arrows.push({ ...other, cls: 'alt' });

  return {
    id: m.id,
    you,
    good,
    label,
    move: m.move || '',
    extra,
    squares: squares(m.fen, you),
    arrows: arrows.map(a => ({ cls: a.cls, from: a.from, to: a.to, line: arrowLine(a, you) })),
  };
}


export function nextUnchecked(moments) {
  return moments.find(m => m.verdict == null) || null;
}
