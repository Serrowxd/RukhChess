import { el, card } from './dom.js';
import { words } from './words.js';
import { progressView } from './model.js';
import { ratingChart } from './chart.js';

function chipRow(list, current, onPick) {
  const row = el('div', 'speeds');

  for (const c of list) {
    const b = el('button', null, c.label);
    b.setAttribute('aria-pressed', String(c.key === current));
    b.addEventListener('click', () => onPick(c.key));
    row.append(b);
  }

  return row;
}

export function renderProgress(section, { data, now, pick, onPick }) {
  section.replaceChildren();

  const view = progressView(data.games, now, pick);

  if (view.state === 'empty' || view.state === 'noRatings') {
    const box = card('wide empty');
    box.append(el('p', 'lead', words.progress.empty));
    if (view.state === 'empty') box.append(el('div', null, words.progress.emptyHow));
    section.append(box);
    return;
  }

  if (view.state === 'noSide') {
    const box = card('wide empty');
    box.append(el('p', 'lead', words.progress.noSide));
    section.append(box);
    return;
  }

  const head = card('wide');
  const line = el('div', 'headline');
  line.append(el('p', 'lead', view.sentence));

  const pickers = el('div', 'pickers');
  if (view.chips.speeds.length) pickers.append(chipRow(view.chips.speeds, view.speed, speed => onPick({ speed })));
  if (view.chips.sites.length) pickers.append(chipRow(view.chips.sites, view.site, site => onPick({ speed: view.speed, site })));
  if (pickers.childElementCount) line.append(pickers);

  head.append(line);
  section.append(head);

  const chart = card('wide', view.title);
  const top = el('div', 'chart-head');
  top.append(el('span', 'now', String(view.now)));
  if (view.delta) top.append(el('span', 'delta ' + view.delta.cls, view.delta.text));
  chart.append(top);
  section.append(chart);

  chart.append(ratingChart(view.points, (chart.clientWidth || 1000) - 38));
}
