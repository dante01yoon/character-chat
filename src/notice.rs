//! What the code counted in a turn, as short notices, and the paragraph after which each belongs.
use serde::Serialize;

use crate::{schema::*, sheet::{self, Change}, story::*};

/// `line` is which of the turn's lines, `after` which of its paragraphs, both from 0. Both are missing if nobody could tell where it happened.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Notice {
    pub kind: &'static str,
    pub label: String,
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub why: String,
    pub line: Option<usize>,
    pub after: Option<usize>,
}

fn paragraphs(text: &str) -> impl Iterator<Item = &str> { text.split('\n').filter(|x| !x.trim().is_empty()) }
/// The turn's lines with a number before every paragraph, for the clerk to point at.
pub fn numbered(t: &Turn) -> Vec<String> {
    let mut n = 0;
    t.lines.iter().map(|x| if x.fact.is_some() { x.text.clone() } else { paragraphs(&x.text).map(|p| { n += 1; format!("〔{n}〕 {p}") }).collect::<Vec<_>>().join("\n") }).collect()
}
/// Where the clerk's paragraph number points.
fn place(t: &Turn, n: i64) -> Option<(usize, usize)> {
    let all = t.lines.iter().enumerate().filter(|(_, x)| x.fact.is_none()).flat_map(|(i, x)| paragraphs(&x.text).enumerate().map(move |(k, _)| (i, k)));
    usize::try_from(n).ok()?.checked_sub(1).and_then(|n| all.into_iter().nth(n))
}

/// What the dice decided. The server also sends it before the answer is written.
pub fn roll(w: &World, stat: &str, difficulty: Difficulty, tier: Tier) -> Change {
    let (l, name) = (w.lang(), w.lang().word("notice_ruling").to_string());
    let own = w.rules.as_ref().and_then(|r| r.play.as_ref()).and_then(|p| p.labels.get("ruling"));
    Change { kind: "ruling", label: own.unwrap_or(&name).clone(), name, text: l.say("notice_roll", &[("stat", &stat), ("difficulty", &l.list("difficulty")[difficulty as usize]), ("tier", &l.list("tiers")[tier as usize])]), why: String::new(), full: String::new() }
}
/// What happened besides the player's situation: a new act, a roll, an emergency. The code knows it before the answer is written.
fn events(g: &Game, a: &State, b: &State, t: &Turn) -> Vec<Change> {
    let l = g.lang();
    let new = |kind, name: &str, label: String, text: String| Change { kind, name: l.word(name).into(), label, text, why: String::new(), full: String::new() };
    let mut out = Vec::new();
    if let Some(x) = g.opens(a, b) { out.push(new("act", "spot_act", l.say("notice_act", &[("n", &(b.act + 1))]), x.title.clone())); }
    if let Some(r) = &t.judgement.ruling { out.push(roll(&g.world, &r.stat, r.difficulty, r.tier)); }
    let title = |d: &Danger| g.world.event(&d.event).and_then(|e| e.crisis.as_ref()).map(|c| c.title.clone());
    let crisis = match (&a.crisis, crisis_end(a, &t.judgement), &b.crisis) {
        (Some(d), Some(met), _) => title(d).map(|x| (if met { "notice_met" } else { "notice_lost" }, x)),
        (None, _, Some(d)) => title(d).map(|x| ("notice_crisis", x)),
        _ => None,
    };
    if let Some((label, x)) = crisis { out.push(new("crisis", "notice_crisis", l.word(label).into(), x)); }
    out
}
/// Asks the clerk where these happened, because they aren't in the clerk's own lists.
pub fn ask(g: &Game, a: &State, b: &State, t: &Turn) -> String {
    let l = g.lang();
    let hurt = t.judgement.ruling.as_ref().filter(|r| r.hurt > 0).map(|_| format!("- {}", l.word("body_name")));
    let rows: Vec<String> = events(g, a, b, t).iter().map(|x| format!("- {}: {} {}", x.name, x.label, x.text)).chain(hurt).collect();
    if rows.is_empty() { String::new() } else { format!("\n\n{}\n{}", l.word("jot_spots"), rows.join("\n")) }
}

/// Everything that changed between two moments. Empty in a world without rules.
pub fn notices(g: &Game, a: &State, b: &State, t: &Turn) -> Vec<Notice> {
    let (Some(r), Some(x), Some(y)) = (&g.world.rules, &a.sheet, &b.sheet) else { return vec![] };
    let l = g.lang();
    let tally = t.review.as_ref().and_then(|r| r.tally.as_ref());
    let marks = y.marks.iter().filter(|m| !x.marks.contains(m)).map(|m| Change { kind: "mark", name: m.clone(), label: l.word("notice_mark").into(), text: m.clone(), why: String::new(), full: String::new() });
    let own = r.play.as_ref().map(|p| &p.labels);
    let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
    events(g, a, b, t).into_iter().chain(sheet::lasting(l, x, y, tally)).chain(sheet::passing(l, r, x, y)).chain(marks).map(|mut c| {
        if c.kind == "ended" && tally.is_some_and(|t| t.won.iter().any(|x| same(x, &c.name))) { (c.kind, c.label) = ("done", l.word("notice_done").into()); }
        // several payments make one sum, so it stands after the last of them. The clerk often copies the whole row of an event, not only its name
        let at = tally.into_iter().flat_map(|t| &t.spots).filter(|s| if c.kind == "money" { r.coins.iter().any(|x| same(&x.id, &s.name)) } else { same(&s.name, &c.name) || matches!(c.kind, "act" | "ruling" | "crisis") && s.name.contains(&c.text) }).filter_map(|s| place(t, s.after)).max();
        // the names of values and ranks are the world's own already
        if let Some(x) = own.and_then(|m| m.get(c.kind)).filter(|_| c.label != c.name) { c.label = x.clone(); }
        Notice { kind: c.kind, label: c.label, text: c.text, why: c.why, line: at.map(|x| x.0), after: at.map(|x| x.1) }
    }).filter(|n| n.kind != "mark" || n.line.is_some()).collect() // the clerk words an old wound anew every turn, and points only at a new one
}
