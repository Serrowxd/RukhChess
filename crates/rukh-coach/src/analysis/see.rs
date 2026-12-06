//! The static exchange count: what a move wins or loses on its square if both sides keep taking with their cheapest piece.

use shakmaty::{Bitboard, Board, Chess, Color, Move, Position, Role, Square};

use crate::rules::KING_SEE;

use super::board::value;

fn worth(role: Role) -> i32 {
    match role {
        Role::King => KING_SEE,
        role => value(role),
    }
}

fn cheapest(board: &Board, attackers: Bitboard) -> Option<(Square, Role)> {
    attackers
        .into_iter()
        .filter_map(|sq| board.role_at(sq).map(|role| (sq, role)))
        .min_by_key(|(sq, role)| (worth(*role), *sq))
}

/// Points the mover ends with on the target square; negative when the piece is given away.
pub fn see(pos: &Chess, m: Move) -> i32 {
    let board = pos.board();
    let Some(from) = m.from() else {
        return 0;
    };
    if m.is_castle() {
        return 0;
    }

    let to = m.to();
    let mut occupied = board.occupied() ^ Bitboard::from(from);
    if m.is_en_passant() {
        let behind = Square::from_coords(to.file(), from.rank());
        occupied ^= Bitboard::from(behind);
    }

    let mut gains = vec![m.capture().map_or(0, value)];
    let mut on_square = m.promotion().unwrap_or(m.role());
    let mut side: Color = !pos.turn();

    loop {
        let attackers = board.attacks_to(to, side, occupied) & occupied;
        let Some((sq, role)) = cheapest(board, attackers) else {
            break;
        };

        if role == Role::King {
            let others = board.attacks_to(to, !side, occupied ^ Bitboard::from(sq)) & occupied;
            if others.any() {
                break;
            }
        }

        let last = *gains.last().unwrap_or(&0);
        gains.push(worth(on_square) - last);

        on_square = role;
        occupied ^= Bitboard::from(sq);
        side = !side;
    }

    for d in (1..gains.len()).rev() {
        gains[d - 1] = -((-gains[d - 1]).max(gains[d]));
    }

    gains[0]
}
