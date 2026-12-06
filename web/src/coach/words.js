const games = n => n === 1 ? 'game' : 'games';


export const words = {

  page: {
    title: 'Rukh',
    brand: 'Rukh',
    board: 'Board',
    coach: 'Coach',
    tabs: { today: 'Today', progress: 'Progress', games: 'Games' },
  },


  speeds: {
    bullet: 'Bullet',
    blitz: 'Blitz',
    rapid: 'Rapid',
    classical: 'Classical',
    daily: 'Daily',
  },

  sites: {
    lichess: 'Lichess',
    'chess.com': 'chess.com',
  },

  days: ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'],

  months: ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'],

  monthNames: ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'],

  day: (weekday, date, month) => `${weekday} ${date} ${month}`,

  dot: ' · ',

  unknownName: '?',


  today: {
    coach: 'Coach',
    empty: "Bring your games in and I'll start reading them.",
    emptyHow: 'Paste them from Lichess or chess.com, or drop the file they give you.',
    gamesIn: (n, day) => `${n} ${games(n)} in. The newest is from ${day}.`,
    gamesInNoDay: n => `${n} ${games(n)} in.`,
    newToday: n => `${n} new today.`,

    rating: speed => `${speed} rating`,
    up: n => `▲ ${n} this month`,
    down: n => `▼ ${n} this month`,
    same: 'Same as a month ago',

    thisWeek: 'This week',
    weekLine: (w, l, d) => `${w} won, ${l} lost` + (d ? `, ${d} drawn` : ''),
    noGamesThisWeek: 'No games yet this week.',
    square: { won: 'W', lost: 'L', drawn: 'D' },

    lastGames: 'Your last games',
    ended: (outcome, how) => how ? `${outcome} ${how}` : outcome,
  },


  outcomes: { won: 'Won', lost: 'Lost', drawn: 'Drawn' },

  how: {
    checkmate: 'by checkmate',
    flag: 'on time',
    resign: 'by resignation',
    stalemate: 'by stalemate',
    repetition: 'by repetition',
    fifty_move: 'by the fifty-move rule',
    insufficient: 'by insufficient material',
    agreed: 'by agreement',
    abandoned: 'abandoned',
  },


  progress: {
    up: (speed, n, month) => `${speed} is up ${n} since ${month}.`,
    down: (speed, n, month) => `${speed} is down ${n} since ${month}.`,
    same: (speed, month) => `${speed} is where it was in ${month}.`,
    best: n => `best ${n}`,
    empty: 'Nothing to show yet.',
    emptyHow: 'Import your games and your progress starts here.',
    noSide: 'Tell me which player is you, and your rating shows up here.',
  },


  games: {
    summary: (n, from) => `${n} ${games(n)} from ${from}.`,
    from: {
      lichess: 'Lichess',
      'chess.com': 'chess.com',
      both: 'Lichess and chess.com',
      text: 'text',
    },
    importGames: 'Import games',
    columns: { date: 'Date', site: 'Site', opponent: 'Opponent', time: 'Time', result: 'Result', accuracy: 'Accuracy', grade: 'Grade' },
    accuracy: n => String(Math.round(n)),
    versus: (white, black) => `${white} – ${black}`,
    score: result => String(result).replace(/1\/2/g, '½').replace('-', '–'),
    more: 'More',
    time: (base, inc) => `${base}+${inc}`,
    fractions: { 0.25: '¼', 0.5: '½', 0.75: '¾' },
  },


  import: {
    placeholder: 'Paste games here, or drop a file',
    added: n => `${n} ${games(n)} added.`,
    alreadyHere: n => `${n} already here.`,
    skipped: (n, reasons) => `${n} skipped: ${reasons}.`,
    reason: (n, word) => `${n} ${word}`,
    reasonJoin: ', ',
    reasons: {
      variant: 'variants',
      too_short: 'too short',
      too_long: 'too long',
      unreadable: 'unreadable',
      unfinished: 'unfinished',
    },
    undo: 'Undo this import',
    undone: 'Import undone.',
    whichPlayer: 'Which player are you?',
    more: 'More',
  },


  strip: {
    running: (done, total) => `Analysing your games: ${done} of ${total}.`,
    paused: (done, total) => `Analysis paused: ${done} of ${total}.`,
    pause: 'Pause',
    continue: 'Continue',
  },


  grades: {
    great: 'Great',
    good: 'Good',
    okay: 'Okay',
    tough: 'Tough',
  },


  check: {
    title: 'Check the coach',
    progress: (done, total) => `${done} of ${total} checked`,

    kinds: {
      took_bait: 'Took the bait',
      missed_sacrifice: 'Missed their sacrifice',
      missed_threat: 'Missed a threat',
      hung_piece: 'Left a piece unguarded',
      missed_tactic: 'Missed a tactic',
      missed_mate: 'Missed mate',
      endgame: 'Endgame slip',
      other: 'Other',
      bait_left: 'Left the bait alone',
      only_move: 'Found the only move',
    },

    better: move => `Better: ${move}`,
    bait: move => `The bait: ${move}`,

    verdicts: { right: 'Right', wrong: 'Wrong', unsure: 'Not sure' },

    done: 'All checked. Thank you.',

    pieces: { k: '♚', q: '♛', r: '♜', b: '♝', n: '♞', p: '♟︎' },
  },


  refusals: {
    no_games: 'No games were found in that text.',
    too_big: 'That is too big for one import (32 MB).',
    too_many_games: 'That text holds more than 50,000 games, so nothing is stored.',
    utf16_text: 'That text is UTF-16. Save it as UTF-8 and import it again.',
    no_data_folder: 'Rukh has no data folder, so games cannot be stored.',
    folder_failed: 'The data folder could not be used, so games cannot be stored.',
  },

};
