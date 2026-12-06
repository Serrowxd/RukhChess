//! Opening names from the Lichess list (CC0), keyed by position.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde_json::{json, Value};
use shakmaty::fen::Epd;
use shakmaty::san::San;
use shakmaty::{Chess, EnPassantMode, Position};

use crate::rules::OPENING_PLIES;

const FILES: [&str; 5] = [
    include_str!("../../data/openings/a.tsv"),
    include_str!("../../data/openings/b.tsv"),
    include_str!("../../data/openings/c.tsv"),
    include_str!("../../data/openings/d.tsv"),
    include_str!("../../data/openings/e.tsv"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    pub eco: String,
    pub name: String,
}

impl Opening {
    pub fn family(&self) -> &str {
        self.name.split(':').next().unwrap_or(&self.name).trim()
    }
}

pub struct Book {
    pub by_position: HashMap<String, Opening>,
    pub rows: usize,
    pub unread: usize,
}

pub fn key(pos: &Chess) -> String {
    Epd::from_position(pos, EnPassantMode::Legal).to_string()
}

fn replay(pgn: &str) -> Option<Chess> {
    let mut pos = Chess::default();

    for token in pgn.split_whitespace() {
        if token.ends_with('.') || token.contains("...") {
            continue;
        }
        let san = San::from_ascii(token.trim_end_matches(['+', '#']).as_bytes()).ok()?;
        let m = san.to_move(&pos).ok()?;
        pos.play_unchecked(m);
    }

    Some(pos)
}

fn build() -> Book {
    let mut by_position = HashMap::new();
    let mut rows = 0;
    let mut unread = 0;

    for file in FILES {
        for line in file.lines().skip(1) {
            let mut cells = line.split('\t');
            let (Some(eco), Some(name), Some(pgn)) = (cells.next(), cells.next(), cells.next())
            else {
                continue;
            };
            rows += 1;

            let Some(pos) = replay(pgn) else {
                unread += 1;
                continue;
            };

            by_position.entry(key(&pos)).or_insert(Opening {
                eco: eco.to_string(),
                name: name.to_string(),
            });
        }
    }

    Book {
        by_position,
        rows,
        unread,
    }
}

pub fn book() -> &'static Book {
    static BOOK: OnceLock<Book> = OnceLock::new();
    BOOK.get_or_init(build)
}

/// The last named position at or before ply 30, walking back.
pub fn opening_of(positions: &[Chess]) -> Option<(Opening, usize)> {
    let book = book();
    let last = positions.len().saturating_sub(1).min(OPENING_PLIES);

    (1..=last).rev().find_map(|ply| {
        book.by_position
            .get(&key(&positions[ply]))
            .map(|o| (o.clone(), ply))
    })
}

pub fn opening_json(positions: &[Chess]) -> Value {
    match opening_of(positions) {
        Some((opening, ply)) => json!({
            "eco": opening.eco,
            "name": opening.name,
            "family": opening.family(),
            "matched_ply": ply,
        }),
        None => Value::Null,
    }
}
