//! The game's summary: accuracy by phase, counts, kinds, the grade and the main moment.

use std::collections::BTreeMap;

use serde_json::{json, Value};
use shakmaty::Position;

use crate::rules::{
    CLEAR_GAP, EQUAL_AT_PLY, EQUAL_HIGH, EQUAL_LOW, EVAL_AT_PLY, LOST, MAIN_FROM, MISTAKE,
    PHASE_MIN_MOVES, SWING, WINNING,
};

use super::good::Moment;
use super::grade::grade;
use super::openings::opening_json;
use super::phase::Phase;
use super::tags::{gap, line_gain, Mv, KINDS};
use super::view::View;
use super::winpct::{curve_cp, game_accuracy, round1, weights, Class};

fn accuracy_of(moves: &[&Mv], weights: &[f64]) -> Option<f64> {
    let pairs: Vec<(f64, f64)> = moves
        .iter()
        .map(|m| (m.acc, weights.get(m.ply).copied().unwrap_or(1.0)))
        .collect();
    game_accuracy(&pairs)
}

fn phase_accuracy(moves: &[&Mv], weights: &[f64], phase: Phase) -> Option<f64> {
    let these: Vec<&Mv> = moves.iter().copied().filter(|m| m.phase == phase).collect();
    if these.len() < PHASE_MIN_MOVES {
        return None;
    }
    accuracy_of(&these, weights)
}

fn phase_loss(moves: &[&Mv], phase: Phase) -> f64 {
    round1(
        moves
            .iter()
            .filter(|m| m.phase == phase)
            .map(|m| m.loss)
            .sum(),
    )
}

fn white_wins(view: &View) -> Vec<f64> {
    let mut last = 50.0;
    (0..view.positions.len())
        .map(|ply| {
            if let Some(w) = view.white_win(ply) {
                last = w;
            }
            last
        })
        .collect()
}

/// Her costliest mistake of 10 Win% or more; else her best good moment: bait first, by cost, then the widest only move.
fn main_moment(moves: &[&Mv], good: &[Moment]) -> Value {
    let worst = moves
        .iter()
        .filter(|m| m.loss >= MAIN_FROM && m.kind.is_some())
        .fold(None::<&&Mv>, |best, m| match best {
            Some(b) if b.loss >= m.loss => Some(b),
            _ => Some(m),
        });
    if let Some(m) = worst {
        return json!({ "ply": m.ply, "kind": m.kind, "good": false });
    }

    let rank = |g: &Moment| match g {
        Moment::BaitLeft { cost, mates, .. } => (
            1,
            if *mates {
                1000.0
            } else {
                f64::from(cost.unwrap_or(0))
            },
        ),
        Moment::OnlyMove { gap, .. } => (0, *gap),
    };
    let best = good.iter().fold(None::<&Moment>, |best, g| match best {
        Some(b) if rank(b) >= rank(g) => Some(b),
        _ => Some(g),
    });

    match best {
        Some(g) => json!({ "ply": g.ply(), "kind": g.kind(), "good": true }),
        None => Value::Null,
    }
}

fn chances(view: &View, moves: &[&Mv]) -> Value {
    let mut offered = 0;
    let mut taken = 0;
    let mut faced = 0;
    let mut met = 0;

    for ply in view.my_plies() {
        let b = &view.positions[ply];

        if let Some(searched) = view.deciding(ply) {
            let clear = gap(searched).is_some_and(|g| g >= CLEAR_GAP);
            let line = &searched.lines[0];
            let wins = line.1.mates() || line_gain(b, &line.0, view.me).is_some_and(|w| w >= SWING);
            if clear && wins {
                offered += 1;
                if searched.best() == Some(view.uci(ply)) {
                    taken += 1;
                }
            }
        }

        if let Some(threat) = super::tags::threat_json(view, ply) {
            let real = threat["mates"].as_bool().unwrap_or(false)
                || threat["wins"]
                    .as_i64()
                    .is_some_and(|w| w >= i64::from(SWING));
            if real {
                faced += 1;
                let mistaken = moves.iter().any(|m| m.ply == ply && m.loss >= MISTAKE);
                if !mistaken {
                    met += 1;
                }
            }
        }
    }

    json!({
        "tactics_offered": offered,
        "tactics_taken": taken,
        "threats_faced": faced,
        "threats_met": met,
    })
}

pub fn summary(view: &View, all: &[Mv], good: &[Moment], history: &[f64]) -> Value {
    let moves: Vec<&Mv> = all.iter().collect();
    let weights = weights(&white_wins(view));

    let acc = accuracy_of(&moves, &weights);
    let count = |class: Class| moves.iter().filter(|m| m.class == Some(class)).count();

    let mut kinds: BTreeMap<&str, usize> = KINDS.iter().map(|k| (*k, 0)).collect();
    for m in &moves {
        if let Some(kind) = m.kind {
            *kinds.entry(kind).or_insert(0) += 1;
        }
    }

    let mut good_counts: BTreeMap<&str, usize> = [("bait_left", 0), ("only_move", 0)].into();
    for g in good {
        *good_counts.entry(g.kind()).or_insert(0) += 1;
    }

    let first_blunder = moves
        .iter()
        .find(|m| m.class == Some(Class::Blunder))
        .map(|m| view.positions[m.ply].fullmoves().get());

    let my_wins: Vec<f64> = (0..view.positions.len())
        .filter_map(|p| view.my_win(p))
        .collect();

    let equal_at_20 = view
        .my_win(EQUAL_AT_PLY)
        .map(|w| (EQUAL_LOW..=EQUAL_HIGH).contains(&w));

    let eval_m12 = view.score(EVAL_AT_PLY).map(|s| {
        let cp = curve_cp(s);
        if view.positions[EVAL_AT_PLY].turn() == view.me {
            cp
        } else {
            -cp
        }
    });

    json!({
        "acc": acc.map(round1),
        "acc_open": phase_accuracy(&moves, &weights, Phase::Opening).map(round1),
        "acc_mid": phase_accuracy(&moves, &weights, Phase::Middle).map(round1),
        "acc_end": phase_accuracy(&moves, &weights, Phase::End).map(round1),
        "loss_open": phase_loss(&moves, Phase::Opening),
        "loss_mid": phase_loss(&moves, Phase::Middle),
        "loss_end": phase_loss(&moves, Phase::End),
        "inaccuracies": count(Class::Inaccuracy),
        "mistakes": count(Class::Mistake),
        "blunders": count(Class::Blunder),
        "kinds": kinds,
        "time_trouble_moves": moves.iter().filter(|m| m.time_trouble).count(),
        "first_blunder_move": first_blunder,
        "had_winning": my_wins.iter().any(|w| *w >= WINNING),
        "had_lost": my_wins.iter().any(|w| *w <= LOST),
        "equal_at_20": equal_at_20,
        "opening": opening_json(&view.positions),
        "eval_m12_cp": eval_m12,
        "chances": chances(view, &moves),
        "good": good_counts,
        "grade": acc.and_then(|a| grade(round1(a), history)).map(|g| g.as_str()),
        "main": main_moment(&moves, good),
    })
}
