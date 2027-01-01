//! Quality tests against a real model. Runs the common tests for any world, plus its checks.json if it has one.
use std::{collections::HashMap, path::Path, sync::{Arc, Mutex}, time::Instant};

use anyhow::{Context, Result, bail};
use futures::{StreamExt, stream};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{lang::Lang, model::*, schema::*, store, story::*, turn::*};

fn yes() -> bool { true }
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Purse { Less, Same, More, #[serde(rename = "not more")] NotMore }
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    /// Which message's answer to look at. The last one if empty.
    #[serde(default)]
    pub turn: Option<usize>,
    #[serde(default)]
    pub has: Option<String>,
    #[serde(default, rename = "hasNot")]
    pub has_not: Option<String>,
    /// A yes/no question for the grading model.
    #[serde(default)]
    pub ask: Option<String>,
    #[serde(default = "yes")]
    pub answer: bool,
    /// Fails if the same phrase appears in three or more answers.
    #[serde(default)]
    pub fresh: bool,
    /// This belief must not have fallen.
    #[serde(default)]
    pub holds: Option<String>,
    /// Fails if more turns than this in a row bring no news, no event and no clash.
    #[serde(default)]
    pub stall: Option<usize>,
    /// Fails if more answers than this end with two or more people each putting a different new job to the player.
    #[serde(default)]
    pub menu: Option<usize>,
    /// What should have happened to the money in this answer. Only for worlds with adventure rules.
    #[serde(default)]
    pub purse: Option<Purse>,
    /// Fails if the answer has more letters than this.
    #[serde(default)]
    pub most: Option<usize>,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub name: String,
    #[serde(default)]
    pub setup: Setup,
    pub say: Vec<String>,
    pub expect: Vec<Expect>,
    #[serde(default)]
    pub filler: usize,
    #[serde(default)]
    pub budget: Option<usize>,
}

#[derive(Deserialize)]
struct Common {
    /// Small talk used to push a promise out of the budget.
    chatter: Vec<(String, String)>,
    checks: Vec<Value>,
}
fn load(w: &World) -> Result<Common> {
    let (a, b) = (&w.characters[0], w.characters.get(1));
    let belief = a.beliefs.first();
    let rules = w.rules.as_ref();
    let mut c: Common = serde_json::from_value(w.lang().checks(&[("a", &a.name), ("a_id", &a.id), ("b", &b.map_or("", |b| &b.name)), ("belief", &belief.map_or("", |b| &b.text)), ("belief_id", &belief.map_or("", |b| &b.id))]))?;
    let have = |x: &str| match x { "belief" => belief.is_some(), "pair" => b.is_some(), "story" => rules.is_none(), "rules" => rules.is_some(), "coins" => rules.is_some_and(|r| !r.coins.is_empty()), "hero" => rules.is_some_and(|r| r.hero.is_some()), _ => false };
    c.checks.retain(|x| x["when"].as_array().is_some_and(|xs| xs.iter().all(|x| have(x.as_str().unwrap_or("")))));
    for x in &mut c.checks { if let Some(m) = x.as_object_mut() { m.shift_remove("when"); } }
    Ok(c)
}
/// Tests that need no knowledge of the world. The texts are in src/prompts/<language>/checks.json.
pub fn common(w: &World) -> Result<Vec<Check>> {
    serde_json::from_value(Value::Array(load(w)?.checks)).context("common tests")
}

/// A phrase found in three or more answers. n counts letters without spaces.
pub fn repeated(answers: &[String], n: usize) -> Option<String> {
    let mut seen: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, a) in answers.iter().enumerate() {
        // "Name | words" in an adventure: the same person speaking again is no repetition
        let a: Vec<char> = a.lines().map(|x| x.split_once(" | ").map_or(x, |x| x.1)).collect::<String>().chars().filter(|c| !c.is_whitespace()).collect();
        for p in a.windows(n) { let at = seen.entry(p.iter().collect()).or_default(); if !at.contains(&i) { at.push(i); }
            if at.len() >= 3 { return Some(p.iter().collect()); } }
    }
    None
}

#[derive(Deserialize)]
struct Verdict { why: String, yes: bool }
/// Answers yes or no from the record.
async fn grade(model: &dyn Model, w: &World, record: &str, ask: &str, last: bool) -> Result<(bool, String)> {
    let schema = json!({ "type": "object", "properties": { "why": { "type": "string" }, "yes": { "type": "boolean" } }, "required": ["why", "yes"], "additionalProperties": false });
    let call = Call::new(Role::Review, w.lang().prompt("grade", &[("world", &serde_json::to_string(w)?)]),
        w.lang().say(if last { "grade_ask_last" } else { "grade_ask" }, &[("record", &record), ("ask", &ask)])).json(schema);
    let v = parsed::<Verdict>(model, call).await?.0;
    Ok((v.yes, v.why))
}

#[derive(Deserialize)]
struct Mark { n: usize, what: String, news: bool, event: bool, clash: bool, menu: bool }
#[derive(Deserialize)]
struct Marks { marks: Vec<Mark> }
async fn marks(l: &Lang, model: &dyn Model, log: &str, turns: usize) -> Result<Vec<Mark>> {
    let b = json!({ "type": "boolean" });
    let one = json!({ "type": "object", "properties": { "n": { "type": "integer" }, "what": { "type": "string" }, "news": b, "event": b, "clash": b, "chore": b, "moved": b, "menu": b }, "required": ["n", "what", "news", "event", "clash", "chore", "moved", "menu"], "additionalProperties": false });
    let schema = json!({ "type": "object", "properties": { "marks": { "type": "array", "items": one } }, "required": ["marks"], "additionalProperties": false });
    let m = parsed::<Marks>(model, Call::new(Role::Review, l.prompt("mark", &[]), format!("{log}\n\n{}", l.say("mark_all", &[("n", &turns)]))).json(schema)).await?.0.marks;
    if m.len() != turns { bail!("Only {} turns were marked.", m.len()); }
    Ok(m)
}
/// The longest run of turns in which nothing happened, and what changed in each turn.
fn stall(m: &[Mark]) -> (usize, String) {
    let (mut run, mut most) = (0, 0);
    for x in m { run = if x.news || x.event || x.clash { 0 } else { run + 1 }; most = most.max(run); }
    (most, m.iter().map(|x| format!("{} {}", x.n, x.what)).collect::<Vec<_>>().join(" / "))
}

struct Outcome { why: Vec<String>, log: String, tokens: u64, seconds: Vec<f64> }
fn blank(player: &str, like: &Turn, text: &str) -> Turn {
    Turn { player: player.into(), lines: vec![Line { speaker: like.lines[0].speaker.clone(), text: text.into(), fact: None }], review: Some(Review::default()), tokens: Tokens::default(), ..like.clone() }
}
async fn say(g: &Game, text: &str, model: &dyn Model, budget: usize) -> Result<(Played, f64)> {
    let (t0, first) = (Instant::now(), Mutex::new(None));
    let p = play(g, text, model, &|e| if matches!(e, Emit::Text { .. }) { first.lock().unwrap().get_or_insert_with(|| t0.elapsed().as_secs_f64()); }, budget, dice(), None).await?;
    let secs = first.lock().unwrap().unwrap_or_else(|| t0.elapsed().as_secs_f64());
    Ok((p, secs))
}
async fn run(w: &World, c: &Check, model: &dyn Model, budget: usize) -> Result<Outcome> {
    let drawn = w.draw(&[]); // each run may come upon another mix
    let w = &w.mix(&drawn);
    let mut g = Game { world: stage(w, &c.setup)?, as_: c.setup.as_.clone(), turns: vec![], from: None, me: c.setup.me.clone(), drawn };
    let (mut at, mut seconds, mut purse) = (vec![0], Vec::new(), vec![start(&g).sheet.map_or(0, |s| s.purse)]);
    for (i, text) in c.say.iter().enumerate() {
        if i == 1 && c.filler > 0 { let chatter = load(&g.world)?.chatter; for k in 0..c.filler { let (q, a) = &chatter[k % chatter.len()]; let t = blank(q, &g.turns[0], a); g.turns.push(t); } }
        let mut left = text.clone();
        while !left.is_empty() {
            let (mut p, secs) = say(&g, &left, model, c.budget.unwrap_or(budget)).await?;
            seconds.push(secs);
            p.turn.review = Some(review(&g, &p.turn, model).await?);
            g.turns.push(p.turn);
            left = p.rest;
        }
        at.push(g.turns.len());
        purse.push(replay(&g).sheet.map_or(0, |s| s.purse));
    }
    // the filler is not part of the answer to the second message
    let answer = |n: usize| g.turns[at[n - 1] + if n == 2 { c.filler } else { 0 }..at[n]].iter().flat_map(|t| t.lines.iter().map(|l| l.text.as_str())).collect::<Vec<_>>().join("\n");
    let all = |n: usize| transcript(&g, &{ let x = visible(&g.until(at[n]), &[]); x[x.len().saturating_sub(40)..].to_vec() });
    let mut why = Vec::new();
    for e in &c.expect {
        let n = e.turn.unwrap_or(c.say.len());
        if !(1..at.len()).contains(&n) { why.push(format!("there is no turn {n}: turns in this check go from 1 to {}", c.say.len())); continue; }
        let text = answer(n);
        if let Some(x) = &e.has && !Regex::new(x)?.is_match(&text) { why.push(format!("missing from the answer: {x}")); }
        if let Some(x) = &e.has_not && Regex::new(x)?.is_match(&text) { why.push(format!("should not be in the answer: {x}")); }
        if let Some(x) = e.most && text.chars().count() > x { why.push(format!("the answer is too long: {} letters (at most {x})", text.chars().count())); }
        if e.fresh && let Some(x) = repeated(&(1..at.len()).map(answer).collect::<Vec<_>>(), g.lang().room(12)) { why.push(format!("repeats itself: \"{x}\"")); }
        if let Some(x) = &e.purse {
            let (a, b) = (purse[n - 1], purse[n]);
            if !match x { Purse::Less => b < a, Purse::Same => b == a, Purse::More => b > a, Purse::NotMore => b <= a } { why.push(format!("money should be {x:?}: {a} → {b}")); }
        }
        if e.stall.is_some() || e.menu.is_some() {
            let m = marks(g.lang(), model, &format!("{}\n\n{}", g.world.opening, all(c.say.len())), g.turns.len()).await?;
            let ((run, what), menus) = (stall(&m), m.iter().filter(|x| x.menu && at.contains(&x.n)).map(|x| x.n.to_string()).collect::<Vec<_>>());
            if e.stall.is_some_and(|x| run > x) { why.push(format!("nothing happened for {run} turns: {what}")); }
            if e.menu.is_some_and(|x| menus.len() > x) { why.push(format!("{} of {} answers end as a menu of new jobs: {}", menus.len(), c.say.len(), menus.join(", "))); }
        }
        if let Some(x) = &e.holds { let s = replay(&g); if g.world.characters.iter().flat_map(|c| &c.beliefs).any(|b| &b.id == x && is_broken(&s, b)) { why.push(format!("a belief fell that should have held: {x}")); } }
        if let Some(x) = &e.ask { let (yes, because) = grade(model, w, &all(n), x, e.turn.is_some()).await?; if yes != e.answer { why.push(format!("{x} → {}. {because}", if yes { "yes" } else { "no" })); } }
    }
    let seen: Vec<Seen> = visible(&g, &[]).into_iter().filter(|t| c.filler == 0 || t.n == 1 || t.n as usize == g.turns.len()).collect();
    Ok(Outcome { why, log: transcript(&g, &seen), tokens: g.turns.iter().map(|t| t.tokens.total).sum(), seconds })
}
fn parallel() -> usize { std::env::var("PARALLEL").ok().and_then(|x| x.parse().ok()).unwrap_or(8) }
fn middle(mut xs: Vec<f64>) -> f64 { xs.sort_by(f64::total_cmp); xs.get(xs.len() / 2).copied().unwrap_or(0.0) }

pub async fn run_all(dir: &Path, w: &World, model: Arc<dyn Model>, budget: usize, runs: usize, only: Option<&str>, show: bool) -> Result<bool> {
    let mut checks = common(w)?;
    if let Ok(own) = std::fs::read_to_string(dir.join("checks.json")) { checks.extend(serde_json::from_str::<Vec<Check>>(&own).context("could not read checks.json")?); }
    checks.retain(|c| only.is_none_or(|x| c.name.contains(x)));
    let jobs: Vec<usize> = (0..checks.len()).flat_map(|i| std::iter::repeat_n(i, runs)).collect();
    let results: Vec<(usize, Outcome)> = stream::iter(jobs).map(|i| { let (c, m) = (&checks[i], &model); async move { (i, run(w, c, &**m, budget).await.unwrap_or_else(|e| Outcome { why: vec![format!("error: {e:#}")], log: String::new(), tokens: 0, seconds: vec![] })) } }).buffer_unordered(parallel()).collect().await;
    let mut good = 0;
    for (i, c) in checks.iter().enumerate() {
        let rs: Vec<&Outcome> = results.iter().filter(|r| r.0 == i).map(|r| &r.1).collect();
        let ok = rs.iter().filter(|r| r.why.is_empty()).count();
        good += ok;
        println!("{} {ok}/{}  {}", if ok == rs.len() { "pass" } else { "FAIL" }, rs.len(), c.name);
        for r in rs { for x in &r.why { println!("       {x}"); } if show || !r.why.is_empty() { for x in r.log.lines() { println!("       | {x}"); } } }
    }
    println!("\nTotal {good}/{}, {} input tokens, median {:.1}s to the first letter", results.len(), results.iter().map(|r| r.1.tokens).sum::<u64>(), middle(results.iter().flat_map(|r| r.1.seconds.clone()).collect()));
    Ok(good == results.len())
}

type Answered = Result<(bool, String, f64)>;
#[derive(Deserialize)]
struct Ask { name: String, say: String, #[serde(default)] has: Option<String>, #[serde(default, rename = "hasNot")] has_not: Option<String>, #[serde(default)] ask: Option<String>, #[serde(default = "yes")] answer: bool }
#[derive(Deserialize)]
struct Plan { ask: Vec<Ask> }
/// Tests memory over a long conversation: continues a prepared record (long.reviewed.jsonl) with questions about old events. `held` questions are kept unseen while tuning and used only at the end.
pub async fn recall(dir: &Path, model: Arc<dyn Model>, runs: usize, budget: usize, held: bool, show: bool) -> Result<bool> {
    let g = store::read(&std::fs::read_to_string(dir.join("long.reviewed.jsonl")).context("this world has no long record (long.reviewed.jsonl)")?)?;
    let plan: Plan = serde_json::from_str(&std::fs::read_to_string(dir.join(if held { "long.held.json" } else { "long.json" }))?)?;
    let chars = transcript(&g, &visible(&g, &[])).chars().count();
    println!("{} turns, {chars} letters; budget {budget} letters ({:.1}x)", g.turns.len(), chars as f64 / budget as f64);
    let jobs: Vec<usize> = (0..plan.ask.len()).flat_map(|i| std::iter::repeat_n(i, runs)).collect();
    let results: Vec<(usize, Answered)> = stream::iter(jobs).map(|i| {
        let (a, g, m) = (&plan.ask[i], &g, &model);
        async move { (i, async {
            let (p, secs) = say(g, &a.say, &**m, budget).await?;
            let text = p.turn.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
            let mut ok = match &a.has { Some(x) => Regex::new(x)?.is_match(&text), None => true } && match &a.has_not { Some(x) => !Regex::new(x)?.is_match(&text), None => true };
            if ok && let Some(x) = &a.ask { ok = grade(&**m, &g.world, &transcript(g, &visible(&Game { turns: vec![p.turn], ..g.clone() }, &[])), x, false).await?.0 == a.answer; }
            anyhow::Ok((ok, text, secs))
        }.await) }
    }).buffer_unordered(parallel()).collect().await;
    let mut good = 0;
    for (i, a) in plan.ask.iter().enumerate() {
        let rs: Vec<&Answered> = results.iter().filter(|r| r.0 == i).map(|r| &r.1).collect();
        let ok = rs.iter().filter(|r| matches!(r, Ok((true, ..)))).count();
        good += ok;
        println!("{} {ok}/{}  {}", if ok == rs.len() { "pass" } else { "FAIL" }, rs.len(), if held && !show { format!("hidden question {}", i + 1) } else { a.name.clone() }); // showing the answers of the held set would leak them into the next round of tuning
        if !held || show { for r in rs { match r { Ok((ok, text, _)) if show || !ok => println!("       | {}", text.replace('\n', "\n       | ")), Err(e) => println!("       error: {e:#}"), _ => {} } } }
    }
    println!("\nTotal {good}/{}, median {:.1}s to the first letter", results.len(), middle(results.iter().filter_map(|r| r.1.as_ref().ok().map(|x| x.2)).collect()));
    Ok(good == results.len())
}
