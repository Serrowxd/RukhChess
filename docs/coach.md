# The coach

Games pasted or dropped as text are stored in the coach folder, analysed while a Rukh page is open, and shown on the Coach page. There is no AI tool yet.

Two crates share the work. `crates/rukh-coach` holds the records and the rules as functions on data. It reads no file, has no clock and does not depend on `rukh-core`. `crates/rukh` reads the text with `rukh_core::pgn`, hands each game to `rukh-coach` in a neutral form (`TextGame`), and does all the file work in `src/coach/store.rs`.

## The folder

The folder is `<data dir>/coach/`. It is made by the first import whose text holds a game, or by the first names call. An undo with no coach folder answers `unknown_batch` and makes nothing.

```
coach/
  persona.md                   the steady persona, written only when missing
  soul.md                      the seed lines and an empty "## Learned", written only when missing
  profile.json                 the student, with "my_names"; written only when missing
  state.json                   {"v":1,"next_game":5,"next_batch":3}, plus "engine_nps" and "tier" after the speed test
  games/g0003.json             one imported game
  imports/b0001/part-001.pgn   the text exactly as it arrived
  imports/b0001/batch.json     what the import did, and its undo
  removed/b0001/g0001.json     the games of an undone import
  derived/keys.json            the duplicate index
  analysis/g0003.json          one game's analysis, written by the queue
  check.json                   the check's kept sample
  check.jsonl                  her verdicts, one line each
  broken/                      files set aside, never overwritten
```

`README.txt` and `meta.json` are not part of this folder.

Only a program that holds the data folder's lock writes here. With no data folder, with another Rukh holding the folder, or when the folder could not be used, every coach route refuses and nothing is written.

Every write goes through `safe.rs`. All file work runs on a blocking thread, one call at a time, and never under the hub lock. One text is received, read and stored at a time: an import waits for its turn before its body is read, so only one import body is in memory however many wait. The games of a text are let go one by one as their records are made. At stop, the program waits for a call in progress before it removes the lock.

Game files and raw texts are written once: the write refuses a path that is already taken, and the next free id is used instead. A file someone put in the way is never replaced. `persona.md` and `soul.md` are written the same way, only when the file is known to be missing.

A folder that cannot be listed, a game file that cannot be read while the key index takes it in, or a `persona.md` or `soul.md` that cannot be looked at, refuses the call with `write_failed` and nothing is written. It never counts as empty, missing or damaged, so the key index never leaves out a stored game and a person's own file is never replaced.

Most of an import's time is the safe writes: every game file is flushed to disk before it is linked in place.

## Damage and versions

Every JSON document carries `"v"`. Unknown fields are kept when the program rewrites `state.json`, `profile.json`, `batch.json`, `keys.json` or a game file.

- A `profile.json`, `state.json`, `keys.json` or `batch.json` that does not parse, or has an older version, is moved to `broken/<name>.<ms>` and a default takes its place. A `state.json` whose counters are above the highest id a file name can hold counts as not parsing.
- When `profile.json`, `state.json`, `keys.json` or a `batch.json` has a newer version than the program knows, nothing in the folder is written and the call answers `newer_version`.
- Temp files left by a stopped program are moved to `broken/` under their own names when the folder opens. Their ids are still never handed out again.
- A game file that does not parse is left alone and skipped. A game file of a newer version is never rewritten.

The next answer of any coach route names each file set aside and counts the game files that could not be read, in `notices`: `[{"code":"set_aside","message":"coach/profile.json could not be read. It was moved to coach/broken/profile.json.1795088081663."}]`. Each notice is given once. The codes are `set_aside`, `temp_files` and `unreadable_games`.

## A game file

```json
{
  "v": 1,
  "id": "g0003",
  "kind": "imported",
  "started": "2026-10-12T19:02:11Z",
  "variant": "standard",
  "start_fen": "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
  "from_position": false,
  "you": "white",
  "you_rating": 1510,
  "white": {"bot":false,"name":"Maren Holt","rating":1510},
  "black": {"bot":false,"name":"quill_fox","rating":1488},
  "opponent": {"name":"quill_fox","rating":1488,"type":"person"},
  "tc": {"base_s":180,"inc_s":2},
  "result": "0-1",
  "reason": "checkmate",
  "plies": 14,
  "source": {"batch":"b0002","raw":{"end":705,"part":"part-001.pgn","start":0},"site":"lichess","site_key":"lichess:Xq7Lm2Pa","verified":false},
  "move_key": "07fb74e3089982e521e96f486e05afe6",
  "moves": [
    {"uci":"e2e4","san":"e4","clk":180000,"ms":2000},
    {"uci":"e7e5","san":"e5","clk":180000,"ms":2000}
  ]
}
```

The list of moves is cut to two here. One field is written per line and one move per line, so a file reads back to the same bytes.

- `started` comes from `UTCDate` and `UTCTime`. Without them it is `null`, and `date` holds the `Date` tag instead when it is a real date.
- `you`, `you_rating` and `opponent` are `null` until a stored name says which side is the player's own.
- `white` and `black` keep both players, so the side can be given later.
- A name loses control, bidirectional and zero-width characters, its spaces are collapsed, and it is cut to 30 characters. Markup stays as text. A name never becomes part of a file name or a path.
- A rating is kept only when it is a plain number. `bot` is true when the title is `BOT`.
- `tc` is `{"base_s","inc_s"}`, or `{"daily_s"}` for a days-per-move game, or `null`.
- `reason` is one of `checkmate`, `resign`, `flag`, `stalemate`, `repetition`, `fifty_move`, `insufficient`, `agreed`, `abandoned`, or `null`. The `Termination` tag is matched to fixed words only, and its text is never stored. A fixed word that stands wholly inside a player's name is not read, so a name never adds a reason; a name never takes a fixed word away either, however short it is. Lichess's "Normal" is completed from the final position the reader reports: mate, stalemate, insufficient material, threefold repetition or the fifty-move rule; otherwise a decisive game is `resign` and a draw `agreed`. The result is not checked against the final position.
- `clk` is on every move that had a `%clk`. `ms` is the thinking time from that clock, the same player's clock before it and the increment, never below 0. The first move of each side counts from the base time. A days-per-move game has no `ms`. A clock is taken as written; a clock-shaped phrase in a person's comment counts as the clock.
- `source.raw` points into the batch's raw text by byte offsets.
- `variant` is `standard` or `chess960`. A set-up position whose castling rights only Chess960 castling can hold is `standard` with `from_position: true`, its `start_fen` writes those rights in Chess960 form, and its castling moves are written king-to-rook. Such a file carries `"chess960_castling": true` after `from_position`, so it says how to read its own castling moves. Every other file leaves the field out; a Chess960 game always castles king-to-rook.

Comments, side lines, glyphs and every other tag stay only in the raw text, which nothing reads.

## Keys

Every game has two keys.

- The move key is a hash of the start position, the moves, the start time (or the date) and both names without case. It decides whether a game is already here. Two exports of the same game from different sites have the same key.
- The site key is `lichess:<id>`, `chess.com:live:<n>` or `chess.com:daily:<n>`. It is taken by strict pattern from `Link`, then `Site`, then a Lichess `GameId`. Text proves nothing about where a game came from, so it is always marked unverified and never stops another game.

The hash is 128-bit FNV-1a, written out in `rukh-coach`, so it gives the same key on every build and machine. Each field goes in with its length first, and an empty field ends the moves.

`derived/keys.json` maps move keys to game ids and site keys to the games that name them. `covers_below` is the first game number it may be missing. At start the program reads every game file that is numbered from there on or is not in the index, and drops entries whose file is gone. A missing index is rebuilt from the game files.

Two games with the same moves and the same names and no date at all have the same move key, so the second counts as already here. The answer counts these under `already_here_undated`.

## An import

The text is read once, game by game. A game that is skipped is counted and dropped as soon as it is read, and a game's moves are not replayed past 600 plies. A text that would keep more than 50,000 games is refused whole and nothing is stored. A text that starts with a UTF-16 byte-order mark is refused with `utf16_text`.

Games that cannot be stored are counted by reason, each under the first that applies:

1. `variant`: not standard chess, or Chess960 that does not begin at its own start position. The whole start position is compared, not only the back ranks. Chess960 from its own start is imported, also when its start arrives with no `Variant` tag.
2. `unreadable`: a move that does not replay, a bad start position, or text cut off inside a tag, a comment or a side line.
3. `unfinished`: no result, or `*`.
4. `too_short`: fewer than 10 plies.
5. `too_long`: more than 600 plies.

Games from a set-up position are imported with `from_position: true`, also when the position has more pieces than a game can reach.

A game whose move key is stored, or which came earlier in the same text, is already here.

The raw text is kept, under a new batch, when the text holds a new game. It is also kept when nothing is new but the text holds a skipped game or a game matched without a date, since those exist nowhere else, unless an earlier batch kept the very same bytes. Otherwise nothing is written and the answer's `batch` is `null`.

The writes go in this order: the raw text, each game file, `state.json`, `keys.json`, `batch.json`. A kill at any point loses nothing. At the next start the counters are raised above every id on disk (in `games/`, `removed/`, `broken/` and `imports/`, temp files included), the key index takes in the games written after it, and the same import stores only what is missing. An id that reached the disk is never handed out again.

The text is read and stored before the route answers. Every game is replayed once, by the reader.

## Which side is yours

`profile.json` holds `my_names`. A name matches a player without case. When exactly one player matches, that side is the player's own. When neither or both match, the side stays unknown, the game is stored anyway, and the answer lists the players of such games with how many games each is in, at most 20, most games first.

Adding names fills `you`, `you_rating` and `opponent` in every stored game whose side was unknown and is now known. Removing a name clears those fields in every game whose side that name gave, then gives the side again from the names that remain. A side that a remaining name still matches is never changed.

## Undo

Undo moves every game file whose `source.batch` is that batch to `removed/<batch>/`, takes them out of the key index and records the time and the ids now in `removed/<batch>/` in `batch.json`. The raw text stays. Nothing is deleted. A second undo of the same batch moves nothing. An undo that stopped part way finishes when asked again.

After an undo, importing the same text stores the games again under new ids. The moved copies stay in `removed/`.

## Routes

The three that write are POST, behind the Host and Origin guard, and need the header `X-Rukh: 1` and one `Content-Type`, each exactly once.

| Route | Content type | Body limit | Body |
| --- | --- | --- | --- |
| `/api/coach/import/text` | `text/plain`, `application/x-chess-pgn`, `application/vnd.chess-pgn` or `application/octet-stream` | 32 MiB | the text's bytes, as they are |
| `/api/coach/names` | `application/json` | 64 KiB | `{"names":["Maren Holt"]}` to add, `{"remove":["Maren Holt"]}` to take out, or both; 1 to 100 names in each list |
| `/api/coach/import/undo` | `application/json` | 64 KiB | `{"batch":"b0001"}` |

The checks run in this order: guard, header, content type, declared length, whether the coach may write. Only then is the body read, an import's after it has its turn, and a body without a declared length is cut at the limit.

A body refused by these checks or cut at the limit is answered at once, and the rest of it is read and thrown away in the background, up to 64 MiB and with pauses of at most 5 seconds. Closing a connection with unread bytes resets it, and a reset can throw away the answer before the client reads it. A body over the limit with a declared length always gets its 413. A body sent without one (chunked) gets it up to about 96 MiB, the 32 MiB read and the 64 MiB thrown away; past that the connection may be reset before the answer is read.

A body that pauses for more than 30 seconds, or takes more than 5 minutes in all, while it is read is refused with `broken_body`, and the rest of it is thrown away as above. So no client keeps an import's turn for more than 5 minutes.

Answers:

```
import  200 {"added":2,"already_here":0,"already_here_undated":0,"batch":"b0001","choose":[{"games":2,"name":"Maren Holt"},{"games":2,"name":"quill_fox"}],"set_up":0,"side_unknown":2,"skipped":{"too_long":0,"too_short":1,"unfinished":0,"unreadable":0,"variant":1},"skipped_total":2}
names   200 {"cleared_side":0,"given_side":2,"names":["maren holt"]}
undo    200 {"already_undone":false,"batch":"b0001","moved":2}
```

`GET /api/coach/games` lists the stored games. It is behind the same guard and needs `X-Rukh: 1` exactly once; it has no content type and no body.

```
games   200 {"choose":[],"games":[{"batch":"b0001","black":{"bot":false,"name":"quill_fox","rating":1488},"date":"2026-10-12T19:02:11Z","id":"g0003","opponent":{"name":"quill_fox","rating":1488,"type":"person"},"plies":14,"reason":"checkmate","result":"0-1","site":"lichess","speed":"blitz","tc":{"base_s":180,"inc_s":2},"white":{"bot":false,"name":"Maren Holt","rating":1510},"you":"white","you_rating":1510}],"names":["Maren Holt"]}
```

- Every game in `games/`, newest first by `started`, or the `date` field when there is no start time, then the higher id. Games with neither come last. Removed games are not listed. A file that is not a game is passed over.
- `date` is `started`, else the `date` field, else `null`. `site` is `lichess`, `chess.com` or `null`. `batch` is the import that stored the game.
- `speed` comes from `tc`: the estimated time is the base plus 40 times the increment. Under 30 seconds is `ultrabullet`, under 180 `bullet`, under 480 `blitz`, under 1,500 `rapid`, and anything longer `classical`. A days-per-move game is `daily`, and a game with no `tc` has `null`. The rule is `speed_of` in `rukh-coach`.
- `you`, `you_rating`, `opponent`, `white`, `black`, `tc`, `result`, `reason` and `plies` are as the game file has them.
- `choose` is the list an import answers with, taken over every stored game whose side is unknown. `names` is `my_names`.
- With no coach folder the answer is `{"games":[],"choose":[],"names":[]}` and nothing is made. Opening the folder works as for the other routes, so the first answer may carry `notices` and may write a missing default.

Any of them may carry `notices`. Refusals are `{"error":{"code":...,"message":...}}`, the shape the socket uses:

| Status | Code | When |
| --- | --- | --- |
| 403 | `no_rukh_header` | the header is missing, repeated or not `1` |
| 415 | `wrong_content_type` | another content type, or more than one |
| 413 | `too_big` | over the limit: "That is too big for one import (32 MB)." or "That is more than 64 KB." |
| 413 | `too_many_games` | the text would keep more than 50,000 games |
| 400 | `broken_body` | the body did not arrive whole |
| 422 | `utf16_text` | the text is UTF-16 |
| 503 | `no_data_folder`, `second_program`, `folder_failed`, `stopping` | the coach reads and writes nothing in this program |
| 409 | `newer_version` | a file in the folder was written by a newer Rukh |
| 422 | `no_games` | the text holds no game; nothing is written |
| 404 | `unknown_batch` | no such batch |
| 404 | `unknown_moment` | a verdict for a moment not in the check's sample |
| 400 | `bad_input` | a JSON body of the wrong shape, or no visible name |
| 500 | `write_failed` | a write failed; an import also returns what it stored under `stored` |
| 500 | `stopped` | the work stopped with an error; what was written before it is kept |

A refusal by the Host and Origin guard is the guard's own plain-text 403.

## Engine host

The program has no engine of its own. Every open Rukh page connects to `/api/coach/engine`, and the program sends engine jobs to one of them. The socket is behind the same Host and Origin guard as `/api/ws`, with the same size limits: a message over 64 KiB is ignored, and one over 1 MiB closes the socket with code 1009. A page that sends more than 100 messages in 5 seconds is closed with code 1008. Any other message that does not read is ignored.

The messages are JSON text frames, one object each, as section 5.1 of the design lists them:

```
page     {"t":"hello","page":"coach","visible":true,"tz_offset_min":-360,"engine":"Stockfish 19 lite single","hash_mb":32}
program  {"t":"ping","n":17}
page     {"t":"pong","n":17,"visible":true,"idle_ms":4200}
program  {"t":"job","id":412,"fen":"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1","moves":["e2e4","e7e5"],"chess960":false,"multipv":3,"nodes":100000}
program  {"t":"job","id":414,"fen":"...","moves":[],"chess960":false,"multipv":2,"depth":3,"searchmoves":["d2d4","b1c3"]}
page     {"t":"result","id":412,"nodes":100213,"depth":14,"ms":180,"lines":[{"pv":["g1f3","b8c6"],"cp":28},{"pv":["f1c4"],"mate":-3}]}
program  {"t":"cancel","id":413}
page     {"t":"failed","id":413,"why":"illegal move"}
program  {"t":"bench"}
page     {"t":"benched","nps":610000}
```

A job has exactly one of `nodes` and `depth`, and `searchmoves` only when it has some. A line has exactly one of `cp` and `mate`; a result with any other line is ignored. The `id` a page sees is new each time a job is sent, so a late answer to a cancelled or timed-out job is never taken for the next one.

- **Checks.** Before a job is queued, the position is loaded with `rukh-core` in the job's variant and every move, then every search move, must be one the move generator writes in that form. So a SAN move, an uppercase move, a promotion without its piece or the other castling form (`e1h1` in standard chess, `e1g1` in Chess960) fails the job at once, and no page sees it.
- **Which page.** Only a page that has said hello is used. A visible page comes before a hidden one, then the smallest `idle_ms` from its last pong, then the page that connected first. One job is in flight at a time.
- **Queue.** A higher priority runs first; equal priorities run in the order they came. A job taken back from a page goes ahead of the others of its priority.
- **Liveness.** The program pings every page every 5 seconds from its own timer. A page whose last two pings went unanswered, or whose socket closes, is dropped; its job in flight goes back to the queue and the next page takes it.
- **Timeout.** A job may take 10 seconds plus 4 × nodes ÷ the stored speed. Before a speed is known, 100,000 nodes a second is assumed. A depth job gets the 10 seconds. A job that times out is cancelled and queued again; the third time it fails.
- **Speed test.** When the first page says hello, the program reads the speed from `state.json`. If none is there, the best page is sent `bench`, and nothing else is sent until it answers or 15 seconds pass. A page that does not answer in time is not asked again. On `benched` the program stores `engine_nps` and `tier`: the largest of 100,000, 200,000 and 400,000 with 101 × tier ÷ nps under 60 seconds. Once a speed is known the test is never sent again. The write goes through the store, on a blocking thread, never under the hub lock, and keeps every other field of `state.json`. A damaged `engine_nps` or `tier` is passed over and the test runs again.
- **No coach folder.** With no coach folder, or no data folder, the speed is kept in memory only and nothing is written or made. The next start runs the test again.

Callers in the program use the `Search` trait in `src/coach/engine.rs`: `submit` a job with a priority and get a ticket whose `answer` is the result or why it failed; `cancel` by the ticket's id; `tier` once it is known.

## An analysis file

`coach/analysis/gNNNN.json` is made by `rukh_coach::analysis` from the game's moves and the engine's searches. Everything in it except `v`, `game`, `game_fnv` and `stamp` comes from `analyse(inputs, history)`, which gives the same bytes for the same inputs.

```json
{
  "complete": true,
  "positions": [
    {"ply":0,"cp":28,"best":"e2e4","pv":["e2e4","e7e5"],"cp2":25,"depth":14,
     "scan":{"depth":14,"nodes":100213,"lines":[{"pv":["e2e4","e7e5"],"cp":28},{"pv":["d2d4"],"cp":25}]}},
    {"ply":26,"cp":35,"best":"d4d5","pv":["d4d5","c6e7"],"cp2":10,"depth":15,"verified":true,
     "scan":{"…":"…"},"confirm":{"…":"…"},"threat":{"move":"b7b5","wins":0,"search":{"…":"…"}}},
    {"ply":61,"end":"checkmate"}
  ],
  "moves": [
    {"ply":26,"win_before":53.2,"win_after":24.2,"loss":29.0,"acc":26.0,"class":"blunder",
     "kind":"hung_piece","time_trouble":false,"phase":"middle","legal":31,"accept":["d4d5"],"strict":false,
     "detail":{"after":"quiet","piece":"N","square":"a4","reply":"b7b5","see":3,"pending_before":false,"how":"moved_into_attack"}}
  ],
  "good": [
    {"ply":30,"kind":"bait_left","move":"g1h1","bait":"d1d5","cost":4,"mates":false},
    {"ply":44,"kind":"only_move","move":"f3e5","gap":31.2}
  ],
  "summary": {
    "acc": 68.4, "acc_open": 84.0, "acc_mid": 66.2, "acc_end": null,
    "loss_open": 6.1, "loss_mid": 71.5, "loss_end": 0.0,
    "inaccuracies": 4, "mistakes": 2, "blunders": 3,
    "kinds": {"missed_mate":0,"took_bait":1,"missed_sacrifice":0,"missed_threat":1,"hung_piece":2,"missed_tactic":1,"endgame":0,"other":0},
    "good": {"bait_left":1,"only_move":1},
    "time_trouble_moves": 0, "first_blunder_move": 14,
    "had_winning": false, "had_lost": true, "equal_at_20": true,
    "opening": {"eco":"C50","name":"Italian Game: Giuoco Pianissimo","family":"Italian Game","matched_ply":9},
    "eval_m12_cp": 40,
    "chances": {"tactics_offered":3,"tactics_taken":1,"threats_faced":4,"threats_met":2},
    "grade": "okay",
    "main": {"ply":26,"kind":"hung_piece","good":false}
  }
}
```

- **Plies count from 0.** `ply` n is the game's move n, played from `positions[n]`, the position after n moves. `fen_before(game, n)` gives that position.
- **Positions.** One per position, the start included. `cp` or `mate`, `best`, `pv` (six plies) and `cp2` or `mate2` are from White's side and come from the confirming search when there is one, else the scan. `scan`, `confirm`, `threat.search` and `bait.search` keep every search whole, with scores from the side to move as the engine gave them, so `stored(file)` gives them back and `analyse` can work the rest out again with no engine. A finished position has only `end` and is never searched.
- **Moves.** Her moves that lost any Win%, or carry a class. Win%, loss, accuracy and the classes (5, 10 and 15, and the mate rules) are Lichess's published maths. `kind` is set on a loss of 10 or more; `detail` says what the kind rests on. `accept` is the lines within 5 Win% of the best; `strict` is true when a confirmed best move is 20 Win% ahead of the second.
- **Kinds,** first match wins: `missed_mate`, `took_bait`, `missed_sacrifice`, `missed_threat`, `hung_piece`, `missed_tactic`, `endgame`, `other`. A line is followed for 6 plies from her move; where the engine's line goes on past that, the better of its last two plies is counted, so a half-done exchange is not a loss.
  - `took_bait`: her move captured, the count right after it says she gained, and the line leaves her 2 or more points below where she was before it, or mates her.
  - `missed_sacrifice`: the reply gives material away by the exchange count (below 0), and the line still leaves her 2 or more points down, or mates her.
  - `missed_threat`, `hung_piece`, `missed_tactic` and `missed_mate` are section 5.6 of the design.
- **Time trouble** is a flag on a mistake made with her clock under 30 seconds or 5% of the base, whichever is more. It needs clocks and a base time, and a base under 3 minutes is taken as bullet and never flagged.
- **Good moments.** `bait_left`: before her move a capture looked like a gain by the exchange count, it was not the engine's best move, she did not play it, her move lost under 5 Win%, and the capture searched alone costs her 2 or more points within 6 plies, or mates her. At most 3 such captures are searched a game, the most tempting first. `only_move`: her move was the best, 20 Win% ahead of the second line, with at least 2 legal moves, and not a capture on the square the other side has just captured on.
- **Accuracy** is Lichess's per-game method: Win%-spread weights over a sliding window, the mean of the weighted and harmonic means. A move at 0 counts as 1 in the harmonic mean. A phase with fewer than 3 of her moves has no accuracy.
- **Grade** compares the accuracy with the mean of her last 50 analysed games: `great` 8 or more above, `good` 2 or more, `okay` down to 6 below, `tough` under that. Before 10 games the fixed bands are used: 85, 75 and 60.
- **Main moment**: the costliest mistake of 10 Win% or more, the first on a tie; with none, the bait left with the highest cost, then the only move with the widest gap.
- **Incomplete.** A position with no search leaves the moves around it out and `complete` false.

Every threshold is a named constant in `crates/rukh-coach/src/rules.rs`. The grade bands are in `crates/rukh-coach/data/grading.json`; a test fails if it does not read or its bands are out of order. The opening names come from `crates/rukh-coach/data/openings/`, walked back from ply 30. The stamp names the rule versions, the grading file's version and a hash of its text, a hash of `rules.rs`, the opening list and the search sizes, so any change marks the files stale. `needs_engine(stamp, tier)` says whether only new searches can fix it; when it is false, `analyse` on `stored(file)` is enough.

## The analysis queue

While a Rukh page hosts the engine, the program analyses her games one at a time, newest first, in the order of the games list. The queue is on disk: a game is in it when its side is known and it has no fresh analysis file. A game whose side is unknown has nothing to judge, so it is passed over and does not hold the queue.

A file is fresh when its `v` is 1, `complete` is true, `game_fnv` matches the game file's bytes now, and `is_stale(stamp, tier)` from `rukh-coach` is false. So a change to a rule, a threshold file, the tier or the game file puts the game back in the queue, and its file is written again.

- **The searches.** Scan probes at 100,000 nodes, then confirm probes at the tier, then threat and bait probes at half the tier, all made by `rukh_coach::analysis` and sent through `Search::submit` at low priority. The tier is the engine host's; until it is known, 200,000.
- **The file.** `analyse(inputs, history)` gets her last 50 analysed games' `summary.acc`, newest first, this game left out. The program adds `v`, `game`, `game_fnv` (64-bit FNV-1a of the game file's bytes, as 16 hex digits) and `stamp`, and writes `coach/analysis/gNNNN.json` through `safe.rs`, on a blocking thread, never under the hub lock. If the game file changed during the searches, nothing is written and the game is looked at again.
- **When it fails.** A job that times out three times, fails on the page or is refused leaves the game without a file, or with an incomplete one, and the queue moves on. The game is tried again when a page next connects.
- **Pause.** `analysis_paused` in `state.json`, with every other field kept, so a paused queue stays paused across a restart. Pausing cancels the jobs in flight; their game is started again from the beginning on continue.
- **When it looks.** Nothing is read or written until a page has said hello. It looks at the folder again after each game, after an import, an undo or a names call, when the tier changes, and once a minute.
- **No coach folder.** Nothing is analysed and nothing is made.

## Analysis routes

All are behind the Host and Origin guard and need `X-Rukh: 1` exactly once. The two POSTs take no body and no content type. A pause or continue with no coach folder makes the folder, as a names call does.

```
GET  /api/coach/analysis           200 {"done":37,"total":500,"paused":false,"running":true}
POST /api/coach/analysis/pause     200 {"paused":true}
POST /api/coach/analysis/continue  200 {"paused":false}
```

`total` counts her games whose side is known, `done` those with a fresh file. `running` is true while a page hosts the engine, the queue is not paused and a game waits. With no coach folder the answer is `{"done":0,"total":0,"paused":false,"running":false}` and nothing is made.

`GET /api/coach/games` adds three fields to each row, read from a fresh analysis file, else `null`:

```
"accuracy": 71.4, "grade": "great", "main": {"ply": 37, "kind": "took_bait", "good": false}
```

`accuracy` is `summary.acc`, `grade` is `summary.grade`, and `main` is `summary.main` with its kind looked up in `moves` or `good` when the main moment does not carry it.

## The check

Her check of the labels, at `GET` and `POST /api/coach/check`, with the same header rule. The POST takes `application/json`, up to 64 KiB.

```
GET  /api/coach/check  200 {"moments":[{"id":"g0012@36","game":"g0012","ply":36,"fen":"...","move":"Nxe4","uci":"f6e4","kind":"took_bait","good":false,"better":"d6","bait":null,"you":"black","verdict":null}],"done":12,"total":70}
POST /api/coach/check  {"id":"g0012@36","verdict":"right"}  ->  200 {"done":13,"total":70}
```

- **The sample** is chosen once and kept in `coach/check.json`, so it does not change under her. It is chosen at the first `GET` when no game is waiting for analysis, or earlier if her newest 50 analysed games already hold 50 mistakes and 20 good moments. Before that the answer is empty and nothing is written.
- **Mistakes:** the moves of class `mistake` or `blunder` in her newest 50 analysed games, up to 50, one from each kind in turn (`missed_mate`, `took_bait`, `missed_sacrifice`, `missed_threat`, `hung_piece`, `missed_tactic`, `endgame`, `other`), worst loss first within a kind, then the newer game. **Good moments:** up to 20, one from each kind in turn (`bait_left`, `only_move`), newer game first.
- `ply` counts moves from 0, as the analysis file does. `fen` is the position before her move. `move`, `better` and `bait` are SAN, written by `rukh-core`; `better` is the position's best move for a mistake, `bait` the capture she left alone.
- **Verdicts** are `right`, `wrong` or `unsure`, one line each, appended to `coach/check.jsonl` with the time. A later verdict on the same moment replaces the earlier one in the answer; every line stays in the file. `done` counts the moments with a verdict.
- A verdict for a moment not in the sample, or before a sample is chosen, is refused with 404 `unknown_moment`; any other verdict with 400 `bad_input`.

## The page

The Coach page is served at `/coach/`, from `web/coach/index.html` and `web/src/coach/`. The board shows its Coach link only when the program serves it. The page has three tabs: Today, Progress and Games. Talk comes with the AI tools.

Every word the page shows is in `web/src/coach/words.js`, grouped by tab. A fork that wants its coach to speak differently changes that file and nothing else.

## Changing the coach

What the coach is lives in files, so a fork can make its own:

- `web/src/coach/words.js`: every word the Coach page and the check page show.
- `crates/rukh-coach/data/grading.json`: the grade bands, the fixed bands for the first games, and how many games the average covers.
- `crates/rukh-coach/src/rules.rs`: every threshold the analysis uses: the Win% steps for an inaccuracy, a mistake and a blunder, how far a line is followed, the size of a gain or a loss, how many bait checks a game gets, the search sizes.
- `crates/rukh-coach/data/openings/`: the opening names.
- `persona.md` and `soul.md` in the coach folder: the coach's voice, for when an AI is connected.

A change to `grading.json` or `rules.rs` marks every analysis file stale, and the files are worked out again; most need no new searches.
