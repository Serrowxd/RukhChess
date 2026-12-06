import { el, card } from './dom.js';
import { words } from './words.js';
import { gameRows, gamesSummary, namesPicker } from './model.js';
import { importBox, namesPickerView } from './importBox.js';

const COLUMNS = ['date', 'site', 'opponent', 'time', 'result', 'accuracy', 'grade'];

function rowView(r) {
  const tr = el('tr');
  tr.append(el('td', 'date', r.date), el('td', 'site', r.site));

  const opp = el('td', 'opp');
  if (r.opponent.known) {
    opp.append(el('span', 'cdot ' + r.opponent.colour), el('span', 'name', r.opponent.name));
    if (r.opponent.rating != null) opp.append(el('small', null, String(r.opponent.rating)));
  } else {
    opp.append(el('span', 'name', r.opponent.text));
  }

  const res = el('td', 'outcome');
  res.append(el('span', r.result.known ? r.result.outcome : 'score', r.result.text));

  const grade = el('td', 'grade');
  if (r.grade) grade.append(el('span', 'pill ' + r.grade.key, r.grade.text));

  tr.append(opp, el('td', 'tc', r.time), res, el('td', 'acc', r.accuracy), grade);
  return tr;
}

function table(list, onMore) {
  const box = card('list');

  const t = el('table');
  const head = el('tr');
  for (const c of COLUMNS) head.append(el('th', 'col-' + c, words.games.columns[c]));

  const thead = el('thead');
  thead.append(head);

  const tbody = el('tbody');
  for (const r of list.rows) tbody.append(rowView(r));

  t.append(thead, tbody);
  box.append(t);

  if (list.more) {
    const more = el('div', 'more');
    const b = el('button', 'btn', words.games.more);
    b.addEventListener('click', onMore);
    more.append(b);
    box.append(more);
  }

  return box;
}

export function renderGames(section, { data, ui, importState, handlers }) {
  section.replaceChildren();

  const games = data.games;
  const open = ui.boxOpen || !games.length;

  const head = el('div', 'games-head');
  head.append(el('p', null, gamesSummary(games) || ''));

  const toggle = el('button', 'btn' + (games.length ? '' : ' primary'), words.games.importGames);
  toggle.setAttribute('aria-expanded', String(open));
  toggle.addEventListener('click', handlers.onToggleBox);
  head.append(toggle);
  section.append(head);

  if (open) {
    const box = card('import-card');
    box.append(importBox({ ...importState, ...handlers }));
    section.append(box);
  }

  if (data.choose.length) {
    const who = card('who-card');
    who.append(namesPickerView(namesPicker(data, ui.allNames), handlers));
    section.append(who);
  }

  if (games.length) section.append(table(gameRows(games, ui.shown), handlers.onMoreRows));
}
