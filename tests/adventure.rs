//! Adventure rules. The code does the counting, and the narrator doesn't know the secrets.
mod common;
use character_chat::{model::*, schema::*, sheet, store, story::*, turn::*};
use common::*;
use serde_json::json;

fn rules() -> Rules {
    serde_json::from_value(json!({ "startsAt": "21:00", "stats": [{ "id": "might", "text": "work done with the body", "start": 10 }, { "id": "speed", "text": "quick work", "start": 10 }], "points": 5, "body": 100, "coins": [{ "id": "silver", "worth": 100 }, { "id": "cinder", "worth": 1 }], "purse": 250, "items": ["old knife"] })).unwrap()
}
fn hero() -> Rules { Rules { stats: vec![], points: 0, body: 0, coins: vec![], purse: 0, items: vec![], hero: Some("Write down who you are".into()), ..rules() } }
fn free(r: Rules, turns: Vec<Turn>) -> Game { on(World { rules: Some(r), ..letters() }, turns) }
fn tally(t: Tally) -> Review { Review { tally: Some(Tally { minutes: 5, ..t }), ..Default::default() } }
fn count(name: &str, by: i64) -> Count { Count { name: name.into(), by } }
fn now(g: &Game) -> Sheet { replay(g).sheet.unwrap() }
fn attempt(difficulty: Difficulty, danger: bool) -> Attempt { Attempt { stat: "might".into(), difficulty, danger } }

#[test]
fn the_same_dice_give_the_same_result_and_more_ability_goes_better() {
    let g = free(rules(), vec![]);
    let mut s = now(&g);
    let a = attempt(Difficulty::Hard, true);
    assert_eq!(sheet::rule(&s, &a, [40, 1]), sheet::rule(&s, &a, [40, 1]));
    let tiers = |s: &Sheet| [4, 40, 60, 61].map(|d| sheet::rule(s, &a, [d, 1]).tier);
    assert_eq!(tiers(&s), [Tier::Great, Tier::Success, Tier::Cost, Tier::Fail]);
    s.stats[0].1 = 16;
    assert_eq!(sheet::rule(&s, &a, [61, 1]).tier, Tier::Success);
    s.body = 20; // harder when badly hurt
    assert_eq!(sheet::rule(&s, &a, [61, 1]).tier, Tier::Cost);
    assert_eq!(sheet::rule(&s, &attempt(Difficulty::Reckless, false), [100, 100]).hurt, 0);
}
#[test]
fn money_and_items_add_and_subtract_but_nobody_spends_what_they_lack() {
    let g = |t: Tally| now(&free(rules(), vec![t_("I buy it", t)]));
    fn t_(p: &str, t: Tally) -> Turn { common::t(p, j(), tally(t)) }
    let s = g(Tally { coins: vec![count("silver", -1), count("cinder", 30)], items: vec![count("bread", 2), count("old knife", -1), count("no such thing", -3)], ..Default::default() });
    assert_eq!((s.purse, sheet::money(letters().lang(), &rules(), s.purse).as_str()), (180, "silver 1 cinder 80"));
    assert_eq!(s.items, [Item { name: "bread".into(), count: 2 }]);
    assert_eq!(g(Tally { coins: vec![count("silver", -3)], ..Default::default() }).purse, 250); // spending more than they have is thrown away
    assert_eq!(g(Tally { coins: vec![count("gold bar", 9)], ..Default::default() }).purse, 250);
    assert_eq!(g(Tally { coins: vec![count("silver", i64::MAX)], ..Default::default() }).purse, 250); // a number that overflows
}
#[test]
fn time_always_moves_and_a_goal_stays_until_it_is_done() {
    let one = t("I take the job", j(), Review { tally: Some(Tally { minutes: 200, goals: xs(&["carry the crates"]), ..Default::default() }), ..Default::default() });
    let two = t("I finish", j(), Review { tally: Some(Tally { minutes: -50, done: xs(&["carry the crates"]), ..Default::default() }), ..Default::default() });
    let g = free(rules(), vec![one, two]);
    assert_eq!(sheet::clock(letters().lang(), &rules(), &now(&g.until(1))), "Day 2, 00:20");
    assert_eq!((now(&g.until(1)).goals, now(&g).goals.len(), now(&g).minutes), (xs(&["carry the crates"]), 0, 201));
}
#[test]
fn used_abilities_grow_and_collapsing_does_not_end_the_story() {
    let hit = |hurt| judged("I charge", Judgement { ruling: Some(Ruling { stat: "might".into(), difficulty: Difficulty::Hard, chance: 40, roll: 10, tier: Tier::Success, hurt }), ..j() });
    let s = now(&free(rules(), vec![hit(10)]));
    assert_eq!((s.stats[0].1, s.stats[1].1, s.body), (11, 10, 90));
    assert_eq!(now(&free(rules(), vec![hit(300)])).body, 20);
    let easy = |minutes| t("I practise", Judgement { ruling: Some(Ruling { stat: "might".into(), difficulty: Difficulty::Normal, chance: 60, roll: 30, tier: Tier::Success, hurt: 0 }), ..j() }, Review { tally: Some(Tally { minutes, ..Default::default() }), ..Default::default() });
    let power = |m| now(&free(rules(), vec![easy(m)])).stats[0].1;
    assert_eq!((power(10), power(300)), (10, 11)); // a whole night of practice shows at once
}
#[test]
fn one_opinion_is_kept_for_each_name() {
    let see = |text: &str| t("ok", j(), tally(Tally { ties: vec![Tie { who: "Moonsun".into(), text: text.into() }], ..Default::default() }));
    let s = now(&free(hero(), vec![see("thinks they are mad"), see("trembles before them")]));
    assert_eq!(s.ties, [Tie { who: "Moonsun".into(), text: "trembles before them".into() }]);
    let d = sheet::describe(letters().lang(), &hero(), &s);
    assert!(d.contains("Moonsun(trembles before them)") && !d.contains("Body:") && !d.contains("Money:") && !d.contains("Abilities"));
}
#[test]
fn points_are_limited_and_only_some_worlds_take_a_backstory() {
    let give = |n: i64| stage(&free(rules(), vec![]).world, &Setup { points: [("might".to_string(), n)].into(), ..Default::default() });
    assert_eq!(give(5).unwrap().rules.unwrap().stats[0].start, 15);
    assert!(give(6).is_err() && give(-1).is_err());
    assert!(stage(&letters(), &Setup { points: [("might".to_string(), 1)].into(), ..Default::default() }).is_err());
    let me = Setup { me: Some("The one who broke a star".into()), ..Default::default() };
    assert!(stage(&free(rules(), vec![]).world, &me).is_err() && stage(&free(hero(), vec![]).world, &me).is_ok());
    assert!(World { rules: Some(hero()), ..letters() }.problems().is_empty());
    assert!(!World { rules: Some(Rules { hero: None, ..hero() }), ..letters() }.problems().is_empty());
}
#[tokio::test]
async fn the_roll_is_recorded_and_the_narrator_is_given_its_outcome() {
    let g = free(rules(), vec![]);
    let m = fake(Judgement { attempt: Some(attempt(Difficulty::Normal, true)), speakers: vec![], ..j() });
    let turn = play(&g, "I break down the door", &m, &|_| {}, BUDGET, [99, 100]).await.unwrap().turn;
    assert_eq!(turn.judgement.ruling.as_ref().unwrap().tier, Tier::Fail);
    assert!(m.seen()[0].contains("It fails. It doesn't stop there"));
    let g = store::read(&store::write(&after(&g, turn)).unwrap()).unwrap();
    assert_eq!(now(&g).body, 100 - g.turns[0].judgement.ruling.as_ref().unwrap().hurt);
}
#[tokio::test]
async fn the_narrator_plays_everyone_and_only_a_character_whose_secret_is_touched_speaks_alone() {
    let g = free(hero(), vec![]);
    let m = saying(j(), |_| Ok("Jay | \"Wow!\"\nMoonsun | \"Quiet.\"".into()));
    let turn = say(&g, "I split the sky", &m).await;
    assert_eq!((turn.lines.len(), turn.lines[0].speaker.as_deref()), (1, None)); // the judge chose Moonsun, but nothing of his was touched
    let secrets: Vec<&String> = g.world.facts.iter().map(|f| &f.text).chain(g.world.characters.iter().flat_map(|c| c.lies.iter().map(|l| &l.truth).chain(c.beliefs.iter().map(|b| &b.text)))).collect();
    assert!(secrets.iter().all(|x| !m.seen()[0].contains(*x)));
    let ask = fake(Judgement { pressed: xs(&["never-opened-one"]), speakers: xs(&["jay"]), ..j() });
    let turn = say(&g, "You opened a letter, didn't you?", &ask).await;
    assert_eq!(turn.lines.iter().map(|l| l.speaker.as_deref()).collect::<Vec<_>>(), [Some("jay"), None]); // touched by words, that character answers first and the scene goes on
    assert!(ask.seen()[1].contains("Jay just spoke"));
    let press = fake(Judgement { pressed: xs(&["never-opened-one"]), speakers: xs(&["jay"]), action: true, ..j() });
    let turn = say(&g, "You opened a letter, didn't you?", &press).await;
    assert_eq!(turn.lines.iter().map(|l| l.speaker.as_deref()).collect::<Vec<_>>(), [None, Some("jay")]);
    assert!(press.seen()[0].contains("Jay is about to speak"));
}
#[tokio::test]
async fn a_character_the_narrator_brings_in_counts_as_having_been_there() {
    let g = free(hero(), vec![]);
    let m = saying(Judgement { present: vec![], hearers: vec![], speakers: vec![], ..j() }, |_| Ok("The door opens.\n\nJay | \"It's me.\"".into()));
    let turn = say(&g, "I wait", &m).await;
    assert_eq!((&turn.witnesses, &turn.judgement.present), (&xs(&["jay"]), &xs(&["jay"])));
}
#[tokio::test]
async fn the_backstory_goes_to_the_narrator_and_the_judge_but_not_to_characters() {
    let g = Game { me: Some("Technique: Starbreaker".into()), ..free(hero(), vec![]) };
    let m = fake(Judgement { pressed: xs(&["never-opened-one"]), speakers: xs(&["jay"]), action: true, ..j() });
    say(&g, "You opened a letter, didn't you?", &m).await;
    let seen = m.seen();
    assert!(seen[0].contains("Starbreaker") && seen[0].contains("Even if the name is ridiculous") && !seen[1].contains("Starbreaker"));
    assert_eq!(store::read(&store::write(&g).unwrap()).unwrap().me, g.me);
}
#[tokio::test]
async fn suggested_actions_can_be_sent_as_they_are_and_know_no_secrets() {
    let g = free(rules(), vec![]);
    let seen = std::sync::Mutex::new(String::new());
    let m = Ask(|c: &Call| { *seen.lock().unwrap() += &format!("{}{}", c.system, c.prompt); Ok(json!({ "choices": [{ "act": "(I open the door)", "say": "Who's there?" }, { "act": "I hide", "say": null }, { "act": " ", "say": "x" }] }).to_string()) });
    assert_eq!(offer(&g, &plain("I look"), &m).await.unwrap(), ["(I open the door) Who's there?", "(I hide)"]);
    assert!(g.world.facts.iter().all(|f| !seen.lock().unwrap().contains(&f.text)));
}
