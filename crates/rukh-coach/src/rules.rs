//! Every threshold of the analysis, in one place.

pub const PIPELINE: u32 = 1;
pub const TAG_RULE: u32 = 1;
pub const PHASE_RULE: u32 = 1;
pub const BAIT_RULE: u32 = 1;
pub const GOOD_RULE: u32 = 1;
pub const OPENINGS: &str = "lichess-cc0-48a8c0e";

/// The fixed hash size every analysis job runs with.
pub const HASH_MB: u32 = 32;

pub const SCAN_NODES: u64 = 100_000;
pub const SCAN_MULTIPV: u32 = 2;
pub const CONFIRM_MULTIPV: u32 = 3;
pub const THREAT_MULTIPV: u32 = 1;
pub const BAIT_MULTIPV: u32 = 1;

/// A scanned move that lost this much Win% is searched again.
pub const CONFIRM_FROM: f64 = 7.0;

pub fn confirm_nodes(tier: u64) -> u64 {
    tier
}

pub fn threat_nodes(tier: u64) -> u64 {
    tier / 2
}

pub fn bait_nodes(tier: u64) -> u64 {
    tier / 2
}

pub const CP_CLAMP: i32 = 1000;
pub const WIN_SLOPE: f64 = 0.003_682_08;
pub const ACC_SCALE: f64 = 103.166_8;
pub const ACC_DECAY: f64 = 0.043_54;
pub const ACC_SHIFT: f64 = 3.166_9;

pub const INACCURACY: f64 = 5.0;
pub const MISTAKE: f64 = 10.0;
pub const BLUNDER: f64 = 15.0;

pub const MATE_HOPELESS_CP: i32 = 999;
pub const MATE_BAD_CP: i32 = 700;

pub const WINDOW_MIN: usize = 2;
pub const WINDOW_MAX: usize = 8;
pub const WEIGHT_MIN: f64 = 0.5;
pub const WEIGHT_MAX: f64 = 12.0;
/// One move at 0 would make the harmonic mean 0; Lichess's +1 keeps it at least 1.
pub const HARMONIC_FLOOR: f64 = 1.0;
pub const PHASE_MIN_MOVES: usize = 3;

pub const MIDDLE_PIECES: u32 = 10;
pub const BACK_RANK_MIN: u32 = 4;
pub const END_PIECES: u32 = 6;

pub const OPENING_PLIES: usize = 30;

pub const PAWN: i32 = 1;
pub const KNIGHT: i32 = 3;
pub const BISHOP: i32 = 3;
pub const ROOK: i32 = 5;
pub const QUEEN: i32 = 9;
/// Only for ordering attackers in the exchange count.
pub const KING_SEE: i32 = 100;

/// Points that count as material won or lost.
pub const SWING: i32 = 2;
/// Plies of a line that are followed.
pub const LINE_PLIES: usize = 6;
/// The design's "material lost" looks after the reply and after the line's third ply.
pub const LOST_PLY: usize = 3;
pub const MATE_SHORT: i32 = 5;
pub const HUNG_MIN: i32 = 3;
pub const CLEAR_GAP: f64 = 20.0;

pub const BAIT_CHECKS: usize = 3;
/// Her move must lose less than this for the bait she left to count.
pub const BAIT_LEFT_LOSS: f64 = 5.0;
pub const ONLY_MOVE_LEGAL: usize = 2;

/// Lines within this much Win% of the best are accepted answers.
pub const ACCEPT_WITHIN: f64 = 5.0;

pub const TIME_TROUBLE_MIN_MS: u64 = 30_000;
pub const TIME_TROUBLE_PERCENT: u64 = 5;
/// A game with less base time than this is bullet: the increment is not known here.
pub const BULLET_BELOW_S: u32 = 180;

pub const MAIN_FROM: f64 = 10.0;

pub const WINNING: f64 = 80.0;
pub const LOST: f64 = 20.0;
pub const EQUAL_LOW: f64 = 40.0;
pub const EQUAL_HIGH: f64 = 60.0;
pub const EQUAL_AT_PLY: usize = 40;
pub const EVAL_AT_PLY: usize = 24;
