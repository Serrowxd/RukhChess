//! The analysis rules on hand-made positions and invented engine searches.

use rukh_coach::analysis::grade::{grade_with, parse_grading, Grade, GRADING_TEXT};
use rukh_coach::analysis::openings::{book, opening_of};
use rukh_coach::analysis::phase::{phases, Phase};
use rukh_coach::analysis::see::see;
use rukh_coach::analysis::winpct::{
    accuracy, class, game_accuracy, loss, weights, win, win_of_cp, Class,
};
use rukh_coach::analysis::{
    analyse, bait_probes, confirm_probes, fen_before, is_stale, needs_engine, scan_probes, stamp,
    stored, threat_probes, Inputs, Positions, Scored, Searched,
};
use rukh_coach::game::Side;
use rukh_coach::rules;
use serde_json::{json, Value};
use shakmaty::fen::Fen;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, Position};

const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.05
}

fn pv(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_string).collect()
}

fn ucis(text: &str) -> Vec<String> {
    pv(text)
}

/// A search from lines of "moves" and a centipawn score for the side to move.
fn s(lines: &[(&str, i32)]) -> Searched {
    Searched {
        lines: lines
            .iter()
            .map(|(m, cp)| (pv(m), Scored::cp(*cp)))
            .collect(),
        depth: 12,
        nodes: 100_000,
    }
}

fn mate(line: &str, n: i32) -> Searched {
    Searched {
        lines: vec![(pv(line), Scored::mate(n))],
        depth: 12,
        nodes: 100_000,
    }
}

fn position(fen: &str) -> Chess {
    Fen::from_ascii(fen.as_bytes())
        .unwrap()
        .into_position(CastlingMode::Standard)
        .unwrap()
}

fn play(pos: &Chess, uci: &str) -> Chess {
    let m = UciMove::from_ascii(uci.as_bytes())
        .unwrap()
        .to_move(pos)
        .unwrap();
    pos.clone().play(m).unwrap()
}

struct Case {
    fen: &'static str,
    moves: Vec<String>,
    you: Side,
    scan: Vec<Searched>,
    confirm: Vec<(usize, Searched)>,
    threat: Vec<(usize, Searched)>,
    bait: Vec<(usize, Searched)>,
    clocks: Option<Vec<Option<u64>>>,
    base_s: Option<u32>,
}

impl Case {
    fn new(fen: &'static str, moves: &str, scan: Vec<Searched>) -> Case {
        Case {
            fen,
            moves: ucis(moves),
            you: Side::White,
            scan,
            confirm: Vec::new(),
            threat: Vec::new(),
            bait: Vec::new(),
            clocks: None,
            base_s: None,
        }
    }

    fn game(&self) -> Positions<'_> {
        Positions {
            start_fen: self.fen,
            chess960: false,
            moves: &self.moves,
        }
    }

    fn inputs(&self) -> Inputs<'_> {
        Inputs {
            game: self.game(),
            you: self.you,
            clocks: self.clocks.as_deref(),
            base_s: self.base_s,
            scan: &self.scan,
            confirm: &self.confirm,
            threat: &self.threat,
            bait: &self.bait,
        }
    }

    fn run(&self) -> Value {
        analyse(&self.inputs(), &[])
    }
}

fn move_at(file: &Value, ply: usize) -> Value {
    file["moves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["ply"] == json!(ply))
        .cloned()
        .unwrap_or(Value::Null)
}

fn kind_at(file: &Value, ply: usize) -> Value {
    move_at(file, ply)["kind"].clone()
}

fn good_kinds(file: &Value) -> Vec<String> {
    file["good"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["kind"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn win_percent_matches_the_published_curve() {
    assert!(near(win_of_cp(0), 50.0));
    assert!(near(win_of_cp(100), 59.10));
    assert!(near(win_of_cp(300), 75.11));
    assert!(near(win_of_cp(-300), 24.89));
    assert!(near(win_of_cp(1000), 97.54));
    assert!(near(win_of_cp(5000), win_of_cp(1000)));

    assert!(near(win(Scored::mate(3)), 97.54));
    assert!(near(win(Scored::mate(-3)), 2.46));
    assert!(near(win(Scored::cp(-2000)), 2.46));
}

#[test]
fn accuracy_matches_the_published_formula() {
    assert!(near(accuracy(0.0), 100.0));
    assert!(near(accuracy(10.0), 63.58));
    assert!(near(accuracy(25.0), 31.57));
    assert_eq!(accuracy(100.0), 0.0);

    assert_eq!(loss(40.0, 60.0), 0.0);
    assert!(near(loss(75.11, 50.0), 25.11));
}

#[test]
fn classes_by_loss() {
    let cp = Scored::cp;
    assert_eq!(class(cp(0), cp(0), 4.9), None);
    assert_eq!(class(cp(0), cp(0), 5.0), Some(Class::Inaccuracy));
    assert_eq!(class(cp(0), cp(0), 10.0), Some(Class::Mistake));
    assert_eq!(class(cp(0), cp(0), 15.0), Some(Class::Blunder));
}

#[test]
fn the_mate_rules_table() {
    let cp = Scored::cp;
    let m = Scored::mate;

    assert_eq!(class(cp(-1000), m(-3), 0.0), Some(Class::Inaccuracy));
    assert_eq!(class(cp(-800), m(-3), 0.0), Some(Class::Mistake));
    assert_eq!(class(cp(50), m(-3), 40.0), Some(Class::Blunder));

    assert_eq!(class(m(3), cp(1200), 0.0), Some(Class::Inaccuracy));
    assert_eq!(class(m(3), cp(800), 0.0), Some(Class::Mistake));
    assert_eq!(class(m(3), cp(100), 38.0), Some(Class::Blunder));

    assert_eq!(class(m(3), m(5), 0.0), None);
    assert_eq!(class(m(3), m(-2), 95.0), Some(Class::Blunder));
    assert_eq!(class(m(-5), m(-2), 0.0), None);
}

#[test]
fn per_game_accuracy_on_a_fixed_series() {
    assert_eq!(weights(&[50.0, 60.0, 40.0, 50.0]), vec![5.0, 10.0, 5.0]);
    assert_eq!(weights(&[50.0, 50.0, 50.0]), vec![0.5, 0.5]);

    let long: Vec<f64> = (0..31).map(|i| f64::from(i % 7) * 10.0).collect();
    let w = weights(&long);
    assert_eq!(w.len(), 30);
    assert_eq!(w[0], w[1]);

    let acc = game_accuracy(&[(100.0, 1.0), (50.0, 1.0)]).unwrap();
    assert!(near(acc, (75.0 + 2.0 / (0.01 + 0.02)) / 2.0));

    let weighted = game_accuracy(&[(100.0, 3.0), (40.0, 1.0)]).unwrap();
    assert!(near(weighted, (85.0 + 2.0 / (0.01 + 0.025)) / 2.0));

    let zero = game_accuracy(&[(100.0, 1.0), (0.0, 1.0)]).unwrap();
    assert!(near(zero, (50.0 + 2.0 / (0.01 + 1.0)) / 2.0));

    assert_eq!(game_accuracy(&[]), None);
}

#[test]
fn phases_by_material() {
    let start = position(START);
    let middle = position("r1bqk2r/pppp1ppp/8/8/8/8/PPPP1PPP/R1BQK2R w KQkq - 0 1");
    let sparse = position("r3k2r/pppppppp/2nqbbn1/8/8/2NQBBN1/PPPPPPPP/R3K2R w KQkq - 0 1");
    let end = position("4k3/pppp1ppp/8/8/8/8/PPPP1PPP/R3K2R w KQ - 0 1");

    assert_eq!(phases(std::slice::from_ref(&start)), vec![Phase::Opening]);
    assert_eq!(phases(std::slice::from_ref(&middle)), vec![Phase::Middle]);
    assert_eq!(phases(&[sparse]), vec![Phase::Middle]);
    assert_eq!(phases(std::slice::from_ref(&end)), vec![Phase::End]);

    assert_eq!(
        phases(&[start.clone(), middle.clone(), start, end]),
        vec![Phase::Opening, Phase::Middle, Phase::Middle, Phase::End]
    );
}

#[test]
fn the_exchange_count() {
    let see_of = |fen: &str, uci: &str| {
        let pos = position(fen);
        let m = UciMove::from_ascii(uci.as_bytes())
            .unwrap()
            .to_move(&pos)
            .unwrap();
        see(&pos, m)
    };

    assert_eq!(see_of("4k3/8/4p3/3n4/4P3/8/8/4K3 w - - 0 1", "e4d5"), 2);
    assert_eq!(see_of("6k1/8/4p3/3p4/8/8/8/3Q2K1 w - - 0 1", "d1d5"), -8);
    assert_eq!(see_of("n5k1/8/8/8/8/8/8/R5K1 w - - 0 1", "a1a8"), 3);
    assert_eq!(see_of("6k1/8/1b6/8/8/5N2/8/6K1 w - - 0 1", "f3d4"), -3);
    assert_eq!(see_of("3r2k1/8/8/3p4/8/8/3R4/3R2K1 w - - 0 1", "d2d5"), 1);
    assert_eq!(see_of("3r2k1/8/8/3p4/8/8/3R4/6K1 w - - 0 1", "d2d5"), -4);
    assert_eq!(see_of("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1", "e5d6"), 1);
    assert_eq!(see_of("6k1/8/8/8/8/8/5q2/6K1 w - - 0 1", "g1f2"), 9);
}

#[test]
fn the_position_before_a_move() {
    let moves = ucis("e2e4 e7e5 g1f3");
    let game = Positions {
        start_fen: START,
        chess960: false,
        moves: &moves,
    };

    assert_eq!(fen_before(&game, 0).unwrap(), START);
    assert_eq!(
        fen_before(&game, 2).unwrap(),
        "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2"
    );
    assert!(fen_before(&game, 4).is_err());

    let bad = ucis("e2e5");
    let game = Positions {
        moves: &bad,
        ..game
    };
    assert!(fen_before(&game, 1).is_err());
}

const BAIT: &str = "6k1/8/4p3/3p4/8/8/8/3Q2K1 w - - 0 1";

#[test]
fn took_bait_a_capture_that_costs_more() {
    let case = Case::new(
        BAIT,
        "d1d5",
        vec![
            s(&[("g1f2 g8f7", 0), ("g1h2 g8f7", -5)]),
            s(&[("e6d5 g1f2", 900), ("g8f7 d5e6", -700)]),
        ],
    );
    let file = case.run();

    assert_eq!(kind_at(&file, 0), json!("took_bait"));
    assert_eq!(move_at(&file, 0)["class"], json!("blunder"));
    assert_eq!(move_at(&file, 0)["detail"]["cost"], json!(8));
    assert_eq!(file["summary"]["kinds"]["took_bait"], json!(1));
}

#[test]
fn took_bait_not_for_a_capture_that_really_wins() {
    let case = Case::new(
        "6k1/8/8/3p4/8/8/8/3Q2K1 w - - 0 1",
        "d1d5",
        vec![
            s(&[("g1f2 g8f7", 300), ("d1d5 g8f7", 290)]),
            s(&[("g8f7 d5d7 f7f6", 0), ("g8h7 d5d7", -10)]),
        ],
    );
    let file = case.run();

    assert_eq!(kind_at(&file, 0), json!("endgame"));
}

const SAC: &str = "4r1k1/8/8/8/7n/8/8/3Q2K1 w - - 0 1";

#[test]
fn missed_sacrifice_their_sacrifice_wins() {
    let case = Case::new(
        SAC,
        "d1d2",
        vec![
            s(&[("g1f1 g8f7", 100), ("d1e1 e8e1", 90)]),
            s(&[("e8e1 d2e1 h4f3 g1h1 f3e1", 400), ("g8f7 d2d7", 0)]),
        ],
    );
    let file = case.run();

    assert_eq!(kind_at(&file, 0), json!("missed_sacrifice"));
    assert_eq!(move_at(&file, 0)["detail"]["see"], json!(-5));
    assert_eq!(move_at(&file, 0)["detail"]["cost"], json!(4));
}

#[test]
fn missed_sacrifice_not_when_the_sacrifice_fails() {
    let case = Case::new(
        SAC,
        "d1d2",
        vec![
            s(&[("g1f1 g8f7", 100), ("d1e1 e8e1", 90)]),
            s(&[("e8e1 d2e1 g8f7 e1e7", 400), ("g8f7 d2d7", 0)]),
        ],
    );
    let file = case.run();

    assert_ne!(kind_at(&file, 0), json!("missed_sacrifice"));
    assert_eq!(kind_at(&file, 0), json!("endgame"));
}

#[test]
fn missed_threat_the_loss_was_already_coming() {
    let mut case = Case::new(
        "6k1/8/1b6/8/3N4/8/8/6K1 w - - 0 1",
        "g1h1",
        vec![
            s(&[("d4f5 g8f7", 0), ("d4e6 g8f7", -10)]),
            s(&[("b6d4 h1g2", 300), ("g8f7 h1g2", 0)]),
        ],
    );
    case.threat = vec![(0, s(&[("b6d4 g1h1", 300)]))];
    let file = case.run();

    assert_eq!(kind_at(&file, 0), json!("missed_threat"));
    assert_eq!(move_at(&file, 0)["detail"]["threat"], json!("b6d4"));
    assert_eq!(file["positions"][0]["threat"]["wins"], json!(3));
}

#[test]
fn hung_piece_her_own_move_left_it() {
    let mut case = Case::new(
        "6k1/8/1b6/8/8/5N2/8/6K1 w - - 0 1",
        "f3d4",
        vec![
            s(&[("g1f2 g8f7", 0), ("f3e5 g8f8", -10)]),
            s(&[("b6d4 g1f1", 300), ("g8f7 g1f1", 0)]),
        ],
    );
    case.threat = vec![(0, s(&[("g8f7 g1f1", 0)]))];
    let file = case.run();

    assert_eq!(kind_at(&file, 0), json!("hung_piece"));
    let detail = &move_at(&file, 0)["detail"];
    assert_eq!(detail["piece"], json!("N"));
    assert_eq!(detail["square"], json!("d4"));
    assert_eq!(detail["see"], json!(3));
    assert_eq!(detail["how"], json!("moved_into_attack"));
    assert_eq!(detail["after"], json!("quiet"));
}

const TACTIC: &str = "n5k1/8/8/8/8/8/8/R5K1 w - - 0 1";

#[test]
fn missed_tactic_a_clear_win_left() {
    let case = Case::new(
        TACTIC,
        "g1h1",
        vec![
            s(&[("a1a8 g8f7", 300), ("g1h1 a8b6", 0)]),
            s(&[("a8b6 h1g1", 0), ("g8f7 a1a8", -300)]),
        ],
    );
    let file = case.run();

    assert_eq!(kind_at(&file, 0), json!("missed_tactic"));
    assert_eq!(move_at(&file, 0)["detail"]["wins"], json!(3));
}

#[test]
fn missed_mate_and_its_class() {
    let case = Case::new(
        TACTIC,
        "g1h1",
        vec![mate("a1a8", 2), s(&[("a8b6 h1g1", 0), ("g8f7 a1a8", -300)])],
    );
    let file = case.run();

    assert_eq!(kind_at(&file, 0), json!("missed_mate"));
    assert_eq!(move_at(&file, 0)["class"], json!("blunder"));
}

#[test]
fn endgame_and_other() {
    let end = Case::new(
        "8/5k2/8/8/8/8/4PK2/8 w - - 0 1",
        "e2e4",
        vec![
            s(&[("f2e3 f7e6", 300), ("e2e4 f7e6", 290)]),
            s(&[("f7e6 f2e3", 0), ("f7e7 f2e3", -10)]),
        ],
    );
    assert_eq!(kind_at(&end.run(), 0), json!("endgame"));

    let other = Case::new(
        START,
        "g1h3",
        vec![
            s(&[("e2e4 e7e5", 300), ("d2d4 d7d5", 290)]),
            s(&[("e7e5 e2e4", 0), ("d7d5 d2d4", -10)]),
        ],
    );
    let file = other.run();
    assert_eq!(kind_at(&file, 0), json!("other"));
    assert_eq!(move_at(&file, 0)["phase"], json!("opening"));
}

#[test]
fn an_inaccuracy_has_no_kind() {
    let case = Case::new(
        START,
        "g1h3",
        vec![
            s(&[("e2e4 e7e5", 100), ("d2d4 d7d5", 90)]),
            s(&[("e7e5 e2e4", 0), ("d7d5 d2d4", -10)]),
        ],
    );
    let m = move_at(&case.run(), 0);

    assert_eq!(m["class"], json!("inaccuracy"));
    assert_eq!(m["kind"], json!(null));
    assert_eq!(m["loss"], json!(9.1));
}

fn clock_case(base: u32, clock_ms: u64) -> Case {
    let mut case = Case::new(
        START,
        "e2e4 e7e5 g1h3",
        vec![
            s(&[("e2e4 e7e5", 30)]),
            s(&[("e7e5 g1f3", -30)]),
            s(&[("g1f3 b8c6", 300), ("d2d4 e5d4", 290)]),
            s(&[("b8c6 d2d4", 0)]),
        ],
    );
    case.clocks = Some(vec![Some(clock_ms), Some(clock_ms), Some(clock_ms)]);
    case.base_s = Some(base);
    case
}

#[test]
fn time_trouble_only_with_clocks_and_never_bullet_or_daily() {
    let file = clock_case(600, 20_000).run();
    assert_eq!(move_at(&file, 2)["time_trouble"], json!(true));
    assert_eq!(file["summary"]["time_trouble_moves"], json!(1));

    assert_eq!(
        move_at(&clock_case(600, 40_000).run(), 2)["time_trouble"],
        json!(false)
    );
    assert_eq!(
        move_at(&clock_case(120, 5_000).run(), 2)["time_trouble"],
        json!(false)
    );

    let mut daily = clock_case(600, 20_000);
    daily.base_s = None;
    assert_eq!(move_at(&daily.run(), 2)["time_trouble"], json!(false));

    let mut none = clock_case(600, 20_000);
    none.clocks = None;
    assert_eq!(move_at(&none.run(), 2)["time_trouble"], json!(false));
}

const BACK_RANK: &str = "r5k1/8/8/3p4/8/8/5PPP/3R2K1 w - - 0 1";

fn back_rank(bait: Searched) -> Case {
    let mut case = Case::new(
        BACK_RANK,
        "h2h3",
        vec![
            s(&[("h2h3 g8f8", 0), ("g2g3 g8f8", -10)]),
            s(&[("g8f8 d1d5", 0), ("g8f7 d1d5", -5)]),
        ],
    );
    case.bait = vec![(0, bait)];
    case
}

#[test]
fn bait_left_she_did_not_take_it() {
    let file = back_rank(mate("d1d5 a8a1 d5d1 a1d1", -2)).run();

    assert_eq!(good_kinds(&file), vec!["bait_left"]);
    assert_eq!(file["good"][0]["bait"], json!("d1d5"));
    assert_eq!(file["good"][0]["mates"], json!(true));
    assert_eq!(file["summary"]["good"]["bait_left"], json!(1));
    assert_eq!(
        file["summary"]["main"],
        json!({"ply": 0, "kind": "bait_left", "good": true})
    );

    let cost = back_rank(s(&[("d1d5 a8a1 d5d1 a1d1", -900)])).run();
    assert_eq!(good_kinds(&cost), vec!["bait_left"]);
    assert_eq!(cost["good"][0]["cost"], json!(4));
}

#[test]
fn bait_left_not_when_the_capture_wins() {
    let file = back_rank(s(&[("d1d5 g8f8", 100)])).run();
    assert!(good_kinds(&file).is_empty());
}

#[test]
fn only_move_found() {
    let case = Case::new(
        TACTIC,
        "a1a8",
        vec![
            s(&[("a1a8 g8f7", 300), ("g1h1 a8b6", 0)]),
            s(&[("g8f7 a8a7", -300)]),
        ],
    );
    let file = case.run();

    assert_eq!(good_kinds(&file), vec!["only_move"]);
    assert_eq!(file["summary"]["main"]["kind"], json!("only_move"));
}

#[test]
fn only_move_not_for_a_plain_recapture() {
    let mut case = Case::new(
        "3qk3/8/8/3p4/4P3/8/8/4K3 w - - 0 1",
        "e4d5 d8d5",
        vec![
            s(&[("e4d5 d8d5", 0)]),
            s(&[("d8d5 e1e2", 0), ("e8e7 d5d6", -800)]),
            s(&[("e1e2 d5e5", 0)]),
        ],
    );
    case.you = Side::Black;

    assert!(good_kinds(&case.run()).is_empty());
}

#[test]
fn the_main_moment_is_the_costliest_mistake() {
    let mut case = clock_case(600, 100_000);
    case.scan[0] = s(&[("e2e4 e7e5", 400), ("d2d4 d7d5", 100)]);
    case.scan[1] = s(&[("e7e5 g1f3", 0)]);
    let file = case.run();

    assert_eq!(file["summary"]["main"]["ply"], json!(0));
    assert_eq!(file["summary"]["main"]["good"], json!(false));
}

#[test]
fn opening_names_from_the_list() {
    let book = book();
    assert_eq!(book.rows, 3865);
    assert_eq!(book.unread, 0);

    let replay = |moves: &str| {
        let mut all = vec![position(START)];
        for m in moves.split_whitespace() {
            let next = play(all.last().unwrap(), m);
            all.push(next);
        }
        all
    };

    let (italian, ply) = opening_of(&replay("e2e4 e7e5 g1f3 b8c6 f1c4 h7h6 a2a3")).unwrap();
    assert_eq!(italian.name, "Italian Game: Anti-Fried Liver Defense");
    assert_eq!(italian.family(), "Italian Game");
    assert_eq!(italian.eco, "C50");
    assert_eq!(ply, 6);

    let (moved, ply) = opening_of(&replay("g1f3 b8c6 e2e4 e7e5 f1c4")).unwrap();
    assert_eq!(moved.name, "Italian Game");
    assert_eq!(ply, 5);

    assert!(opening_of(&replay("")).is_none());
}

#[test]
fn the_opening_lands_in_the_summary() {
    let moves = ucis("e2e4 e7e5 g1f3 b8c6 f1c4");
    let scan: Vec<Searched> = (0..6).map(|_| s(&[("a2a3", 0)])).collect();
    let case = Case {
        moves,
        ..Case::new(START, "", scan)
    };

    assert_eq!(
        case.run()["summary"]["opening"],
        json!({"eco": "C50", "name": "Italian Game", "family": "Italian Game", "matched_ply": 5})
    );
}

#[test]
fn the_grading_file_is_valid() {
    let grading = parse_grading(GRADING_TEXT).expect("data/grading.json parses and is ordered");
    assert_eq!(grading.window, 50);
    assert_eq!(grading.minimum, 10);

    assert!(parse_grading("{").is_none());
    assert!(parse_grading(r#"{"v":1,"window":50,"minimum":10}"#).is_none());
    assert!(parse_grading(
        r#"{"v":1,"window":50,"minimum":10,"bands":{"great":1,"good":2,"okay":3},"fallback":{"great":85,"good":75,"okay":60}}"#
    )
    .is_none());
}

#[test]
fn grade_bands_and_the_fallback() {
    let grading = parse_grading(GRADING_TEXT).unwrap();
    let few = [70.0; 9];

    assert_eq!(grade_with(&grading, 85.0, &few), Grade::Great);
    assert_eq!(grade_with(&grading, 80.0, &few), Grade::Good);
    assert_eq!(grade_with(&grading, 60.0, &few), Grade::Okay);
    assert_eq!(grade_with(&grading, 59.9, &[]), Grade::Tough);

    let ten = [70.0; 10];
    assert_eq!(grade_with(&grading, 78.0, &ten), Grade::Great);
    assert_eq!(grade_with(&grading, 72.0, &ten), Grade::Good);
    assert_eq!(grade_with(&grading, 64.0, &ten), Grade::Okay);
    assert_eq!(grade_with(&grading, 63.9, &ten), Grade::Tough);

    let mut long = vec![70.0; 50];
    long.extend([10.0; 30]);
    assert_eq!(grade_with(&grading, 72.0, &long), Grade::Good);
}

fn italian_case() -> Case {
    let moves = ucis("e2e4 e7e5 g1f3 b8c6 f1c4 g8f6 f3g5 d7d5 e4d5 f6d5 g5f7");
    let scan = vec![
        s(&[("e2e4 e7e5", 30), ("d2d4 d7d5", 25)]),
        s(&[("e7e5 g1f3", -30), ("c7c5 g1f3", -35)]),
        s(&[("g1f3 b8c6", 35), ("f1c4 g8f6", 30)]),
        s(&[("b8c6 f1b5", -35), ("g8f6 f3e5", -40)]),
        s(&[("f1b5 a7a6", 40), ("f1c4 g8f6", 35)]),
        s(&[("g8f6 f3g5", -30), ("f8c5 c2c3", -40)]),
        s(&[("f3g5 d7d5", 60), ("d2d3 f8e7", 30)]),
        s(&[("d7d5 e4d5", -70), ("f8c5 g5f7", -250)]),
        s(&[("e4d5 f6d5", 60), ("c4d5 f6d5", 20)]),
        s(&[("c6a5 c4b5", 0), ("f6d5 g5f7", -200)]),
        s(&[("d1f3 c8e6", 300), ("g5f7 e8f7", 200)]),
        s(&[("e8f7 d1f3", 150), ("d8f6 f7h8", -100)]),
    ];
    let mut case = Case {
        moves,
        ..Case::new(START, "", scan)
    };
    case.confirm = vec![(
        10,
        s(&[("d1f3 c8e6", 320), ("g5f7 e8f7", 210), ("d2d4 e5d4", 150)]),
    )];
    case.threat = vec![(10, s(&[("d8g5 d1g4", 600)]))];
    case
}

#[test]
fn the_same_inputs_give_the_same_bytes() {
    let case = italian_case();
    let a = serde_json::to_string(&analyse(&case.inputs(), &[71.0, 64.5])).unwrap();
    let b = serde_json::to_string(&analyse(&case.inputs(), &[71.0, 64.5])).unwrap();
    assert_eq!(a, b);
}

#[test]
fn the_file_is_worked_out_again_from_its_positions() {
    let case = italian_case();
    let first = analyse(&case.inputs(), &[]);

    let kept = stored(&first).expect("the positions keep every search");
    assert_eq!(kept.scan, case.scan);
    assert_eq!(kept.confirm, case.confirm);
    assert_eq!(kept.threat, case.threat);

    let again = Inputs {
        scan: &kept.scan,
        confirm: &kept.confirm,
        threat: &kept.threat,
        bait: &kept.bait,
        ..case.inputs()
    };
    assert_eq!(
        serde_json::to_string(&analyse(&again, &[])).unwrap(),
        serde_json::to_string(&first).unwrap()
    );
}

#[test]
fn a_whole_game_has_a_summary() {
    let file = italian_case().run();
    let summary = &file["summary"];

    assert_eq!(file["complete"], json!(true));
    assert_eq!(file["positions"].as_array().unwrap().len(), 12);
    assert_eq!(file["positions"][10]["verified"], json!(true));
    assert_eq!(file["positions"][10]["cp"], json!(320));
    assert!(summary["acc"].as_f64().is_some());
    assert_eq!(summary["opening"]["family"], json!("Italian Game"));
    assert_eq!(summary["kinds"].as_object().unwrap().len(), 8);
    assert!(summary["grade"].as_str().is_some());
}

#[test]
fn an_unknown_position_leaves_the_file_incomplete() {
    let mut case = italian_case();
    case.scan[5] = Searched::default();
    let file = case.run();

    assert_eq!(file["complete"], json!(false));
    assert_eq!(stored(&file).unwrap().scan.len(), 12);
}

#[test]
fn a_mate_on_the_board_is_not_probed() {
    let moves = ucis("f2f3 e7e5 g2g4 d8h4");
    let game = Positions {
        start_fen: START,
        chess960: false,
        moves: &moves,
    };
    let probes = scan_probes(&game, rules::SCAN_NODES);

    assert_eq!(probes.len(), 4);
    assert_eq!(probes[3].moves, ucis("f2f3 e7e5 g2g4"));
    assert!(probes.iter().all(|p| p.multipv == 2 && p.nodes == 100_000));
    assert!(probes
        .iter()
        .all(|p| p.fen == START && p.searchmoves.is_empty()));

    let scan: Vec<Searched> = (0..4).map(|_| s(&[("a2a3", 0)])).collect();
    let mut case = Case {
        moves,
        ..Case::new(START, "", scan)
    };
    case.scan[3] = mate("d8h4", 1);
    let file = case.run();
    assert_eq!(file["positions"][4]["end"], json!("checkmate"));
    assert_eq!(file["complete"], json!(true));
    assert_eq!(file["summary"]["had_lost"], json!(true));
}

#[test]
fn confirm_and_threat_probes() {
    let case = italian_case();
    let game = case.game();

    let confirm = confirm_probes(&game, Side::White, &case.scan, 200_000);
    let plies: Vec<usize> = confirm.iter().map(|p| p.ply).collect();
    assert_eq!(plies, vec![10]);
    assert_eq!(confirm[0].multipv, 3);
    assert_eq!(confirm[0].nodes, 200_000);
    assert_eq!(confirm[0].moves.len(), 10);

    let black = confirm_probes(&game, Side::Black, &case.scan, 200_000);
    assert!(black.iter().all(|p| p.ply % 2 == 1));

    let threat = threat_probes(&game, Side::White, &[10], 100_000);
    assert_eq!(threat.len(), 1);
    assert!(threat[0].moves.is_empty());
    assert_eq!(threat[0].multipv, 1);
    assert!(threat[0].fen.contains(" b "));
    assert!(!threat[0].fen.contains(" w "));
}

#[test]
fn no_threat_probe_while_in_check() {
    let moves = ucis("e2e4 f7f6 d2d4 g7g5 d1h5");
    let game = Positions {
        start_fen: START,
        chess960: false,
        moves: &moves,
    };

    assert!(threat_probes(&game, Side::Black, &[5], 100_000).is_empty());
    assert_eq!(threat_probes(&game, Side::Black, &[3], 100_000).len(), 1);
}

#[test]
fn bait_probes_at_most_three_with_the_capture_alone() {
    let moves = ucis("g1h1 g8h8 h1g1 h8g8 g1h1 g8h8 h1g1 h8g8");
    let fen = "6k1/p7/8/8/8/8/8/R5K1 w - - 0 1";
    let game = Positions {
        start_fen: fen,
        chess960: false,
        moves: &moves,
    };
    let scan: Vec<Searched> = (0..9)
        .map(|_| s(&[("a1a2 g8f8", 0), ("a1b1", 0)]))
        .collect();

    let probes = bait_probes(&game, Side::White, &scan, 200_000);
    assert_eq!(probes.len(), 3);
    assert_eq!(
        probes.iter().map(|p| p.ply).collect::<Vec<_>>(),
        vec![0, 2, 4]
    );
    assert!(probes
        .iter()
        .all(|p| p.searchmoves == ucis("a1a7") && p.multipv == 1));
    assert_eq!(probes[1].moves, ucis("g1h1 g8h8"));
}

#[test]
fn bait_probes_skip_her_move_and_the_best_move() {
    let moves = ucis("h2h3");
    let game = Positions {
        start_fen: BACK_RANK,
        chess960: false,
        moves: &moves,
    };

    let scan = vec![s(&[("h2h3 g8f8", 0)]), s(&[("g8f8 d1d5", 0)])];
    let probes = bait_probes(&game, Side::White, &scan, 200_000);
    assert_eq!(probes.len(), 1);
    assert_eq!(probes[0].searchmoves, ucis("d1d5"));

    let took = ucis("d1d5");
    let game = Positions {
        moves: &took,
        ..game
    };
    let scan = vec![s(&[("h2h3 g8f8", 0)]), s(&[("a8a1 d5d1", 0)])];
    assert!(bait_probes(&game, Side::White, &scan, 200_000).is_empty());
}

#[test]
fn stale_stamps() {
    let now = stamp(200_000);
    assert!(!is_stale(&now, 200_000));
    assert!(!needs_engine(&now, 200_000));

    let mut extra = now.clone();
    extra["engine"] = json!("Stockfish 19 lite single");
    assert!(!is_stale(&extra, 200_000));

    let mut rule = now.clone();
    rule["tag_rule"] = json!(0);
    assert!(is_stale(&rule, 200_000));
    assert!(!needs_engine(&rule, 200_000));

    let mut grading = now.clone();
    grading["grading"] = json!("0-00000000");
    assert!(is_stale(&grading, 200_000));
    assert!(!needs_engine(&grading, 200_000));

    let mut bait = now.clone();
    bait["bait_rule"] = json!(0);
    assert!(needs_engine(&bait, 200_000));

    assert!(is_stale(&now, 400_000));
    assert!(needs_engine(&now, 400_000));
    assert!(is_stale(&json!({}), 200_000));
}

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn random_line(rng: &mut Lcg, pos: &Chess) -> Vec<String> {
    let mut pos = pos.clone();
    let mut line = Vec::new();
    for _ in 0..1 + rng.below(6) {
        let legal = pos.legal_moves();
        if legal.is_empty() {
            break;
        }
        let m = legal[rng.below(legal.len())];
        line.push(UciMove::from_move(m, CastlingMode::Standard).to_string());
        pos.play_unchecked(m);
    }
    line
}

fn random_score(rng: &mut Lcg) -> Scored {
    match rng.below(10) {
        0 => Scored::mate(rng.below(9) as i32 - 4),
        _ => Scored::cp(rng.below(3001) as i32 - 1500),
    }
}

fn random_search(rng: &mut Lcg, pos: &Chess, lines: usize) -> Searched {
    Searched {
        lines: (0..lines)
            .map(|_| (random_line(rng, pos), random_score(rng)))
            .filter(|(pv, _)| !pv.is_empty())
            .collect(),
        depth: 10,
        nodes: 100_000,
    }
}

#[test]
fn random_games_keep_accuracy_in_range_and_loss_never_negative() {
    let mut rng = Lcg(0x5eed);

    for round in 0..60 {
        let mut pos = position(START);
        let mut positions = vec![pos.clone()];
        let mut moves = Vec::new();
        for _ in 0..rng.below(60) {
            let legal = pos.legal_moves();
            if legal.is_empty() {
                break;
            }
            let m = legal[rng.below(legal.len())];
            moves.push(UciMove::from_move(m, CastlingMode::Standard).to_string());
            pos.play_unchecked(m);
            positions.push(pos.clone());
        }

        let scan: Vec<Searched> = positions
            .iter()
            .filter(|p| !p.legal_moves().is_empty())
            .map(|p| random_search(&mut rng, p, 2))
            .collect();
        let pick = |rng: &mut Lcg| rng.below(positions.len().saturating_sub(1).max(1));
        let confirm: Vec<(usize, Searched)> = (0..3)
            .map(|_| {
                let ply = pick(&mut rng);
                (ply, random_search(&mut rng, &positions[ply], 3))
            })
            .collect();
        let bait: Vec<(usize, Searched)> = (0..2)
            .map(|_| {
                let ply = pick(&mut rng);
                (ply, random_search(&mut rng, &positions[ply], 1))
            })
            .collect();
        let clocks: Vec<Option<u64>> = moves.iter().map(|_| Some(rng.next() % 600_000)).collect();

        let you = if round % 2 == 0 {
            Side::White
        } else {
            Side::Black
        };
        let inputs = Inputs {
            game: Positions {
                start_fen: START,
                chess960: false,
                moves: &moves,
            },
            you,
            clocks: Some(&clocks),
            base_s: Some(600),
            scan: &scan,
            confirm: &confirm,
            threat: &[],
            bait: &bait,
        };
        let file = analyse(&inputs, &[60.0; 12]);

        for m in file["moves"].as_array().unwrap() {
            let acc = m["acc"].as_f64().unwrap();
            assert!((0.0..=100.0).contains(&acc), "{m}");
            assert!(m["loss"].as_f64().unwrap() >= 0.0, "{m}");
        }
        for key in ["acc", "acc_open", "acc_mid", "acc_end"] {
            if let Some(acc) = file["summary"][key].as_f64() {
                assert!((0.0..=100.0).contains(&acc), "{key} {acc}");
            }
        }

        let again = analyse(&inputs, &[60.0; 12]);
        assert_eq!(file, again);

        let _ = scan_probes(&inputs.game, rules::SCAN_NODES);
        let _ = confirm_probes(&inputs.game, you, &scan, 200_000);
        assert!(bait_probes(&inputs.game, you, &scan, 200_000).len() <= rules::BAIT_CHECKS);
    }
}

#[test]
fn bait_probes_put_the_most_tempting_first() {
    let moves = ucis("g1h1 b8a6 h1g1");
    let game = Positions {
        start_fen: "1n4k1/p7/8/8/8/8/8/R5K1 w - - 0 1",
        chess960: false,
        moves: &moves,
    };
    let scan: Vec<Searched> = (0..4).map(|_| s(&[("a1b1", 0), ("a1c1", 0)])).collect();

    let probes = bait_probes(&game, Side::White, &scan, 200_000);
    assert_eq!(probes.iter().map(|p| p.ply).collect::<Vec<_>>(), vec![2, 0]);
    assert_eq!(probes[0].searchmoves, ucis("a1a6"));
    assert_eq!(probes[1].searchmoves, ucis("a1a7"));
}
