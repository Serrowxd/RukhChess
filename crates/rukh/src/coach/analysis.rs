//! The analysis queue: while a page hosts the engine, her newest game without a fresh analysis file is analysed.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rukh_coach::game::GameRecord;
use rukh_coach::text::Variant;
use serde_json::{json, Map, Value};
use tokio::sync::{watch, Notify};
use tokio::time::Instant;

use super::engine::{
    EngineHost, Failure as JobFailure, Found, Job, JobId, Limit, Priority, Score, Search,
};
use super::list::Row;
use super::store::{fnv64, Failure, DEFAULT_TIER};
use super::Coach;
use rukh_coach::analysis::{
    analyse, bait_probes, confirm_probes, scan_probes, stamp, threat_probes, Inputs, Positions,
    Probe, Scored, Searched,
};

pub const SCAN_NODES: u64 = 100_000;

/// Her analysed games whose accuracies grade the next one.
pub const HISTORY: usize = 50;

#[cfg(not(test))]
const TICK: Duration = Duration::from_secs(1);

#[cfg(test)]
const TICK: Duration = Duration::from_millis(50);

const RESCAN_EVERY: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub done: usize,
    pub total: usize,
}

impl Status {
    /// A game whose side is unknown has nothing to judge, so it is neither done nor waiting.
    pub fn of(rows: &[Row]) -> Status {
        let judged = rows.iter().filter(|row| row.you.is_some());

        Status {
            done: judged.clone().filter(|row| row.analysed).count(),
            total: judged.count(),
        }
    }

    pub fn waiting(&self) -> bool {
        self.done < self.total
    }
}

pub struct Analysis {
    coach: Arc<Coach>,
    engine: Arc<EngineHost>,
    /// `None` until read from `state.json` or set by a route.
    paused: Mutex<Option<bool>>,
    /// `None` when the games may have changed since the last look.
    status: Mutex<Option<Status>>,
    jobs: Mutex<Vec<JobId>>,
    wake: Notify,
}

enum Stop {
    Paused,
    Stopping,
    /// Timed out, refused or failed on the page; tried again when a page next connects.
    Failed,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn searched(found: Found) -> Searched {
    let lines = found
        .lines
        .into_iter()
        .map(|line| {
            let scored = match line.score {
                Score::Cp(cp) => Scored {
                    cp: Some(cp),
                    mate: None,
                },
                Score::Mate(mate) => Scored {
                    cp: None,
                    mate: Some(mate),
                },
            };
            (line.pv, scored)
        })
        .collect();

    Searched {
        lines,
        depth: found.depth,
        nodes: found.nodes,
    }
}

/// Blocking work on the store, off the async threads; `None` with no coach folder.
async fn on_store<T: Send + 'static>(
    coach: &Arc<Coach>,
    f: impl FnOnce(&mut super::store::Store) -> Result<T, Failure> + Send + 'static,
) -> Option<T> {
    let coach = coach.clone();
    let run = tokio::task::spawn_blocking(move || coach.with_folder(|store, _| f(store)));

    match run.await {
        Ok(Ok(found)) => found,
        _ => None,
    }
}

impl Analysis {
    pub fn new(coach: Arc<Coach>, engine: Arc<EngineHost>) -> Arc<Analysis> {
        Arc::new(Analysis {
            coach,
            engine,
            paused: Mutex::new(None),
            status: Mutex::new(None),
            jobs: Mutex::new(Vec::new()),
            wake: Notify::new(),
        })
    }

    pub fn start(self: &Arc<Self>, shutdown: watch::Receiver<bool>) {
        tokio::spawn(run(self.clone(), shutdown));
    }

    pub fn tier(&self) -> u64 {
        self.engine.tier().unwrap_or(DEFAULT_TIER)
    }

    pub fn known_tier(&self) -> Option<u64> {
        self.engine.tier()
    }

    pub fn has_page(&self) -> bool {
        self.engine.has_page()
    }

    /// Games were added, removed or given a side.
    pub fn changed(&self) {
        *lock(&self.status) = None;
        self.wake.notify_one();
    }

    pub fn status(&self) -> Option<Status> {
        *lock(&self.status)
    }

    pub fn set_status(&self, status: Status) {
        *lock(&self.status) = Some(status);
    }

    pub fn paused(&self) -> Option<bool> {
        *lock(&self.paused)
    }

    fn load_paused(&self, stored: bool) {
        let mut paused = lock(&self.paused);
        if paused.is_none() {
            *paused = Some(stored);
        }
    }

    /// Called once `state.json` holds it; every job in flight is cancelled.
    pub fn set_paused(&self, paused: bool) {
        *lock(&self.paused) = Some(paused);

        if paused {
            self.cancel_all();
        }

        self.wake.notify_one();
    }

    fn is_paused(&self) -> bool {
        self.paused() == Some(true)
    }

    /// Her games, newest first, with their analysis at this tier.
    async fn look(&self, tier: u64) -> Option<Vec<Row>> {
        let (rows, paused) = on_store(&self.coach, move |store| {
            Ok((store.rows(tier)?, store.analysis_paused()))
        })
        .await?;

        self.load_paused(paused);
        self.set_status(Status::of(&rows));
        Some(rows)
    }

    async fn run_probes(&self, probes: &[Probe], chess960: bool) -> Result<Vec<Searched>, Stop> {
        let mut tickets = Vec::with_capacity(probes.len());

        for probe in probes {
            let job = Job {
                fen: probe.fen.clone(),
                moves: probe.moves.clone(),
                chess960,
                multipv: probe.multipv,
                limit: Limit::Nodes(probe.nodes),
                searchmoves: probe.searchmoves.clone(),
            };

            let ticket = self.engine.submit(job, Priority::Low);
            lock(&self.jobs).push(ticket.id);
            tickets.push(ticket);
        }

        if self.is_paused() {
            self.cancel_all();
            return Err(Stop::Paused);
        }

        let mut results = Vec::with_capacity(tickets.len());

        for ticket in tickets {
            match ticket.answer().await {
                Ok(found) => results.push(searched(found)),
                Err(failure) => {
                    self.cancel_all();

                    return Err(match failure {
                        JobFailure::Cancelled if self.is_paused() => Stop::Paused,
                        JobFailure::Stopping => Stop::Stopping,
                        _ => Stop::Failed,
                    });
                }
            }
        }

        lock(&self.jobs).clear();
        Ok(results)
    }

    /// Newest first, so the one in flight goes last and no queued job is sent in its place.
    fn cancel_all(&self) {
        let jobs = std::mem::take(&mut *lock(&self.jobs));
        for id in jobs.into_iter().rev() {
            self.engine.cancel(id);
        }
    }

    /// One game end to end; the file is written only when every search came back.
    async fn analyse_game(&self, id: String, history: Vec<f64>) -> Result<(), Stop> {
        let read_id = id.clone();
        let Some(Some(bytes)) = on_store(&self.coach, move |store| store.game_file(&read_id)).await
        else {
            return Err(Stop::Failed);
        };

        let Ok(record) = serde_json::from_slice::<GameRecord>(&bytes) else {
            return Err(Stop::Failed);
        };
        let Some(you) = record.you else {
            return Err(Stop::Failed);
        };

        let fnv = fnv64(&bytes);
        let tier = self.tier();
        let chess960 = record.variant == Variant::Chess960 || record.chess960_castling;

        let moves: Vec<String> = record.moves.iter().map(|m| m.uci.clone()).collect();
        let clocks: Vec<Option<u64>> = record.moves.iter().map(|m| m.clk).collect();
        let has_clocks = clocks.iter().any(Option::is_some);

        let positions = || Positions {
            start_fen: &record.start_fen,
            chess960,
            moves: &moves,
        };

        let scan = self
            .run_probes(&scan_probes(&positions(), SCAN_NODES), chess960)
            .await?;

        let confirm_asked = confirm_probes(&positions(), you, &scan, tier);
        let confirm_plies: Vec<usize> = confirm_asked.iter().map(|p| p.ply).collect();
        let confirm = self.paired(&confirm_asked, chess960).await?;

        let threat_asked = threat_probes(&positions(), you, &confirm_plies, tier / 2);
        let threat = self.paired(&threat_asked, chess960).await?;

        let bait_asked = bait_probes(&positions(), you, &scan, tier / 2);
        let bait = self.paired(&bait_asked, chess960).await?;

        let inputs = Inputs {
            game: positions(),
            you,
            clocks: has_clocks.then_some(clocks.as_slice()),
            base_s: record.tc.and_then(|tc| tc.base_s),
            scan: &scan,
            confirm: &confirm,
            threat: &threat,
            bait: &bait,
        };

        let mut file = Map::new();
        file.insert("v".to_string(), json!(1));
        file.insert("game".to_string(), json!(id));
        file.insert("game_fnv".to_string(), json!(fnv));
        file.insert("stamp".to_string(), stamp(tier));
        file.insert("complete".to_string(), json!(true));

        if let Value::Object(body) = analyse(&inputs, &history) {
            for (key, value) in body {
                if !["v", "game", "game_fnv", "stamp"].contains(&key.as_str()) {
                    file.insert(key, value);
                }
            }
        }

        // An incomplete file is kept, and the game tried again when a page next connects.
        let complete = file.get("complete") == Some(&json!(true));

        if self.is_paused() {
            return Err(Stop::Paused);
        }

        // A game file changed during the searches is left for the next look.
        let file = Value::Object(file);
        let written = on_store(&self.coach, move |store| {
            let now = store.game_file(&id)?.map(|bytes| fnv64(&bytes));
            if now.as_deref() != Some(fnv.as_str()) {
                return Ok(false);
            }

            store.write_analysis(&id, &file)?;
            Ok(true)
        })
        .await;

        match written {
            Some(true) if complete => Ok(()),
            Some(false) => Ok(()),
            _ => Err(Stop::Failed),
        }
    }

    async fn paired(
        &self,
        probes: &[Probe],
        chess960: bool,
    ) -> Result<Vec<(usize, Searched)>, Stop> {
        let found = self.run_probes(probes, chess960).await?;
        Ok(probes.iter().map(|p| p.ply).zip(found).collect())
    }
}

/// The accuracies of her analysed games played before this one, newest first.
fn history_for(rows: &[Row], id: &str) -> Vec<f64> {
    rows.iter()
        .skip_while(|row| row.id != id)
        .skip(1)
        .filter(|row| row.analysed)
        .filter_map(|row| row.accuracy)
        .take(HISTORY)
        .collect()
}

async fn run(analysis: Arc<Analysis>, mut shutdown: watch::Receiver<bool>) {
    let mut look_again = true;
    let mut had_page = false;
    let mut last_tier = None;
    let mut last_look = Instant::now();
    let mut failed: BTreeSet<String> = BTreeSet::new();
    let mut rows: Vec<Row> = Vec::new();

    loop {
        if *shutdown.borrow() {
            break;
        }

        let has_page = analysis.has_page();
        if has_page && !had_page {
            failed.clear();
            look_again = true;
        }
        had_page = has_page;

        let tier = analysis.engine.tier();
        if tier != last_tier {
            last_tier = tier;
            look_again = true;
        }

        if analysis.status().is_none() || last_look.elapsed() >= RESCAN_EVERY {
            look_again = true;
        }

        // Nothing is read or written until a page can run the engine.
        if has_page && look_again {
            rows = analysis.look(analysis.tier()).await.unwrap_or_default();
            last_look = Instant::now();
            look_again = false;
        }

        let next = rows
            .iter()
            .find(|row| row.you.is_some() && !row.analysed && !failed.contains(&row.id))
            .map(|row| row.id.clone());

        if let (true, false, Some(id)) = (has_page, analysis.is_paused(), next) {
            let history = history_for(&rows, &id);

            match analysis.analyse_game(id.clone(), history).await {
                Ok(()) | Err(Stop::Paused) => {}
                Err(Stop::Stopping) => break,
                Err(Stop::Failed) => {
                    failed.insert(id);
                }
            }

            look_again = true;
            continue;
        }

        tokio::select! {
            _ = shutdown.wait_for(|stopping| *stopping) => break,
            _ = analysis.wake.notified() => look_again = true,
            _ = tokio::time::sleep(TICK) => {}
        }
    }
}
