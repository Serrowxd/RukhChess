//! `/api/coach/engine`: open Rukh pages run engine jobs for the program, one job at a time.

mod host;
mod socket;
mod wire;

pub use socket::upgrade;

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use rukh_coach::state::EngineSpeed;
use rukh_core::{Game, Variant};
use tokio::sync::{mpsc, oneshot, watch};

use super::Coach;
use host::{Command, Host, PageId};
use wire::PageMessage;

/// Stockfish's own ceiling.
const MAX_MULTIPV: u32 = 256;

pub type JobId = u64;

/// A job has exactly one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    Nodes(u64),
    Depth(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub fen: String,
    /// UCI, as the program's nodes write them.
    pub moves: Vec<String>,
    pub chess960: bool,
    pub multipv: u32,
    pub limit: Limit,
    /// Empty searches every move.
    pub searchmoves: Vec<String>,
}

/// Higher runs first; equal priorities run in the order they came.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Low,
    Normal,
    High,
}

/// From the side to move; mate is moves to mate, negative when that side is mated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Score {
    Cp(i32),
    Mate(i32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub pv: Vec<String>,
    pub score: Score,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub lines: Vec<Line>,
    pub depth: u32,
    pub nodes: u64,
    pub ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Refused before it reached a page: the position, a move or a search move.
    Illegal(String),
    BadJob(String),
    Cancelled,
    /// It timed out three times.
    TimedOut,
    /// The page's own reason, as in `illegal move`.
    Page(String),
    Stopping,
}

/// What the rest of the program calls to have a position searched.
pub trait Search: Send + Sync {
    /// Checked at once; a job that fails the check answers without reaching the queue.
    fn submit(&self, job: Job, priority: Priority) -> Ticket;

    fn cancel(&self, id: JobId);

    /// Nodes per analysed position, once a speed test has run or one is stored.
    fn tier(&self) -> Option<u64>;
}

pub struct Ticket {
    pub id: JobId,
    answer: oneshot::Receiver<Result<Found, Failure>>,
}

impl Ticket {
    pub async fn answer(self) -> Result<Found, Failure> {
        self.answer.await.unwrap_or(Err(Failure::Stopping))
    }
}

pub struct EngineHost {
    commands: mpsc::UnboundedSender<Command>,
    next_job: AtomicU64,
    next_page: AtomicU64,
    speed: watch::Receiver<Option<EngineSpeed>>,
    hosts: Arc<AtomicUsize>,
}

impl EngineHost {
    pub fn start(coach: Arc<Coach>, shutdown: watch::Receiver<bool>) -> Arc<EngineHost> {
        let (commands, inbox) = mpsc::unbounded_channel();
        let (published, speed) = watch::channel(None);

        let host = Host::new(coach, commands.clone(), published);
        let hosts = host.hosts();

        tokio::spawn(host::run(host, inbox, shutdown));

        Arc::new(EngineHost {
            commands,
            next_job: AtomicU64::new(1),
            next_page: AtomicU64::new(1),
            speed,
            hosts,
        })
    }

    fn join(&self, to_page: mpsc::UnboundedSender<String>) -> PageId {
        let page = self.next_page.fetch_add(1, Ordering::Relaxed);

        let _ = self.commands.send(Command::Joined { page, to_page });
        page
    }

    fn said(&self, page: PageId, message: PageMessage) {
        let _ = self.commands.send(Command::Said { page, message });
    }

    fn left(&self, page: PageId) {
        let _ = self.commands.send(Command::Left(page));
    }

    /// Pages that have said hello.
    pub fn hosts(&self) -> usize {
        self.hosts.load(Ordering::SeqCst)
    }

    pub fn has_page(&self) -> bool {
        self.hosts() > 0
    }
}

impl Search for EngineHost {
    fn submit(&self, job: Job, priority: Priority) -> Ticket {
        let id = self.next_job.fetch_add(1, Ordering::Relaxed);
        let (sender, answer) = oneshot::channel();

        match check(&job) {
            Ok(()) => {
                let _ = self.commands.send(Command::Submit {
                    id,
                    job,
                    priority,
                    answer: sender,
                });
            }
            Err(failure) => {
                let _ = sender.send(Err(failure));
            }
        }

        Ticket { id, answer }
    }

    fn cancel(&self, id: JobId) {
        let _ = self.commands.send(Command::Cancel(id));
    }

    fn tier(&self) -> Option<u64> {
        self.speed.borrow().map(|speed| speed.tier)
    }
}

/// Every move, and every search move, as rukh-core writes it for the variant.
pub fn check(job: &Job) -> Result<(), Failure> {
    if job.multipv == 0 || job.multipv > MAX_MULTIPV {
        return Err(Failure::BadJob(format!(
            "multipv must be 1 to {MAX_MULTIPV}, not {}.",
            job.multipv
        )));
    }

    if matches!(job.limit, Limit::Nodes(0) | Limit::Depth(0)) {
        return Err(Failure::BadJob(
            "A job needs at least one node or one ply.".to_string(),
        ));
    }

    let variant = if job.chess960 {
        Variant::Chess960
    } else {
        Variant::Standard
    };

    let mut game = Game::from_fen(&job.fen, Some(variant))
        .map_err(|e| Failure::Illegal(format!("The position does not load: {e}")))?;

    for (ply, uci) in job.moves.iter().enumerate() {
        if !is_legal(&game, uci) {
            return Err(Failure::Illegal(format!(
                "Move {} ({uci}) is not legal there.",
                ply + 1
            )));
        }

        game.play(uci)
            .map_err(|e| Failure::Illegal(format!("Move {} ({uci}): {e}", ply + 1)))?;
    }

    if let Some(uci) = job.searchmoves.iter().find(|uci| !is_legal(&game, uci)) {
        return Err(Failure::Illegal(format!(
            "The search move {uci} is not legal there."
        )));
    }

    Ok(())
}

/// Exactly the generator's form, so a SAN move or the other castling form is refused.
fn is_legal(game: &Game, uci: &str) -> bool {
    game.legal_moves().iter().any(|legal| legal.uci == uci)
}
