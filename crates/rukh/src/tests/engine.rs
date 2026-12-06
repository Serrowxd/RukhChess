//! The engine host: fake pages on real sockets, no engine and no network.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use tokio::sync::mpsc;

use super::*;
use crate::coach::engine::{
    check, Failure, Found, Job, Limit, Line, Priority, Score, Search, Ticket,
};

const MATE_IN_ONE_FEN: &str = "6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 1";

const CASTLING_FEN: &str = "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1";

/// The idle time a fake page reports when none is given.
pub(super) const IDLE_MS: u64 = 1000;

/// A Rukh page with no engine: it answers pings and, when told to, the speed test.
pub(super) struct FakePage {
    inbox: mpsc::UnboundedReceiver<Value>,
    outbox: mpsc::UnboundedSender<Value>,
    answers_pings: Arc<AtomicBool>,
}

impl FakePage {
    pub(super) async fn open(
        port: u16,
        visible: bool,
        idle_ms: u64,
        bench_nps: Option<u64>,
    ) -> FakePage {
        let url = format!("ws://127.0.0.1:{port}/api/coach/engine");
        let (mut socket, _) = tokio_tungstenite::connect_async(url)
            .await
            .expect("the engine socket connects");

        let (to_test, inbox) = mpsc::unbounded_channel::<Value>();
        let (outbox, mut from_test) = mpsc::unbounded_channel::<Value>();
        let answers_pings = Arc::new(AtomicBool::new(true));
        let answers = answers_pings.clone();

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    out = from_test.recv() => {
                        let Some(value) = out else {
                            let _ = socket.close(None).await;
                            break;
                        };

                        if socket.send(Message::Text(value.to_string().into())).await.is_err() {
                            break;
                        }
                    }
                    message = socket.next() => {
                        let Some(Ok(message)) = message else {
                            break;
                        };

                        let Message::Text(text) = message else {
                            continue;
                        };

                        let value: Value = serde_json::from_str(text.as_str()).expect("JSON");

                        let reply = match value["t"].as_str() {
                            Some("ping") if answers.load(Ordering::SeqCst) => Some(json!({
                                "t": "pong", "n": value["n"], "visible": visible, "idle_ms": idle_ms,
                            })),
                            Some("ping") => continue,
                            Some("bench") => bench_nps.map(|nps| json!({"t": "benched", "nps": nps})),
                            _ => None,
                        };

                        match reply {
                            Some(reply) => {
                                if socket.send(Message::Text(reply.to_string().into())).await.is_err() {
                                    break;
                                }
                            }
                            None => {
                                if to_test.send(value).is_err() {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        });

        let page = FakePage {
            inbox,
            outbox,
            answers_pings,
        };

        page.send(json!({
            "t": "hello", "page": "coach", "visible": visible, "tz_offset_min": -360,
            "engine": "Stockfish 19 lite single", "hash_mb": 32,
        }));
        page
    }

    pub(super) fn send(&self, value: Value) {
        self.outbox.send(value).expect("the fake page is running");
    }

    /// The next message that is not a ping, or a bench the page answers itself.
    pub(super) async fn next(&mut self) -> Value {
        tokio::time::timeout(WAIT, self.inbox.recv())
            .await
            .expect("a message in time")
            .expect("the socket is still open")
    }

    /// The next message within `time`, if any.
    pub(super) async fn within(&mut self, time: Duration) -> Option<Value> {
        tokio::time::timeout(time, self.inbox.recv())
            .await
            .ok()
            .flatten()
    }

    async fn job(&mut self) -> Value {
        let message = self.next().await;
        assert_eq!(message["t"], "job", "{message}");
        message
    }

    async fn quiet_for(&mut self, time: Duration) {
        if let Ok(Some(message)) = tokio::time::timeout(time, self.inbox.recv()).await {
            panic!("the page was sent {message}");
        }
    }

    async fn closed(&mut self) {
        loop {
            match tokio::time::timeout(WAIT, self.inbox.recv()).await {
                Ok(None) => return,
                Ok(Some(_)) => continue,
                Err(_) => panic!("the socket stayed open"),
            }
        }
    }

    fn answer(&self, job: &Value, cp: i32) {
        self.send(json!({
            "t": "result", "id": job["id"], "nodes": 100_213, "depth": 14, "ms": 180,
            "lines": [{"pv": ["g1f3", "b8c6"], "cp": cp}],
        }));
    }
}

fn job(moves: &[&str], multipv: u32, nodes: u64) -> Job {
    Job {
        fen: INITIAL_FEN.to_string(),
        moves: moves.iter().map(|m| m.to_string()).collect(),
        chess960: false,
        multipv,
        limit: Limit::Nodes(nodes),
        searchmoves: Vec::new(),
    }
}

fn found(cp: i32) -> Found {
    Found {
        lines: vec![Line {
            pv: vec!["g1f3".to_string(), "b8c6".to_string()],
            score: Score::Cp(cp),
        }],
        depth: 14,
        nodes: 100_213,
        ms: 180,
    }
}

async fn answer_of(ticket: Ticket) -> Result<Found, Failure> {
    tokio::time::timeout(WAIT, ticket.answer())
        .await
        .expect("an answer in time")
}

/// Waits until `hosts` pages have said hello and the tier is known.
async fn ready(server: &Running, hosts: usize) {
    let engine = server.engine.clone();
    until("the pages and the tier", move || {
        engine.hosts() == hosts && engine.tier().is_some()
    })
    .await;
}

// ------------------------------------------------------------------ jobs

#[tokio::test]
async fn a_job_goes_out_as_fields_and_its_result_comes_back() {
    let server = serve("web").await;
    let mut page = FakePage::open(server.port, true, IDLE_MS, Some(610_000)).await;
    ready(&server, 1).await;
    assert_eq!(server.engine.tier(), Some(200_000));

    let ticket = server
        .engine
        .submit(job(&["e2e4", "e7e5"], 3, 100_000), Priority::Normal);

    let sent = page.job().await;
    assert_eq!(
        sent,
        json!({
            "t": "job", "id": sent["id"], "fen": INITIAL_FEN, "moves": ["e2e4", "e7e5"],
            "chess960": false, "multipv": 3, "nodes": 100_000,
        })
    );
    assert!(sent["id"].is_u64());

    page.send(json!({
        "t": "result", "id": sent["id"], "nodes": 100_213, "depth": 14, "ms": 180,
        "lines": [
            {"pv": ["g1f3", "b8c6", "f1c4"], "cp": 28},
            {"pv": ["f1c4"], "mate": -3},
        ],
    }));

    let answer = answer_of(ticket).await.expect("a result");
    assert_eq!(
        answer.lines,
        vec![
            Line {
                pv: vec!["g1f3".into(), "b8c6".into(), "f1c4".into()],
                score: Score::Cp(28),
            },
            Line {
                pv: vec!["f1c4".into()],
                score: Score::Mate(-3),
            },
        ]
    );
    assert_eq!((answer.depth, answer.nodes, answer.ms), (14, 100_213, 180));

    let depth_job = Job {
        limit: Limit::Depth(3),
        searchmoves: vec!["g1f3".to_string(), "b1c3".to_string()],
        ..job(&["e2e4", "e7e5"], 2, 1)
    };
    let ticket = server.engine.submit(depth_job, Priority::Normal);

    let sent = page.job().await;
    assert_eq!(sent["depth"], 3);
    assert_eq!(sent["searchmoves"], json!(["g1f3", "b1c3"]));
    assert!(sent.get("nodes").is_none(), "{sent}");

    page.send(json!({"t": "failed", "id": sent["id"], "why": "illegal move"}));
    assert_eq!(
        answer_of(ticket).await,
        Err(Failure::Page("illegal move".to_string()))
    );

    server.stop().await;
}

#[tokio::test]
async fn a_cancelled_job_answers_cancelled_whether_queued_or_running() {
    let server = serve("web").await;

    let queued = server.engine.submit(job(&[], 1, 1000), Priority::Normal);
    server.engine.cancel(queued.id);
    assert_eq!(answer_of(queued).await, Err(Failure::Cancelled));

    let mut page = FakePage::open(server.port, true, IDLE_MS, Some(610_000)).await;
    ready(&server, 1).await;

    let running = server.engine.submit(job(&[], 1, 1000), Priority::Normal);
    let sent = page.job().await;
    let id = running.id;
    server.engine.cancel(id);

    assert_eq!(page.next().await, json!({"t": "cancel", "id": sent["id"]}));
    assert_eq!(answer_of(running).await, Err(Failure::Cancelled));

    // A late result for the cancelled job is not taken as the next one's.
    let next = server
        .engine
        .submit(job(&["d2d4"], 1, 1000), Priority::Normal);
    let next_sent = page.job().await;
    page.answer(&sent, 99);
    page.answer(&next_sent, 7);
    assert_eq!(answer_of(next).await, Ok(found(7)));

    server.stop().await;
}

#[tokio::test]
async fn a_job_that_times_out_is_cancelled_and_sent_again_and_the_third_time_dropped() {
    let server = serve("web").await;
    let mut page = FakePage::open(server.port, true, IDLE_MS, Some(610_000)).await;
    ready(&server, 1).await;

    let ticket = server
        .engine
        .submit(job(&["e2e4"], 1, 1000), Priority::Normal);
    let mut ids = Vec::new();

    for _ in 0..3 {
        let sent = page.job().await;
        assert_eq!(sent["moves"], json!(["e2e4"]));

        assert_eq!(page.next().await, json!({"t": "cancel", "id": sent["id"]}));
        ids.push(sent["id"].clone());
    }

    assert_eq!(answer_of(ticket).await, Err(Failure::TimedOut));
    assert!(ids[0] != ids[1] && ids[1] != ids[2], "{ids:?}");
    page.quiet_for(Duration::from_millis(300)).await;

    server.stop().await;
}

// ------------------------------------------------------------------ hosts

#[tokio::test]
async fn a_visible_page_is_chosen_over_a_hidden_one_then_the_most_recent_input() {
    let server = serve("web").await;
    let mut hidden = FakePage::open(server.port, false, 10, Some(610_000)).await;
    let mut idle = FakePage::open(server.port, true, 60_000, Some(610_000)).await;
    let mut busy = FakePage::open(server.port, true, 50, Some(610_000)).await;
    ready(&server, 3).await;

    // Every page has answered a ping, so each one's idle time is known.
    tokio::time::sleep(Duration::from_millis(500)).await;

    let ticket = server.engine.submit(job(&[], 1, 1000), Priority::Normal);
    let sent = busy.job().await;
    busy.answer(&sent, 2);
    assert_eq!(answer_of(ticket).await, Ok(found(2)));

    hidden.quiet_for(Duration::from_millis(200)).await;
    idle.quiet_for(Duration::from_millis(50)).await;

    server.stop().await;
}

#[tokio::test]
async fn a_closed_host_loses_its_job_to_the_next_page() {
    let server = serve("web").await;
    let mut hidden = FakePage::open(server.port, false, IDLE_MS, Some(610_000)).await;
    let mut visible = FakePage::open(server.port, true, IDLE_MS, Some(610_000)).await;
    ready(&server, 2).await;

    let ticket = server
        .engine
        .submit(job(&["e2e4", "c7c5"], 2, 100_000), Priority::Normal);

    let first = visible.job().await;
    drop(visible);

    let again = hidden.job().await;
    assert_eq!(again["moves"], first["moves"]);
    assert_eq!(again["multipv"], 2);

    hidden.answer(&again, 5);
    assert_eq!(answer_of(ticket).await, Ok(found(5)));

    server.stop().await;
}

#[tokio::test]
async fn a_host_that_misses_two_pings_is_dropped_and_its_job_moves_on() {
    let server = serve("web").await;
    let mut hidden = FakePage::open(server.port, false, IDLE_MS, Some(610_000)).await;
    let mut visible = FakePage::open(server.port, true, IDLE_MS, Some(610_000)).await;
    ready(&server, 2).await;

    let ticket = server
        .engine
        .submit(job(&["d2d4"], 1, 100_000), Priority::Normal);

    let first = visible.job().await;
    visible.answers_pings.store(false, Ordering::SeqCst);

    let again = hidden.job().await;
    assert_eq!(again["moves"], first["moves"]);
    visible.closed().await;

    let engine = server.engine.clone();
    until("one host left", move || engine.hosts() == 1).await;

    hidden.answer(&again, 3);
    assert_eq!(answer_of(ticket).await, Ok(found(3)));

    server.stop().await;
}

#[tokio::test]
async fn higher_priority_runs_first_and_equal_priority_in_order() {
    let server = serve("web").await;

    let low = server.engine.submit(job(&[], 1, 1000), Priority::Low);
    let high = server.engine.submit(job(&[], 2, 1000), Priority::High);
    let normal = server.engine.submit(job(&[], 3, 1000), Priority::Normal);
    let second_high = server.engine.submit(job(&[], 4, 1000), Priority::High);

    let mut page = FakePage::open(server.port, true, IDLE_MS, Some(610_000)).await;

    let mut order = Vec::new();
    for _ in 0..4 {
        let sent = page.job().await;
        order.push(sent["multipv"].as_u64().expect("multipv"));
        page.answer(&sent, 0);
    }
    assert_eq!(order, vec![2, 4, 3, 1]);

    for ticket in [low, high, normal, second_high] {
        assert!(answer_of(ticket).await.is_ok());
    }

    server.stop().await;
}

// ------------------------------------------------------------------ checks

#[tokio::test]
async fn an_illegal_move_fails_the_job_before_any_page_sees_it() {
    let server = serve("web").await;
    let mut page = FakePage::open(server.port, true, IDLE_MS, Some(610_000)).await;
    ready(&server, 1).await;

    let refused = [
        job(&["e2e4", "e2e4"], 1, 1000),
        job(&["e4"], 1, 1000),
        job(&["E2E4"], 1, 1000),
        Job {
            searchmoves: vec!["e7e5".to_string()],
            ..job(&[], 1, 1000)
        },
        Job {
            fen: "not a position".to_string(),
            ..job(&[], 1, 1000)
        },
    ];

    for refused_job in refused {
        let ticket = server.engine.submit(refused_job.clone(), Priority::High);
        let answer = answer_of(ticket).await;
        assert!(
            matches!(answer, Err(Failure::Illegal(_))),
            "{refused_job:?}: {answer:?}"
        );
    }

    for bad in [job(&[], 0, 1000), job(&[], 1, 0)] {
        let answer = answer_of(server.engine.submit(bad, Priority::High)).await;
        assert!(matches!(answer, Err(Failure::BadJob(_))), "{answer:?}");
    }

    page.quiet_for(Duration::from_millis(300)).await;
    server.stop().await;
}

#[test]
fn castling_and_promotion_are_checked_in_the_variant_s_own_form() {
    let at = |fen: &str, moves: &[&str], chess960: bool| Job {
        fen: fen.to_string(),
        chess960,
        ..job(moves, 1, 1000)
    };

    assert_eq!(check(&at(CASTLING_FEN, &["e1g1", "e8c8"], false)), Ok(()));
    assert!(check(&at(CASTLING_FEN, &["e1h1"], false)).is_err());

    assert_eq!(check(&at(CASTLING_FEN, &["e1h1", "e8a8"], true)), Ok(()));
    assert!(check(&at(CASTLING_FEN, &["e1g1"], true)).is_err());

    let promotion = "8/4P3/8/8/8/8/8/k6K w - - 0 1";
    assert_eq!(check(&at(promotion, &["e7e8n"], false)), Ok(()));
    assert!(check(&at(promotion, &["e7e8"], false)).is_err());

    assert!(check(&at(MATE_IN_ONE_FEN, &["a1a8", "g8h8"], false)).is_err());
}

// ------------------------------------------------------------------ the tier

static NEXT_FOLDER: AtomicU64 = AtomicU64::new(0);

struct TempFolder {
    path: PathBuf,
}

impl TempFolder {
    fn new(name: &str) -> TempFolder {
        let n = NEXT_FOLDER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "rukh-engine-{name}-{}-{n}-{}",
            std::process::id(),
            crate::hub::now_ms()
        ));

        fs::create_dir_all(path.join("coach")).expect("make the test folder");
        TempFolder { path }
    }

    fn state(&self) -> Option<Value> {
        let text = fs::read_to_string(self.path.join("coach").join("state.json")).ok()?;
        serde_json::from_str(&text).ok()
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

async fn serve_in(dir: &Path) -> Running {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind a test port");

    start(listener, testdata("web"), Some(dir.to_path_buf()))
        .await
        .expect("start the test server")
}

#[tokio::test]
async fn the_speed_test_stores_the_tier_once_and_keeps_unknown_fields() {
    let folder = TempFolder::new("tier");
    fs::write(
        folder.path.join("coach").join("state.json"),
        "{\"v\":1,\"next_game\":4,\"next_batch\":2,\"tz_offset_min\":-360}\n",
    )
    .expect("write state.json");

    let server = serve_in(&folder.path).await;
    let mut first = FakePage::open(server.port, true, IDLE_MS, None).await;
    assert_eq!(first.next().await, json!({"t": "bench"}));

    let mut second = FakePage::open(server.port, false, IDLE_MS, None).await;
    first.send(json!({"t": "benched", "nps": 610_000}));

    let stored = || folder.state().is_some_and(|s| s["tier"] == 200_000);
    until("the tier in state.json", stored).await;

    let state = folder.state().expect("state.json");
    assert_eq!(state["engine_nps"], 610_000);
    assert_eq!(state["tz_offset_min"], -360);
    assert_eq!(
        (state["next_game"].clone(), state["next_batch"].clone()),
        (json!(4), json!(2))
    );
    assert_eq!(server.engine.tier(), Some(200_000));

    second.quiet_for(Duration::from_millis(300)).await;
    drop((first, second));
    server.stop().await;

    let server = serve_in(&folder.path).await;
    let mut page = FakePage::open(server.port, true, IDLE_MS, None).await;
    let engine = server.engine.clone();
    until("the stored tier", move || engine.tier() == Some(200_000)).await;

    let ticket = server.engine.submit(job(&[], 1, 1000), Priority::Normal);
    let sent = page.job().await;
    page.answer(&sent, 4);
    assert_eq!(answer_of(ticket).await, Ok(found(4)));

    server.stop().await;
}

#[tokio::test]
async fn with_no_coach_folder_the_tier_is_kept_in_memory_and_nothing_is_written() {
    let folder = TempFolder::new("no-coach");
    fs::remove_dir(folder.path.join("coach")).expect("remove coach/");

    let server = serve_in(&folder.path).await;
    let mut page = FakePage::open(server.port, true, IDLE_MS, None).await;
    assert_eq!(page.next().await, json!({"t": "bench"}));
    page.send(json!({"t": "benched", "nps": 1_200_000}));

    let engine = server.engine.clone();
    until("the tier in memory", move || engine.tier() == Some(400_000)).await;

    let mut later = FakePage::open(server.port, true, IDLE_MS, None).await;
    later.quiet_for(Duration::from_millis(300)).await;
    assert!(!folder.path.join("coach").exists());

    drop(page);
    server.stop().await;
}

// ------------------------------------------------------------------ the socket

#[tokio::test]
async fn malformed_messages_are_ignored_and_a_flooding_page_is_dropped() {
    let server = serve("web").await;
    let mut page = FakePage::open(server.port, true, IDLE_MS, Some(610_000)).await;
    ready(&server, 1).await;

    for junk in [
        json!("not an object"),
        json!({"t": "shout"}),
        json!({"t": "hello", "page": "elsewhere", "visible": true}),
        json!({"t": "pong", "n": "x"}),
        json!({"t": "result", "id": 1, "nodes": 1, "depth": 1, "ms": 1, "lines": [{"pv": [], "cp": 1, "mate": 2}]}),
        json!({"t": "benched", "nps": 1}),
    ] {
        page.send(junk);
    }

    let ticket = server.engine.submit(job(&[], 1, 1000), Priority::Normal);
    let sent = page.job().await;
    page.answer(&sent, 6);
    assert_eq!(answer_of(ticket).await, Ok(found(6)));
    assert_eq!(server.engine.tier(), Some(200_000));

    for n in 0..150 {
        page.send(json!({"t": "noise", "n": n}));
    }
    page.closed().await;

    let engine = server.engine.clone();
    until("no hosts", move || engine.hosts() == 0).await;

    server.stop().await;
}
