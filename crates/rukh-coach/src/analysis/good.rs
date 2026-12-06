//! Good moments: bait she left alone, and the only move she found.

use serde_json::{json, Value};
use shakmaty::Position;

use crate::rules::{BAIT_LEFT_LOSS, CLEAR_GAP, LINE_PLIES, ONLY_MOVE_LEGAL, SWING};

use super::board::{balance, to_move, walk};
use super::see::see;
use super::tags::gap;
use super::view::View;
use super::winpct::{loss, win};
use super::Searched;

#[derive(Debug, Clone, PartialEq)]
pub enum Moment {
    BaitLeft {
        ply: usize,
        played: String,
        bait: String,
        cost: Option<i32>,
        mates: bool,
    },
    OnlyMove {
        ply: usize,
        played: String,
        gap: f64,
    },
}

impl Moment {
    pub fn ply(&self) -> usize {
        match self {
            Moment::BaitLeft { ply, .. } | Moment::OnlyMove { ply, .. } => *ply,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Moment::BaitLeft { .. } => "bait_left",
            Moment::OnlyMove { .. } => "only_move",
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            Moment::BaitLeft {
                ply,
                played,
                bait,
                cost,
                mates,
            } => json!({
                "ply": ply, "kind": self.kind(), "move": played, "bait": bait,
                "cost": cost, "mates": mates,
            }),
            Moment::OnlyMove { ply, played, gap } => json!({
                "ply": ply, "kind": self.kind(), "move": played,
                "gap": super::winpct::round1(*gap),
            }),
        }
    }
}

fn her_loss(view: &View, ply: usize) -> Option<f64> {
    let (before, after) = view.around(ply)?;
    Some(loss(win(before), win(after)))
}

fn bait_left(view: &View, ply: usize, searched: &Searched) -> Option<Moment> {
    let b = &view.positions[ply];
    let played = view.uci(ply);
    let (line, score) = searched.lines.first()?;
    let bait = line.first()?;

    let capture = to_move(b, bait)?;
    let best = view.deciding(ply).and_then(Searched::best);
    if !capture.is_capture() || bait == played || best == Some(bait.as_str()) {
        return None;
    }
    if see(b, capture) <= 0 {
        return None;
    }
    if her_loss(view, ply)? >= BAIT_LEFT_LOSS {
        return None;
    }

    let before = balance(b, view.me);
    let end = walk(b, line, LINE_PLIES, view.me).low()?;
    let cost = before - end;
    let mates = score.mated();

    (mates || cost >= SWING).then(|| Moment::BaitLeft {
        ply,
        played: played.to_string(),
        bait: bait.clone(),
        cost: Some(cost),
        mates,
    })
}

fn plain_recapture(view: &View, ply: usize) -> bool {
    let Some(prev) = ply.checked_sub(1) else {
        return false;
    };
    let theirs = view.moves[prev];
    let mine = view.moves[ply];
    theirs.is_capture() && mine.is_capture() && theirs.to() == mine.to()
}

fn only_move(view: &View, ply: usize) -> Option<Moment> {
    let searched = view.deciding(ply)?;
    let played = view.uci(ply);

    if searched.best() != Some(played) {
        return None;
    }
    if view.positions[ply].legal_moves().len() < ONLY_MOVE_LEGAL || plain_recapture(view, ply) {
        return None;
    }

    let gap = gap(searched)?;
    (gap >= CLEAR_GAP).then(|| Moment::OnlyMove {
        ply,
        played: played.to_string(),
        gap,
    })
}

/// Her good moments in ply order; one per ply, bait first.
pub fn moments(view: &View) -> Vec<Moment> {
    view.my_plies()
        .filter_map(|ply| {
            view.bait[ply]
                .and_then(|s| bait_left(view, ply, s))
                .or_else(|| only_move(view, ply))
        })
        .collect()
}
