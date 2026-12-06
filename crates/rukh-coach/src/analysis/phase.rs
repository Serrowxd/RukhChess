//! Phase rule 1: material only, Lichess's divider without its mixedness table.

use shakmaty::{Bitboard, Chess, Color, Position, Rank};

use crate::rules::{BACK_RANK_MIN, END_PIECES, MIDDLE_PIECES};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Opening,
    Middle,
    End,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Phase::Opening => "opening",
            Phase::Middle => "middle",
            Phase::End => "end",
        }
    }
}

fn pieces(pos: &Chess) -> u32 {
    let board = pos.board();
    (board.occupied() & !board.pawns() & !board.kings()).count() as u32
}

fn back_rank_sparse(pos: &Chess) -> bool {
    let board = pos.board();
    let white = board.by_color(Color::White) & Bitboard::from_rank(Rank::First);
    let black = board.by_color(Color::Black) & Bitboard::from_rank(Rank::Eighth);
    white.count() < BACK_RANK_MIN as usize || black.count() < BACK_RANK_MIN as usize
}

/// The phase of every position.
pub fn phases(positions: &[Chess]) -> Vec<Phase> {
    let middle = positions
        .iter()
        .position(|p| pieces(p) <= MIDDLE_PIECES || back_rank_sparse(p));

    let end = middle.and_then(|start| {
        positions
            .iter()
            .enumerate()
            .skip(start)
            .find(|(_, p)| pieces(p) <= END_PIECES)
            .map(|(i, _)| i)
    });

    (0..positions.len())
        .map(|i| match (middle, end) {
            (_, Some(e)) if i >= e => Phase::End,
            (Some(m), _) if i >= m => Phase::Middle,
            _ => Phase::Opening,
        })
        .collect()
}
