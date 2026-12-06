import { test } from 'node:test';
import assert from 'node:assert/strict';
import { words } from '../src/coach/words.js';
import {
  gameRow, gameRows, gamesSummary, thisWeek, lastGames, ratingSeries, monthChange, todaySpeed, ratingCard,
  progressState, progressSentence, progressView, chips, coachLine, importLine, refusalLine, fileRefusal,
  namesPicker, chartModel, timeText, outcome, dayWord, stripView, IMPORT_LIMIT,
} from '../src/coach/model.js';

const NOW = new Date(2026, 11, 6, 15, 0).getTime();

let next = 1;

function game(over = {}) {
  const you = over.you === undefined ? 'white' : over.you;
  const white = over.white || { bot: false, name: 'Wren Halloway', rating: 1500 };
  const black = over.black || { bot: false, name: 'quill_fox', rating: 1480 };
  const opp = you === 'white' ? black : you === 'black' ? white : null;

  return {
    id: 'g' + String(next++).padStart(4, '0'),
    date: '2026-12-05',
    site: 'lichess',
    speed: 'blitz',
    tc: { base_s: 180, inc_s: 2 },
    you,
    you_rating: you ? (you === 'white' ? white.rating : black.rating) : null,
    opponent: opp ? { name: opp.name, rating: opp.rating, type: 'person' } : null,
    white,
    black,
    result: '1-0',
    reason: 'checkmate',
    plies: 40,
    batch: 'b0001',
    ...over,
  };
}

function fakeRoute(games, choose = [], names = []) {
  return { games, choose, names };
}


test('outcome reads the result from her side', () => {
  assert.equal(outcome(game({ you: 'white', result: '1-0' })), 'won');
  assert.equal(outcome(game({ you: 'black', result: '1-0' })), 'lost');
  assert.equal(outcome(game({ you: 'black', result: '0-1' })), 'won');
  assert.equal(outcome(game({ you: 'white', result: '1/2-1/2' })), 'drawn');
  assert.equal(outcome(game({ you: null })), null);
});

test('time control text', () => {
  assert.equal(timeText({ base_s: 180, inc_s: 2 }), words.games.time('3', 2));
  assert.equal(timeText({ base_s: 30, inc_s: 0 }), words.games.time(words.games.fractions[0.5], 0));
  assert.equal(timeText({ daily_s: 86400 }), words.speeds.daily);
  assert.equal(timeText(null), '');
});


test('games table: a known side shows the opponent and the outcome word', () => {
  const row = gameRow(game({ you: 'black', result: '0-1' }));

  assert.deepEqual(row.opponent, { known: true, colour: 'b', name: 'Wren Halloway', rating: 1500 });
  assert.equal(row.result.text, words.outcomes.won);
  assert.equal(row.date, '2026-12-05');
  assert.equal(row.site, words.sites.lichess);
});

test('games table: an unknown side shows both names and the plain score', () => {
  const row = gameRow(game({ you: null, result: '1/2-1/2', site: null }));

  assert.equal(row.opponent.known, false);
  assert.equal(row.opponent.text, words.games.versus('Wren Halloway', 'quill_fox'));
  assert.equal(row.result.known, false);
  assert.equal(row.result.text, words.games.score('1/2-1/2'));
  assert.equal(row.site, '');
});

test('games table: a name full of markup stays plain text', () => {
  const row = gameRow(game({ you: null, white: { bot: false, name: '<img src=x onerror=alert(1)>', rating: null } }));
  assert.ok(row.opponent.text.includes('<img src=x onerror=alert(1)>'));
});

test('games table: accuracy as a whole number and the grade word, empty when not analysed', () => {
  const row = gameRow(game({ accuracy: 71.4, grade: 'great' }));

  assert.equal(row.accuracy, '71');
  assert.deepEqual(row.grade, { key: 'great', text: words.grades.great });

  assert.equal(gameRow(game({ accuracy: 89.6, grade: 'tough' })).accuracy, '90');
  assert.equal(gameRow(game({ accuracy: 89.6, grade: 'tough' })).grade.text, words.grades.tough);

  const fresh = gameRow(game({ accuracy: null, grade: null }));
  assert.equal(fresh.accuracy, '');
  assert.equal(fresh.grade, null);

  assert.equal(gameRow(game()).accuracy, '');
  assert.equal(gameRow(game({ grade: 'brilliant' })).grade, null);
});

test('the strip: running, paused, finished, idle, and no answer', () => {
  const at = body => stripView({ ok: true, body });

  assert.deepEqual(at({ done: 37, total: 500, paused: false, running: true }),
    { text: words.strip.running(37, 500), button: words.strip.pause, action: 'pause' });

  assert.deepEqual(at({ done: 37, total: 500, paused: true, running: false }),
    { text: words.strip.paused(37, 500), button: words.strip.continue, action: 'continue' });

  assert.deepEqual(at({ done: 37, total: 500, paused: true, running: true }).action, 'continue');

  assert.equal(at({ done: 37, total: 500, paused: false, running: false }), null);
  assert.equal(at({ done: 500, total: 500, paused: false, running: true }), null);
  assert.equal(at({ done: 500, total: 500, paused: true, running: false }), null);
  assert.equal(at({ done: 0, total: 0, paused: false, running: true }), null);

  assert.equal(stripView({ ok: false, error: { code: 'http_404', message: '' } }), null);
  assert.equal(stripView(null), null);
});

test('games table shows 50 rows and says when there are more', () => {
  const many = Array.from({ length: 120 }, () => game());

  assert.equal(gameRows(many).rows.length, 50);
  assert.equal(gameRows(many).more, true);
  assert.equal(gameRows(many, 150).rows.length, 120);
  assert.equal(gameRows(many, 150).more, false);
});

test('games summary names the sites', () => {
  assert.equal(gamesSummary([]), null);
  assert.equal(gamesSummary([game(), game()]), words.games.summary(2, words.games.from.lichess));
  assert.equal(gamesSummary([game(), game({ site: 'chess.com' })]), words.games.summary(2, words.games.from.both));
  assert.equal(gamesSummary([game({ site: 'chess.com' }), game({ site: null })]), words.games.summary(2, words.games.from['chess.com']));
  assert.equal(gamesSummary([game({ site: null })]), words.games.summary(1, words.games.from.text));
});


test('this week: one square per game since Monday, oldest first', () => {
  const games = [
    game({ date: '2026-12-06', result: '1-0' }),
    game({ date: '2026-12-04', result: '0-1' }),
    game({ date: '2026-12-01', result: '1/2-1/2' }),
    game({ date: '2026-11-29', result: '1-0' }),
    game({ date: '2026-12-03', you: null }),
  ];

  const week = thisWeek(games, NOW);

  assert.deepEqual(week.squares.map(s => s.kind), ['drawn', 'lost', 'won']);
  assert.deepEqual(week.squares.map(s => s.text), [words.today.square.drawn, words.today.square.lost, words.today.square.won]);
  assert.equal(week.line, words.today.weekLine(1, 1, 1));
});

test('this week: no draws leaves the drawn part out, no games says so', () => {
  assert.equal(thisWeek([game({ date: '2026-12-02' })], NOW).line, words.today.weekLine(1, 0, 0));
  assert.ok(!words.today.weekLine(1, 0, 0).includes(words.today.weekLine(0, 0, 1).split(', ').at(-1)));

  const none = thisWeek([game({ date: '2026-11-20' })], NOW);
  assert.deepEqual(none.squares, []);
  assert.equal(none.line, words.today.noGamesThisWeek);
});


test('your last games: six rows with the result and how it ended', () => {
  const reasons = ['checkmate', 'flag', 'resign', 'stalemate', 'repetition', 'fifty_move', 'insufficient', 'agreed', 'abandoned', null];
  const games = reasons.map(reason => game({ reason, result: reason === 'stalemate' ? '1/2-1/2' : '1-0' }));
  games.splice(1, 0, game({ you: null }));

  const rows = lastGames(games);

  assert.equal(rows.length, 6);
  assert.equal(rows[0].ended, words.today.ended(words.outcomes.won, words.how.checkmate));
  assert.equal(rows[1].ended, words.today.ended(words.outcomes.won, words.how.flag));
  assert.equal(rows[3].ended, words.today.ended(words.outcomes.drawn, words.how.stalemate));
  assert.equal(rows[0].opponent, 'quill_fox');
  assert.equal(rows[0].rating, 1480);
  assert.equal(rows[0].when, dayWord(new Date(2026, 11, 5, 12).getTime()) + words.dot + words.speeds.blitz);

  const unknown = lastGames([game({ reason: null })])[0];
  assert.equal(unknown.ended, words.outcomes.won);
});


test('rating series: one site and speed, in date order, only games with her rating', () => {
  const games = [
    game({ date: '2026-12-05', you_rating: 1530 }),
    game({ date: '2026-11-01', you_rating: 1490 }),
    game({ date: '2026-11-15', you_rating: 1510, site: 'chess.com' }),
    game({ date: '2026-11-20', you_rating: 1505, speed: 'rapid' }),
    game({ date: '2026-11-10', you_rating: null }),
    game({ date: null, you_rating: 1600 }),
  ];

  assert.deepEqual(ratingSeries(games, 'lichess', 'blitz').map(p => p.rating), [1490, 1530]);
  assert.deepEqual(ratingSeries(games, 'chess.com', 'blitz').map(p => p.rating), [1510]);
  assert.deepEqual(ratingSeries(games, 'lichess', 'rapid').map(p => p.rating), [1505]);
});

test('the 30-day change is now minus the last point at least 30 days old', () => {
  const day = 24 * 3600 * 1000;
  const points = [
    { t: NOW - 60 * day, rating: 1400 },
    { t: NOW - 31 * day, rating: 1450 },
    { t: NOW - 10 * day, rating: 1470 },
    { t: NOW - 1 * day, rating: 1490 },
  ];

  assert.equal(monthChange(points, NOW), 40);
  assert.equal(monthChange(points.slice(2), NOW), null);
  assert.equal(monthChange([], NOW), null);
});

test('Today shows the speed with most games in 90 days, ties to the slower', () => {
  const games = [
    game({ speed: 'blitz', date: '2026-12-01' }),
    game({ speed: 'blitz', date: '2026-11-30' }),
    game({ speed: 'rapid', date: '2026-11-29' }),
    game({ speed: 'rapid', date: '2026-11-28' }),
    game({ speed: 'bullet', date: '2026-06-01' }),
    game({ speed: 'bullet', date: '2026-06-02' }),
    game({ speed: 'bullet', date: '2026-06-03' }),
  ];

  assert.equal(todaySpeed(games, NOW), 'rapid');
  assert.equal(todaySpeed(games.slice(0, 3), NOW), 'blitz');
  assert.equal(todaySpeed(games.slice(4), NOW), 'bullet');
  assert.equal(todaySpeed([game({ you: null })], NOW), null);
});

test('the rating card: speed, now, change, line', () => {
  const games = [
    game({ date: '2026-12-05', you_rating: 1530 }),
    game({ date: '2026-10-20', you_rating: 1500 }),
    game({ date: '2026-10-01', you_rating: 1480 }),
  ];

  const card = ratingCard(games, NOW);

  assert.equal(card.title, words.today.rating(words.speeds.blitz));
  assert.equal(card.now, 1530);
  assert.deepEqual(card.delta, { cls: 'up', text: words.today.up(30) });
  assert.deepEqual(card.values, [1480, 1500, 1530]);

  assert.deepEqual(ratingCard([game({ date: '2026-12-05', you_rating: 1450 }), game({ date: '2026-10-20', you_rating: 1500 })], NOW).delta,
    { cls: 'down', text: words.today.down(50) });
  assert.deepEqual(ratingCard([game({ date: '2026-12-05' }), game({ date: '2026-10-20' })], NOW).delta,
    { cls: 'same', text: words.today.same });
  assert.equal(ratingCard([game({ date: '2026-12-05' })], NOW).delta, null);
  assert.equal(ratingCard([game({ you: null })], NOW), null);
});


test('the Progress sentence: up, down, where it was', () => {
  const july = new Date(2026, 6, 10, 12).getTime();
  const dec = new Date(2026, 11, 5, 12).getTime();
  const month = words.monthNames[6];

  assert.equal(progressSentence([{ t: july, rating: 1400 }, { t: dec, rating: 1522 }], 'rapid'), words.progress.up(words.speeds.rapid, 122, month));
  assert.equal(progressSentence([{ t: july, rating: 1400 }, { t: dec, rating: 1350 }], 'blitz'), words.progress.down(words.speeds.blitz, 50, month));
  assert.equal(progressSentence([{ t: july, rating: 1400 }, { t: dec, rating: 1400 }], 'daily'), words.progress.same(words.speeds.daily, month));
});

test('chips: a chip per speed with games, sites only when there are two', () => {
  const one = [game({ speed: 'blitz' }), game({ speed: 'rapid' }), game({ speed: 'ultrabullet' }), game({ speed: null })];

  assert.deepEqual(chips(one, 'blitz').speeds, [{ key: 'blitz', label: words.speeds.blitz }, { key: 'rapid', label: words.speeds.rapid }]);
  assert.deepEqual(chips(one, 'blitz').sites, []);

  const two = [game(), game({ site: 'chess.com' }), game({ site: null })];
  assert.deepEqual(chips(two, 'blitz').sites, [{ key: 'lichess', label: words.sites.lichess }, { key: 'chess.com', label: words.sites['chess.com'] }]);
  assert.deepEqual(chips(two, 'rapid').sites, []);
});

test('Progress states and the picked series never mix sites', () => {
  assert.equal(progressState([]), 'empty');
  assert.equal(progressState([game({ you: null })]), 'noSide');
  assert.equal(progressState([game({ you_rating: null })]), 'noRatings');

  const games = [
    game({ date: '2026-12-05', you_rating: 1530 }),
    game({ date: '2026-12-04', you_rating: 1700, site: 'chess.com' }),
    game({ date: '2026-12-03', you_rating: 1690, site: 'chess.com' }),
  ];

  const first = progressView(games, NOW);
  assert.equal(first.site, 'chess.com');
  assert.deepEqual(first.points.map(p => p.rating), [1690, 1700]);

  const lichess = progressView(games, NOW, { speed: 'blitz', site: 'lichess' });
  assert.deepEqual(lichess.points.map(p => p.rating), [1530]);
});


test('the coach line counts games and names the newest day', () => {
  const games = [game({ date: '2026-12-06' }), game({ date: '2026-12-06' }), game({ date: '2026-11-01' })];
  const day = dayWord(new Date(2026, 11, 6, 12).getTime());

  assert.equal(coachLine(games, NOW), words.today.gamesIn(3, day) + ' ' + words.today.newToday(2));
  assert.equal(coachLine(games.slice(2), NOW), words.today.gamesIn(1, dayWord(new Date(2026, 10, 1, 12).getTime())));
  assert.equal(coachLine([], NOW), null);
});

test('a started time counts as that local day', () => {
  const started = new Date(2026, 11, 6, 9, 30).toISOString();
  assert.ok(coachLine([game({ date: started })], NOW).endsWith(words.today.newToday(1)));
});


test('the import result line from an import answer', () => {
  const answer = {
    added: 142, already_here: 2, already_here_undated: 1, batch: 'b0003', choose: [], set_up: 0, side_unknown: 0,
    skipped: { too_long: 0, too_short: 2, unfinished: 0, unreadable: 0, variant: 4 }, skipped_total: 6,
  };

  const line = importLine(answer);
  const reasons = [words.import.reason(4, words.import.reasons.variant), words.import.reason(2, words.import.reasons.too_short)].join(words.import.reasonJoin);

  assert.equal(line.added, words.import.added(142));
  assert.equal(line.rest, words.import.alreadyHere(3) + ' ' + words.import.skipped(6, reasons));

  assert.deepEqual(importLine({ added: 2, already_here: 0, skipped: {}, skipped_total: 0 }), { added: words.import.added(2), rest: '' });
});

test('refusals use the program sentences', () => {
  for (const code of Object.keys(words.refusals)) assert.equal(refusalLine({ code, message: 'x' }), words.refusals[code]);

  assert.equal(refusalLine({ code: 'second_program', message: 'Another Rukh holds the folder.' }), 'Another Rukh holds the folder.');
  assert.equal(refusalLine({ code: 'network', message: '' }), null);
});

test('a file over 32 MB is refused before it is read', () => {
  assert.equal(fileRefusal(IMPORT_LIMIT + 1), words.refusals.too_big);
  assert.equal(fileRefusal(IMPORT_LIMIT), null);
  assert.equal(fileRefusal(1000), null);
});


test('the names picker: chosen names pressed, three choices, then more', () => {
  const games = [game({ you: null, white: { bot: false, name: 'Wren Halloway', rating: null } })];
  const choose = [
    { name: 'Wren Halloway', games: 9 },
    { name: 'quill_fox', games: 5 },
    { name: 'Perrin Vole', games: 3 },
    { name: 'Ida Quill', games: 2 },
    { name: 'oswin_tack', games: 1 },
  ];

  const first = namesPicker(fakeRoute(games, choose, []));
  assert.deepEqual(first.options.map(o => o.name), ['Wren Halloway', 'quill_fox', 'Perrin Vole']);
  assert.equal(first.more, true);

  const all = namesPicker(fakeRoute(games, choose, []), true);
  assert.equal(all.options.length, 5);
  assert.equal(all.more, false);

  const chosen = namesPicker(fakeRoute(games, choose, ['wren halloway']));
  assert.deepEqual(chosen.chosen, [{ name: 'Wren Halloway', key: 'wren halloway' }]);
  assert.ok(!chosen.options.some(o => o.name === 'Wren Halloway'));
});


test('the chart model labels the best point and the last', () => {
  const points = [
    { t: new Date(2026, 6, 1).getTime(), rating: 1400 },
    { t: new Date(2026, 8, 1).getTime(), rating: 1560 },
    { t: new Date(2026, 11, 1).getTime(), rating: 1520 },
  ];

  const m = chartModel(points, 800);

  assert.equal(m.peak.label, words.progress.best(1560));
  assert.equal(m.last.label, '1520');
  assert.ok(m.months.length >= 3);
  assert.ok(m.months.every(x => words.months.includes(x.label)));
  assert.ok(m.line.every(([x, y]) => x >= m.left && x <= m.right && y >= 0 && y <= m.height));

  const single = chartModel(points.slice(0, 1), 300);
  assert.equal(single.line.length, 1);
});
