//! Positions with shakmaty: replaying a game, following a line, counting material.

use shakmaty::fen::Fen;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, Color, EnPassantMode, FromSetup, Move, Position, Role};

use crate::game::Side;
use crate::rules::{BISHOP, KNIGHT, PAWN, QUEEN, ROOK};

use super::Positions;

pub fn color(side: Side) -> Color {
    match side {
        Side::White => Color::White,
        Side::Black => Color::Black,
    }
}

pub fn mode(chess960: bool) -> CastlingMode {
    if chess960 {
        CastlingMode::Chess960
    } else {
        CastlingMode::Standard
    }
}

pub fn parse(fen: &str, chess960: bool) -> Result<Chess, String> {
    let fen = Fen::from_ascii(fen.as_bytes()).map_err(|e| format!("bad fen: {e}"))?;
    fen.into_position(mode(chess960))
        .map_err(|e| format!("bad position: {e}"))
}

pub fn to_move(pos: &Chess, uci: &str) -> Option<Move> {
    UciMove::from_ascii(uci.as_bytes()).ok()?.to_move(pos).ok()
}

pub fn uci_of(m: Move, chess960: bool) -> String {
    UciMove::from_move(m, mode(chess960)).to_string()
}

pub fn fen_of(pos: &Chess) -> String {
    Fen::from_position(pos, EnPassantMode::Legal).to_string()
}

/// Every position of the game, the start first; an illegal move ends it with an error.
pub fn replay(game: &Positions) -> Result<Vec<Chess>, String> {
    let mut pos = parse(game.start_fen, game.chess960)?;
    let mut all = Vec::with_capacity(game.moves.len() + 1);
    all.push(pos.clone());

    for (ply, uci) in game.moves.iter().enumerate() {
        let m = to_move(&pos, uci).ok_or_else(|| format!("illegal move {uci} at ply {ply}"))?;
        pos.play_unchecked(m);
        all.push(pos.clone());
    }

    Ok(all)
}

/// The same position with the other side to move and no en passant square.
pub fn flipped(pos: &Chess) -> Option<Chess> {
    if pos.is_check() {
        return None;
    }

    let mode = pos.castles().mode();
    let mut setup = pos.to_setup(EnPassantMode::Legal);
    setup.turn = !setup.turn;
    setup.ep_square = None;

    Chess::from_setup(setup, mode).ok()
}

pub fn value(role: Role) -> i32 {
    match role {
        Role::Pawn => PAWN,
        Role::Knight => KNIGHT,
        Role::Bishop => BISHOP,
        Role::Rook => ROOK,
        Role::Queen => QUEEN,
        Role::King => 0,
    }
}

pub fn letter(role: Role) -> &'static str {
    match role {
        Role::Pawn => "P",
        Role::Knight => "N",
        Role::Bishop => "B",
        Role::Rook => "R",
        Role::Queen => "Q",
        Role::King => "K",
    }
}

fn material(pos: &Chess, color: Color) -> i32 {
    let side = pos.board().material_side(color);
    i32::from(side.pawn) * PAWN
        + i32::from(side.knight) * KNIGHT
        + i32::from(side.bishop) * BISHOP
        + i32::from(side.rook) * ROOK
        + i32::from(side.queen) * QUEEN
}

/// Her material minus theirs.
pub fn balance(pos: &Chess, me: Color) -> i32 {
    material(pos, me) - material(pos, !me)
}

/// The balance for `me` after each ply of `line` played from `pos`, up to `most` plies.
pub fn balances(pos: &Chess, line: &[String], most: usize, me: Color) -> Vec<i32> {
    let mut pos = pos.clone();
    let mut out = Vec::new();

    for uci in line.iter().take(most) {
        let Some(m) = to_move(&pos, uci) else {
            break;
        };
        pos.play_unchecked(m);
        out.push(balance(&pos, me));
    }

    out
}

/// The balances along a line, and whether the line went on past them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walk {
    pub balances: Vec<i32>,
    pub cut: bool,
}

pub fn walk(pos: &Chess, line: &[String], most: usize, me: Color) -> Walk {
    let balances = balances(pos, line, most, me);
    let cut = line.len() > most && balances.len() == most;
    Walk { balances, cut }
}

impl Walk {
    fn last_two(&self) -> Option<(i32, i32)> {
        match self.balances.as_slice() {
            [] => None,
            [only] => Some((*only, *only)),
            [.., a, b] if self.cut => Some((*a, *b)),
            [.., b] => Some((*b, *b)),
        }
    }

    /// Where it ends for someone counting a loss; a line cut mid-exchange counts its better half.
    pub fn low(&self) -> Option<i32> {
        self.last_two().map(|(a, b)| a.max(b))
    }

    /// Where it ends for someone counting a gain; a line cut mid-exchange counts its worse half.
    pub fn high(&self) -> Option<i32> {
        self.last_two().map(|(a, b)| a.min(b))
    }
}
