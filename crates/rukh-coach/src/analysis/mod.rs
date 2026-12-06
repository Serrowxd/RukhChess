//! Analysing a game from engine searches: scores, mistakes and their kinds, good moments, the grade.

mod board;
mod good;
pub mod grade;
pub mod openings;
pub mod phase;
mod probes;
pub mod see;
mod stored;
mod summary;
mod tags;
mod view;
pub mod winpct;

use serde_json::{json, Value};

use crate::game::Side;
use crate::rules;

pub use probes::{bait_probes, confirm_probes, scan_probes, threat_probes};
pub use stored::{searched_json, searched_of, stored, Stored};

/// A score from the side to move; exactly one of the two is set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Scored {
    pub cp: Option<i32>,
    pub mate: Option<i32>,
}

impl Scored {
    pub fn cp(cp: i32) -> Scored {
        Scored {
            cp: Some(cp),
            mate: None,
        }
    }

    pub fn mate(mate: i32) -> Scored {
        Scored {
            cp: None,
            mate: Some(mate),
        }
    }

    /// The same score from the other side; a mated side's `mate 0` becomes a mate delivered.
    pub fn flip(self) -> Scored {
        Scored {
            cp: self.cp.map(|cp| -cp),
            mate: self.mate.map(|m| if m == 0 { 1 } else { -m }),
        }
    }

    pub fn mates(self) -> bool {
        self.mate.is_some_and(|m| m > 0)
    }

    pub fn mated(self) -> bool {
        self.mate.is_some_and(|m| m <= 0)
    }
}

/// An engine search: its lines best first, each a line in UCI and its score.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Searched {
    pub lines: Vec<(Vec<String>, Scored)>,
    pub depth: u32,
    pub nodes: u64,
}

impl Searched {
    pub fn best(&self) -> Option<&str> {
        self.lines
            .first()
            .and_then(|(pv, _)| pv.first())
            .map(String::as_str)
    }

    pub fn score(&self) -> Option<Scored> {
        self.lines.first().map(|(_, s)| *s)
    }
}

/// A game as its start and its moves in UCI.
#[derive(Debug, Clone, Copy)]
pub struct Positions<'a> {
    pub start_fen: &'a str,
    pub chess960: bool,
    pub moves: &'a [String],
}

/// The position before move `ply`, counting from 0: `fen_before(game, 0)` is the start.
pub fn fen_before(game: &Positions, ply: usize) -> Result<String, String> {
    if ply > game.moves.len() {
        return Err(format!(
            "ply {ply} is past the game's {} moves",
            game.moves.len()
        ));
    }

    let short = Positions {
        moves: &game.moves[..ply],
        ..*game
    };
    let all = board::replay(&short)?;
    Ok(board::fen_of(&all[ply]))
}

/// One engine job: `fen` with `moves` played; for a threat probe `fen` is the flipped position and `moves` is empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub ply: usize,
    pub fen: String,
    pub moves: Vec<String>,
    pub multipv: u32,
    pub nodes: u64,
    pub searchmoves: Vec<String>,
}

/// Everything one analysis is made from. `scan[i]` answers `scan_probes(game, …)[i]`; the others are keyed by ply.
#[derive(Debug, Clone, Copy)]
pub struct Inputs<'a> {
    pub game: Positions<'a>,
    pub you: Side,
    /// Each move's clock after it, in milliseconds.
    pub clocks: Option<&'a [Option<u64>]>,
    pub base_s: Option<u32>,
    pub scan: &'a [Searched],
    pub confirm: &'a [(usize, Searched)],
    pub threat: &'a [(usize, Searched)],
    pub bait: &'a [(usize, Searched)],
}

/// The analysis file's body without `v`, `game`, `game_fnv` and `stamp`. Same inputs, same bytes.
pub fn analyse(inputs: &Inputs, history: &[f64]) -> Value {
    let view = match view::View::new(inputs) {
        Ok(view) => view,
        Err(why) => {
            return json!({
                "complete": false,
                "error": why,
                "positions": [],
                "moves": [],
                "good": [],
                "summary": Value::Null,
            })
        }
    };

    let moves = tags::all_moves(&view);
    let good = good::moments(&view);
    let summary = summary::summary(&view, &moves, &good, history);

    json!({
        "complete": view.complete(),
        "positions": stored::positions_json(&view),
        "moves": moves.iter().filter(|m| tags::shown(m)).map(tags::Mv::to_json).collect::<Vec<_>>(),
        "good": good.iter().map(good::Moment::to_json).collect::<Vec<_>>(),
        "summary": summary,
    })
}

fn rules_hash() -> String {
    crate::hash::fnv128_hex(include_str!("../rules.rs").as_bytes())[..8].to_string()
}

const SEARCH_KEYS: [&str; 11] = [
    "pipeline",
    "hash_mb",
    "tier_nodes",
    "scan_nodes",
    "multipv",
    "verify_nodes",
    "verify_multipv",
    "threat_nodes",
    "bait_nodes",
    "bait_checks",
    "bait_rule",
];

/// The rule and file versions and the search sizes an analysis was made with.
pub fn stamp(tier: u64) -> Value {
    json!({
        "pipeline": rules::PIPELINE,
        "hash_mb": rules::HASH_MB,
        "tier_nodes": tier,
        "scan_nodes": rules::SCAN_NODES,
        "multipv": rules::SCAN_MULTIPV,
        "verify_nodes": rules::confirm_nodes(tier),
        "verify_multipv": rules::CONFIRM_MULTIPV,
        "threat_nodes": rules::threat_nodes(tier),
        "bait_nodes": rules::bait_nodes(tier),
        "bait_checks": rules::BAIT_CHECKS,
        "bait_rule": rules::BAIT_RULE,
        "tag_rule": rules::TAG_RULE,
        "phase_rule": rules::PHASE_RULE,
        "good_rule": rules::GOOD_RULE,
        "grading": grade::grading_version(),
        "openings": rules::OPENINGS,
        "rules": rules_hash(),
    })
}

fn differs(stamp: &Value, tier: u64, keys: Option<&[&str]>) -> bool {
    let now = self::stamp(tier);
    let Value::Object(now) = now else {
        return true;
    };

    now.iter()
        .filter(|(key, _)| keys.is_none_or(|keys| keys.contains(&key.as_str())))
        .any(|(key, value)| stamp.get(key) != Some(value))
}

/// Stale when any rule, file version or search size differs; other keys in the stamp are ignored.
pub fn is_stale(stamp: &Value, tier: u64) -> bool {
    differs(stamp, tier, None)
}

/// Stale in a way only new searches can fix; otherwise `analyse` on the stored searches is enough.
pub fn needs_engine(stamp: &Value, tier: u64) -> bool {
    differs(stamp, tier, Some(&SEARCH_KEYS))
}
