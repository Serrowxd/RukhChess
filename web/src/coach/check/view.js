import { el, svg, card } from '../dom.js';
import { words } from '../words.js';

const VERDICTS = ['right', 'wrong', 'unsure'];

const point = p => p.map(n => +n.toFixed(3)).join(',');


export function diagram(view) {
  const box = el('div', 'diagram');

  for (const s of view.squares) {
    const cell = el('div', 'sq ' + (s.light ? 'l' : 'd'));
    cell.style.left = s.x * 12.5 + '%';
    cell.style.top = s.y * 12.5 + '%';
    cell.dataset.sq = s.sq;

    if (s.piece) cell.append(el('span', 'pc ' + s.piece.colour, words.check.pieces[s.piece.role]));

    box.append(cell);
  }

  const drawing = svg('svg', { viewBox: '0 0 8 8', 'aria-hidden': 'true' });

  for (const a of view.arrows) {
    const g = svg('g', { class: 'arrow ' + a.cls, 'data-from': a.from, 'data-to': a.to });
    const [x1, y1] = a.line.from;
    const [x2, y2] = a.line.to;

    g.append(
      svg('line', { x1: +x1.toFixed(3), y1: +y1.toFixed(3), x2: +x2.toFixed(3), y2: +y2.toFixed(3) }),
      svg('polygon', { points: a.line.head.map(point).join(' ') }),
    );

    drawing.append(g);
  }

  box.append(drawing);
  return box;
}


export function momentCard(view, { busy, onVerdict }) {
  const box = card('moment');
  box.append(diagram(view));

  const side = el('div', 'side');
  side.append(el('p', 'label', view.label));

  const move = el('div', 'move');
  move.append(el('span', view.good ? 'good' : 'bad', view.move));
  side.append(move);

  if (view.extra) side.append(el('p', 'extra', view.extra));

  const acts = el('div', 'acts');

  for (const v of VERDICTS) {
    const b = el('button', 'btn', words.check.verdicts[v]);
    b.dataset.verdict = v;
    b.disabled = !!busy;
    b.addEventListener('click', () => onVerdict(v));
    acts.append(b);
  }

  side.append(acts);
  box.append(side);

  return box;
}
