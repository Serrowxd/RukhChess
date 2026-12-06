import { words } from './words.js';

export const SPEED_ORDER = ['ultrabullet', 'bullet', 'blitz', 'rapid', 'classical', 'daily'];

export const ROWS_PER_PAGE = 50;
export const LAST_GAMES = 6;
export const NAMES_FIRST = 3;
export const NAMES_MAX = 20;
export const IMPORT_LIMIT = 32 * 1024 * 1024;

const DAY_MS = 24 * 60 * 60 * 1000;


export function gameTime(game) {
  if (game.date == null) return null;

  const day = /^(\d{4})-(\d{2})-(\d{2})$/.exec(game.date);
  if (day) return new Date(+day[1], +day[2] - 1, +day[3], 12).getTime();

  const t = Date.parse(game.date);
  return Number.isFinite(t) ? t : null;
}

export function isoDay(t) {
  const d = new Date(t);
  const pad = n => String(n).padStart(2, '0');

  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

export function dayWord(t) {
  const d = new Date(t);
  return words.day(words.days[d.getDay()], d.getDate(), words.months[d.getMonth()]);
}

function sameDay(a, b) {
  return isoDay(a) === isoDay(b);
}

function startOfWeek(now) {
  const d = new Date(now);
  const back = (d.getDay() + 6) % 7;

  return new Date(d.getFullYear(), d.getMonth(), d.getDate() - back).getTime();
}


export function outcome(game) {
  if (game.you !== 'white' && game.you !== 'black') return null;
  if (game.result === '1/2-1/2') return 'drawn';
  if (game.result === '1-0') return game.you === 'white' ? 'won' : 'lost';
  if (game.result === '0-1') return game.you === 'black' ? 'won' : 'lost';

  return null;
}

export function speedWord(speed) {
  return words.speeds[speed] || null;
}

function opponentOf(game) {
  return game.opponent || (game.you === 'white' ? game.black : game.white) || {};
}

function name(player) {
  return (player && player.name) || words.unknownName;
}

function minutes(seconds) {
  const m = seconds / 60;
  if (Number.isInteger(m)) return String(m);
  if (words.games.fractions[m]) return words.games.fractions[m];

  return String(Math.round(m * 10) / 10);
}

export function timeText(tc) {
  if (!tc) return '';
  if (tc.daily_s != null) return words.speeds.daily;
  if (tc.base_s == null) return '';

  return words.games.time(minutes(tc.base_s), tc.inc_s || 0);
}


export function gameRow(game) {
  const t = gameTime(game);
  const result = outcome(game);

  const row = {
    id: game.id,
    date: t == null ? '' : isoDay(t),
    site: words.sites[game.site] || '',
    time: timeText(game.tc),
  };

  if (result) {
    const opponent = opponentOf(game);
    const colour = game.you === 'white' ? 'w' : 'b';

    row.opponent = { known: true, colour, name: name(opponent), rating: opponent.rating ?? null };
    row.result = { known: true, outcome: result, text: words.outcomes[result] };
  } else {
    row.opponent = { known: false, text: words.games.versus(name(game.white), name(game.black)) };
    row.result = { known: false, text: words.games.score(game.result || '') };
  }

  row.accuracy = Number.isFinite(game.accuracy) ? words.games.accuracy(game.accuracy) : '';
  row.grade = words.grades[game.grade] ? { key: game.grade, text: words.grades[game.grade] } : null;

  return row;
}


export function stripView(answer) {
  if (!answer || !answer.ok) return null;

  const { done, total, paused, running } = answer.body;
  if (!Number.isFinite(done) || !Number.isFinite(total)) return null;
  if (done >= total) return null;

  if (paused) return { text: words.strip.paused(done, total), button: words.strip.continue, action: 'continue' };
  if (!running) return null;

  return { text: words.strip.running(done, total), button: words.strip.pause, action: 'pause' };
}

export function gameRows(games, shown = ROWS_PER_PAGE) {
  return {
    rows: games.slice(0, shown).map(gameRow),
    more: games.length > shown,
  };
}

export function gamesSummary(games) {
  if (!games.length) return null;

  const sites = new Set(games.map(g => g.site).filter(s => s === 'lichess' || s === 'chess.com'));
  const from = words.games.from;

  const text = sites.size === 2 ? from.both
    : sites.has('lichess') ? from.lichess
    : sites.has('chess.com') ? from['chess.com']
    : from.text;

  return words.games.summary(games.length, text);
}


export function thisWeek(games, now) {
  const start = startOfWeek(now);

  const week = games
    .map(g => ({ t: gameTime(g), result: outcome(g) }))
    .filter(g => g.result && g.t != null && g.t >= start && g.t <= now + DAY_MS)
    .sort((a, b) => a.t - b.t);

  if (!week.length) return { squares: [], line: words.today.noGamesThisWeek };

  const count = kind => week.filter(g => g.result === kind).length;

  return {
    squares: week.map(g => ({ kind: g.result, text: words.today.square[g.result] })),
    line: words.today.weekLine(count('won'), count('lost'), count('drawn')),
  };
}

export function lastGames(games, n = LAST_GAMES) {
  return games
    .filter(g => outcome(g))
    .slice(0, n)
    .map(g => {
      const result = outcome(g);
      const t = gameTime(g);
      const opponent = opponentOf(g);
      const when = [t == null ? null : dayWord(t), speedWord(g.speed)].filter(Boolean).join(words.dot);

      return {
        id: g.id,
        outcome: result,
        square: words.today.square[result],
        ended: words.today.ended(words.outcomes[result], words.how[g.reason] || ''),
        opponent: name(opponent),
        rating: opponent.rating ?? null,
        when,
      };
    });
}


export function siteKey(game) {
  return game.site || 'text';
}

function rated(game) {
  return outcome(game) && Number.isFinite(game.you_rating) && speedWord(game.speed) && gameTime(game) != null;
}

export function ratingSeries(games, site, speed) {
  return games
    .filter(g => rated(g) && siteKey(g) === site && g.speed === speed)
    .map(g => ({ t: gameTime(g), rating: g.you_rating }))
    .sort((a, b) => a.t - b.t);
}

export function monthChange(points, now) {
  if (!points.length) return null;

  const old = points.filter(p => p.t <= now - 30 * DAY_MS);
  if (!old.length) return null;

  return points.at(-1).rating - old.at(-1).rating;
}

export function deltaText(change) {
  if (change == null) return null;
  if (change > 0) return { cls: 'up', text: words.today.up(change) };
  if (change < 0) return { cls: 'down', text: words.today.down(-change) };

  return { cls: 'same', text: words.today.same };
}

function mostPlayed(counts) {
  let best = null;

  for (const speed of SPEED_ORDER) {
    const n = counts.get(speed) || 0;
    if (n && (best == null || n >= counts.get(best))) best = speed;
  }

  return best;
}

export function todaySpeed(games, now) {
  const ratedGames = games.filter(rated);
  const recent = ratedGames.filter(g => gameTime(g) >= now - 90 * DAY_MS);
  const pool = recent.length ? recent : ratedGames;

  const counts = new Map();
  for (const g of pool) counts.set(g.speed, (counts.get(g.speed) || 0) + 1);

  return mostPlayed(counts);
}

export function sitesFor(games, speed) {
  const counts = new Map();

  for (const g of games) {
    if (rated(g) && g.speed === speed) counts.set(siteKey(g), (counts.get(siteKey(g)) || 0) + 1);
  }

  return [...counts].sort((a, b) => b[1] - a[1]).map(([site]) => site);
}

export function ratingCard(games, now) {
  const speed = todaySpeed(games, now);
  if (!speed) return null;

  const latest = games.find(g => rated(g) && g.speed === speed);
  const points = ratingSeries(games, siteKey(latest), speed);

  return {
    speed,
    title: words.today.rating(speedWord(speed)),
    now: points.at(-1).rating,
    delta: deltaText(monthChange(points, now)),
    values: points.map(p => p.rating),
  };
}


export function progressState(games) {
  if (!games.length) return 'empty';
  if (!games.some(outcome)) return 'noSide';
  if (!games.some(rated)) return 'noRatings';

  return 'chart';
}

export function progressSentence(points, speed) {
  const label = speedWord(speed);
  const first = points[0];
  const month = words.monthNames[new Date(first.t).getMonth()];
  const change = points.at(-1).rating - first.rating;

  if (change > 0) return words.progress.up(label, change, month);
  if (change < 0) return words.progress.down(label, -change, month);

  return words.progress.same(label, month);
}

export function chips(games, speed) {
  const present = new Set(games.filter(rated).map(g => g.speed));
  const sites = sitesFor(games, speed);
  const named = ['lichess', 'chess.com'].filter(s => sites.includes(s));

  return {
    speeds: SPEED_ORDER.filter(s => present.has(s) && speedWord(s)).map(s => ({ key: s, label: speedWord(s) })),
    sites: named.length === 2 ? named.map(s => ({ key: s, label: words.sites[s] })) : [],
  };
}

export function progressView(games, now, pick = {}) {
  const state = progressState(games);
  if (state !== 'chart') return { state };

  const all = chips(games, null).speeds.map(c => c.key);
  const speed = all.includes(pick.speed) ? pick.speed : todaySpeed(games, now);
  const sites = sitesFor(games, speed);
  const site = sites.includes(pick.site) ? pick.site : sites[0];
  const points = ratingSeries(games, site, speed);

  return {
    state,
    speed,
    site,
    chips: chips(games, speed),
    sentence: progressSentence(points, speed),
    title: words.today.rating(speedWord(speed)),
    now: points.at(-1).rating,
    delta: deltaText(monthChange(points, now)),
    points,
  };
}


export function coachLine(games, now) {
  if (!games.length) return null;

  const times = games.map(gameTime).filter(t => t != null);
  const newest = times.length ? Math.max(...times) : null;
  const today = times.filter(t => sameDay(t, now)).length;

  const parts = [newest == null ? words.today.gamesInNoDay(games.length) : words.today.gamesIn(games.length, dayWord(newest))];
  if (today) parts.push(words.today.newToday(today));

  return parts.join(' ');
}


export function importLine(answer) {
  const rest = [];
  const already = (answer.already_here || 0) + (answer.already_here_undated || 0);
  if (already) rest.push(words.import.alreadyHere(already));

  const skipped = answer.skipped || {};
  const reasons = Object.keys(words.import.reasons)
    .filter(k => skipped[k] > 0)
    .map(k => words.import.reason(skipped[k], words.import.reasons[k]));

  const total = answer.skipped_total ?? Object.values(skipped).reduce((a, b) => a + (b || 0), 0);
  if (total) rest.push(words.import.skipped(total, reasons.join(words.import.reasonJoin)));

  return { added: words.import.added(answer.added || 0), rest: rest.join(' ') };
}

export function refusalLine(error) {
  if (!error) return null;

  return words.refusals[error.code] || error.message || null;
}

export function fileRefusal(size) {
  return size > IMPORT_LIMIT ? words.refusals.too_big : null;
}


export function namesPicker(data, showAll = false) {
  const games = data.games || [];
  const chosenLower = new Set((data.names || []).map(n => n.toLowerCase()));

  const shown = name => {
    for (const g of games) {
      for (const p of [g.white, g.black]) {
        if (p && p.name && p.name.toLowerCase() === name.toLowerCase()) return p.name;
      }
    }

    return name;
  };

  const options = (data.choose || []).filter(c => !chosenLower.has(c.name.toLowerCase())).slice(0, NAMES_MAX);
  const limit = showAll ? NAMES_MAX : NAMES_FIRST;

  return {
    chosen: (data.names || []).map(n => ({ name: shown(n), key: n })),
    options: options.slice(0, limit),
    more: options.length > limit,
  };
}


export function chartModel(points, width, height = 240) {
  const W = Math.max(280, Math.round(width));
  const H = height;
  const L = 46, R = 56, T = 22, B = 28;

  const values = points.map(p => p.rating);
  const lo = Math.floor((Math.min(...values) - 30) / 50) * 50;
  const hi = Math.ceil((Math.max(...values) + 30) / 50) * 50;

  const t0 = points[0].t;
  const t1 = points.at(-1).t;
  const x = t => t1 === t0 ? (L + W - R) / 2 : L + (t - t0) / (t1 - t0) * (W - L - R);
  const y = v => T + (1 - (v - lo) / (hi - lo)) * (H - T - B);

  const step = (hi - lo) / 50 > 6 ? Math.ceil((hi - lo) / 6 / 50) * 50 : 50;
  const grid = [];
  for (let v = lo; v <= hi; v += step) grid.push({ y: y(v), label: String(v) });

  const months = [];
  const first = new Date(t0);
  let m = new Date(first.getFullYear(), first.getMonth() + 1, 1).getTime();
  if (t1 === t0) m = t0;

  const span = Math.max(1, Math.round((t1 - t0) / (30 * DAY_MS)));
  const every = Math.max(1, Math.ceil(span / Math.max(1, Math.floor((W - L - R) / 60))));

  for (let i = 0; m <= t1; i++) {
    const d = new Date(m);
    if (i % every === 0) months.push({ x: x(m), label: words.months[d.getMonth()] });
    m = new Date(d.getFullYear(), d.getMonth() + 1, 1).getTime();
  }

  const line = points.map(p => [x(p.t), y(p.rating)]);
  const peakIndex = values.indexOf(Math.max(...values));
  const peakIsNow = values[peakIndex] === values.at(-1);

  return {
    width: W,
    height: H,
    left: L,
    right: W - R,
    bottom: y(lo),
    grid,
    months,
    line,
    peak: peakIsNow ? null : { x: line[peakIndex][0], y: line[peakIndex][1], label: words.progress.best(values[peakIndex]) },
    last: { x: line.at(-1)[0], y: line.at(-1)[1], label: String(values.at(-1)) },
  };
}

export function sparkModel(values, width = 280, height = 34) {
  const lo = Math.min(...values);
  const hi = Math.max(...values);
  const n = values.length;

  return values.map((v, i) => [n === 1 ? width : i / (n - 1) * width, height - 4 - (v - lo) / (hi - lo || 1) * (height - 8)]);
}
