//! A game's grade against her own recent average, from `data/grading.json`.

use std::sync::OnceLock;

use serde::Deserialize;

use crate::hash::fnv128_hex;

pub const GRADING_TEXT: &str = include_str!("../../data/grading.json");

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bands {
    pub great: f64,
    pub good: f64,
    pub okay: f64,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grading {
    pub v: u32,
    pub window: usize,
    pub minimum: usize,
    pub bands: Bands,
    pub fallback: Bands,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grade {
    Great,
    Good,
    Okay,
    Tough,
}

impl Grade {
    pub fn as_str(self) -> &'static str {
        match self {
            Grade::Great => "great",
            Grade::Good => "good",
            Grade::Okay => "okay",
            Grade::Tough => "tough",
        }
    }
}

fn sound(g: &Grading) -> bool {
    let ordered = |b: &Bands| b.great > b.good && b.good > b.okay;
    let finite = |b: &Bands| [b.great, b.good, b.okay].iter().all(|x| x.is_finite());

    g.window > 0
        && g.minimum > 0
        && g.minimum <= g.window
        && ordered(&g.bands)
        && ordered(&g.fallback)
        && finite(&g.bands)
        && finite(&g.fallback)
}

/// The grading file read and checked; none when it is malformed, which a test catches.
pub fn parse_grading(text: &str) -> Option<Grading> {
    serde_json::from_str::<Grading>(text).ok().filter(sound)
}

pub fn grading() -> Option<&'static Grading> {
    static GRADING: OnceLock<Option<Grading>> = OnceLock::new();
    GRADING.get_or_init(|| parse_grading(GRADING_TEXT)).as_ref()
}

/// The file's version and a hash of its text, so any edit marks analyses stale.
pub fn grading_version() -> String {
    let v = grading().map_or(0, |g| g.v);
    format!("{v}-{}", &fnv128_hex(GRADING_TEXT.as_bytes())[..8])
}

fn band(value: f64, bands: &Bands) -> Grade {
    if value >= bands.great {
        Grade::Great
    } else if value >= bands.good {
        Grade::Good
    } else if value >= bands.okay {
        Grade::Okay
    } else {
        Grade::Tough
    }
}

/// `history` is her last analysed games' accuracies, newest first.
pub fn grade_with(grading: &Grading, accuracy: f64, history: &[f64]) -> Grade {
    let recent: Vec<f64> = history
        .iter()
        .copied()
        .filter(|x| x.is_finite())
        .take(grading.window)
        .collect();

    if recent.len() < grading.minimum {
        return band(accuracy, &grading.fallback);
    }

    let average = recent.iter().sum::<f64>() / recent.len() as f64;
    band(accuracy - average, &grading.bands)
}

pub fn grade(accuracy: f64, history: &[f64]) -> Option<Grade> {
    grading().map(|g| grade_with(g, accuracy, history))
}
