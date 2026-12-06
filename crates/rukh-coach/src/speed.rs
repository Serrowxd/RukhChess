//! How fast a game was played, from its time control.

use serde::{Deserialize, Serialize};

use crate::game::TimeControl;

/// Moves the increment is counted for in a game's estimated length.
const MOVES_COUNTED: u64 = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Speed {
    Ultrabullet,
    Bullet,
    Blitz,
    Rapid,
    Classical,
    Daily,
}

impl Speed {
    pub fn as_str(self) -> &'static str {
        match self {
            Speed::Ultrabullet => "ultrabullet",
            Speed::Bullet => "bullet",
            Speed::Blitz => "blitz",
            Speed::Rapid => "rapid",
            Speed::Classical => "classical",
            Speed::Daily => "daily",
        }
    }
}

/// Estimated time is base + 40 × increment; a days-per-move game is daily; no time control, none.
pub fn speed_of(tc: Option<&TimeControl>) -> Option<Speed> {
    let tc = tc?;

    if tc.daily_s.is_some() {
        return Some(Speed::Daily);
    }

    let base = u64::from(tc.base_s?);
    let inc = u64::from(tc.inc_s.unwrap_or(0));
    let estimated = base + MOVES_COUNTED * inc;

    let speed = match estimated {
        0..30 => Speed::Ultrabullet,
        30..180 => Speed::Bullet,
        180..480 => Speed::Blitz,
        480..1500 => Speed::Rapid,
        _ => Speed::Classical,
    };
    Some(speed)
}
