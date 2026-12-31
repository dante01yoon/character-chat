//! Answers with fixed text instead of a model.
#![allow(dead_code)]
use std::sync::Mutex;

use anyhow::Result;
use storyajar::{model::*, schema::*, story::*, turn::*};
use futures::future::BoxFuture;
use serde_json::json;

pub fn xs(x: &[&str]) -> Vec<String> { x.iter().map(|x| x.to_string()).collect() }
pub fn letters() -> World {
    let mut w = World::parse(include_str!("../../worlds/letters/world.json")).unwrap();
    w.events.clear();
    w
}
pub fn name(id: &str) -> String { letters().character(id).map_or(id.into(), |c| c.name.clone()) }
pub fn game(turns: Vec<Turn>) -> Game { Game { world: letters(), as_: None, turns, from: None, me: None, drawn: Default::default() } }
pub fn on(world: World, turns: Vec<Turn>) -> Game { Game { world, ..game(turns) } }
pub fn event(id: &str, who: Option<&str>) -> Event { Event { id: id.into(), who: who.map(str::to_string), text: "This happens now".into(), act: None, crisis: None } }
pub fn with_events(events: Vec<Event>) -> World { World { events, ..letters() } }

pub fn j() -> Judgement {
    Judgement { place: "post-office".into(), present: xs(&["moonsun", "jay"]), hearers: xs(&["moonsun", "jay"]), speakers: xs(&["moonsun"]), ..Default::default() }
}
pub fn line(who: &str, text: &str) -> Line { Line { speaker: Some(who.into()), text: text.into(), fact: None } }
pub fn t(player: &str, j: Judgement, r: Review) -> Turn {
    Turn { player: player.into(), place: j.place.clone(), witnesses: j.hearers.clone(), judgement: j, lines: vec![line("moonsun", "Hm.")], key: String::new(), tokens: 0.into(), review: Some(r) }
}
pub fn plain(player: &str) -> Turn { t(player, j(), Review::default()) }
pub fn judged(player: &str, j: Judgement) -> Turn { t(player, j, Review::default()) }
pub fn raised(player: &str, id: &str) -> Turn { t(player, j(), Review { raised: xs(&[id]), ..Default::default() }) }
pub fn note(kind: NoteKind, text: &str, line: i64) -> Note { Note { kind, text: text.into(), line } }
pub fn checked(g: &Game, j: Judgement) -> Judgement { check(g, &replay(g), &j, "") }
pub fn told(g: &Game, j: &Judgement, who: &str) -> String { let s = replay(g); brief(g, &s, &step(g, &s, j), j, Some(who), false) }

type Say = Box<dyn Fn(&str) -> Result<String> + Send + Sync>;
pub struct Fake { pub j: Judgement, pub say: Say, pub seen: Mutex<Vec<String>> }
pub fn fake(j: Judgement) -> Fake { saying(j, |_| Ok("Fine.".into())) }
pub fn saying(j: Judgement, say: impl Fn(&str) -> Result<String> + Send + Sync + 'static) -> Fake { Fake { j, say: Box::new(say), seen: Default::default() } }
impl Fake {
    pub fn seen(&self) -> Vec<String> { self.seen.lock().unwrap().clone() }
    /// What this character was told under "Your instructions this time".
    pub fn order(&self, who: &str) -> String { self.seen().iter().find(|x| x.ends_with(&format!("It is {}'s turn.", name(who)))).and_then(|x| x.split("Your instructions this time").nth(1)).unwrap_or("").into() }
}
impl Model for Fake {
    fn call<'a>(&'a self, c: Call<'a>) -> BoxFuture<'a, Result<Reply>> {
        let text = if c.schema.is_some() { Ok(if c.system.contains("You are the judge") { json!(self.j) } else if c.system.contains("You are the clerk") { json!({ "notes": [] }) } else if c.system.contains("three things they could do next") { json!({ "choices": [] }) } else if c.system.contains("actions to choose from") { json!({ "fork": false, "choices": [] }) } else if c.system.contains("the memory of a story") { json!({ "turns": [] }) } else { json!(Review::default()) }.to_string()) }
            else { self.seen.lock().unwrap().push(format!("{}{}", c.system, c.prompt)); (self.say)(&c.prompt) };
        if let (Ok(x), Some(f), None) = (&text, c.on_text, &c.schema) { f(x); }
        Box::pin(async move { Ok(Reply { text: text?, tokens: 1.into() }) })
    }
}
/// A model made of one function.
pub struct Ask<F>(pub F);
impl<F: Fn(&Call) -> Result<String> + Send + Sync> Model for Ask<F> {
    fn call<'a>(&'a self, c: Call<'a>) -> BoxFuture<'a, Result<Reply>> { let r = (self.0)(&c); Box::pin(async move { Ok(Reply { text: r?, tokens: 1.into() }) }) }
}
pub async fn try_say(g: &Game, input: &str, m: &dyn Model) -> Result<Played> { play(g, input, m, &|_| {}, BUDGET, [50, 50], None).await }
pub async fn say(g: &Game, input: &str, m: &dyn Model) -> Turn { try_say(g, input, m).await.unwrap().turn }
pub fn after(g: &Game, t: Turn) -> Game { let mut g = g.clone(); g.turns.push(t); g }
