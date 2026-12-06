//! The one task that owns the queue, the pages and their timers.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rukh_coach::state::EngineSpeed;
use rukh_coach::tier::tier_for;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Instant, MissedTickBehavior};

use super::wire::{self, PageMessage};
use super::{Failure, Found, Job, JobId, Limit, Priority};
use crate::coach::Coach;

#[cfg(not(test))]
const PING_EVERY: Duration = Duration::from_secs(5);

#[cfg(test)]
const PING_EVERY: Duration = Duration::from_millis(150);

#[cfg(not(test))]
const JOB_BASE: Duration = Duration::from_secs(10);

#[cfg(test)]
const JOB_BASE: Duration = Duration::from_secs(1);

/// The speed test itself takes one second.
#[cfg(not(test))]
const BENCH_TIMEOUT: Duration = Duration::from_secs(15);

#[cfg(test)]
const BENCH_TIMEOUT: Duration = Duration::from_secs(1);

const MISSED_PINGS: u32 = 2;

const MAX_TIMEOUTS: u32 = 3;

/// Slower than any measured engine, so a job is never cut short before the speed test.
pub const DEFAULT_NPS: u64 = 100_000;

pub type PageId = u64;

type Answer = oneshot::Sender<Result<Found, Failure>>;

pub enum Command {
    Submit {
        id: JobId,
        job: Job,
        priority: Priority,
        answer: Answer,
    },
    Cancel(JobId),
    Joined {
        page: PageId,
        to_page: mpsc::UnboundedSender<String>,
    },
    Said {
        page: PageId,
        message: PageMessage,
    },
    Left(PageId),
    SpeedRead(Option<EngineSpeed>),
}

struct Entry {
    id: JobId,
    job: Job,
    priority: Priority,
    timeouts: u32,
    answer: Answer,
}

struct Page {
    to_page: mpsc::UnboundedSender<String>,
    said_hello: bool,
    visible: bool,
    idle_ms: Option<u64>,
    sent_ping: u64,
    answered_ping: u64,
    missed: u32,
    bench_failed: bool,
}

struct Running {
    /// The id the page sees; a new one each time the job is sent.
    wire: u64,
    page: PageId,
    entry: Entry,
    deadline: Instant,
}

struct Benching {
    page: PageId,
    deadline: Instant,
}

enum Speed {
    Unread,
    Reading,
    Missing,
    Known(EngineSpeed),
}

pub struct Host {
    coach: Arc<Coach>,
    commands: mpsc::UnboundedSender<Command>,
    published: watch::Sender<Option<EngineSpeed>>,
    pages: BTreeMap<PageId, Page>,
    queue: VecDeque<Entry>,
    running: Option<Running>,
    benching: Option<Benching>,
    speed: Speed,
    next_wire: u64,
    hosts: Arc<AtomicUsize>,
}

pub async fn run(
    mut host: Host,
    mut inbox: mpsc::UnboundedReceiver<Command>,
    mut shutdown: watch::Receiver<bool>,
) {
    let mut ping = tokio::time::interval_at(Instant::now() + PING_EVERY, PING_EVERY);
    ping.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        let deadline = host.next_deadline();
        let far = Instant::now() + Duration::from_secs(3600);

        tokio::select! {
            _ = shutdown.wait_for(|stopping| *stopping) => break,
            command = inbox.recv() => match command {
                Some(command) => host.obey(command),
                None => break,
            },
            _ = ping.tick() => host.ping_all(),
            _ = tokio::time::sleep_until(deadline.unwrap_or(far)), if deadline.is_some() => {
                host.expire(Instant::now());
            }
        }

        host.dispatch();
    }

    host.stop();
}

/// The time a job may take: 10 s plus four times its nodes at the measured speed.
fn timeout(job: &Job, nps: u64) -> Duration {
    let search = match job.limit {
        Limit::Nodes(nodes) => Duration::from_secs_f64(4.0 * nodes as f64 / nps.max(1) as f64),
        Limit::Depth(_) => Duration::ZERO,
    };

    JOB_BASE + search
}

impl Host {
    pub fn new(
        coach: Arc<Coach>,
        commands: mpsc::UnboundedSender<Command>,
        published: watch::Sender<Option<EngineSpeed>>,
    ) -> Host {
        Host {
            coach,
            commands,
            published,
            pages: BTreeMap::new(),
            queue: VecDeque::new(),
            running: None,
            benching: None,
            speed: Speed::Unread,
            next_wire: 1,
            hosts: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub fn hosts(&self) -> Arc<AtomicUsize> {
        self.hosts.clone()
    }

    fn obey(&mut self, command: Command) {
        match command {
            Command::Submit {
                id,
                job,
                priority,
                answer,
            } => self.enqueue(Entry {
                id,
                job,
                priority,
                timeouts: 0,
                answer,
            }),
            Command::Cancel(id) => self.cancel(id),
            Command::Joined { page, to_page } => {
                self.pages.insert(
                    page,
                    Page {
                        to_page,
                        said_hello: false,
                        visible: false,
                        idle_ms: None,
                        sent_ping: 0,
                        answered_ping: 0,
                        missed: 0,
                        bench_failed: false,
                    },
                );
            }
            Command::Said { page, message } => self.heard(page, message),
            Command::Left(page) => self.drop_page(page),
            Command::SpeedRead(Some(speed)) => self.know(speed),
            Command::SpeedRead(None) => self.speed = Speed::Missing,
        }
    }

    /// Behind every job of its priority or higher.
    fn enqueue(&mut self, entry: Entry) {
        let at = self
            .queue
            .iter()
            .position(|queued| queued.priority < entry.priority)
            .unwrap_or(self.queue.len());

        self.queue.insert(at, entry);
    }

    /// Ahead of every job of its priority, behind any higher one.
    fn requeue(&mut self, entry: Entry) {
        let at = self
            .queue
            .iter()
            .position(|queued| queued.priority <= entry.priority)
            .unwrap_or(self.queue.len());

        self.queue.insert(at, entry);
    }

    fn cancel(&mut self, id: JobId) {
        if let Some(at) = self.queue.iter().position(|queued| queued.id == id) {
            if let Some(entry) = self.queue.remove(at) {
                let _ = entry.answer.send(Err(Failure::Cancelled));
            }
            return;
        }

        if self.running.as_ref().is_some_and(|r| r.entry.id == id) {
            if let Some(running) = self.running.take() {
                self.send(running.page, wire::cancel(running.wire));
                let _ = running.entry.answer.send(Err(Failure::Cancelled));
            }
        }
    }

    fn heard(&mut self, from: PageId, message: PageMessage) {
        let Some(page) = self.pages.get_mut(&from) else {
            return;
        };

        match message {
            PageMessage::Hello { visible } => {
                page.said_hello = true;
                page.visible = visible;
                self.count_hosts();

                if matches!(self.speed, Speed::Unread) {
                    self.read_speed();
                }
            }
            PageMessage::Pong {
                n,
                visible,
                idle_ms,
            } => {
                if n > page.answered_ping && n <= page.sent_ping {
                    page.answered_ping = n;
                    page.missed = 0;
                    page.visible = visible;
                    page.idle_ms = Some(idle_ms);
                }
            }
            PageMessage::Result { id, found } => {
                if let Some(running) = self.take_running(from, id) {
                    let _ = running.entry.answer.send(Ok(found));
                }
            }
            PageMessage::Failed { id, why } => {
                if let Some(running) = self.take_running(from, id) {
                    let _ = running.entry.answer.send(Err(Failure::Page(why)));
                }
            }
            PageMessage::Benched { nps } => {
                let asked = self.benching.as_ref().is_some_and(|b| b.page == from);

                if asked && nps > 0 {
                    self.benching = None;

                    let speed = EngineSpeed {
                        nps,
                        tier: tier_for(nps),
                    };
                    self.know(speed);
                    self.save(speed);
                }
            }
        }
    }

    fn take_running(&mut self, page: PageId, wire: u64) -> Option<Running> {
        let ours = self
            .running
            .as_ref()
            .is_some_and(|r| r.page == page && r.wire == wire);

        if ours {
            self.running.take()
        } else {
            None
        }
    }

    fn know(&mut self, speed: EngineSpeed) {
        self.speed = Speed::Known(speed);
        self.published.send_replace(Some(speed));
    }

    fn read_speed(&mut self) {
        self.speed = Speed::Reading;

        let coach = self.coach.clone();
        let commands = self.commands.clone();

        tokio::task::spawn_blocking(move || {
            let read = coach.with_folder(|store, _| Ok(store.engine_speed()));
            let speed = match read {
                Ok(Some(speed)) => speed,
                _ => None,
            };

            let _ = commands.send(Command::SpeedRead(speed));
        });
    }

    /// With no coach folder, or a folder that cannot be written, the speed stays in memory only.
    fn save(&self, speed: EngineSpeed) {
        let coach = self.coach.clone();

        tokio::task::spawn_blocking(move || {
            let _ = coach.with_folder(|store, _| store.set_engine_speed(speed));
        });
    }

    fn count_hosts(&self) {
        let hosts = self.pages.values().filter(|p| p.said_hello).count();
        self.hosts.store(hosts, Ordering::SeqCst);
    }

    /// False when the page's socket is gone.
    fn send(&self, page: PageId, text: String) -> bool {
        self.pages
            .get(&page)
            .is_some_and(|p| p.to_page.send(text).is_ok())
    }

    /// Its job in flight goes back to the front, and its socket task closes the socket.
    fn drop_page(&mut self, page: PageId) {
        if self.pages.remove(&page).is_none() {
            return;
        }

        if self.running.as_ref().is_some_and(|r| r.page == page) {
            if let Some(running) = self.running.take() {
                self.requeue(running.entry);
            }
        }

        if self.benching.as_ref().is_some_and(|b| b.page == page) {
            self.benching = None;
        }

        self.count_hosts();
    }

    fn ping_all(&mut self) {
        let mut lost = Vec::new();

        for (&id, page) in self.pages.iter_mut() {
            if page.sent_ping > page.answered_ping {
                page.missed += 1;
            }

            if page.missed >= MISSED_PINGS {
                lost.push(id);
                continue;
            }

            page.sent_ping += 1;
            if page.to_page.send(wire::ping(page.sent_ping)).is_err() {
                lost.push(id);
            }
        }

        for page in lost {
            self.drop_page(page);
        }
    }

    fn next_deadline(&self) -> Option<Instant> {
        let running = self.running.as_ref().map(|r| r.deadline);
        let benching = self.benching.as_ref().map(|b| b.deadline);

        running.into_iter().chain(benching).min()
    }

    fn expire(&mut self, now: Instant) {
        if self.running.as_ref().is_some_and(|r| r.deadline <= now) {
            if let Some(mut running) = self.running.take() {
                self.send(running.page, wire::cancel(running.wire));
                running.entry.timeouts += 1;

                if running.entry.timeouts >= MAX_TIMEOUTS {
                    let _ = running.entry.answer.send(Err(Failure::TimedOut));
                } else {
                    self.requeue(running.entry);
                }
            }
        }

        if self.benching.as_ref().is_some_and(|b| b.deadline <= now) {
            if let Some(benching) = self.benching.take() {
                if let Some(page) = self.pages.get_mut(&benching.page) {
                    page.bench_failed = true;
                }
            }
        }
    }

    /// A visible page before a hidden one, then the most recent input, then the first to connect.
    fn best_page(&self, wanted: impl Fn(&Page) -> bool) -> Option<PageId> {
        self.pages
            .iter()
            .filter(|(_, page)| page.said_hello && wanted(page))
            .min_by_key(|(&id, page)| (!page.visible, page.idle_ms.unwrap_or(u64::MAX), id))
            .map(|(&id, _)| id)
    }

    fn nps(&self) -> u64 {
        match self.speed {
            Speed::Known(speed) => speed.nps,
            _ => DEFAULT_NPS,
        }
    }

    /// Sends the speed test or the next job when nothing is in flight.
    fn dispatch(&mut self) {
        loop {
            if self.running.is_some() || self.benching.is_some() {
                return;
            }

            match self.speed {
                Speed::Unread | Speed::Reading => return,
                Speed::Missing => {
                    if let Some(page) = self.best_page(|p| !p.bench_failed) {
                        if self.send(page, wire::bench()) {
                            self.benching = Some(Benching {
                                page,
                                deadline: Instant::now() + BENCH_TIMEOUT,
                            });
                        } else {
                            self.drop_page(page);
                        }
                        continue;
                    }
                }
                Speed::Known(_) => {}
            }

            if self.queue.is_empty() {
                return;
            }

            let Some(page) = self.best_page(|_| true) else {
                return;
            };

            let Some(entry) = self.queue.pop_front() else {
                return;
            };

            let wire = self.next_wire;
            self.next_wire += 1;

            if !self.send(page, wire::job(wire, &entry.job)) {
                self.requeue(entry);
                self.drop_page(page);
                continue;
            }

            let deadline = Instant::now() + timeout(&entry.job, self.nps());
            self.running = Some(Running {
                wire,
                page,
                entry,
                deadline,
            });
        }
    }

    /// Every waiting caller hears `Stopping`, and every page's socket closes.
    fn stop(&mut self) {
        for entry in self.queue.drain(..) {
            let _ = entry.answer.send(Err(Failure::Stopping));
        }

        if let Some(running) = self.running.take() {
            let _ = running.entry.answer.send(Err(Failure::Stopping));
        }

        self.pages.clear();
    }
}
