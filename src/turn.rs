//! The course of one turn: judge, apply rules, act, reread.
use std::sync::OnceLock;

use anyhow::{Result, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{memory::*, lang::Lang, model::*, schema::*, sheet, story::*};

/// Default number of letters of raw record to send. Beyond it: the recent record, the memory ledger, and old turns tied to what was just said.
pub const BUDGET: usize = 120_000;

/// Letters of the record read to make a new act. The ledger covers the rest.
const SEQUEL: usize = 40_000;

/// How long an answer the player wants. Without one, the story's own length holds.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Length { Short, Normal, Long }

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
    /// Where this answer takes place, if the player has just come there, and the event in it. The server turns it into a picture.
    Scene { place: Option<String>, event: Option<String> },
}

/// With more characters than this, the narrator gets one line on everyone and full cards of only those who matter this turn.
const CROWD: usize = 20;
const CARDS: usize = 12;
fn crowded(w: &World) -> bool { w.characters.len() > CROWD }
fn card(l: &Lang, c: &Character) -> String {
    let faces = if c.moods.is_empty() { String::new() } else { l.say("moods", &[("list", &c.moods.join(", "))]) };
    l.say("person", &[("name", &c.name), ("role", &c.role), ("voice", &c.voice), ("wants", &c.wants)]) + &faces + &sample(l, c)
}
/// In a crowded world: the cards of whoever is here or may well turn up in this answer, nearest first, and a few the player hasn't met yet.
fn cards(g: &Game, s: &State, j: &Judgement, input: &str) -> String {
    let (w, l) = (&g.world, g.lang());
    if !crowded(w) || w.rules.is_none() { return String::new(); }
    let cast: Vec<&Character> = g.on_stage(s).collect();
    let beat = beats(g, s).into_iter().find(|b| Some(&b.id) == j.event.as_ref());
    let crisis = s.crisis.as_ref().and_then(|d| w.event(&d.event));
    let here: Vec<&str> = j.present.iter().chain(&j.speakers).chain(beat.as_ref().and_then(|b| b.who.as_ref())).chain(crisis.and_then(|e| e.who.as_ref())).map(String::as_str).collect();
    let recent: String = g.turns.iter().rev().take(2).flat_map(|t| std::iter::once(t.player.as_str()).chain(t.lines.iter().map(|x| x.text.as_str()))).collect::<Vec<_>>().join("\n");
    let place = if s.out { "" } else { w.place(&s.place).map_or("", |p| p.text.as_str()) };
    let event = beat.as_ref().map_or("", |b| b.text.as_str());
    let act = g.act(s).map_or("", |a| a.text.as_str());
    let met: Vec<&String> = g.turns.iter().flat_map(|t| &t.judgement.present).chain(&w.start.present).collect();
    let mut fresh: Vec<&Character> = cast.iter().copied().filter(|c| c.act.is_some() && c.act.as_deref() == g.act(s).map(|a| a.id.as_str()) && !met.contains(&&c.id)).collect();
    let turn = g.turns.len() / 3 % fresh.len().max(1); // so that people in another town don't keep the rest from coming up
    fresh.rotate_left(turn);
    fresh.sort_by_key(|c| !place.contains(&c.name));
    fresh.truncate(4);
    let named = |text: &str| cast.iter().copied().filter(|c| text.contains(&c.name)).collect::<Vec<_>>();
    let mut out: Vec<&Character> = Vec::new();
    for c in cast.iter().copied().filter(|c| here.contains(&c.id.as_str())).chain(named(input)).chain(named(event)).chain(named(&recent)).chain(fresh.iter().copied()).chain(named(place)).chain(named(act)) {
        if out.len() < CARDS && !out.iter().any(|x| x.id == c.id) { out.push(c); }
    }
    let names = |xs: &[&Character]| xs.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ");
    let new = if fresh.is_empty() { String::new() } else { format!("\n{}", l.say("cards_new", &[("names", &names(&fresh))])) };
    format!("\n\n{}\n{}{new}", l.word("cards"), bullets(l, out.into_iter().map(|c| card(l, c))))
}

pub fn act_rules(g: &Game, s: &State, who: Option<&str>) -> String {
    let (w, l) = (&g.world, g.lang());
    let shared = l.prompt("shared", &[("outside", &l.word("outside"))]);
    let story = l.say("story", &[("title", &w.title), ("common", &w.common), ("style", &w.style)]);
    let Some(c) = who.and_then(|x| w.character(x)) else {
        let head = if let Some(r) = &w.rules {
            let hero = if r.hero.is_some() { format!("\n{}", l.prompt("hero", &[])) } else { String::new() };
            let people = g.on_stage(s).map(|c| if crowded(w) { format!("{}: {}", c.name, c.role) } else { card(l, c) });
            let mood = if g.cast().any(|c| !c.moods.is_empty()) { format!("\n{}", l.word("mood_rule")) } else { String::new() };
            format!("{}{mood}{hero}{}\n\n{}\n{}{}", l.prompt("guide", &[]), own(l, "play_tell", r, |p| &p.tell), l.word("people"), bullets(l, people), me_text(g)) + &if crowded(w) { format!("\n\n{}", l.word("crowd")) } else { String::new() }
        } else { l.word("narrator_rules").into() };
        return format!("{head}\n{shared}\n\n{story}");
    };
    let me = g.as_.as_deref().and_then(|x| w.character(x)).map_or(String::new(), |m| format!("\n\n{}", l.say("playing", &[("name", &m.name), ("role", &m.role)])));
    let talk = l.word(if w.rules.is_some() { "talk_adventure" } else { "talk" });
    format!("{}\n{shared}\n\n{story}\n\n{}{}{me}", l.prompt("act", &[("name", &c.name), ("talk", &talk)]), l.say("you", &[("name", &c.name), ("role", &c.role), ("voice", &c.voice), ("wants", &c.wants)]), sample(l, c))
}
/// What the maker asks of whoever plays this character, and lines that show how they talk. A description of a voice alone comes out flat.
fn sample(l: &Lang, c: &Character) -> String {
    c.note.as_ref().map_or(String::new(), |x| format!("\n{}", l.say("keep", &[("note", x)]))) + &if c.lines.is_empty() { String::new() } else { format!("\n{}\n{}", l.word("sample"), c.lines.iter().map(|x| format!("  {x}")).collect::<Vec<_>>().join("\n")) }
}

/// What the maker of the world set for this kind of story. It comes after the defaults and wins over them.
pub fn own(l: &Lang, key: &str, r: &Rules, of: fn(&Play) -> &Option<String>) -> String {
    r.play.as_ref().and_then(|p| of(p).as_ref()).map_or(String::new(), |x| format!("\n\n{}", l.say(key, &[("text", x)])))
}
fn me_text(g: &Game) -> String {
    g.me.as_ref().map_or(String::new(), |x| format!("\n\n{}\n<<<\n{x}\n>>>", g.lang().word("me")))
}
/// Leaves out events that haven't happened and people who haven't come into the story. Seen in advance, they would be taken as already there.
fn world_text(g: &Game, s: &State) -> String {
    let mut w = g.world.clone();
    let on: Vec<&String> = g.on_stage(s).map(|c| &c.id).chain(&g.as_).collect();
    w.characters.retain(|c| on.contains(&&c.id));
    w.facts.retain(|f| g.in_play(s, f));
    for p in &mut w.places { p.sight = None; } // only the narrator paints
    if crowded(&g.world) { for c in &mut w.characters { c.voice.clear(); c.lines.clear(); (c.look, c.note) = (None, None); } } // how someone talks is for whoever plays them
    let mut v = serde_json::to_value(w).unwrap_or(Value::Null);
    if let Some(m) = v.as_object_mut() { for k in ["about", "opening", "start", "events", "acts", "rules"] { m.shift_remove(k); } }
    v.to_string()
}
/// The opening scene. Only characters who were there and the narrator know it.
fn first(g: &Game, who: Option<&str>, narrator: bool) -> String {
    if !narrator && !who.is_some_and(|x| g.world.start.present.iter().any(|p| p == x)) { return String::new(); }
    g.lang().say("opening", &[("opening", &g.world.opening)]) + "\n\n"
}
pub fn bullets(l: &Lang, xs: impl IntoIterator<Item = String>) -> String {
    let rows: Vec<String> = xs.into_iter().map(|x| format!("- {x}")).collect();
    if rows.is_empty() { format!("- {}", l.word("nothing")) } else { rows.join("\n") }
}

/// The act and the crisis the story is in, for the judge.
fn plot_now(g: &Game, s: &State) -> String {
    let l = g.lang();
    let act = g.act(s).map_or(String::new(), |a| {
        let left: Vec<String> = a.until.iter().enumerate().filter(|(i, _)| !s.met.contains(&(i + 1))).map(|(i, x)| format!("  {}. {x}", i + 1)).collect();
        format!("\n{}", l.say("judge_act", &[("title", &a.title), ("text", &a.text), ("until", &left.join("\n"))]))
    });
    let crisis = s.crisis.as_ref().and_then(|d| g.world.event(&d.event)).and_then(|e| Some((e, e.crisis.as_ref()?))).map_or(String::new(), |(e, c)| format!("\n{}", l.say("judge_crisis", &[("title", &c.title), ("text", &e.text), ("solve", &c.solve)])));
    act + &crisis
}
fn judge_prompt(g: &Game, s: &State, input: &str, budget: usize) -> (String, Vec<usize>) {
    let l = g.lang();
    let or = |xs: &[String]| if xs.is_empty() { l.word("nothing").to_string() } else { xs.join(", ") };
    let waiting = g.cast().flat_map(|c| &c.beliefs).filter(|b| s.asked.contains(&b.id) && !is_broken(s, b)).map(|b| format!("{}: {}", b.id, b.objections[passed(s, &b.id)]));
    let recall = Recall { turns: vec![], words: vec![input.into()] };
    let sheet = match (&g.world.rules, &s.sheet) { (Some(r), Some(x)) => format!("\n{}\n{}{}", l.word("player_sheet"), sheet::describe(l, r, x), me_text(g)), _ => String::new() } + &plot_now(g, s);
    let m = memory(g, &visible(g, &[]), budget, &recall);
    let now = l.say("judge_now", &[
        ("place", &if s.out { l.word("judge_out") } else { &s.place }), ("present", &or(&s.present)),
        ("player", &g.as_.as_ref().map_or(l.word("judge_stranger").into(), |x| l.say("judge_as", &[("id", x)]))), ("found", &or(&s.found)), ("exposed", &or(&s.exposed)), ("sheet", &sheet),
        ("waiting", &bullets(l, waiting)), ("settled", &bullets(l, settled(g, &[]))), ("beats", &bullets(l, beats(g, s).into_iter().map(|b| format!("{}: {}", b.id, b.text)))), ("input", &input),
    ]);
    (format!("{}{}{now}", m.record, m.linked), m.seams)
}

/// Cuts the name tag in front of a line, and anything the model went on to write for someone else.
pub fn trim(g: &Game, who: Option<&str>, text: &str) -> String {
    let own = g.name_of(who);
    let text = text.trim();
    let text = text.strip_prefix(own).and_then(|x| x.strip_prefix([':', '：'])).map_or(text, str::trim);
    // the narrator's own text can hold a name and a wide colon, as at the top of a letter
    let tagged = |x: &str| x.starts_with(':') || who.is_some() && x.starts_with('：');
    let others: Vec<&str> = std::iter::once(g.player_name()).chain(g.world.characters.iter().map(|c| c.name.as_str())).filter(|n| *n != own).collect();
    let rows: Vec<&str> = text.split('\n').enumerate().take_while(|(i, r)| *i == 0 || !others.iter().any(|n| r.trim_start().strip_prefix(n).is_some_and(tagged))).map(|x| x.1).collect();
    rows.join("\n").trim().to_string()
}

/// What follows the name in `Name | "words"` or `Name(mood) | "words"`.
fn is_spoken(rest: &str) -> bool {
    let rest = rest.trim_start();
    rest.strip_prefix(['(', '（']).and_then(|x| x.split_once([')', '）'])).map_or(rest, |x| x.1).trim_start().starts_with(['|', '｜'])
}

/// The characters who say something in these lines, also where the narrator writes for them.
pub fn voices(g: &Game, lines: &[Line]) -> Vec<String> {
    g.cast().filter(|c| lines.iter().any(|l| l.speaker.as_ref() == Some(&c.id) || l.speaker.is_none() && l.fact.is_none() && l.text.lines().any(|x| x.trim_start().strip_prefix(&c.name).is_some_and(is_spoken)))).map(|c| c.id.clone()).collect()
}

pub struct Played {
    pub turn: Turn,
    /// What was left over because the listeners changed.
    pub rest: String,
}
pub fn dice() -> [i64; 2] {
    [rand::random_range(1..=100), rand::random_range(1..=100)]
}

pub async fn play(g: &Game, input: &str, model: &dyn Model, emit: &(dyn Fn(Emit) + Send + Sync), budget: usize, dice: [i64; 2], length: Option<Length>) -> Result<Played> {
    static EMAIL: OnceLock<Regex> = OnceLock::new();
    let before = replay(g);
    let people: Vec<String> = g.on_stage(&before).map(|c| c.id.clone()).collect();
    let all = visible(g, &[]);
    let l = g.lang();
    let free = g.world.rules.is_some();
    let judge = format!("{}{}\n\n{}\n{}", l.prompt("judge", &[]), match &g.world.rules { None => String::new(), Some(r) => format!("\n{}{}", l.prompt("free", &[]), if r.stats.is_empty() { String::new() } else { format!("\n{}{}", l.prompt("attempt", &[]), own(l, "play_rolls", r, |p| &p.rolls)) } + &if r.waits() { format!("\n{}", l.word("judge_waits")) } else { String::new() }) + &if g.world.plotted() { format!("\n{}", l.prompt("plot", &[])) } else { String::new() } }, l.word("world"), world_text(g, &before));
    let (prompt, seams) = judge_prompt(g, &before, input, budget);
    let mut ask = Call::new(Role::Judge, judge, prompt).json(judgement_schema(&g.world, &people));
    ask.seams = seams;
    let (judged, found) = tokio::join!(parsed::<Judgement>(model, ask), seek(g, &all, input, budget, model));
    let (raw, tokens) = judged?;
    let mut tokens = tokens;
    tokens += found.1;
    let mut said = raw.clone();
    said.recall.turns = uniq(raw.recall.turns.iter().copied().chain(found.0));
    said.speakers = rouse(g, &said, input); // before check() fills an empty speaker with the last one, put forward a character who heard the matter
    if free { said.speakers = raw.speakers.clone(); }
    let mut j = check(g, &before, &said, input);
    if let (Some(a), Some(s)) = (&j.attempt, &before.sheet) && let Some(r) = &g.world.rules { j.ruling = Some(sheet::rule(r, s, a, dice)); }
    if j.ruling.as_ref().is_some_and(|r| r.tier == Tier::Fail) {
        j.handled = false;
        j.observed.clear();
        if j.event.as_ref().and_then(|x| g.world.event(x)).is_some_and(|e| e.crisis.is_some()) { j.event = None; } // one blow at a time
    }
    let (now, rest) = match j.rest.as_ref().filter(|x| !x.is_empty()).and_then(|x| input.find(x.as_str())).filter(|at| *at > 0) { Some(at) => (input[..at].trim(), input[at..].trim()), None => (input, "") };
    let s = step(g, &before, &j);
    let mut lines: Vec<Line> = j.observed.iter().filter_map(|id| g.world.fact(id)).map(|f| Line { speaker: None, text: f.text.clone(), fact: Some(f.id.clone()) }).collect();
    if !lines.is_empty() { emit(Emit::Found { facts: lines.iter().map(|l| Found { id: l.fact.clone().unwrap_or_default(), text: l.text.clone() }).collect() }); }
    emit(Emit::Scene { place: (before.place != s.place).then(|| s.place.clone()), event: j.event.clone() });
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
        // pace and length stand last, next to this turn: among the general rules they aren't kept
        let size = if closing { String::new() } else { match (who, free) {
            (None, true) => format!("\n{}\n{}", l.word("pace"), l.word(match length { None => "length_own", Some(Length::Short) => "length_short", Some(Length::Normal) => "length_normal", Some(Length::Long) => "length_long" })) + &if !g.first_time(&before, &s) { String::new() } else { format!("\n{}", l.say("arrive", &[("name", &g.world.place(&s.place).map_or("", |p| &p.name))])) },
            (Some(_), false) => length.map_or(String::new(), |x| format!("\n{}", l.word(match x { Length::Short => "talk_short", Length::Normal => "talk_normal", Length::Long => "talk_long" }))),
            _ => String::new(),
        } };
        let m = memory(g, &seen, budget, &recall);
        let record = first(g, who.filter(|_| !late), who.is_none()) + &m.record;
        let seams = m.seams.iter().map(|x| x + record.len() - m.record.len()).collect();
        let prompt = format!("{record}{}{}\n{}\n\n{}{}\n{}\n\n{}{size}",
            m.linked, l.word("order"), brief(g, &before, &s, &j, who, closing) + &if who.is_none() { cards(g, &s, &j, now) } else { String::new() },
            if (who.is_some() || free) && !late { remind(g, &seen, &j.recall.turns, who.is_none()) } else { String::new() }, l.word("now"),
            if late { l.say("player_here", &[("name", &g.player_name())]) } else { std::iter::once(format!("{}: {now}", g.player_name())).chain(so_far).collect::<Vec<_>>().join("\n") },
            who.map_or(l.word("narrate").into(), |x| l.say("your_turn", &[("name", &g.name_of(Some(x)))])));
        let stream = |t: &str| emit(Emit::Text { text: t.into() });
        let mut call = Call::new(Role::Act, act_rules(g, &s, who), prompt);
        call.seams = seams;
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
    let mut witnesses: Vec<String> = j.hearers.iter().chain(&j.late).cloned().collect();
    if free { // a character brought in by the narrator saw and heard this turn too, but not as one of `hearers`: step() ran without them
        for c in g.cast().filter(|c| lines.iter().any(|l| l.speaker.is_none() && l.text.lines().any(|x| x.trim_start().strip_prefix(&c.name).is_some_and(is_spoken)))) {
            for xs in [&mut j.present, &mut witnesses] { if !xs.contains(&c.id) { xs.push(c.id.clone()); } }
        }
    }
    Ok(Played { rest: rest.into(), turn: Turn { player: now.into(), place: j.place.clone(), witnesses, judgement: j, lines, key: String::new(), tokens, review: None } })
}

/// g must hold only the turns before this one.
pub async fn review(g: &Game, t: &Turn, model: &dyn Model) -> Result<Review> {
    let (l, s) = (g.lang(), step(g, &replay(g), &t.judgement));
    let rows: Vec<String> = t.lines.iter().enumerate().map(|(i, x)| l.say(if x.fact.is_some() { "line_fact" } else { "line" }, &[("n", &i), ("name", &g.name_of(x.speaker.as_deref())), ("text", &x.text)])).collect();
    let call = Call::new(Role::Review, format!("{}\n\n{}\n{}", l.prompt("review", &[]), l.word("world"), world_text(g, &s)), format!("{}: {}\n\n{}", g.player_name(), t.player, rows.join("\n"))).json(review_schema(&g.world, &g.on_stage(&s).map(|c| c.id.clone()).collect::<Vec<_>>()));
    let (r, notes, choices, act, next) = tokio::join!(parsed::<Review>(model, call), jot(g, t, model), offer(g, t, model), sequel(g, t, model), fit(g, t, model));
    let (notes, tally) = notes?;
    Ok(Review { notes, tally, choices: choices.unwrap_or_default(), act: next.unwrap_or_default().or(act.unwrap_or_default()), ..check_review(g, t, r?.0) })
}

/// An act can be over after this many turns, so by then the next one has to be written.
const FIT: usize = 5;
/// The next act, if the world only has a plan for it. It is written again every few turns, because the player may have turned elsewhere since.
/// It never gets the world's secrets either.
async fn fit(g: &Game, t: &Turn, model: &dyn Model) -> Result<Option<Act>> {
    let mut now = g.clone();
    now.turns.push(t.clone());
    let (l, s) = (g.lang(), replay(&now));
    let Some((r, sheet)) = g.world.rules.as_ref().zip(s.sheet.as_ref()) else { return Ok(None) };
    let Some(plan) = g.world.acts.get(now.due(&s).unwrap_or(s.act + 1)).filter(|a| a.fit && !s.out && s.act_turns >= FIT) else { return Ok(None) };
    if g.turns.iter().rev().take(FIT - 1).filter_map(|t| t.review.as_ref()?.act.as_ref()).any(|x| x.id == plan.id) { return Ok(None); }
    let past = bullets(l, now.acts().take(s.act + 1).map(|a| format!("{}: {}", a.title, a.text)));
    let system = format!("{}{}\n\n{}\n\n{}\n{}{}", l.prompt("fit", &[]), own(l, "play_tell", r, |p| &p.tell), l.say("story", &[("title", &g.world.title), ("common", &g.world.common), ("style", &g.world.style)]), l.word("people"), bullets(l, now.on_stage(&s).map(|c| format!("{}: {}. {}", c.name, c.role, c.wants))), me_text(g));
    let prompt = format!("{}{}\n{}\n\n{}\n{past}\n\n{}", memory(&now, &visible(&now, &[]), SEQUEL, &Recall::default()).record, l.word("player_sheet"), sheet::describe(l, r, sheet), l.word("fit_past"), l.say("fit_plan", &[("title", &plan.title), ("text", &plan.text), ("until", &bullets(l, plan.until.iter().cloned()))]));
    let mut call = Call::new(Role::Review, system, prompt).json(sequel_schema());
    call.careful = true;
    let (a, _) = parsed::<Sequel>(model, call).await?;
    let until: Vec<String> = a.until.into_iter().map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).take(3).collect();
    Ok((!until.is_empty() && !a.title.trim().is_empty() && !a.text.trim().is_empty()).then(|| Act { title: a.title.trim().into(), text: a.text.trim().into(), until, ..plan.clone() }))
}

/// A new act for a player who goes on after the last one, made from what they left open. It comes right behind the last, or the story would stand still.
/// It never gets the world's secrets, because the narrator reads it.
async fn sequel(g: &Game, t: &Turn, model: &dyn Model) -> Result<Option<Act>> {
    let mut now = g.clone();
    now.turns.push(t.clone());
    let (l, s) = (g.lang(), replay(&now));
    let Some((r, sheet)) = g.world.rules.as_ref().zip(s.sheet.as_ref()) else { return Ok(None) };
    if !now.between(&s) || s.out || r.ends() { return Ok(None); }
    let past = bullets(l, now.acts().map(|a| format!("{}: {}", a.title, a.text)));
    let system = format!("{}{}\n\n{}\n\n{}\n{}{}", l.prompt("sequel", &[]), own(l, "play_tell", r, |p| &p.tell), l.say("story", &[("title", &g.world.title), ("common", &g.world.common), ("style", &g.world.style)]), l.word("people"), bullets(l, g.cast().map(|c| format!("{}: {}. {}", c.name, c.role, c.wants))), me_text(g));
    let prompt = format!("{}{}\n{}\n\n{}\n{past}", memory(&now, &visible(&now, &[]), SEQUEL, &Recall::default()).record, l.word("player_sheet"), sheet::describe(l, r, sheet), l.word("sequel_past"));
    let mut call = Call::new(Role::Review, system, prompt).json(sequel_schema());
    call.careful = true;
    let (a, _) = parsed::<Sequel>(model, call).await?;
    let until: Vec<String> = a.until.into_iter().map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).take(3).collect();
    Ok((!until.is_empty() && !a.title.trim().is_empty() && !a.text.trim().is_empty()).then(|| Act { id: format!("more-{}", s.act + 1), title: a.title.trim().into(), text: a.text.trim().into(), until, day: None, fit: false }))
}

/// Takes off the parentheses around the whole text and those without a partner at either end. The ones inside belong to the text.
fn bare(x: &str) -> &str {
    let x = x.trim();
    let (mut depth, mut low, mut early) = (0, 0, false); // early: the first one closes before the end
    for (i, c) in x.char_indices() {
        match c { '(' | '（' => depth += 1, ')' | '）' => depth -= 1, _ => {} }
        low = low.min(depth);
        early |= depth == 0 && i + c.len_utf8() < x.len();
    }
    let (open, close) = (x.strip_prefix(['(', '（']), x.strip_suffix([')', '）']));
    match (open, close) {
        (Some(y), _) if depth > 0 => bare(y),
        (_, Some(y)) if low < 0 => bare(y),
        (Some(y), Some(_)) if !early => y.strip_suffix([')', '）']).map_or("", bare),
        _ => x,
    }
}

/// The sentences of an act without the people the player hasn't come across. An act may plan for them, but a choice that names one gives them away.
fn met_only(g: &Game, text: &str) -> String {
    let told = std::iter::once(g.world.opening.as_str()).chain(g.turns.iter().flat_map(|t| std::iter::once(t.player.as_str()).chain(t.lines.iter().map(|x| x.text.as_str())))).collect::<Vec<_>>().join("\n");
    let spoke = |c: &Character| g.turns.iter().flat_map(|t| &t.lines).any(|x| x.speaker.as_ref() == Some(&c.id));
    let unmet: Vec<&str> = g.cast().filter(|c| !spoke(c) && !c.name.split_whitespace().any(|x| crate::art::named(&told, x))).map(|c| c.name.as_str()).collect();
    let ends = |c: char| matches!(c, '.' | '!' | '?' | '。' | '！' | '？' | '\n');
    text.split_inclusive(ends).filter(|x| !unmet.iter().any(|n| crate::art::named(x, n))).collect::<String>().trim().to_string()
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
    let clean = |x: &str| bare(x).to_string();
    if let (Some(r), Some(sheet)) = (&g.world.rules, &s.sheet) {
        let act = now.act(&s).map(|a| (&a.title, met_only(&now, &a.text))).filter(|x| !x.1.is_empty()).map_or(String::new(), |(title, text)| format!("\n\n{}", l.say("moves_act", &[("title", title), ("text", &text)])));
        let rush = s.crisis.as_ref().and_then(|d| g.world.event(&d.event)).and_then(|e| e.crisis.as_ref()).map_or(String::new(), |c| format!("\n\n{}", l.say("moves_crisis", &[("title", &c.title)])));
        let prior: Vec<String> = g.turns.iter().rev().take(3).filter_map(|x| x.review.as_ref()).flat_map(|r| r.choices.iter().cloned()).collect();
        let recent = if prior.is_empty() { String::new() } else { format!("\n\n{}", l.say("moves_recent", &[("choices", &prior.iter().map(|c| format!("- {c}")).collect::<Vec<_>>().join("\n"))])) };
        let call = Call::new(Role::Review, l.prompt("moves", &[("outside", &l.word("outside")), ("kinds", &r.play.as_ref().and_then(|p| p.choices.as_deref()).unwrap_or(l.word("moves_kinds")))]), format!("{log}\n\n{}\n{}{}{act}{rush}{recent}", l.word("player_sheet"), sheet::describe(l, r, sheet), me_text(g))).json(moves_schema());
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
