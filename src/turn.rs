//! The course of one turn: judge, apply rules, act, reread.
use std::sync::OnceLock;

use anyhow::{Result, bail};
use regex::Regex;
use serde::Serialize;
use serde_json::Value;

use crate::{memory::*, lang::Lang, model::*, schema::*, sheet, story::*};

/// Default number of letters of raw record to send. Beyond it: the recent record, the memory ledger, and old turns tied to what was just said.
pub const BUDGET: usize = 120_000;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Found { pub id: String, pub text: String }
/// What is streamed to the screen while the answer is being made.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Emit {
    Found { facts: Vec<Found> },
    Ruling { stat: String, difficulty: Difficulty, tier: Tier },
    Speaker { speaker: Option<String>, name: String },
    Text { text: String },
}

fn act_rules(g: &Game, who: Option<&str>) -> String {
    let (w, l) = (&g.world, g.lang());
    let shared = l.prompt("shared", &[("outside", &l.word("outside"))]);
    let story = l.say("story", &[("title", &w.title), ("common", &w.common), ("style", &w.style)]);
    let Some(c) = who.and_then(|x| w.character(x)) else {
        let head = if let Some(r) = &w.rules {
            let hero = if r.hero.is_some() { format!("\n{}", l.prompt("hero", &[])) } else { String::new() };
            let people = g.cast().map(|c| l.say("person", &[("name", &c.name), ("role", &c.role), ("voice", &c.voice), ("wants", &c.wants)]));
            format!("{}{hero}\n\n{}\n{}{}", l.prompt("guide", &[]), l.word("people"), bullets(l, people), me_text(g))
        } else { l.word("narrator_rules").into() };
        return format!("{head}\n{shared}\n\n{story}");
    };
    let me = g.as_.as_deref().and_then(|x| w.character(x)).map_or(String::new(), |m| format!("\n\n{}", l.say("playing", &[("name", &m.name), ("role", &m.role)])));
    format!("{}\n{shared}\n\n{story}\n\n{}{me}", l.prompt("act", &[("name", &c.name)]), l.say("you", &[("name", &c.name), ("role", &c.role), ("voice", &c.voice), ("wants", &c.wants)]))
}

fn me_text(g: &Game) -> String {
    g.me.as_ref().map_or(String::new(), |x| format!("\n\n{}\n<<<\n{x}\n>>>", g.lang().word("me")))
}
/// Leaves out events that haven't happened. Seen in advance, they would be taken as already past.
fn world_text(w: &World) -> String {
    let mut v = serde_json::to_value(w).unwrap_or(Value::Null);
    if let Some(m) = v.as_object_mut() { for k in ["opening", "start", "events", "rules"] { m.shift_remove(k); } }
    v.to_string()
}
/// The opening scene. Only characters who were there and the narrator know it.
fn first(g: &Game, who: Option<&str>, narrator: bool) -> String {
    if !narrator && !who.is_some_and(|x| g.world.start.present.iter().any(|p| p == x)) { return String::new(); }
    g.lang().say("opening", &[("opening", &g.world.opening)]) + "\n\n"
}
fn bullets(l: &Lang, xs: impl IntoIterator<Item = String>) -> String {
    let rows: Vec<String> = xs.into_iter().map(|x| format!("- {x}")).collect();
    if rows.is_empty() { format!("- {}", l.word("nothing")) } else { rows.join("\n") }
}

fn judge_prompt(g: &Game, s: &State, input: &str, budget: usize) -> String {
    let l = g.lang();
    let or = |xs: &[String]| if xs.is_empty() { l.word("nothing").to_string() } else { xs.join(", ") };
    let waiting = g.cast().flat_map(|c| &c.beliefs).filter(|b| s.asked.contains(&b.id) && !is_broken(s, b)).map(|b| format!("{}: {}", b.id, b.objections[passed(s, &b.id)]));
    let recall = Recall { turns: vec![], words: vec![input.into()] };
    let sheet = match (&g.world.rules, &s.sheet) { (Some(r), Some(x)) => format!("\n{}\n{}{}", l.word("player_sheet"), sheet::describe(l, r, x), me_text(g)), _ => String::new() };
    l.say("judge_now", &[
        ("record", &memory(g, &visible(g, &[]), budget, &recall)), ("place", &if s.out { l.word("judge_out") } else { &s.place }), ("present", &or(&s.present)),
        ("player", &g.as_.as_ref().map_or(l.word("judge_stranger").into(), |x| l.say("judge_as", &[("id", x)]))), ("found", &or(&s.found)), ("exposed", &or(&s.exposed)), ("sheet", &sheet),
        ("waiting", &bullets(l, waiting)), ("settled", &bullets(l, settled(g, &[]))), ("beats", &bullets(l, beats(g, s).into_iter().map(|b| format!("{}: {}", b.id, b.text)))), ("input", &input),
    ])
}

/// Cuts the name tag in front of a line, and anything the model went on to write for someone else.
pub fn trim(g: &Game, who: Option<&str>, text: &str) -> String {
    let own = g.name_of(who);
    let text = text.trim();
    let text = text.strip_prefix(own).and_then(|x| x.strip_prefix(':')).map_or(text, str::trim);
    let others: Vec<&str> = std::iter::once(g.player_name()).chain(g.world.characters.iter().map(|c| c.name.as_str())).filter(|n| *n != own).collect();
    let rows: Vec<&str> = text.split('\n').enumerate().take_while(|(i, r)| *i == 0 || !others.iter().any(|n| r.trim_start().strip_prefix(n).is_some_and(|x| x.starts_with(':')))).map(|x| x.1).collect();
    rows.join("\n").trim().to_string()
}

pub struct Played {
    pub turn: Turn,
    /// What was left over because the listeners changed.
    pub rest: String,
}
pub fn dice() -> [i64; 2] {
    [rand::random_range(1..=100), rand::random_range(1..=100)]
}

pub async fn play(g: &Game, input: &str, model: &dyn Model, emit: &(dyn Fn(Emit) + Send + Sync), budget: usize, dice: [i64; 2]) -> Result<Played> {
    static EMAIL: OnceLock<Regex> = OnceLock::new();
    let before = replay(g);
    let people = g.cast_ids();
    let all = visible(g, &[]);
    let l = g.lang();
    let free = g.world.rules.is_some();
    let judge = format!("{}{}\n\n{}\n{}", l.prompt("judge", &[]), match &g.world.rules { None => String::new(), Some(r) => format!("\n{}{}", l.prompt("free", &[]), if r.stats.is_empty() { String::new() } else { format!("\n{}", l.prompt("attempt", &[])) }) }, l.word("world"), world_text(&g.world));
    let ids: Vec<String> = beats(g, &before).into_iter().map(|b| b.id).collect();
    let ask = Call::new(Role::Judge, judge, judge_prompt(g, &before, input, budget)).json(judgement_schema(&g.world, &people, &ids));
    let (judged, found) = tokio::join!(parsed::<Judgement>(model, ask), seek(g, &all, input, budget, model));
    let (raw, tokens) = judged?;
    let mut tokens = tokens + found.1;
    let mut said = raw.clone();
    said.recall.turns = uniq(raw.recall.turns.iter().copied().chain(found.0));
    said.speakers = rouse(g, &said, input); // before check() fills an empty speaker with the last one, put forward a character who heard the matter
    if free { said.speakers = raw.speakers.clone(); }
    let mut j = check(g, &before, &said, input);
    if let (Some(a), Some(s)) = (&j.attempt, &before.sheet) { j.ruling = Some(sheet::rule(s, a, dice)); }
    let (now, rest) = match j.rest.as_ref().filter(|x| !x.is_empty()).and_then(|x| input.find(x.as_str())).filter(|at| *at > 0) { Some(at) => (input[..at].trim(), input[at..].trim()), None => (input, "") };
    let s = step(g, &before, &j);
    let mut lines: Vec<Line> = j.observed.iter().filter_map(|id| g.world.fact(id)).map(|f| Line { speaker: None, text: f.text.clone(), fact: Some(f.id.clone()) }).collect();
    if !lines.is_empty() { emit(Emit::Found { facts: lines.iter().map(|l| Found { id: l.fact.clone().unwrap_or_default(), text: l.text.clone() }).collect() }); }
    if let Some(r) = &j.ruling { emit(Emit::Ruling { stat: r.stat.clone(), difficulty: r.difficulty, tier: r.tier }); }

    // on leaving: a farewell, then the narrator's ending. In an adventure, a character touched by words alone answers first and the narrator carries on. After an action, the narrator shows the result before anyone reacts
    let voices = j.speakers.iter().map(|x| Some(x.as_str()));
    let order: Vec<Option<&str>> = if j.exit { voices.take(1).chain([None]).collect() } else if j.speakers.is_empty() { vec![None] } else if free && !j.action { voices.chain([None]).collect() } else { j.action.then_some(None).into_iter().chain(voices).collect() };
    let mut spoke: Vec<String> = Vec::new();
    for (i, who) in order.iter().copied().enumerate() {
        let closing = (j.cut.is_some() || j.exit) && i + 1 < order.len();
        if let Some(cut) = j.cut.as_ref().filter(|_| !closing) {
            let text = l.say("cut_line", &[("cut", cut)]);
            emit(Emit::Speaker { speaker: None, name: g.name_of(None).into() });
            emit(Emit::Text { text: text.clone() });
            lines.push(Line { speaker: None, text, fact: None });
        }
        let late = who.is_some() && who == j.late.as_deref();
        emit(Emit::Speaker { speaker: who.map(str::to_string), name: g.name_of(who).into() });
        let so_far: Vec<String> = lines.iter().filter(|l| l.fact.is_none()).map(|l| format!("{}: {}", g.name_of(l.speaker.as_deref()), l.text)).collect();
        let me: Vec<String> = who.map_or_else(|| if free { vec![] } else { j.present.clone() }, |x| vec![x.to_string()]); // the narrator knows everything the player went through
        let recall = Recall { turns: j.recall.turns.clone(), words: if late { vec![] } else { std::iter::once(now.to_string()).chain(j.recall.words.iter().cloned()).collect() } };
        let seen = visible(g, &me);
        let prompt = format!("{}{}\n\n{}\n{}\n\n{}{}\n{}\n\n{}",
            first(g, who.filter(|_| !late), who.is_none()), memory(g, &seen, budget, &recall), l.word("order"), brief(g, &before, &s, &j, who, closing),
            if who.is_some() && !late { remind(g, &seen, &j.recall.turns) } else { String::new() }, l.word("now"),
            if late { l.say("player_here", &[("name", &g.player_name())]) } else { std::iter::once(format!("{}: {now}", g.player_name())).chain(so_far).collect::<Vec<_>>().join("\n") },
            who.map_or(l.word("narrate").into(), |x| l.say("your_turn", &[("name", &g.name_of(Some(x)))])));
        let stream = |t: &str| emit(Emit::Text { text: t.into() });
        let mut call = Call::new(Role::Act, act_rules(g, who), prompt);
        call.careful = true;
        call.on_text = Some(&stream);
        let turn = async {
            let r = model.call(call).await?;
            let text = trim(g, who, &r.text);
            if text.is_empty() { bail!("The model sent an empty answer."); }
            let email = EMAIL.get_or_init(|| Regex::new(r"[\w.+-]+@[\w-]+\.[\w.-]+").unwrap());
            let given = |x: &str| input.contains(x) || g.turns.iter().any(|t| t.player.contains(x)) || serde_json::to_string(&g.world).is_ok_and(|w| w.contains(x));
            if email.find_iter(&text).any(|m| !given(m.as_str())) { bail!("Dropped an answer that contained an email address from outside the story."); }
            anyhow::Ok((text, r.tokens))
        }.await;
        match turn {
            Ok((text, n)) => { tokens += n; lines.push(Line { speaker: who.map(str::to_string), text, fact: None }); if let Some(x) = who { spoke.push(x.into()); } }
            Err(e) if spoke.is_empty() || j.exit => return Err(e),
            Err(_) => {}
        }
    }
    // if the character who should cause the event failed to answer, the event didn't happen
    let beat = beats(g, &before).into_iter().find(|b| Some(&b.id) == j.event.as_ref());
    if !free && beat.and_then(|b| b.who).is_some_and(|x| !spoke.contains(&x)) {
        let late = j.late.take();
        j.present.retain(|x| Some(x) != late.as_ref() || raw.present.contains(x));
        j.event = None;
    }
    j.speakers = spoke;
    if free { // a character brought in by the narrator saw and heard this turn too
        for c in g.cast().filter(|c| lines.iter().any(|l| l.speaker.is_none() && l.text.lines().any(|x| x.trim_start().strip_prefix(&c.name).is_some_and(|x| x.trim_start().starts_with('|'))))) {
            for xs in [&mut j.present, &mut j.hearers] { if !xs.contains(&c.id) { xs.push(c.id.clone()); } }
        }
    }
    let witnesses = j.hearers.iter().chain(&j.late).cloned().collect();
    Ok(Played { rest: rest.into(), turn: Turn { player: now.into(), place: j.place.clone(), witnesses, judgement: j, lines, tokens, review: None } })
}

/// g must hold only the turns before this one.
pub async fn review(g: &Game, t: &Turn, model: &dyn Model) -> Result<Review> {
    let l = g.lang();
    let rows: Vec<String> = t.lines.iter().enumerate().map(|(i, x)| l.say(if x.fact.is_some() { "line_fact" } else { "line" }, &[("n", &i), ("name", &g.name_of(x.speaker.as_deref())), ("text", &x.text)])).collect();
    let call = Call::new(Role::Review, format!("{}\n\n{}\n{}", l.prompt("review", &[]), l.word("world"), world_text(&g.world)), format!("{}: {}\n\n{}", g.player_name(), t.player, rows.join("\n"))).json(review_schema(&g.world, &g.cast_ids()));
    let (r, notes, choices) = tokio::join!(parsed::<Review>(model, call), jot(g, t, model), offer(g, t, model));
    let (notes, tally) = notes?;
    Ok(Review { notes, tally, choices: choices.unwrap_or_default(), ..check_review(g, t, r?.0) })
}

/// Offers things to do. Each can be sent back exactly as it is.
/// It never gets the world's secrets, because a choice would become a hint.
pub async fn offer(g: &Game, t: &Turn, model: &dyn Model) -> Result<Vec<String>> {
    if t.judgement.exit { return Ok(vec![]); }
    let l = g.lang();
    let mut now = g.clone();
    now.turns.push(t.clone());
    let s = replay(&now);
    if s.out { return Ok(vec![]); }
    let seen = visible(&now, &[]);
    let log = format!("{}{}", if seen.len() <= 6 { first(g, None, true) } else { String::new() }, transcript(&now, &seen[seen.len().saturating_sub(6)..]));
    let clean = |x: &str| x.trim_matches(|c: char| c.is_whitespace() || c == '(' || c == ')').to_string();
    if let (Some(r), Some(sheet)) = (&g.world.rules, &s.sheet) {
        let call = Call::new(Role::Review, l.prompt("moves", &[("outside", &l.word("outside"))]), format!("{log}\n\n{}\n{}{}", l.word("player_sheet"), sheet::describe(l, r, sheet), me_text(g))).json(moves_schema());
        let (m, _) = parsed::<Moves>(model, call).await?;
        return Ok(m.choices.iter().filter(|m| !clean(&m.act).is_empty()).take(3).map(|m| format!("({}) {}", clean(&m.act), m.say.as_deref().unwrap_or("").trim()).trim().to_string()).collect());
    }
    // offering every turn makes a quiz of the conversation. Only a turn with an event or a new scene is excepted
    if g.turns.last().and_then(|x| x.review.as_ref()).is_some_and(|r| !r.choices.is_empty()) && t.judgement.event.is_none() && t.judgement.cut.is_none() { return Ok(vec![]); }
    let end = if beats(&now, &s).is_empty() && t.judgement.cut.is_some() { format!("\n\n{}", l.word("offer_end")) } else { String::new() };
    let call = Call::new(Role::Review, l.prompt("offer", &[("outside", &l.word("outside"))]), format!("{log}\n\n{}\n{}{end}", l.word("offer_done"), bullets(l, settled(&now, &[])))).json(offer_schema());
    let (r, _) = parsed::<Offer>(model, call).await?;
    if !r.fork { return Ok(vec![]); }
    Ok(uniq(r.choices.iter().map(|x| clean(x)).filter(|x| !x.is_empty() && x.chars().count() <= l.room(80))).into_iter().take(3).collect())
}
