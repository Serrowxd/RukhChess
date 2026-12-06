//! The analysis tier: nodes per position, picked once from the engine's measured speed.

/// The tiers, smallest first.
pub const TIERS: [u64; 3] = [100_000, 200_000, 400_000];

/// Nodes a full re-analysis of an 80-ply game takes, in tiers.
const NODES_PER_GAME_IN_TIERS: u64 = 101;

/// Seconds that re-analysis may take.
const SECONDS_PER_GAME: u64 = 60;

/// The largest tier whose 101 × tier ÷ nps is under 60 seconds; never below the smallest.
pub fn tier_for(nps: u64) -> u64 {
    TIERS
        .iter()
        .copied()
        .filter(|&tier| {
            let nodes = u128::from(NODES_PER_GAME_IN_TIERS) * u128::from(tier);
            nodes < u128::from(SECONDS_PER_GAME) * u128::from(nps)
        })
        .max()
        .unwrap_or(TIERS[0])
}

pub fn is_tier(n: u64) -> bool {
    TIERS.contains(&n)
}
