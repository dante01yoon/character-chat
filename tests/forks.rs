//! Worlds that begin and go on in more than one way, and acts that are written for the player who reaches them.
mod common;
use std::{collections::HashSet, sync::{Arc, Mutex}};

use common::*;
use serde_json::json;
use storyajar::{model::*, schema::*, story::*, store::*, turn::*};

fn rules() -> Rules { serde_json::from_value(json!({ "startsAt": "09:00", "stats": [], "points": 0, "body": 0, "coins": [], "purse": 0, "items": ["a coat"] })).unwrap() }
fn begin(text: &str, present: &[&str]) -> Begin { Begin { opening: text.into(), start: Start { place: letters().places[0].id.clone(), present: xs(present) }, starts_at: Some("21:30".into()), items: Some(xs(&["a wet hat"])) } }
fn act(id: &str, fit: bool) -> Act { Act { id: id.into(), title: format!("Title {id}"), text: format!("Plan of {id}"), until: vec![format!("End of {id}")], day: None, fit } }
/// Four openings and three story lines.
fn forked() -> World {
    let opening = |n: usize| Way { id: format!("door-{n}"), begin: Some(begin(&format!("Opening number {n}."), &[])), ..Default::default() };
    let line = |n: usize| Way { id: format!("line-{n}"), common: Some(format!("Rumour number {n}.")), acts: vec![act(&format!("act-{n}"), false)], ..Default::default() };
    World { rules: Some(rules()), forks: vec![Fork { id: "opening".into(), ways: (0..4).map(opening).collect() }, Fork { id: "line".into(), ways: (0..3).map(line).collect() }], ..letters() }
}
fn shelf(w: &World) -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("worlds/w")).unwrap();
    std::fs::write(dir.path().join("worlds/w/world.json"), serde_json::to_string(w).unwrap()).unwrap();
    let store = Store::new(Arc::new(Files(dir.path().join("sessions"))), dir.path().join("worlds"));
    (dir, store)
}
fn setup() -> Setup { Setup { world: "w".into(), ..Default::default() } }

#[tokio::test]
async fn each_new_story_takes_ways_the_last_ones_did_not() {
    let w = forked();
    assert_eq!(w.problems(), Vec::<String>::new());
    let (dir, store) = shelf(&w);
    let mut all: Vec<Drawn> = Vec::new();
    for _ in 0..16 {
        let used: Vec<Drawn> = all.iter().rev().cloned().collect();
        let d = w.draw(&used);
        if let Some(x) = used.first() { assert!(d["opening"] != x["opening"] && d["line"] != x["line"]); }
        if let Some(x) = used.get(1) { assert_ne!(d["opening"], x["opening"]); } // half of the four rest
        all.push(d);
    }
    assert_eq!(all.iter().map(|d| &d["line"]).collect::<HashSet<_>>().len(), 3);

    let first = store.create(&setup()).await.unwrap().game();
    std::thread::sleep(std::time::Duration::from_millis(1100)); // the name of a session counts seconds
    let next = Store::new(Arc::new(Files(dir.path().join("sessions"))), dir.path().join("worlds")).create(&setup()).await.unwrap(); // after a restart
    let game = next.game();
    assert!(first.drawn["opening"] != game.drawn["opening"] && first.drawn["line"] != game.drawn["line"]);

    let text = std::fs::read_to_string(dir.path().join(format!("sessions/{}.jsonl", next.id))).unwrap();
    assert_eq!(read(&text).unwrap().drawn, game.drawn);
    let n = &game.drawn["line"][5..];
    assert_eq!((game.world.common.contains(&format!("Rumour number {n}.")), game.world.acts.len(), game.world.forks.len()), (true, 1, 0));
    assert_eq!((text.matches("Opening number").count(), text.matches("Rumour number").count()), (1, 1)); // the other ways aren't in the file at all
    assert_eq!((game.world.rules.as_ref().unwrap().starts_at.as_str(), &game.world.rules.as_ref().unwrap().items), ("21:30", &xs(&["a wet hat"])));
}
#[tokio::test]
async fn no_model_hears_which_way_was_taken() {
    let w = forked();
    let mut g = on(w.mix(&w.draw(&[])), vec![]);
    g.drawn = [("opening".to_string(), "door-secret".to_string())].into();
    let seen = Mutex::new(String::new());
    let m = Ask(|c: &Call| { *seen.lock().unwrap() += &format!("{}{}", c.system, c.prompt); Ok(if c.role == Role::Judge { json!(j()).to_string() } else if c.role == Role::Act { "Fine.".into() } else { json!({ "disclosed": [], "raised": [], "left": [], "slips": [], "notes": [], "tally": null, "choices": [] }).to_string() }) });
    let t = play(&g, "Hello", &m, &|_| {}, BUDGET, [50, 50], None).await.unwrap().turn;
    review(&g, &t, &m).await.unwrap();
    let seen = seen.into_inner().unwrap();
    assert!(seen.contains("Rumour number") && !seen.contains("door-secret") && !seen.contains("forks"));
}
#[tokio::test]
async fn a_scene_of_ones_own_comes_before_any_opening_and_keeps_the_line() {
    let mut w = forked();
    let who = w.characters[0].id.clone();
    for y in &mut w.forks[0].ways { y.begin.as_mut().unwrap().start.present = vec![who.clone()]; }
    let (_dir, store) = shelf(&w);
    let g = store.create(&Setup { scene: Some("A boat at dawn.".into()), ..setup() }).await.unwrap().game();
    assert_eq!((g.world.opening.as_str(), &g.world.start.present), ("A boat at dawn.", &letters().start.present));
    assert_eq!((g.world.acts.len(), g.drawn.keys().map(String::as_str).collect::<Vec<_>>(), g.world.rules.unwrap().starts_at.as_str()), (1, vec!["line"], "09:00"));
}
#[tokio::test]
async fn a_world_without_forks_is_saved_as_before() {
    let (dir, store) = shelf(&letters());
    let s = store.create(&setup()).await.unwrap();
    let text = std::fs::read_to_string(dir.path().join(format!("sessions/{}.jsonl", s.id))).unwrap();
    assert!(!text.contains("\"drawn\"") && !text.contains("\"forks\"") && read(&text).unwrap().drawn.is_empty());
    assert_eq!(s.game().world, letters());
}
#[test]
fn a_way_takes_the_place_of_what_has_the_same_id() {
    let mut w = forked();
    let other = Character { wants: "To be left alone.".into(), act: Some("act-0".into()), ..w.characters[0].clone() };
    w.forks[1].ways[0].characters = vec![other.clone()];
    let of = |opening: &str, line: &str| [("opening".to_string(), opening.to_string()), ("line".to_string(), line.to_string())].into();
    let mixed = w.mix(&of("door-0", "line-0"));
    assert_eq!((mixed.characters.len(), &mixed.characters[0]), (w.characters.len(), &other));
    assert_eq!(w.mix(&of("door-0", "line-1")).characters, w.characters);
    w.forks[0].ways[0].begin.as_mut().unwrap().start.present = vec![other.id.clone()];
    assert_eq!(w.mix(&of("door-0", "line-0")).characters[0].act, None); // there from the first scene
}
#[test]
fn every_mix_is_checked_and_the_one_that_fails_is_named() {
    let mut w = forked();
    w.forks[1].ways[1].facts = vec![Fact { id: "cellar".into(), text: "There is a cellar.".into(), places: vec!["cellar".into()], known_by: vec![], open: None }];
    w.forks[0].ways[0].places = vec![Place { id: "cellar".into(), name: "Cellar".into(), text: "Dark.".into(), sight: None }];
    let bad = w.problems(); // with door-0 it fits, with the others it points at nothing
    assert!(bad[0].contains("line line-1, opening door-1") && bad[0].contains("\"cellar\""), "{bad:?}");
    let with = |f: &dyn Fn(&mut World)| { let mut w = forked(); f(&mut w); w.problems().join("\n") };
    assert!(with(&|w| w.forks[0].ways[1].id = "door-0".into()).contains("appears twice"));
    assert!(with(&|w| { let a = w.forks[1].ways[0].acts[0].clone(); w.forks[1].ways[0].acts.push(a); }).contains("way line-0: act id \"act-0\" appears twice"));
    assert!(with(&|w| w.forks[0].ways.clear()).contains("has no ways"));
    assert!(with(&|w| { let y = w.forks[1].ways[0].clone(); w.forks[1].ways = (0..60).map(|n| Way { id: format!("line-{n}"), ..y.clone() }).collect(); }).contains("more than 200"));
}

fn planned(turns: usize) -> Game { on(World { rules: Some(rules()), acts: vec![act("one", false), act("two", true)], ..letters() }, vec![plain("ok"); turns]) }
#[tokio::test]
async fn a_planned_act_is_written_for_this_player_before_it_can_open() {
    let asked = Mutex::new(0);
    let m = Ask(|c: &Call| Ok(if c.system.contains("exists only as a plan") {
        *asked.lock().unwrap() += 1;
        assert!(c.prompt.contains("Plan of two") && c.prompt.contains("Title one") && !format!("{}{}", c.system, c.prompt).contains(&letters().facts[0].text)); // the narrator reads what it makes
        json!({ "title": "The ring", "text": "It begins in the ring", "until": ["The bout is over"] })
    } else if c.system.contains("You are the clerk") { json!({ "notes": [], "tally": null }) } else if c.system.contains("three things they could do next") { json!({ "choices": [] }) } else { json!({ "disclosed": [], "raised": [], "left": [], "slips": [] }) }.to_string()));
    let made = async |g: &Game| review(&g.until(g.turns.len() - 1), g.turns.last().unwrap(), &m).await.unwrap().act;
    assert_eq!(made(&planned(4)).await, None); // it can't open yet
    let mut g = planned(5);
    let written = made(&g).await.unwrap();
    assert_eq!((written.id.as_str(), written.title.as_str(), written.fit), ("two", "The ring", true));
    g.turns.last_mut().unwrap().review = Some(Review { act: Some(written), ..Default::default() });
    let s = replay(&g);
    assert_eq!((g.act(&s).unwrap().id.as_str(), s.act_turns, s.acts), ("one", 5, 2)); // writing it opens nothing
    let more = |n: usize| { let mut g = g.clone(); g.turns.extend(vec![plain("ok"); n]); g };
    assert_eq!(made(&more(4)).await, None);
    assert!(made(&more(5)).await.is_some()); // the player may have turned elsewhere since
    assert_eq!(*asked.lock().unwrap(), 2);

    let said = |g: &Game| { let s = replay(g); let j = checked(g, Judgement { met: vec![Met { n: 1, proof: "It ended".into() }], ..j() }); brief(g, &s, &step(g, &s, &j), &j, None, false) };
    assert!(said(&g).contains("It begins in the ring") && !said(&g).contains("Plan of two") && said(&g).contains("No stranger turns up"));
    assert!(said(&planned(5)).contains("Plan of two")); // the plan itself, when it could not be written
}
/// A way that changes what someone wants has to repeat the whole person, so a voice corrected in one copy could stay wrong in the others. Sample lines may differ, because some fit only one scene.
#[test]
fn people_sound_and_look_the_same_in_every_way() {
    let mut seen = 0;
    for dir in std::fs::read_dir("worlds").unwrap().map(|d| d.unwrap().path()) {
        for file in std::fs::read_dir(&dir).into_iter().flatten().map(|f| f.unwrap().path()).filter(|f| f.file_name().unwrap().to_str().unwrap().starts_with("world.") && f.extension().is_some_and(|x| x == "json")) {
            let w = World::parse(&std::fs::read_to_string(&file).unwrap()).unwrap_or_else(|e| panic!("{}: {e:?}", file.display()));
            for (y, c) in w.forks.iter().flat_map(|f| &f.ways).flat_map(|y| y.characters.iter().map(move |c| (y, c))) {
                let Some(first) = w.character(&c.id) else { continue };
                assert_eq!((&c.name, &c.voice, &c.look, &c.moods), (&first.name, &first.voice, &first.look, &first.moods), "{}: {} in {}", file.display(), c.id, y.id);
                seen += 1;
            }
        }
    }
    assert!(seen > 0);
}
