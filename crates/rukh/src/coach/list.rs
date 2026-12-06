//! One row of `GET /api/coach/games` from a stored game file, and their order.

use std::cmp::Reverse;

use rukh_coach::analysis::grade::grade;
use rukh_coach::batch::{game_number, PlayerCount, Players};
use rukh_coach::game::TimeControl;
use rukh_coach::speed::{speed_of, Speed};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const SITES: [&str; 2] = ["lichess", "chess.com"];

/// The fields a row needs; the moves are passed over unread.
#[derive(Deserialize)]
struct Stored {
    #[serde(default)]
    started: Value,
    #[serde(default)]
    date: Value,
    #[serde(default)]
    you: Value,
    #[serde(default)]
    you_rating: Value,
    #[serde(default)]
    white: Value,
    #[serde(default)]
    black: Value,
    #[serde(default)]
    opponent: Value,
    #[serde(default)]
    tc: Value,
    #[serde(default)]
    result: Value,
    #[serde(default)]
    reason: Value,
    #[serde(default)]
    plies: Value,
    #[serde(default)]
    source: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    pub id: String,
    pub date: Option<String>,
    pub site: Option<String>,
    pub speed: Option<Speed>,
    pub tc: Value,
    pub you: Option<String>,
    pub you_rating: Value,
    pub opponent: Value,
    pub white: Value,
    pub black: Value,
    pub result: Value,
    pub reason: Value,
    pub plies: Value,
    pub batch: Option<String>,
    pub accuracy: Option<f64>,
    pub grade: Option<String>,
    pub main: Value,
    /// A complete analysis file that is not stale.
    #[serde(skip)]
    pub analysed: bool,
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string)
}

fn object_or_null(value: Value) -> Value {
    if value.is_object() {
        value
    } else {
        Value::Null
    }
}

/// The row of a game file's bytes; `None` when the file is not a game object.
pub fn row(id: &str, bytes: &[u8]) -> Option<Row> {
    let stored: Stored = serde_json::from_slice(bytes).ok()?;

    let date = text(&stored.started).or_else(|| text(&stored.date));

    let site = stored
        .source
        .get("site")
        .and_then(Value::as_str)
        .filter(|site| SITES.contains(site))
        .map(str::to_string);

    let batch = stored.source.get("batch").and_then(text);

    let tc = object_or_null(stored.tc);
    let speed = serde_json::from_value::<TimeControl>(tc.clone())
        .ok()
        .and_then(|tc| speed_of(Some(&tc)));

    let you = text(&stored.you).filter(|side| side == "white" || side == "black");

    Some(Row {
        id: id.to_string(),
        date,
        site,
        speed,
        tc,
        you,
        you_rating: stored.you_rating,
        opponent: object_or_null(stored.opponent),
        white: object_or_null(stored.white),
        black: object_or_null(stored.black),
        result: stored.result,
        reason: stored.reason,
        plies: stored.plies,
        batch,
        accuracy: None,
        grade: None,
        main: Value::Null,
        analysed: false,
    })
}

/// Each analysed game graded against the analysed games played before it.
pub fn regrade(rows: &mut [Row]) {
    let accuracies: Vec<Option<f64>> = rows
        .iter()
        .map(|row| if row.analysed { row.accuracy } else { None })
        .collect();

    for (at, row) in rows.iter_mut().enumerate() {
        let Some(accuracy) = accuracies[at] else {
            continue;
        };

        let before: Vec<f64> = accuracies[at + 1..].iter().flatten().copied().collect();
        row.grade = grade(accuracy, &before).map(|g| g.as_str().to_string());
    }
}

/// Newest first by the start time or the date, then the higher id; undated games last.
pub fn newest_first(rows: &mut [Row]) {
    let key = |row: &Row| (row.date.clone(), game_number(&row.id).unwrap_or(0));
    rows.sort_by_cached_key(|row| Reverse(key(row)));
}

fn name_of(player: &Value) -> Option<&str> {
    player.get("name").and_then(Value::as_str)
}

/// The players of the games whose side is not known, as an import offers them.
pub fn choose(rows: &[Row]) -> Vec<PlayerCount> {
    let mut players = Players::default();

    for row in rows.iter().filter(|row| row.you.is_none()) {
        players.count(name_of(&row.white), name_of(&row.black));
    }

    players.choices()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn analysed(id: &str, accuracy: f64) -> Row {
        let mut row = row(id, b"{}").expect("a row");
        row.analysed = true;
        row.accuracy = Some(accuracy);
        row
    }

    #[test]
    fn each_game_is_graded_against_the_games_played_before_it() {
        let mut rows: Vec<Row> = (0..12)
            .map(|n| analysed(&format!("g{:04}", 12 - n), if n == 0 { 86.0 } else { 99.0 }))
            .collect();

        regrade(&mut rows);

        assert_eq!(rows[0].grade.as_deref(), Some("tough"));
        assert_eq!(rows[11].grade.as_deref(), Some("great"));
        assert_eq!(rows[1].grade.as_deref(), Some("okay"));
    }
}
