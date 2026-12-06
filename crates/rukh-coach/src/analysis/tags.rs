//! Her moves that lost Win%: loss, accuracy, class, and for a mistake its kind (tag rule 1, with the two trap kinds).

use serde_json::{json, Map, Value};
use shakmaty::{Chess, Color, Move, Position};

use crate::rules::{
    ACCEPT_WITHIN, BULLET_BELOW_S, CLEAR_GAP, HUNG_MIN, LINE_PLIES, LOST_PLY, MATE_SHORT, MISTAKE,
    SWING, TIME_TROUBLE_MIN_MS, TIME_TROUBLE_PERCENT,
};

use super::board::{self, balance, balances, letter, value, walk, Walk};
use super::phase::Phase;
use super::see::see;
use super::view::View;
use super::winpct::{accuracy, class, loss, round1, win, Class};
use super::Searched;

pub const KINDS: [&str; 8] = [
    "missed_mate",
    "took_bait",
    "missed_sacrifice",
    "missed_threat",
    "hung_piece",
    "missed_tactic",
    "endgame",
    "other",
];

#[derive(Debug, Clone)]
pub struct Mv {
    pub ply: usize,
    pub win_before: f64,
    pub win_after: f64,
    pub loss: f64,
    pub acc: f64,
    pub class: Option<Class>,
    pub kind: Option<&'static str>,
    pub time_trouble: bool,
    pub phase: Phase,
    pub legal: usize,
    pub accept: Vec<String>,
    pub strict: bool,
    pub detail: Value,
}

impl Mv {
    pub fn to_json(&self) -> Value {
        let mut out = json!({
            "ply": self.ply,
            "win_before": round1(self.win_before),
            "win_after": round1(self.win_after),
            "loss": round1(self.loss),
            "acc": round1(self.acc),
            "class": self.class.map(Class::as_str),
            "kind": self.kind,
            "time_trouble": self.time_trouble,
            "phase": self.phase.as_str(),
            "legal": self.legal,
            "accept": self.accept,
            "strict": self.strict,
        });
        if !self.detail.is_null() {
            out["detail"] = self.detail.clone();
        }
        out
    }
}

/// Win% of each line of a search, for the side to move.
pub fn line_wins(searched: &Searched) -> Vec<f64> {
    searched.lines.iter().map(|(_, s)| win(*s)).collect()
}

/// How far the best line is ahead of the second, in Win%; none with one line.
pub fn gap(searched: &Searched) -> Option<f64> {
    let wins = line_wins(searched);
    Some(wins.first()? - wins.get(1)?)
}

fn sq(m: Move) -> String {
    m.to().to_string()
}

/// What the opponent's previous move was.
fn after_kind(view: &View, ply: usize) -> &'static str {
    let Some(prev) = ply.checked_sub(1) else {
        return "quiet";
    };
    let m = view.moves[prev];

    if view.positions[ply].is_check() {
        "check"
    } else if m.is_capture() {
        "capture"
    } else if m.role() == shakmaty::Role::Pawn {
        "pawn_push"
    } else {
        "quiet"
    }
}

/// The balance after each ply of her move followed by the reply line, up to six plies.
fn window(view: &View, ply: usize, reply_line: &[String]) -> Walk {
    let after = &view.positions[ply + 1];
    let rest = walk(after, reply_line, LINE_PLIES - 1, view.me);

    let mut balances = vec![balance(after, view.me)];
    balances.extend(rest.balances);
    Walk {
        balances,
        cut: rest.cut,
    }
}

/// Points a line wins for `who` within six plies, from `pos`.
pub fn line_gain(pos: &Chess, line: &[String], who: Color) -> Option<i32> {
    let start = balance(pos, who);
    walk(pos, line, LINE_PLIES, who)
        .high()
        .map(|end| end - start)
}

struct Facts<'a> {
    before: i32,
    reply_line: &'a [String],
    reply: Option<Move>,
    reply_mates: bool,
    lost: bool,
    worse_by: Option<i32>,
}

fn facts<'a>(view: &View, ply: usize, after: Option<&'a Searched>) -> Facts<'a> {
    let b = &view.positions[ply];
    let a = &view.positions[ply + 1];
    let before = balance(b, view.me);

    let (reply_line, reply_mates) = match after.and_then(|s| s.lines.first()) {
        Some((pv, score)) => (pv.as_slice(), score.mates()),
        None => (&[][..], false),
    };
    let reply = reply_line.first().and_then(|uci| board::to_move(a, uci));

    let seen = balances(a, reply_line, LOST_PLY, view.me);
    let dropped = |i: usize| seen.get(i).is_some_and(|x| *x <= before - SWING);
    let lost = dropped(0) || dropped(LOST_PLY - 1) || reply_mates;

    let worse_by = window(view, ply, reply_line).low().map(|end| before - end);

    Facts {
        before,
        reply_line,
        reply,
        reply_mates,
        lost,
        worse_by,
    }
}

fn ends_down(f: &Facts) -> bool {
    f.reply_mates || f.worse_by.is_some_and(|w| w >= SWING)
}

struct Threat {
    mv: String,
    to: Option<shakmaty::Square>,
    wins: Option<i32>,
    mates: bool,
}

fn threat_of(view: &View, ply: usize) -> Option<Threat> {
    let searched = view.threat[ply]?;
    let (pv, score) = searched.lines.first()?;
    let flipped = board::flipped(&view.positions[ply])?;
    let first = board::to_move(&flipped, pv.first()?)?;

    Some(Threat {
        mv: pv[0].clone(),
        to: Some(first.to()),
        wins: line_gain(&flipped, pv, !view.me),
        mates: score.mates(),
    })
}

/// The threat's points as stored: what it wins within six plies.
pub fn threat_json(view: &View, ply: usize) -> Option<Value> {
    let t = threat_of(view, ply)?;
    let mut out = json!({ "move": t.mv, "wins": t.wins.unwrap_or(0) });
    if t.mates {
        out["mates"] = json!(true);
    }
    Some(out)
}

fn kind_of(view: &View, ply: usize, mut detail: Map<String, Value>) -> (&'static str, Value) {
    let b = &view.positions[ply];
    let a = &view.positions[ply + 1];
    let m = view.moves[ply];

    let deciding = view.deciding(ply);
    let before = view.score(ply).unwrap_or_default();
    let after = view.score(ply + 1).map(|s| s.flip()).unwrap_or_default();
    let best = deciding.and_then(Searched::best).map(str::to_string);

    let f = facts(view, ply, view.deciding(ply + 1));
    let reply_uci = f.reply_line.first().cloned();

    let mut done = |kind: &'static str, extra: Value| {
        if let Value::Object(extra) = extra {
            detail.extend(extra);
        }
        (kind, Value::Object(detail.clone()))
    };

    if before.mate.is_some_and(|k| k > 0 && k <= MATE_SHORT) && !after.mates() {
        return done("missed_mate", json!({ "mate": before.mate, "best": best }));
    }

    let gained = balance(a, view.me) > f.before;
    if m.is_capture() && gained && ends_down(&f) {
        return done(
            "took_bait",
            json!({
                "took": m.capture().map(letter),
                "square": sq(m),
                "cost": f.worse_by,
                "reply": reply_uci,
            }),
        );
    }

    if let Some(r) = f.reply {
        let exchange = see(a, r);
        if exchange < 0 && ends_down(&f) {
            return done(
                "missed_sacrifice",
                json!({
                    "reply": reply_uci,
                    "piece": letter(r.role()),
                    "square": sq(r),
                    "see": exchange,
                    "cost": f.worse_by,
                }),
            );
        }
    }

    let threat = threat_of(view, ply);
    let pending = threat.as_ref().filter(|t| {
        let real = t.mates || t.wins.is_some_and(|w| w >= SWING);
        let same = reply_uci.as_deref() == Some(t.mv.as_str())
            || f.reply
                .is_some_and(|r| r.is_capture() && Some(r.to()) == t.to)
            || (f.reply_mates && t.mates);
        real && same
    });

    if let (true, Some(t)) = (f.lost, pending) {
        return done(
            "missed_threat",
            json!({ "threat": t.mv, "wins": t.wins, "reply": reply_uci, "pending_before": true }),
        );
    }

    if let Some(r) = f.reply {
        let taken = r.capture().map_or(0, value);
        let exchange = see(a, r);
        if f.lost && taken >= HUNG_MIN && exchange > 0 {
            let how = if r.to() == m.to() {
                "moved_into_attack"
            } else if m
                .from()
                .is_some_and(|from| b.board().attacks_from(from).contains(r.to()))
            {
                "moved_defender"
            } else {
                "opened_line"
            };

            return done(
                "hung_piece",
                json!({
                    "piece": r.capture().map(letter),
                    "square": sq(r),
                    "reply": reply_uci,
                    "see": exchange,
                    "pending_before": false,
                    "how": how,
                }),
            );
        }
    }

    if !f.lost {
        if let (Some(searched), Some(best_uci)) = (deciding, best.as_deref()) {
            let clear = gap(searched).is_some_and(|g| g >= CLEAR_GAP);
            let line = &searched.lines[0].0;
            let wins = line_gain(b, line, view.me);
            let mates = searched.lines[0].1.mates();

            if clear && (mates || wins.is_some_and(|w| w >= SWING)) {
                return done(
                    "missed_tactic",
                    json!({ "best": best_uci, "wins": wins, "mates": mates }),
                );
            }
        }
    }

    if view.phases[ply] == Phase::End {
        return done("endgame", Value::Null);
    }

    done("other", Value::Null)
}

fn time_trouble(view: &View, ply: usize) -> bool {
    let (Some(clocks), Some(base)) = (view.inputs.clocks, view.inputs.base_s) else {
        return false;
    };
    if base < BULLET_BELOW_S {
        return false;
    }

    let base_ms = u64::from(base) * 1000;
    let before = match ply.checked_sub(2) {
        Some(prev) => clocks.get(prev).copied().flatten(),
        None => Some(base_ms),
    };
    let floor = TIME_TROUBLE_MIN_MS.max(base_ms * TIME_TROUBLE_PERCENT / 100);

    before.is_some_and(|ms| ms < floor)
}

fn accepted(searched: &Searched) -> Vec<String> {
    let wins = line_wins(searched);
    let Some(top) = wins.first().copied() else {
        return Vec::new();
    };

    searched
        .lines
        .iter()
        .zip(wins)
        .filter(|(_, w)| top - w < ACCEPT_WITHIN)
        .filter_map(|((pv, _), _)| pv.first().cloned())
        .collect()
}

/// One entry for each of her moves that lost Win% or has a class; every loss and accuracy, for the game's score.
pub fn all_moves(view: &View) -> Vec<Mv> {
    view.my_plies()
        .filter_map(|ply| {
            let (before, after) = view.around(ply)?;
            let win_before = win(before);
            let win_after = win(after);
            let lost = loss(win_before, win_after);
            let class = class(before, after, lost);

            let mistake = lost >= MISTAKE;
            let (kind, detail) = if mistake {
                let mut detail = Map::new();
                detail.insert("after".into(), json!(after_kind(view, ply)));
                let (kind, detail) = kind_of(view, ply, detail);
                (Some(kind), detail)
            } else {
                (None, Value::Null)
            };

            let deciding = view.deciding(ply);
            let verified = view.confirm[ply].is_some();

            Some(Mv {
                ply,
                win_before,
                win_after,
                loss: lost,
                acc: accuracy(lost),
                class,
                kind,
                time_trouble: mistake && time_trouble(view, ply),
                phase: view.phases[ply],
                legal: view.positions[ply].legal_moves().len(),
                accept: deciding.map(accepted).unwrap_or_default(),
                strict: verified && deciding.and_then(gap).is_some_and(|g| g >= CLEAR_GAP),
                detail,
            })
        })
        .collect()
}

/// Written to the file: a move that lost any Win%, or carries a class.
pub fn shown(m: &Mv) -> bool {
    round1(m.loss) > 0.0 || m.class.is_some()
}
