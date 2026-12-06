//! The messages on `/api/coach/engine`, as section 5.1 of the design lists them.

use serde::Deserialize;
use serde_json::{json, Value};

use super::{Found, Job, Limit, Line, Score};

/// What a page said, once it has been read.
#[derive(Debug)]
pub enum PageMessage {
    Hello { visible: bool },
    Pong { n: u64, visible: bool, idle_ms: u64 },
    Result { id: u64, found: Found },
    Failed { id: u64, why: String },
    Benched { nps: u64 },
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum PageKind {
    Board,
    Coach,
}

#[derive(Deserialize)]
struct RawLine {
    pv: Vec<String>,
    cp: Option<i32>,
    mate: Option<i32>,
}

#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
enum Raw {
    Hello {
        #[serde(rename = "page")]
        _page: PageKind,
        visible: bool,
    },
    Pong {
        n: u64,
        visible: bool,
        idle_ms: u64,
    },
    Result {
        id: u64,
        nodes: u64,
        depth: u32,
        ms: u64,
        lines: Vec<RawLine>,
    },
    Failed {
        id: u64,
        why: String,
    },
    Benched {
        nps: u64,
    },
}

/// None for anything malformed or unknown.
pub fn read(text: &str) -> Option<PageMessage> {
    let raw: Raw = serde_json::from_str(text).ok()?;

    let message = match raw {
        Raw::Hello { visible, .. } => PageMessage::Hello { visible },
        Raw::Pong {
            n,
            visible,
            idle_ms,
        } => PageMessage::Pong {
            n,
            visible,
            idle_ms,
        },
        Raw::Result {
            id,
            nodes,
            depth,
            ms,
            lines,
        } => {
            let lines = lines.into_iter().map(line).collect::<Option<Vec<Line>>>()?;

            PageMessage::Result {
                id,
                found: Found {
                    lines,
                    depth,
                    nodes,
                    ms,
                },
            }
        }
        Raw::Failed { id, why } => PageMessage::Failed { id, why },
        Raw::Benched { nps } => PageMessage::Benched { nps },
    };

    Some(message)
}

/// Exactly one of `cp` and `mate`.
fn line(raw: RawLine) -> Option<Line> {
    let score = match (raw.cp, raw.mate) {
        (Some(cp), None) => Score::Cp(cp),
        (None, Some(mate)) => Score::Mate(mate),
        _ => return None,
    };

    Some(Line { pv: raw.pv, score })
}

pub fn ping(n: u64) -> String {
    json!({"t": "ping", "n": n}).to_string()
}

pub fn job(id: u64, job: &Job) -> String {
    let mut message = json!({
        "t": "job",
        "id": id,
        "fen": job.fen,
        "moves": job.moves,
        "chess960": job.chess960,
        "multipv": job.multipv,
    });

    match job.limit {
        Limit::Nodes(nodes) => message["nodes"] = json!(nodes),
        Limit::Depth(depth) => message["depth"] = json!(depth),
    }

    if !job.searchmoves.is_empty() {
        message["searchmoves"] = Value::from(job.searchmoves.clone());
    }

    message.to_string()
}

pub fn cancel(id: u64) -> String {
    json!({"t": "cancel", "id": id}).to_string()
}

pub fn bench() -> String {
    json!({"t": "bench"}).to_string()
}
