//! The analysis queue, its routes and her check: a fake page answers every job, no engine and no network.

use std::fs;

use rukh_core::{Game, Variant};

use super::coach::{import, lichess, list, post_json, quiet, send, serve_in, Shape, TempFolder};
use super::engine::{FakePage, IDLE_MS};
use super::*;
use crate::coach::engine::Search;
use crate::coach::store::fnv64;
use rukh_coach::analysis::stamp;

const TIER: u64 = 200_000;

/// The QUIET game's moves as the game file stores them.
const QUIET_UCI: [&str; 12] = [
    "d2d4", "d7d5", "c2c4", "e7e6", "b1c3", "g8f6", "c1g5", "f8e7", "e2e3", "e8g8", "g1f3", "b8d7",
];

fn rukh() -> Vec<(&'static str, String)> {
    vec![("X-Rukh", "1".to_string())]
}

async fn get(port: u16, path: &str) -> (u16, Value) {
    let (status, _, body) = raw(port, "GET", path, &rukh(), "").await;
    (status, serde_json::from_str(&body).expect("a JSON answer"))
}

async fn post_empty(port: u16, path: &str) -> (u16, Value) {
    let (status, _, body) = send(port, path, &rukh(), b"").await;
    (status, serde_json::from_str(&body).expect("a JSON answer"))
}

/// Imports these games and names Maren Holt as her, so their side is known.
async fn her_games(port: u16, shapes: &[Shape<'_>]) {
    let text: String = shapes.iter().map(lichess).collect();
    let (status, answer) = import(port, text.as_bytes()).await;
    assert_eq!(status, 200, "{answer}");

    let (status, answer) =
        post_json(port, "/api/coach/names", json!({"names": ["Maren Holt"]})).await;
    assert_eq!(status, 200, "{answer}");
}

fn stranger(second: usize) -> Shape<'static> {
    Shape {
        white: "Odo Brask",
        black: "Pell Varn",
        ..quiet(second)
    }
}

/// Lines a real engine could give: legal moves of the job's position, best first.
fn reply(job: &Value) -> Value {
    let variant = if job["chess960"] == true {
        Variant::Chess960
    } else {
        Variant::Standard
    };

    let mut game = Game::from_fen(job["fen"].as_str().expect("a fen"), Some(variant))
        .expect("the job's position loads");
    for uci in job["moves"].as_array().expect("moves") {
        game.play(uci.as_str().expect("a move"))
            .expect("a legal move");
    }

    let asked: Vec<String> = job["searchmoves"]
        .as_array()
        .map(|moves| {
            moves
                .iter()
                .filter_map(|m| m.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let moves = if asked.is_empty() {
        game.legal_moves().into_iter().map(|m| m.uci).collect()
    } else {
        asked
    };

    let wanted = job["multipv"].as_u64().unwrap_or(1) as usize;
    let lines: Vec<Value> = if moves.is_empty() {
        vec![json!({"pv": [], "mate": 0})]
    } else {
        moves
            .iter()
            .take(wanted)
            .enumerate()
            .map(|(i, uci)| json!({"pv": [uci], "cp": 30 - 10 * i as i32}))
            .collect()
    };

    json!({"t": "result", "id": job["id"], "nodes": 100_213, "depth": 14, "ms": 5, "lines": lines})
}

/// Answers every job until `done` holds; returns the jobs seen.
async fn work_until(page: &mut FakePage, what: &str, done: impl Fn() -> bool) -> Vec<Value> {
    let deadline = Instant::now() + WAIT * 3;
    let mut jobs = Vec::new();

    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");

        if let Some(message) = page.within(Duration::from_millis(50)).await {
            if message["t"] == "job" {
                page.send(reply(&message));
                jobs.push(message);
            }
        }
    }

    jobs
}

/// Fails if the page is sent a job within `time`.
async fn no_job_for(page: &mut FakePage, time: Duration) {
    let deadline = Instant::now() + time;

    while Instant::now() < deadline {
        if let Some(message) = page.within(Duration::from_millis(50)).await {
            assert_ne!(message["t"], "job", "the page was sent {message}");
        }
    }
}

fn has(folder: &TempFolder, relative: &str) -> bool {
    folder.coach().join(relative).is_file()
}

fn game_fnv(folder: &TempFolder, id: &str) -> String {
    let bytes = fs::read(folder.coach().join(format!("games/{id}.json"))).expect("the game file");
    fnv64(&bytes)
}

/// An analysis file the queue takes as done, with this body.
fn fresh_file(folder: &TempFolder, id: &str, body: Value) {
    let mut file = json!({
        "v": 1, "game": id, "game_fnv": game_fnv(folder, id), "stamp": stamp(TIER), "complete": true,
    });

    for (key, value) in body.as_object().expect("a body object") {
        file[key] = value.clone();
    }

    folder.write(&format!("analysis/{id}.json"), &file.to_string());
}

fn fen_after(plies: usize) -> String {
    let mut game = Game::from_fen(INITIAL_FEN, Some(Variant::Standard)).expect("the start");
    for uci in &QUIET_UCI[..plies] {
        game.play(uci).expect("a legal move");
    }
    game.fen().to_string()
}

async fn open_page(server: &Running) -> FakePage {
    let page = FakePage::open(server.port, true, IDLE_MS, Some(610_000)).await;

    let engine = server.engine.clone();
    until("the page and the tier", move || {
        engine.hosts() == 1 && engine.tier().is_some()
    })
    .await;

    page
}

// ------------------------------------------------------------------ the queue

#[tokio::test]
async fn her_games_are_analysed_newest_first_and_each_file_written_whole() {
    let folder = TempFolder::new("analysis-run");
    let server = serve_in(&folder.path).await;
    her_games(server.port, &[quiet(1), quiet(2)]).await;

    let (status, before) = get(server.port, "/api/coach/analysis").await;
    assert_eq!(status, 200, "{before}");
    assert_eq!(
        before,
        json!({"done": 0, "total": 2, "paused": false, "running": false})
    );

    let mut page = open_page(&server).await;

    let jobs = work_until(&mut page, "the newest game's file", || {
        has(&folder, "analysis/g0002.json")
    })
    .await;
    assert!(
        !has(&folder, "analysis/g0001.json"),
        "the older game waits for the newer"
    );

    let first = &jobs[0];
    assert_eq!(first["fen"], INITIAL_FEN);
    assert_eq!(first["moves"], json!([]));
    assert_eq!(
        (first["multipv"].clone(), first["nodes"].clone()),
        (json!(2), json!(100_000))
    );
    assert!(jobs.iter().all(|job| job["chess960"] == false));
    assert!(jobs
        .iter()
        .any(|job| job["moves"] == json!(QUIET_UCI.to_vec())));

    let file = folder.json("analysis/g0002.json");
    assert_eq!(file["v"], 1);
    assert_eq!(file["game"], "g0002");
    assert_eq!(file["game_fnv"], game_fnv(&folder, "g0002"));
    assert_eq!(file["stamp"], stamp(TIER));
    assert_eq!(file["complete"], true);
    assert!(file["summary"].is_object(), "{file}");

    work_until(&mut page, "the older game's file", || {
        has(&folder, "analysis/g0001.json")
    })
    .await;
    no_job_for(&mut page, Duration::from_millis(300)).await;

    let (_, after) = get(server.port, "/api/coach/analysis").await;
    assert_eq!(
        after,
        json!({"done": 2, "total": 2, "paused": false, "running": false})
    );

    server.stop().await;
}

#[tokio::test]
async fn a_game_whose_side_is_unknown_is_passed_over_and_does_not_hold_the_queue() {
    let folder = TempFolder::new("analysis-unknown");
    let server = serve_in(&folder.path).await;
    her_games(server.port, &[quiet(1), stranger(2)]).await;

    let mut page = open_page(&server).await;
    work_until(&mut page, "her game's file", || {
        has(&folder, "analysis/g0001.json")
    })
    .await;
    no_job_for(&mut page, Duration::from_millis(300)).await;

    assert!(!has(&folder, "analysis/g0002.json"));

    let (_, status) = get(server.port, "/api/coach/analysis").await;
    assert_eq!(
        (status["done"].clone(), status["total"].clone()),
        (json!(1), json!(1))
    );

    server.stop().await;
}

#[tokio::test]
async fn pause_cancels_the_job_in_flight_and_holds_across_a_restart() {
    let folder = TempFolder::new("analysis-pause");
    let server = serve_in(&folder.path).await;
    her_games(server.port, &[quiet(1)]).await;

    let mut page = open_page(&server).await;
    let job = loop {
        let message = page.next().await;
        if message["t"] == "job" {
            break message;
        }
    };

    let (status, paused) = post_empty(server.port, "/api/coach/analysis/pause").await;
    assert_eq!((status, paused), (200, json!({"paused": true})));

    let cancel = page.next().await;
    assert_eq!(cancel, json!({"t": "cancel", "id": job["id"]}));

    no_job_for(&mut page, Duration::from_millis(300)).await;
    assert!(!has(&folder, "analysis/g0001.json"));
    assert_eq!(folder.json("state.json")["analysis_paused"], true);
    assert_eq!(folder.json("state.json")["next_game"], 2);

    let (_, status) = get(server.port, "/api/coach/analysis").await;
    assert_eq!(
        status,
        json!({"done": 0, "total": 1, "paused": true, "running": false})
    );

    drop(page);
    server.stop().await;

    let server = serve_in(&folder.path).await;
    let (_, status) = get(server.port, "/api/coach/analysis").await;
    assert_eq!(status["paused"], true);

    let mut page = open_page(&server).await;
    no_job_for(&mut page, Duration::from_millis(500)).await;

    let (status, resumed) = post_empty(server.port, "/api/coach/analysis/continue").await;
    assert_eq!((status, resumed), (200, json!({"paused": false})));
    assert_eq!(folder.json("state.json")["analysis_paused"], false);

    work_until(&mut page, "the file after continuing", || {
        has(&folder, "analysis/g0001.json")
    })
    .await;

    server.stop().await;
}

#[tokio::test]
async fn a_stale_stamp_or_a_changed_game_file_is_redone_and_a_fresh_file_is_kept() {
    let folder = TempFolder::new("analysis-stale");
    let server = serve_in(&folder.path).await;
    her_games(server.port, &[quiet(1), quiet(2), quiet(3)]).await;

    fresh_file(
        &folder,
        "g0003",
        json!({"summary": {"acc": 55.5}, "kept": true}),
    );
    fresh_file(&folder, "g0002", json!({"stamp": {}, "kept": true}));
    fresh_file(
        &folder,
        "g0001",
        json!({"game_fnv": "0000000000000000", "kept": true}),
    );

    let (_, status) = get(server.port, "/api/coach/analysis").await;
    assert_eq!(
        (status["done"].clone(), status["total"].clone()),
        (json!(1), json!(3))
    );

    let mut page = open_page(&server).await;
    let redone = |id: &str| folder.json(&format!("analysis/{id}.json"))["kept"].is_null();

    work_until(&mut page, "both files redone", || {
        redone("g0002") && redone("g0001")
    })
    .await;
    no_job_for(&mut page, Duration::from_millis(300)).await;

    assert_eq!(folder.json("analysis/g0003.json")["kept"], true);
    for id in ["g0001", "g0002"] {
        let file = folder.json(&format!("analysis/{id}.json"));
        assert_eq!(file["stamp"], stamp(TIER));
        assert_eq!(file["game_fnv"], game_fnv(&folder, id));
    }

    server.stop().await;
}

#[tokio::test]
async fn with_no_coach_folder_analysis_does_nothing_and_writes_nothing() {
    let folder = TempFolder::new("analysis-none");
    let server = serve_in(&folder.path).await;

    let mut page = open_page(&server).await;
    no_job_for(&mut page, Duration::from_millis(400)).await;

    let (status, answer) = get(server.port, "/api/coach/analysis").await;
    assert_eq!(status, 200);
    assert_eq!(
        answer,
        json!({"done": 0, "total": 0, "paused": false, "running": false})
    );

    let (status, answer) = get(server.port, "/api/coach/check").await;
    assert_eq!(status, 200);
    assert_eq!(answer, json!({"moments": [], "done": 0, "total": 0}));

    for path in folder.tree() {
        assert!(path.starts_with("boards/") || path == ".lock", "{path}");
    }

    server.stop().await;
}

// ------------------------------------------------------------------ the games list

#[tokio::test]
async fn before_a_page_connects_the_status_judges_files_by_the_stored_tier() {
    let folder = TempFolder::new("analysis-stored-tier");
    let server = serve_in(&folder.path).await;
    her_games(server.port, &[quiet(1), quiet(2)]).await;
    server.stop().await;

    let mut state = folder.json("state.json");
    state["engine_nps"] = json!(720_000);
    state["tier"] = json!(400_000);
    folder.write("state.json", &state.to_string());

    for id in ["g0001", "g0002"] {
        let mut file = json!({
            "v": 1, "game": id, "game_fnv": game_fnv(&folder, id), "stamp": stamp(400_000), "complete": true,
        });
        file["summary"] = json!({"acc": 80.0, "main": null});
        folder.write(&format!("analysis/{id}.json"), &file.to_string());
    }

    let server = serve_in(&folder.path).await;
    let (_, status) = get(server.port, "/api/coach/analysis").await;
    assert_eq!(status["done"], 2, "{status}");
    assert_eq!(status["total"], 2, "{status}");

    server.stop().await;
}

#[tokio::test]
async fn the_games_list_carries_accuracy_grade_and_main_from_fresh_files_only() {
    let folder = TempFolder::new("analysis-list");
    let server = serve_in(&folder.path).await;
    her_games(server.port, &[quiet(1), quiet(2), quiet(3)]).await;

    fresh_file(
        &folder,
        "g0003",
        json!({
            "moves": [{"ply": 6, "kind": "took_bait", "class": "blunder", "loss": 25.0}],
            "good": [],
            "summary": {"acc": 71.4, "grade": "great", "main": {"ply": 6, "good": false}},
        }),
    );
    fresh_file(
        &folder,
        "g0002",
        json!({"stamp": {}, "summary": {"acc": 60.0, "grade": "okay", "main": null}}),
    );

    let (status, answer) = list(server.port).await;
    assert_eq!(status, 200, "{answer}");

    let games = answer["games"].as_array().expect("games");
    let shown: Vec<Value> = games
        .iter()
        .map(|g| json!([g["id"], g["accuracy"], g["grade"], g["main"]]))
        .collect();

    assert_eq!(
        shown,
        vec![
            json!(["g0003", 71.4, "okay", {"ply": 6, "kind": "took_bait", "good": false}]),
            json!(["g0002", null, null, null]),
            json!(["g0001", null, null, null]),
        ]
    );

    server.stop().await;
}

// ------------------------------------------------------------------ the check

fn check_files(folder: &TempFolder) {
    fresh_file(
        folder,
        "g0002",
        json!({
            "positions": [{"ply": 2, "best": "g1f3"}, {"ply": 6, "best": "c1f4"}],
            "moves": [
                {"ply": 0, "kind": "other", "class": "inaccuracy", "loss": 6.0},
                {"ply": 2, "kind": "hung_piece", "class": "blunder", "loss": 30.0},
                {"ply": 6, "kind": "took_bait", "class": "blunder", "loss": 25.0},
                {"ply": 8, "kind": "hung_piece", "class": "mistake", "loss": 12.0},
            ],
            "good": [
                {"ply": 4, "kind": "bait_left", "move": "b1c3", "bait": "c4d5"},
                {"ply": 10, "kind": "only_move", "move": "g1f3"},
            ],
            "summary": {"acc": 70.0},
        }),
    );

    fresh_file(
        folder,
        "g0001",
        json!({
            "positions": [],
            "moves": [
                {"ply": 0, "kind": "missed_tactic", "class": "mistake", "loss": 11.0},
                {"ply": 2, "kind": "hung_piece", "class": "blunder", "loss": 40.0},
            ],
            "good": [],
            "summary": {"acc": 64.0},
        }),
    );
}

#[tokio::test]
async fn the_check_sample_is_spread_over_the_kinds_kept_and_its_verdicts_counted() {
    let folder = TempFolder::new("analysis-check");
    let server = serve_in(&folder.path).await;
    her_games(server.port, &[quiet(1), quiet(2)]).await;
    check_files(&folder);

    let (status, answer) = get(server.port, "/api/coach/check").await;
    assert_eq!(status, 200, "{answer}");

    let ids: Vec<&str> = answer["moments"]
        .as_array()
        .expect("moments")
        .iter()
        .map(|m| m["id"].as_str().expect("an id"))
        .collect();
    assert_eq!(
        ids,
        vec!["g0002@6", "g0001@2", "g0001@0", "g0002@2", "g0002@8", "g0002@4", "g0002@10"]
    );
    assert_eq!(
        (answer["done"].clone(), answer["total"].clone()),
        (json!(0), json!(7))
    );

    assert_eq!(
        answer["moments"][0],
        json!({
            "id": "g0002@6", "game": "g0002", "ply": 6, "fen": fen_after(6), "move": "Bg5",
            "uci": "c1g5", "kind": "took_bait", "good": false, "better": "Bf4", "bait": null,
            "you": "white", "verdict": null,
        })
    );
    assert_eq!(answer["moments"][3]["better"], "Nf3");
    assert_eq!(answer["moments"][5]["move"], "Nc3");
    assert_eq!(answer["moments"][5]["bait"], "cxd5");
    assert_eq!(answer["moments"][5]["better"], Value::Null);

    fresh_file(
        &folder,
        "g0001",
        json!({"moves": [{"ply": 4, "kind": "missed_mate", "class": "blunder", "loss": 90.0}]}),
    );
    let (_, again) = get(server.port, "/api/coach/check").await;
    assert_eq!(again, answer, "the sample does not change under her");

    let verdict = |id: &str, verdict: &str| json!({"id": id, "verdict": verdict});
    let (status, done) =
        post_json(server.port, "/api/coach/check", verdict("g0002@6", "right")).await;
    assert_eq!((status, done), (200, json!({"done": 1, "total": 7})));

    let (_, done) = post_json(server.port, "/api/coach/check", verdict("g0002@6", "wrong")).await;
    assert_eq!(done, json!({"done": 1, "total": 7}));

    let (_, done) = post_json(
        server.port,
        "/api/coach/check",
        verdict("g0002@10", "unsure"),
    )
    .await;
    assert_eq!(done, json!({"done": 2, "total": 7}));

    let (status, refused) =
        post_json(server.port, "/api/coach/check", verdict("g0009@1", "right")).await;
    assert_eq!(status, 404, "{refused}");
    assert_eq!(refused["error"]["code"], "unknown_moment");

    let (status, refused) =
        post_json(server.port, "/api/coach/check", verdict("g0002@6", "maybe")).await;
    assert_eq!(status, 400, "{refused}");

    assert_eq!(folder.read("check.jsonl").lines().count(), 3);

    let (_, after) = get(server.port, "/api/coach/check").await;
    assert_eq!(after["moments"][0]["verdict"], "wrong");
    assert_eq!(after["moments"][6]["verdict"], "unsure");
    assert_eq!(after["moments"][1]["verdict"], Value::Null);
    assert_eq!(
        (after["done"].clone(), after["total"].clone()),
        (json!(2), json!(7))
    );

    server.stop().await;
}

#[tokio::test]
async fn the_check_waits_while_games_wait_and_its_sample_is_not_full() {
    let folder = TempFolder::new("analysis-check-wait");
    let server = serve_in(&folder.path).await;
    her_games(server.port, &[quiet(1), quiet(2), quiet(3)]).await;
    check_files(&folder);

    let (status, answer) = get(server.port, "/api/coach/check").await;
    assert_eq!(status, 200);
    assert_eq!(answer, json!({"moments": [], "done": 0, "total": 0}));
    assert!(!has(&folder, "check.json"));

    let (status, refused) = post_json(
        server.port,
        "/api/coach/check",
        json!({"id": "g0002@6", "verdict": "right"}),
    )
    .await;
    assert_eq!(status, 404, "{refused}");

    server.stop().await;
}

// ------------------------------------------------------------------ refusals

#[tokio::test]
async fn the_new_routes_need_their_header_once_and_write_nothing_when_refused() {
    let folder = TempFolder::new("analysis-refused");
    let server = serve_in(&folder.path).await;
    let port = server.port;

    let routes = [
        ("GET", "/api/coach/analysis"),
        ("POST", "/api/coach/analysis/pause"),
        ("POST", "/api/coach/analysis/continue"),
        ("GET", "/api/coach/check"),
        ("POST", "/api/coach/check"),
    ];

    for (method, path) in routes {
        for headers in [
            vec![("Content-Type", "application/json".to_string())],
            vec![
                ("X-Rukh", "1".to_string()),
                ("X-Rukh", "1".to_string()),
                ("Content-Type", "application/json".to_string()),
            ],
            vec![
                ("X-Rukh", "yes".to_string()),
                ("Content-Type", "application/json".to_string()),
            ],
        ] {
            let body = "{\"id\":\"g0001@1\",\"verdict\":\"right\"}";
            let (status, _, text) = raw(port, method, path, &headers, body).await;
            assert_eq!(status, 403, "{method} {path} {headers:?}: {text}");
            assert!(text.contains("no_rukh_header"), "{text}");
        }

        let foreign = [
            ("X-Rukh", "1".to_string()),
            ("Origin", "http://evil.example".to_string()),
        ];
        let (status, _, text) = raw(port, method, path, &foreign, "").await;
        assert_eq!(status, 403, "{method} {path}: {text}");
        assert!(text.contains("Rukh only answers"), "{text}");
    }

    for path in folder.tree() {
        assert!(path.starts_with("boards/") || path == ".lock", "{path}");
    }

    server.stop().await;
}
