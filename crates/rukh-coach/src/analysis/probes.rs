//! Which positions go to the engine, and how.

use shakmaty::{Chess, Move, Position};

use crate::game::Side;
use crate::rules::{
    BAIT_CHECKS, BAIT_LEFT_LOSS, BAIT_MULTIPV, CONFIRM_FROM, CONFIRM_MULTIPV, SCAN_MULTIPV,
    THREAT_MULTIPV,
};

use super::board::{self, color};
use super::see::see;
use super::view::end_of;
use super::winpct::{loss, win};
use super::{Positions, Probe, Searched};

/// Every position that is not already over.
pub fn probed_plies(positions: &[Chess]) -> Vec<usize> {
    (0..positions.len())
        .filter(|&ply| end_of(&positions[ply]).is_none())
        .collect()
}

fn probe(game: &Positions, ply: usize, multipv: u32, nodes: u64) -> Probe {
    Probe {
        ply,
        fen: game.start_fen.to_string(),
        moves: game.moves[..ply].to_vec(),
        multipv,
        nodes,
        searchmoves: Vec::new(),
    }
}

/// Every position not yet over, two lines each. A game that does not replay gives none.
pub fn scan_probes(game: &Positions, nodes: u64) -> Vec<Probe> {
    let Ok(positions) = board::replay(game) else {
        return Vec::new();
    };

    probed_plies(&positions)
        .into_iter()
        .map(|ply| probe(game, ply, SCAN_MULTIPV, nodes))
        .collect()
}

/// Her moves' scanned scores before and after, by ply, where both are known.
fn scanned_losses(positions: &[Chess], you: Side, scan: &[Searched]) -> Vec<(usize, f64)> {
    let me = color(you);
    let mut score = vec![None; positions.len()];

    for (i, ply) in probed_plies(positions).into_iter().enumerate() {
        score[ply] = scan.get(i).and_then(Searched::score);
    }
    for (ply, pos) in positions.iter().enumerate() {
        if let Some(end) = end_of(pos) {
            score[ply] = Some(match end {
                super::view::End::Checkmate => super::Scored::mate(0),
                super::view::End::Stalemate => super::Scored::cp(0),
            });
        }
    }

    (0..positions.len().saturating_sub(1))
        .filter(|&ply| positions[ply].turn() == me)
        .filter_map(|ply| {
            let before = score[ply]?;
            let after = score[ply + 1]?.flip();
            Some((ply, loss(win(before), win(after))))
        })
        .collect()
}

/// The positions before her moves that lost 7 Win% or more in the scan, three lines each.
pub fn confirm_probes(game: &Positions, you: Side, scan: &[Searched], tier: u64) -> Vec<Probe> {
    let Ok(positions) = board::replay(game) else {
        return Vec::new();
    };

    scanned_losses(&positions, you, scan)
        .into_iter()
        .filter(|(_, lost)| *lost >= CONFIRM_FROM)
        .map(|(ply, _)| {
            probe(
                game,
                ply,
                CONFIRM_MULTIPV,
                crate::rules::confirm_nodes(tier),
            )
        })
        .collect()
}

/// The same positions with the other side to move; none for a position where she is in check.
pub fn threat_probes(
    game: &Positions,
    _you: Side,
    confirm_plies: &[usize],
    nodes: u64,
) -> Vec<Probe> {
    let Ok(positions) = board::replay(game) else {
        return Vec::new();
    };

    confirm_plies
        .iter()
        .filter_map(|&ply| {
            let flipped = board::flipped(positions.get(ply)?)?;
            if end_of(&flipped).is_some() {
                return None;
            }
            Some(Probe {
                ply,
                fen: board::fen_of(&flipped),
                moves: Vec::new(),
                multipv: THREAT_MULTIPV,
                nodes,
                searchmoves: Vec::new(),
            })
        })
        .collect()
}

/// The capture that looks best in a position, by the exchange count, and how much it seems to win.
pub fn tempting(pos: &Chess, not: &[&str], chess960: bool) -> Option<(Move, i32)> {
    let mut best: Option<(Move, i32, String)> = None;

    for m in pos.legal_moves() {
        if !m.is_capture() {
            continue;
        }
        let uci = board::uci_of(m, chess960);
        if not.contains(&uci.as_str()) {
            continue;
        }

        let gain = see(pos, m);
        if gain <= 0 {
            continue;
        }

        let better = match &best {
            None => true,
            Some((_, g, u)) => gain > *g || (gain == *g && uci < *u),
        };
        if better {
            best = Some((m, gain, uci));
        }
    }

    best.map(|(m, gain, _)| (m, gain))
}

/// At most three captures she left alone that looked like a gain, the most tempting first; each searched alone.
pub fn bait_probes(game: &Positions, you: Side, scan: &[Searched], nodes: u64) -> Vec<Probe> {
    let Ok(positions) = board::replay(game) else {
        return Vec::new();
    };

    let mut best_moves = vec![None; positions.len()];
    for (i, ply) in probed_plies(&positions).into_iter().enumerate() {
        best_moves[ply] = scan.get(i).and_then(Searched::best);
    }

    let mut found: Vec<(i32, usize, String)> = scanned_losses(&positions, you, scan)
        .into_iter()
        .filter(|(_, lost)| *lost < BAIT_LEFT_LOSS)
        .filter_map(|(ply, _)| {
            let best = best_moves[ply]?;
            let played = game.moves[ply].as_str();
            let (m, gain) = tempting(&positions[ply], &[best, played], game.chess960)?;
            Some((gain, ply, board::uci_of(m, game.chess960)))
        })
        .collect();

    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));

    found
        .into_iter()
        .take(BAIT_CHECKS)
        .map(|(_, ply, capture)| Probe {
            searchmoves: vec![capture],
            ..probe(game, ply, BAIT_MULTIPV, nodes)
        })
        .collect()
}
