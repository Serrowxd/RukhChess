//! The `positions` list: every search kept whole, so the rest can be worked out again with no engine.

use serde_json::{json, Map, Value};
use shakmaty::{Color, Position};

use super::probes::probed_plies;
use super::tags::threat_json;
use super::view::{end_of, End, View};
use super::{Scored, Searched};

fn score_fields(out: &mut Map<String, Value>, score: Scored, cp_key: &str, mate_key: &str) {
    if let Some(mate) = score.mate {
        out.insert(mate_key.into(), json!(mate));
    } else if let Some(cp) = score.cp {
        out.insert(cp_key.into(), json!(cp));
    }
}

pub fn searched_json(searched: &Searched) -> Value {
    let lines: Vec<Value> = searched
        .lines
        .iter()
        .map(|(pv, score)| {
            let mut line = Map::new();
            line.insert("pv".into(), json!(pv));
            score_fields(&mut line, *score, "cp", "mate");
            Value::Object(line)
        })
        .collect();

    json!({ "depth": searched.depth, "nodes": searched.nodes, "lines": lines })
}

/// A search read back from `searched_json`; none when it is not that shape.
pub fn searched_of(value: &Value) -> Option<Searched> {
    let lines = value
        .get("lines")?
        .as_array()?
        .iter()
        .map(|line| {
            let pv = line
                .get("pv")?
                .as_array()?
                .iter()
                .map(|m| m.as_str().map(str::to_string))
                .collect::<Option<Vec<String>>>()?;
            let int = |key: &str| {
                line.get(key)
                    .and_then(Value::as_i64)
                    .and_then(|x| i32::try_from(x).ok())
            };
            let score = match (int("cp"), int("mate")) {
                (Some(cp), None) => Scored::cp(cp),
                (None, Some(mate)) => Scored::mate(mate),
                _ => return None,
            };
            Some((pv, score))
        })
        .collect::<Option<Vec<_>>>()?;

    Some(Searched {
        lines,
        depth: u32::try_from(value.get("depth")?.as_u64()?).ok()?,
        nodes: value.get("nodes")?.as_u64()?,
    })
}

fn white(score: Scored, turn: Color) -> Scored {
    match turn {
        Color::White => score,
        Color::Black => Scored {
            cp: score.cp.map(|cp| -cp),
            mate: score.mate.map(|m| -m),
        },
    }
}

fn position_json(view: &View, ply: usize, scan_index: Option<usize>) -> Value {
    let pos = &view.positions[ply];
    let mut out = Map::new();
    out.insert("ply".into(), json!(ply));

    if let Some(end) = end_of(pos) {
        let word = match end {
            End::Checkmate => "checkmate",
            End::Stalemate => "stalemate",
        };
        out.insert("end".into(), json!(word));
        return Value::Object(out);
    }

    if let Some(searched) = view.deciding(ply) {
        if let Some((pv, score)) = searched.lines.first() {
            score_fields(&mut out, white(*score, pos.turn()), "cp", "mate");
            out.insert("best".into(), json!(pv.first()));
            out.insert("pv".into(), json!(pv.iter().take(6).collect::<Vec<_>>()));
        }
        if let Some((_, second)) = searched.lines.get(1) {
            score_fields(&mut out, white(*second, pos.turn()), "cp2", "mate2");
        }
        out.insert("depth".into(), json!(searched.depth));
    }

    if let Some(i) = scan_index {
        if let Some(scan) = view.inputs.scan.get(i) {
            out.insert("scan".into(), searched_json(scan));
        }
    }
    if let Some(confirm) = view.confirm[ply] {
        out.insert("verified".into(), json!(true));
        out.insert("confirm".into(), searched_json(confirm));
    }
    if let Some(threat) = view.threat[ply] {
        let mut t = threat_json(view, ply).unwrap_or_else(|| json!({}));
        t["search"] = searched_json(threat);
        out.insert("threat".into(), t);
    }
    if let Some(bait) = view.bait[ply] {
        out.insert(
            "bait".into(),
            json!({ "move": bait.best(), "search": searched_json(bait) }),
        );
    }

    Value::Object(out)
}

pub fn positions_json(view: &View) -> Vec<Value> {
    let probed = probed_plies(&view.positions);
    let index_of = |ply: usize| probed.iter().position(|p| *p == ply);

    (0..view.positions.len())
        .map(|ply| position_json(view, ply, index_of(ply)))
        .collect()
}

/// The searches an analysis file was made from, ready to be given to `analyse` again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stored {
    pub scan: Vec<Searched>,
    pub confirm: Vec<(usize, Searched)>,
    pub threat: Vec<(usize, Searched)>,
    pub bait: Vec<(usize, Searched)>,
}

/// The searches kept in an analysis file's `positions`; none when a kept search is damaged.
pub fn stored(file: &Value) -> Option<Stored> {
    let mut out = Stored::default();

    for position in file.get("positions")?.as_array()? {
        let ply = usize::try_from(position.get("ply")?.as_u64()?).ok()?;

        if let Some(scan) = position.get("scan") {
            out.scan.push(searched_of(scan)?);
        }
        if let Some(confirm) = position.get("confirm") {
            out.confirm.push((ply, searched_of(confirm)?));
        }
        if let Some(threat) = position.get("threat") {
            out.threat.push((ply, searched_of(threat.get("search")?)?));
        }
        if let Some(bait) = position.get("bait") {
            out.bait.push((ply, searched_of(bait.get("search")?)?));
        }
    }

    Some(out)
}
