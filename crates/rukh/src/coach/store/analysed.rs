//! `coach/analysis/`, the queue's pause in `state.json`, and the check's `check.json` and `check.jsonl`.

use std::fs;
use std::io;

use rukh_coach::batch::{game_id, game_number};
use rukh_coach::time::utc_text;
use serde_json::{json, Value};

use super::{io_text, look, Failure, Store};
use crate::coach::list::Row;
use rukh_coach::analysis::is_stale;

/// The tier until a speed test has run or one is stored.
pub const DEFAULT_TIER: u64 = 200_000;

pub const ANALYSIS_VERSION: u64 = 1;

const PAUSED: &str = "analysis_paused";

const CHECK_VERSION: u64 = 1;

/// 64-bit FNV-1a of a game file's bytes, as 16 hex digits.
pub fn fnv64(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;

    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }

    format!("{hash:016x}")
}

/// Complete, of this version, for exactly these game bytes, and not stale at this tier.
pub fn fresh(file: &Value, fnv: &str, tier: u64) -> bool {
    file.get("v").and_then(Value::as_u64) == Some(ANALYSIS_VERSION)
        && file.get("complete").and_then(Value::as_bool) == Some(true)
        && file.get("game_fnv").and_then(Value::as_str) == Some(fnv)
        && file
            .get("stamp")
            .is_some_and(|stamp| !is_stale(stamp, tier))
}

fn at_ply(list: &Value, ply: u64) -> Option<&Value> {
    list.as_array()?
        .iter()
        .find(|item| item.get("ply").and_then(Value::as_u64) == Some(ply))
}

/// `summary.main` as the games list shows it: ply, kind, and whether it is a good moment.
pub fn main_of(file: &Value) -> Value {
    let main = &file["summary"]["main"];
    let Some(ply) = main.get("ply").and_then(Value::as_u64) else {
        return Value::Null;
    };

    let mistake = at_ply(&file["moves"], ply);
    let good_moment = at_ply(&file["good"], ply);

    let good = match main.get("good").and_then(Value::as_bool) {
        Some(good) => good,
        None => mistake.is_none() && good_moment.is_some(),
    };

    let listed = if good { good_moment } else { mistake };
    let kind = main
        .get("kind")
        .filter(|kind| kind.is_string())
        .or_else(|| listed.and_then(|item| item.get("kind")))
        .cloned()
        .unwrap_or(Value::Null);

    json!({"ply": ply, "kind": kind, "good": good})
}

/// The file name of a game id, so an id from a request can never name another path.
fn file_name(id: &str) -> Option<String> {
    let number = game_number(id)?;
    (game_id(number) == id).then(|| format!("{id}.json"))
}

impl Store {
    pub fn tier(&self) -> u64 {
        self.engine_speed().map_or(DEFAULT_TIER, |speed| speed.tier)
    }

    /// Fills a row's accuracy, grade and main moment from a fresh analysis file.
    pub(super) fn add_analysis(&self, row: &mut Row, bytes: &[u8], tier: u64) {
        let Some(file) = self.analysis_file(&row.id) else {
            return;
        };

        if !fresh(&file, &fnv64(bytes), tier) {
            return;
        }

        row.analysed = true;
        row.accuracy = file["summary"]["acc"].as_f64();
        row.grade = file["summary"]["grade"].as_str().map(str::to_string);
        row.main = main_of(&file);
    }

    pub fn game_file(&self, id: &str) -> Result<Option<Vec<u8>>, Failure> {
        let Some(name) = file_name(id) else {
            return Ok(None);
        };

        match self.game_bytes(&name) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Failure::Io(io_text(
                &format!("read coach/games/{name}"),
                &e,
            ))),
        }
    }

    /// The analysis file of a game, whatever its state; `None` when absent or not JSON.
    pub fn analysis_file(&self, id: &str) -> Option<Value> {
        let path = self.path("analysis").join(file_name(id)?);

        look(&path).ok()?;
        let bytes = fs::read(path).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub fn write_analysis(&self, id: &str, file: &Value) -> Result<(), Failure> {
        let Some(name) = file_name(id) else {
            return Err(Failure::Io(format!("{id} is not a game id.")));
        };

        let dir = self.path("analysis");
        fs::create_dir_all(&dir).map_err(|e| Failure::Io(io_text("make coach/analysis", &e)))?;

        let mut text = serde_json::to_string(file).unwrap_or_default();
        text.push('\n');
        self.write(&dir.join(name), text.as_bytes())
    }

    pub fn analysis_paused(&self) -> bool {
        self.state.extra.get(PAUSED).and_then(Value::as_bool) == Some(true)
    }

    /// Kept in `state.json` with every other field.
    pub fn set_analysis_paused(&mut self, paused: bool) -> Result<(), Failure> {
        self.state.extra.insert(PAUSED.to_string(), json!(paused));
        self.write(&self.path("state.json"), self.state.to_text().as_bytes())
    }

    /// The kept sample, or `None` before one is chosen or when it does not read.
    pub fn check_sample(&self) -> Option<Vec<Value>> {
        let text = fs::read_to_string(self.path("check.json")).ok()?;
        let file: Value = serde_json::from_str(&text).ok()?;

        if file.get("v").and_then(Value::as_u64) != Some(CHECK_VERSION) {
            return None;
        }
        file.get("moments")?.as_array().cloned()
    }

    pub fn keep_check_sample(&self, moments: &[Value], now_ms: u64) -> Result<(), Failure> {
        let file = json!({"v": CHECK_VERSION, "chosen": utc_text(now_ms), "moments": moments});

        let mut text = serde_json::to_string(&file).unwrap_or_default();
        text.push('\n');
        self.write(&self.path("check.json"), text.as_bytes())
    }

    /// Every verdict line in order; a line that does not read is passed over.
    pub fn verdicts(&self) -> Result<Vec<Value>, Failure> {
        let text = match fs::read_to_string(self.path("check.jsonl")) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(Failure::Io(io_text("read coach/check.jsonl", &e))),
        };

        Ok(text
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect())
    }

    /// Appends one line; what was there before is written back unchanged ahead of it.
    pub fn add_verdict(&self, id: &str, verdict: &str, now_ms: u64) -> Result<(), Failure> {
        let path = self.path("check.jsonl");

        let mut bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(Failure::Io(io_text("read coach/check.jsonl", &e))),
        };

        if bytes.last().is_some_and(|&b| b != b'\n') {
            bytes.push(b'\n');
        }

        let line = json!({"id": id, "verdict": verdict, "at": utc_text(now_ms)});
        bytes.extend_from_slice(line.to_string().as_bytes());
        bytes.push(b'\n');

        self.write(&path, &bytes)
    }
}
