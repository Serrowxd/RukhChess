//! A game's positions beside their searches: what every rule reads.

use shakmaty::{Chess, Color, Move, Position};

use super::board::{self, color};
use super::phase::{phases, Phase};
use super::probes::probed_plies;
use super::winpct::win;
use super::{Inputs, Scored, Searched};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Checkmate,
    Stalemate,
}

pub struct View<'a> {
    pub inputs: &'a Inputs<'a>,
    pub me: Color,
    pub positions: Vec<Chess>,
    pub moves: Vec<Move>,
    pub phases: Vec<Phase>,
    pub scan: Vec<Option<&'a Searched>>,
    pub confirm: Vec<Option<&'a Searched>>,
    pub threat: Vec<Option<&'a Searched>>,
    pub bait: Vec<Option<&'a Searched>>,
}

fn keyed(list: &[(usize, Searched)], count: usize) -> Vec<Option<&Searched>> {
    let mut out = vec![None; count];
    for (ply, searched) in list {
        if let Some(slot) = out.get_mut(*ply) {
            if slot.is_none() && !searched.lines.is_empty() {
                *slot = Some(searched);
            }
        }
    }
    out
}

pub fn end_of(pos: &Chess) -> Option<End> {
    if pos.is_checkmate() {
        Some(End::Checkmate)
    } else if pos.is_stalemate() {
        Some(End::Stalemate)
    } else {
        None
    }
}

impl<'a> View<'a> {
    pub fn new(inputs: &'a Inputs<'a>) -> Result<View<'a>, String> {
        let positions = board::replay(&inputs.game)?;
        let count = positions.len();

        let moves = inputs
            .game
            .moves
            .iter()
            .enumerate()
            .map(|(ply, uci)| {
                board::to_move(&positions[ply], uci).ok_or_else(|| format!("illegal move {uci}"))
            })
            .collect::<Result<Vec<Move>, String>>()?;

        let mut scan = vec![None; count];
        for (i, ply) in probed_plies(&positions).into_iter().enumerate() {
            if let Some(searched) = inputs.scan.get(i).filter(|s| !s.lines.is_empty()) {
                scan[ply] = Some(searched);
            }
        }

        Ok(View {
            inputs,
            me: color(inputs.you),
            phases: phases(&positions),
            confirm: keyed(inputs.confirm, count),
            threat: keyed(inputs.threat, count),
            bait: keyed(inputs.bait, count),
            scan,
            moves,
            positions,
        })
    }

    pub fn is_mine(&self, ply: usize) -> bool {
        ply < self.moves.len() && self.positions[ply].turn() == self.me
    }

    pub fn my_plies(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.moves.len()).filter(|&ply| self.is_mine(ply))
    }

    /// The search that decides a position: the confirming one when there is one.
    pub fn deciding(&self, ply: usize) -> Option<&'a Searched> {
        self.confirm
            .get(ply)
            .copied()
            .flatten()
            .or(self.scan.get(ply).copied().flatten())
    }

    /// The score of a position for its side to move; a finished position scores itself.
    pub fn score(&self, ply: usize) -> Option<Scored> {
        match end_of(self.positions.get(ply)?) {
            Some(End::Checkmate) => Some(Scored::mate(0)),
            Some(End::Stalemate) => Some(Scored::cp(0)),
            None => self.deciding(ply)?.score(),
        }
    }

    /// Win% for White.
    pub fn white_win(&self, ply: usize) -> Option<f64> {
        let w = win(self.score(ply)?);
        Some(match self.positions[ply].turn() {
            Color::White => w,
            Color::Black => 100.0 - w,
        })
    }

    /// Win% for her.
    pub fn my_win(&self, ply: usize) -> Option<f64> {
        let w = self.white_win(ply)?;
        Some(match self.me {
            Color::White => w,
            Color::Black => 100.0 - w,
        })
    }

    /// A move's scores before and after, both from the mover's side.
    pub fn around(&self, ply: usize) -> Option<(Scored, Scored)> {
        Some((self.score(ply)?, self.score(ply + 1)?.flip()))
    }

    pub fn complete(&self) -> bool {
        (0..self.positions.len()).all(|ply| self.score(ply).is_some())
    }

    pub fn uci(&self, ply: usize) -> &str {
        &self.inputs.game.moves[ply]
    }
}
