//! Her check: a fixed sample of mistakes and good moments from her newest analysed games, and her verdicts.

use std::collections::{BTreeMap, BTreeSet};

use rukh_coach::game::{GameRecord, Side};
use rukh_coach::text::Variant as TextVariant;
use rukh_core::{Game, Variant};
use serde_json::{json, Value};

use super::analysis::{Status, HISTORY};
use super::store::{Failure, Store};

pub const MISTAKES: usize = 50;

pub const GOOD_MOMENTS: usize = 20;

pub const VERDICTS: [&str; 3] = ["right", "wrong", "unsure"];

/// The design's order of the kinds; a kind not listed comes after them.
const MISTAKE_KINDS: [&str; 8] = [
    "missed_mate",
    "took_bait",
    "missed_sacrifice",
    "missed_threat",
    "hung_piece",
    "missed_tactic",
    "endgame",
    "other",
];

const GOOD_KINDS: [&str; 2] = ["bait_left", "only_move"];

const MISTAKE_CLASSES: [&str; 2] = ["mistake", "blunder"];

struct Candidate {
    kind: String,
    loss: f64,
    /// 0 for her newest analysed game.
    age: usize,
    ply: u64,
    moment: Value,
}

/// A board at one ply of a game, so moves can be written as SAN.
struct Board {
    game: Game,
}

impl Board {
    fn before(record: &GameRecord, ply: u64) -> Option<Board> {
        let chess960 = record.variant == TextVariant::Chess960 || record.chess960_castling;
        let variant = if chess960 {
            Variant::Chess960
        } else {
            Variant::Standard
        };

        let mut game = Game::from_fen(&record.start_fen, Some(variant)).ok()?;
        let played = usize::try_from(ply).ok()?;

        for record in record.moves.iter().take(played) {
            game.play(&record.uci).ok()?;
        }
        Some(Board { game })
    }

    fn san(&self, uci: Option<&str>) -> Option<String> {
        let uci = uci?;
        self.game
            .legal_moves()
            .into_iter()
            .find(|legal| legal.uci == uci)
            .map(|legal| legal.san)
    }
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::White => "white",
        Side::Black => "black",
    }
}

fn at_ply(list: &Value, ply: u64) -> Option<&Value> {
    list.as_array()?
        .iter()
        .find(|item| item.get("ply").and_then(Value::as_u64) == Some(ply))
}

/// `ply` counts moves from 0, as the analysis file does; the board is the position before it.
fn moment(record: &GameRecord, analysis: &Value, entry: &Value, good: bool) -> Option<Candidate> {
    let you = record.you?;
    let ply = entry.get("ply").and_then(Value::as_u64)?;
    let kind = entry.get("kind").and_then(Value::as_str)?.to_string();

    let board = Board::before(record, ply)?;
    let uci = record.moves.get(usize::try_from(ply).ok()?)?.uci.clone();
    let san = board.san(Some(&uci))?;

    let better = if good {
        None
    } else {
        let best = at_ply(&analysis["positions"], ply)
            .and_then(|position| position.get("best"))
            .or_else(|| entry.get("accept").and_then(|accept| accept.get(0)))
            .and_then(Value::as_str);
        board.san(best)
    };

    let bait = if good && kind == "bait_left" {
        board.san(entry.get("bait").and_then(Value::as_str))
    } else {
        None
    };

    let id = format!("{}@{ply}", record.id);
    let moment = json!({
        "id": id, "game": record.id, "ply": ply, "fen": board.game.fen(), "move": san, "uci": uci,
        "kind": kind, "good": good, "better": better, "bait": bait, "you": side_name(you),
    });

    Some(Candidate {
        kind,
        loss: entry.get("loss").and_then(Value::as_f64).unwrap_or(0.0),
        age: 0,
        ply,
        moment,
    })
}

fn kind_rank(kind: &str, order: &[&str]) -> usize {
    order.iter().position(|k| *k == kind).unwrap_or(order.len())
}

/// One from each kind in turn, until `most` are taken or none are left.
fn round_robin(
    candidates: Vec<Candidate>,
    order: &[&str],
    most: usize,
    worst_first: bool,
) -> Vec<Value> {
    let mut by_kind: BTreeMap<(usize, String), Vec<Candidate>> = BTreeMap::new();

    for candidate in candidates {
        let key = (kind_rank(&candidate.kind, order), candidate.kind.clone());
        by_kind.entry(key).or_default().push(candidate);
    }

    for list in by_kind.values_mut() {
        list.sort_by(|a, b| {
            let loss = if worst_first {
                b.loss.total_cmp(&a.loss)
            } else {
                std::cmp::Ordering::Equal
            };
            loss.then(a.age.cmp(&b.age)).then(a.ply.cmp(&b.ply))
        });
        list.reverse();
    }

    let mut taken = Vec::new();
    while taken.len() < most {
        let mut any = false;

        for list in by_kind.values_mut() {
            if taken.len() >= most {
                break;
            }

            if let Some(candidate) = list.pop() {
                taken.push(candidate.moment);
                any = true;
            }
        }

        if !any {
            break;
        }
    }

    taken
}

/// The sample from her newest analysed games; `None` while games still wait and the pool is not full.
pub fn choose(store: &Store) -> Result<Option<Vec<Value>>, Failure> {
    let rows = store.rows(store.tier())?;
    let waiting = Status::of(&rows).waiting();

    let mut mistakes = Vec::new();
    let mut good = Vec::new();

    let analysed = rows.iter().filter(|row| row.analysed && row.you.is_some());
    for (age, row) in analysed.take(HISTORY).enumerate() {
        let Some(analysis) = store.analysis_file(&row.id) else {
            continue;
        };
        let Some(bytes) = store.game_file(&row.id)? else {
            continue;
        };
        let Ok(record) = serde_json::from_slice::<GameRecord>(&bytes) else {
            continue;
        };

        let entries = |key: &str| analysis[key].as_array().cloned().unwrap_or_default();

        for entry in entries("moves") {
            let class = entry.get("class").and_then(Value::as_str).unwrap_or("");
            if !MISTAKE_CLASSES.contains(&class) {
                continue;
            }

            if let Some(candidate) = moment(&record, &analysis, &entry, false) {
                mistakes.push(Candidate { age, ..candidate });
            }
        }

        for entry in entries("good") {
            if let Some(candidate) = moment(&record, &analysis, &entry, true) {
                good.push(Candidate { age, ..candidate });
            }
        }
    }

    let full = mistakes.len() >= MISTAKES && good.len() >= GOOD_MOMENTS;
    if waiting && !full {
        return Ok(None);
    }

    let mut sample = round_robin(mistakes, &MISTAKE_KINDS, MISTAKES, true);
    sample.extend(round_robin(good, &GOOD_KINDS, GOOD_MOMENTS, false));
    Ok(Some(sample))
}

/// The latest verdict of each moment in the sample.
pub fn latest(sample: &[Value], verdicts: &[Value]) -> BTreeMap<String, String> {
    let ids: BTreeSet<&str> = sample.iter().filter_map(|m| m["id"].as_str()).collect();
    let mut latest = BTreeMap::new();

    for line in verdicts {
        let (Some(id), Some(verdict)) = (line["id"].as_str(), line["verdict"].as_str()) else {
            continue;
        };

        if ids.contains(id) && VERDICTS.contains(&verdict) {
            latest.insert(id.to_string(), verdict.to_string());
        }
    }

    latest
}

pub fn answer(sample: &[Value], verdicts: &[Value]) -> Value {
    let latest = latest(sample, verdicts);

    let moments: Vec<Value> = sample
        .iter()
        .map(|moment| {
            let mut moment = moment.clone();
            let verdict = moment["id"].as_str().and_then(|id| latest.get(id)).cloned();
            moment["verdict"] = json!(verdict);
            moment
        })
        .collect();

    json!({"moments": moments, "done": latest.len(), "total": sample.len()})
}
