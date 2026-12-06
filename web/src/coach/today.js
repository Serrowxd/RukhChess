import { el, card } from './dom.js';
import { words } from './words.js';
import { coachLine, ratingCard, thisWeek, lastGames, outcome } from './model.js';
import { spark } from './chart.js';
import { importBox } from './importBox.js';

function coachCard(lines, extra) {
  const note = card('c12 note');
  note.append(el('div', 'face'));

  const body = el('div', 'body');
  const top = el('div', 'top');
  top.append(el('b', null, words.today.coach));
  body.append(top);

  lines.forEach((line, i) => body.append(el('p', i ? 'sub' : null, line)));
  if (extra) body.append(extra);

  note.append(body);
  return note;
}

function ratingView(rating) {
  const box = card('rating', rating.title);

  const big = el('div', 'big', String(rating.now));
  if (rating.delta) big.append(el('small', rating.delta.cls, rating.delta.text));
  box.append(big);

  if (rating.values.length > 1) box.append(spark(rating.values));

  return box;
}

function weekView(week) {
  const box = card('week-card', words.today.thisWeek);

  if (week.squares.length) {
    const row = el('div', 'week');
    for (const s of week.squares) row.append(el('i', s.kind, s.text));
    box.append(row);
  }

  box.append(el('div', 'say', week.line));
  return box;
}

function lastView(rows) {
  const box = card('c7 games-list', words.today.lastGames);

  for (const r of rows) {
    const row = el('div', 'g');
    row.append(el('span', 'res ' + r.outcome, r.square));

    const who = el('span', 'who');
    who.append(el('b', null, r.opponent));
    if (r.rating != null) who.append(el('small', null, String(r.rating)));
    who.append(el('div', null, r.ended));

    row.append(who, el('span', 'when', r.when));
    box.append(row);
  }

  return box;
}

export function renderToday(section, { data, now, importState, handlers }) {
  const games = data.games;
  section.replaceChildren();

  if (!games.length) {
    section.append(coachCard([words.today.empty, words.today.emptyHow], importBox({ ...importState, ...handlers })));
    return;
  }

  section.append(coachCard([coachLine(games, now)]));

  if (!games.some(outcome)) return;

  const side = el('div', 'c5 stack');
  const rating = ratingCard(games, now);
  if (rating) side.append(ratingView(rating));
  side.append(weekView(thisWeek(games, now)));
  section.append(side);

  section.append(lastView(lastGames(games)));
}
