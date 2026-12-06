//! Win%, a move's loss and accuracy, its class, and the game's accuracy: Lichess's published maths.

use crate::rules::{
    ACC_DECAY, ACC_SCALE, ACC_SHIFT, BLUNDER, CP_CLAMP, HARMONIC_FLOOR, INACCURACY, MATE_BAD_CP,
    MATE_HOPELESS_CP, MISTAKE, WEIGHT_MAX, WEIGHT_MIN, WINDOW_MAX, WINDOW_MIN, WIN_SLOPE,
};

use super::Scored;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    Inaccuracy,
    Mistake,
    Blunder,
}

impl Class {
    pub fn as_str(self) -> &'static str {
        match self {
            Class::Inaccuracy => "inaccuracy",
            Class::Mistake => "mistake",
            Class::Blunder => "blunder",
        }
    }
}

/// Centipawns for the curve: clamped, and any mate counts as the clamp.
pub fn curve_cp(score: Scored) -> i32 {
    match (score.cp, score.mate) {
        (_, Some(mate)) if mate > 0 => CP_CLAMP,
        (_, Some(_)) => -CP_CLAMP,
        (Some(cp), None) => cp.clamp(-CP_CLAMP, CP_CLAMP),
        (None, None) => 0,
    }
}

pub fn win_of_cp(cp: i32) -> f64 {
    let cp = f64::from(cp.clamp(-CP_CLAMP, CP_CLAMP));
    50.0 + 50.0 * (2.0 / (1.0 + (-WIN_SLOPE * cp).exp()) - 1.0)
}

/// Win% for the side the score belongs to.
pub fn win(score: Scored) -> f64 {
    win_of_cp(curve_cp(score))
}

pub fn loss(before: f64, after: f64) -> f64 {
    (before - after).max(0.0)
}

pub fn accuracy(loss: f64) -> f64 {
    (ACC_SCALE * (-ACC_DECAY * loss).exp() - ACC_SHIFT).clamp(0.0, 100.0)
}

fn by_loss(loss: f64) -> Option<Class> {
    if loss >= BLUNDER {
        Some(Class::Blunder)
    } else if loss >= MISTAKE {
        Some(Class::Mistake)
    } else if loss >= INACCURACY {
        Some(Class::Inaccuracy)
    } else {
        None
    }
}

fn by_cp(cp: i32, hopeless: bool) -> Class {
    let (worst, bad) = if hopeless {
        (cp < -MATE_HOPELESS_CP, cp < -MATE_BAD_CP)
    } else {
        (cp > MATE_HOPELESS_CP, cp > MATE_BAD_CP)
    };

    if worst {
        Class::Inaccuracy
    } else if bad {
        Class::Mistake
    } else {
        Class::Blunder
    }
}

/// The class of a move; `before` and `after` are both from the mover's side.
pub fn class(before: Scored, after: Scored, loss: f64) -> Option<Class> {
    match (before.mate, after.mate) {
        (None, Some(next)) if next < 0 => Some(by_cp(before.cp.unwrap_or(0), true)),
        (Some(prev), None) if prev > 0 => Some(by_cp(after.cp.unwrap_or(0), false)),
        (Some(prev), Some(next)) if prev > 0 && next < 0 => Some(Class::Blunder),
        (Some(prev), Some(next)) if prev > 0 && next > 0 => None,
        _ => by_loss(loss),
    }
}

pub fn window_of(positions: usize) -> usize {
    (positions.saturating_sub(1) / 10).clamp(WINDOW_MIN, WINDOW_MAX)
}

fn deviation(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        return 0.0;
    }
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let variance = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n;
    variance.sqrt()
}

/// One weight per move, from White's Win% of every position, the start included.
pub fn weights(white_wins: &[f64]) -> Vec<f64> {
    let n = white_wins.len();
    if n < 2 {
        return Vec::new();
    }

    let size = window_of(n).min(n);
    let first = &white_wins[..size];

    let mut windows: Vec<&[f64]> = vec![first; size.saturating_sub(2)];
    windows.extend(white_wins.windows(size));

    windows
        .into_iter()
        .take(n - 1)
        .map(|w| deviation(w).clamp(WEIGHT_MIN, WEIGHT_MAX))
        .collect()
}

/// The mean of the weighted mean and the harmonic mean of move accuracies; none with no moves.
pub fn game_accuracy(moves: &[(f64, f64)]) -> Option<f64> {
    if moves.is_empty() {
        return None;
    }

    let total_weight: f64 = moves.iter().map(|(_, w)| w).sum();
    let weighted = moves.iter().map(|(a, w)| a * w).sum::<f64>() / total_weight;

    let n = moves.len() as f64;
    let harmonic = n / moves
        .iter()
        .map(|(a, _)| 1.0 / a.max(HARMONIC_FLOOR))
        .sum::<f64>();

    Some((weighted + harmonic) / 2.0)
}

pub fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}
