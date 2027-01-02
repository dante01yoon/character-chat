//! Adventure rules. The code does the counting, and the narrator doesn't know the secrets.
mod common;
use storyajar::{lang::Lang, model::*, notice, schema::*, sheet, store, story::*, turn::*};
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
    assert_eq!(sheet::rule(&rules(), &s, &a, [40, 1]), sheet::rule(&rules(), &s, &a, [40, 1]));
    let tiers = |s: &Sheet| [4, 40, 60, 61].map(|d| sheet::rule(&rules(), s, &a, [d, 1]).tier);
    assert_eq!(tiers(&s), [Tier::Great, Tier::Success, Tier::Cost, Tier::Fail]);
    s.stats[0].1 = 16;
    assert_eq!(sheet::rule(&rules(), &s, &a, [61, 1]).tier, Tier::Success);
    s.body = 20; // harder when badly hurt
    assert_eq!(sheet::rule(&rules(), &s, &a, [61, 1]).tier, Tier::Cost);
    assert_eq!(sheet::rule(&rules(), &s, &attempt(Difficulty::Reckless, false), [100, 100]).hurt, 0);
}
#[test]
fn a_hero_who_has_grown_a_lot_can_still_fail_at_what_is_hard_for_them() {
    let g = free(rules(), vec![]);
    let mut s = now(&g);
    s.stats[0].1 = 47;
    let chance = |s: &Sheet, d| sheet::rule(&rules(), s, &attempt(d, false), [1, 1]).chance;
    assert_eq!([Difficulty::Easy, Difficulty::Normal, Difficulty::Hard, Difficulty::Reckless].map(|d| chance(&s, d)), [95, 90, 65, 25]);
    assert_eq!([35, 36].map(|d| sheet::rule(&rules(), &s, &attempt(Difficulty::Reckless, false), [d, 1]).tier), [Tier::Cost, Tier::Fail]);
    s.body = 20;
    assert_eq!(chance(&s, Difficulty::Hard), 55); // a bad wound counts for the strong too

    // something close to impossible takes more than one turn, unless the dice are splendid
    let told = |difficulty, tier| sheet::verdict(g.lang(), &Ruling { stat: "might".into(), difficulty, chance: 25, roll: 20, tier, hurt: 0 }, &s);
    assert!(told(Difficulty::Reckless, Tier::Success).contains("only the first hurdle falls") && told(Difficulty::Reckless, Tier::Cost).contains("only the first one falls"));
    assert!(told(Difficulty::Hard, Tier::Success).contains("works as hoped") && told(Difficulty::Reckless, Tier::Great).contains("far better"));
}
#[test]
fn money_puts_the_number_where_the_language_does() {
    for (lang, large, small, wanted) in [("en", "Gold", "Silver", "Gold 5 Silver 4996"), ("ko", "억", "만원", "5억 4996만원"), ("ja", "億", "万ウォン", "5億 4996万ウォン"), ("zh", "亿韩元", "万韩元", "5亿韩元 4996万韩元"), ("ko", "2금", "금", "2금 5 4996금")] {
        let r = Rules { coins: vec![Coin { id: large.into(), worth: 10000 }, Coin { id: small.into(), worth: 1 }], ..rules() };
        assert_eq!(sheet::money(Lang::get(lang).unwrap(), &r, 54996), wanted);
    }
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
    let month = Review { tally: Some(Tally { minutes: 30 * 24 * 60, ..Default::default() }), ..Default::default() };
    assert_eq!(sheet::clock(letters().lang(), &rules(), &now(&free(rules(), vec![t("I keep the shop open for a month", j(), month)]))), "Day 31, 21:00");
    assert_eq!((now(&g.until(1)).goals, now(&g).goals.len(), now(&g).minutes), (xs(&["carry the crates"]), 0, 201));
}
#[test]
fn a_date_in_the_answer_settles_which_day_it_is() {
    let r = Rules { starts_on: Some("09-28".into()), ..rules() };
    let day = |minutes: i64, date: &str| { let g = free(r.clone(), vec![t("I wait", j(), tally(Tally::default())), t("I sail", j(), Review { tally: Some(Tally { minutes, date: date.into(), ..Default::default() }), ..Default::default() })]); (sheet::day(&r, &now(&g)), sheet::clock(g.lang(), &r, &now(&g))) };
    assert_eq!(day(200 * 1440, "05-01"), (216, "Day 216, May 1, 21:05".into())); // counted badly, the date is right
    assert_eq!(day(1440, "01-01").0, 96); // over the new year
    assert_eq!(day(360 * 1440, "09-28").0, 366); // a year later, not back to the first day
    assert_eq!(day(30, "09-27").0, 1); // time never goes back
    assert_eq!((day(8, "09-29").0, day(8 * 60, "10-01").0), (1, 4)); // a few words don't take a day, whatever the date says
    assert_eq!([day(1440, "").0, day(1440, "13-40").0], [2, 2]);
    let asked = |r: &Rules| notes_schema(letters().lang(), Some(r))["properties"]["tally"]["required"].as_array().unwrap().iter().any(|x| x == "date");
    assert_eq!((asked(&r), asked(&rules())), (true, false));
    assert!(World { rules: Some(Rules { starts_on: Some("2-30".into()), ..rules() }), ..letters() }.problems().iter().any(|x| x.contains("startsOn")));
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
#[tokio::test]
async fn pace_and_length_stand_last_in_an_adventure() {
    let g = free(rules(), vec![]);
    let seen = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let s = seen.clone();
    let m = Ask(move |c: &Call| { if c.role == Role::Act { s.lock().unwrap().push(c.prompt.clone()); } Ok(if c.system.contains("You are the judge") { json!(j()).to_string() } else { "The door gives.".into() }) });
    for x in [None, Some(Length::Short)] { play(&g, "I look around", &m, &|_| {}, BUDGET, [50, 50], x).await.unwrap(); }
    let seen = seen.lock().unwrap();
    assert!(seen.iter().all(|p| p.contains("Let what the player just wrote set the pace")));
    assert!(seen[0].lines().last().unwrap().starts_with("Length of this answer") && seen[1].lines().last().unwrap().starts_with("Write 170 to 270 words"), "{seen:?}");
}
#[tokio::test]
async fn growth_comes_with_its_reason_and_the_narrator_shows_it_happening() {
    let label = |n: &str, t: &str| Label { name: n.into(), text: t.into() };
    let l = letters();
    let (a, mut b) = (now(&free(rich(), vec![])), now(&free(rich(), vec![])));
    (b.stats[0].1, b.gauges[0].max, b.body) = (27, 60, 90);
    b.skills = vec![label("stealth", "high"), label("aura", "low")];
    assert_eq!(sheet::grown(l.lang(), &a, &b, Some(&Tally { whys: vec![label("might", "Held the gate alone."), label("aura", "")], ..Default::default() })), [
        "Held the gate alone: might permanently rises by 1. 26 → 27", "mana limit rises by 10. 50 → 60", "a skill deepens, stealth(high)", "a new skill, aura(low)"]);
    assert!(sheet::grown(l.lang(), &a, &b, None)[0].starts_with("Used again and again")); // turns from before reasons were kept
    assert!(sheet::grown(l.lang(), &a, &b, Some(&Tally { grows: vec![count("might", 1)], ..Default::default() }))[0].starts_with("might permanently")); // a breakthrough is not practice
    assert_eq!(sheet::diff(l.lang(), &rich(), &a, &b), ["Body 100 → 90"]);

    let told = |difficulty| { let r = Ruling { stat: "might".into(), difficulty, chance: 60, roll: 30, tier: Tier::Success, hurt: 0 }; let g = free(rules(), vec![]); let (s, j) = (replay(&g), Judgement { ruling: Some(r), ..j() }); brief(&g, &s, &step(&g, &s, &j), &j, None, false) };
    assert!(told(Difficulty::Hard).contains("abilities grows (might)") && !told(Difficulty::Normal).contains("abilities grows"));

    let seen = std::sync::Mutex::new(String::new());
    let m = Ask(|c: &Call| { *seen.lock().unwrap() += &c.prompt; Ok(json!({ "notes": [], "tally": null }).to_string()) });
    let hit = judged("I charge", Judgement { ruling: Some(Ruling { stat: "might".into(), difficulty: Difficulty::Hard, chance: 40, roll: 10, tier: Tier::Success, hurt: 0 }), ..j() });
    let _ = storyajar::memory::jot(&free(rules(), vec![]), &hit, &m).await;
    assert!(seen.lock().unwrap().contains("give its reason in whys): might"));
}
#[test]
fn one_opinion_is_kept_for_each_name() {
    let see = |text: &str| t("ok", j(), tally(Tally { ties: vec![Tie { who: "Moonsun".into(), text: text.into(), bond: String::new(), ..Default::default() }], ..Default::default() }));
    let s = now(&free(hero(), vec![see("thinks they are mad"), see("trembles before them")]));
    assert_eq!(s.ties, [Tie { who: "Moonsun".into(), text: "trembles before them".into(), bond: String::new(), ..Default::default() }]);
    let d = sheet::describe(letters().lang(), &hero(), &s);
    assert!(d.contains("Moonsun(trembles before them)") && !d.contains("Body:") && !d.contains("Money:") && !d.contains("Abilities"));
}
#[test]
fn nobody_met_is_forgotten_and_a_new_goal_is_never_lost() {
    let meet = |i: usize| t("ok", j(), tally(Tally { ties: vec![Tie { who: format!("P{i}"), text: "met".into(), bond: String::new(), ..Default::default() }], goals: vec![format!("G{i}")], ..Default::default() }));
    let s = now(&free(rules(), (0..20).map(meet).collect()));
    assert_eq!((s.ties.len(), s.ties[0].who.as_str()), (20, "P0"));
    assert_eq!((s.goals.len(), s.goals[11].as_str()), (12, "G19"));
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
}
#[tokio::test]
async fn the_roll_is_recorded_and_the_narrator_is_given_its_outcome() {
    let g = free(rules(), vec![]);
    let m = fake(Judgement { attempt: Some(attempt(Difficulty::Normal, true)), speakers: vec![], ..j() });
    let turn = play(&g, "I break down the door", &m, &|_| {}, BUDGET, [99, 100], None).await.unwrap().turn;
    assert_eq!(turn.judgement.ruling.as_ref().unwrap().tier, Tier::Fail);
    assert!(m.seen()[0].contains("only one turning point goes wrong"));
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
async fn everything_the_player_does_in_a_row_happens_in_one_turn() {
    let m = fake(Judgement { rest: Some("I walk to the harbour".into()), ..j() });
    let r = try_say(&free(hero(), vec![]), "I finish my tea. I walk to the harbour.", &m).await.unwrap();
    assert_eq!((r.turn.player.as_str(), r.rest.as_str()), ("I finish my tea. I walk to the harbour.", ""));
}
#[tokio::test]
async fn example_lines_reach_the_narrator_and_the_one_who_speaks_alone() {
    let mut w = World { rules: Some(rules()), ..letters() };
    for c in &mut w.characters { c.lines = vec![format!("(laughs) A line of {}", c.name)]; }
    let g = on(w, vec![]);
    let m = fake(Judgement { speakers: xs(&["jay"]), ..j() });
    say(&g, "I look at Jay", &m).await;
    assert!(m.seen()[0].contains("(laughs) A line of Jay"));
    let ask = fake(Judgement { pressed: xs(&["never-opened-one"]), speakers: xs(&["jay"]), ..j() });
    say(&g, "You opened a letter, didn't you?", &ask).await;
    assert!(ask.seen()[0].contains("(laughs) A line of Jay") && !ask.seen()[0].contains("(laughs) A line of Moonsun"));
}
#[test]
fn the_narrator_hears_an_open_question_until_its_answer_comes_out() {
    let mut g = free(hero(), vec![]);
    (g.world.facts[0].open, g.world.facts[1].open) = (Some("Who did it".into()), Some("Where it went".into()));
    let found = Judgement { observed: vec![g.world.facts[0].id.clone()], ..j() };
    let told = |j: &Judgement| { let s = replay(&g); brief(&g, &s, &step(&g, &s, j), j, None, false) };
    assert!(told(&j()).contains("Who did it") && !told(&j()).contains(&g.world.facts[0].text));
    let after = told(&found);
    assert!(!after.contains("Who did it") && after.contains(&g.world.facts[0].text) && after.contains("Where it went"));
}
#[tokio::test]
async fn a_character_the_narrator_brings_in_counts_as_having_been_there() {
    let g = free(hero(), vec![]);
    let m = saying(Judgement { present: vec![], hearers: vec![], speakers: vec![], ..j() }, |_| Ok("The door opens.\n\nJay | \"It's me.\"".into()));
    let turn = say(&g, "I wait", &m).await;
    assert_eq!((&turn.witnesses, &turn.judgement.present), (&xs(&["jay"]), &xs(&["jay"])));
}
#[tokio::test]
async fn a_character_brought_in_by_the_narrator_was_not_there_for_what_came_before() {
    let mut g = free(rules(), vec![judged("I look", Judgement { present: xs(&["moonsun"]), hearers: xs(&["moonsun"]), observed: xs(&["two-days-early"]), ..j() })]);
    let jay = g.world.characters.iter_mut().find(|c| c.id == "jay").unwrap();
    jay.lies[0].exposed_by = xs(&["two-days-early"]);
    let m = saying(Judgement { present: xs(&["moonsun"]), hearers: xs(&["moonsun"]), speakers: vec![], presented: xs(&["two-days-early"]), ..j() }, |_| Ok("The door opens.\n\nJay | \"It's me.\"".into()));
    let turn = say(&g, "I hold up the letter", &m).await;
    assert!(turn.witnesses.contains(&"jay".to_string()) && turn.judgement.present.contains(&"jay".to_string()));
    assert!(replay(&after(&g, turn)).exposed.is_empty()); // or the lie would be over without anybody having seen it fall
}
#[test]
fn an_event_waits_for_the_act_of_its_character() {
    let mut w = plotted(vec![]).world;
    w.events = vec![event("knock", Some("jay"))];
    w.characters.iter_mut().find(|c| c.id == "jay").unwrap().act = Some("two".into());
    let g = on(w, vec![]);
    let s = replay(&g);
    assert!(beats(&g, &s).is_empty());
    assert_eq!(beats(&g, &State { act: 1, ..s })[0].id, "knock");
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
#[tokio::test]
async fn suggested_actions_hear_nothing_of_people_the_player_has_not_met() {
    let mut w = World { rules: Some(rules()), acts: vec![Act { id: "one".into(), title: "The line".into(), text: "The tower is falling. 마레나 dines alone at the corner! Nobody has seen 린 yet.".into(), until: xs(&["it ends"]), day: None, fit: false }], ..letters() };
    for (c, name) in w.characters.iter_mut().zip(["마레나", "린"]) { c.name = name.into(); }
    w.opening = "어린 사내가 문을 연다.".into(); // 린 is only the end of another word here
    let shown = async |turns: Vec<Turn>| {
        let seen = std::sync::Mutex::new(String::new());
        let m = Ask(|c: &Call| { *seen.lock().unwrap() += &c.prompt; Ok(json!({ "choices": [] }).to_string()) });
        offer(&on(w.clone(), turns), &Turn { lines: vec![], ..plain("I look") }, &m).await.unwrap();
        seen.into_inner().unwrap()
    };
    let before = shown(vec![]).await;
    assert!(before.contains("The tower is falling.") && !before.contains("마레나") && !before.contains("has seen 린"), "{before}");
    let after = shown(vec![Turn { lines: vec![Line { speaker: None, text: "마레나가 웃는다.".into(), fact: None }], ..plain("I greet her") }]).await;
    assert!(after.contains("마레나 dines alone") && !after.contains("has seen 린"), "{after}");
}

fn rich() -> Rules {
    serde_json::from_value(json!({ "startsAt": "21:00", "stats": [{ "id": "might", "text": "work done with the body", "start": 26, "even": 26 }], "points": 0, "body": 100, "coins": [], "purse": 0, "items": [],
        "gauges": [{ "id": "mana", "text": "a sword aura costs 20", "start": 50 }], "traits": [{ "id": "rank", "text": "novice, then expert", "start": "novice" }], "skills": "name and grade", "known": [{ "name": "stealth", "text": "low" }] })).unwrap()
}
#[test]
fn a_strong_hero_still_rolls_and_a_breakthrough_raises_what_the_world_counts() {
    let g = free(rich(), vec![]);
    assert_eq!(sheet::rule(&rich(), &now(&g), &attempt(Difficulty::Normal, false), [61, 1]).tier, Tier::Cost); // 26 is even here, so 60%
    let label = |n: &str, t: &str| Label { name: n.into(), text: t.into() };
    let jump = Tally { grows: vec![count("might", 6), count("mana", 30), count("Body", 40), count("luck", 9)], spent: vec![count("mana", 20)], traits: vec![label("rank", "expert"), label("title", "king")], skills: vec![label("stealth", "high"), label("aura", "low")], ..Default::default() };
    let g = free(rich(), vec![t("I break through", j(), tally(jump))]);
    let s = now(&g);
    assert_eq!((s.stats[0].1, s.body, s.body_max), (32, 140, 140));
    assert_eq!(s.gauges, [Level { id: "mana".into(), now: 60, max: 80, moves: false }]);
    assert_eq!((s.traits, s.skills), (vec![label("rank", "expert")], vec![label("stealth", "high"), label("aura", "low")]));
    let rest = free(rich(), vec![g.turns[0].clone(), t("I sleep", j(), tally(Tally { rest: Rest::Full, ..Default::default() }))]);
    assert_eq!(now(&rest).gauges[0].now, 80);
    assert_eq!(store::read(&store::write(&g).unwrap()).unwrap().turns, g.turns);
    assert!(notes_schema(letters().lang(), Some(&rules()))["properties"]["tally"]["properties"].get("grows").is_none()); // plain worlds are asked for nothing new
}

fn plotted(turns: Vec<Turn>) -> Game {
    let act = |id: &str| Act { id: id.into(), title: format!("Title {id}"), text: format!("About {id}"), until: vec![format!("End of {id}")], day: None, fit: false };
    let ev = |id: &str, act: &str, crisis| Event { act: Some(act.into()), crisis, ..event(id, None) };
    let fire = Crisis { title: "Fire".into(), turns: 2, solve: "put it out".into(), fails: "The archive burns down".into() };
    on(World { rules: Some(rules()), acts: vec![act("one"), act("two")], events: vec![ev("fire", "one", Some(fire)), ev("guest", "two", None)], ..letters() }, turns)
}
fn met(ns: &[usize]) -> Vec<Met> { ns.iter().map(|n| Met { n: *n, proof: "It happened".into() }).collect() }
fn starts() -> Turn { judged("I wait", Judgement { event: Some("fire".into()), ..j() }) }
#[test]
fn a_crisis_counts_down_and_blocks_other_events_until_it_ends() {
    assert!(plotted(vec![]).world.problems().is_empty());
    let g = plotted(vec![plain("ok"), starts()]);
    assert_eq!(replay(&g).crisis, Some(Danger { event: "fire".into(), left: 2 }));
    assert_eq!(checked(&plotted([vec![plain("ok"); 9], vec![starts()], vec![plain("ok"); 1]].concat()), Judgement { met: met(&[1]), event: Some("guest".into()), ..j() }).event, None);
    let told = |turns: Vec<Turn>, j: Judgement| { let g = plotted(turns); let s = replay(&g); brief(&g, &s, &step(&g, &s, &j), &j, None, false) };
    let first = told(vec![starts()], j());
    assert!(first.contains("Urgent and not over yet") && first.contains("1 chances left") && !first.contains("archive"));
    assert!(told(vec![starts()], Judgement { handled: true, ..j() }).contains("gets past the emergency"));
    assert!(told(vec![starts(), plain("I look around")], j()).contains("The archive burns down"));
    assert_eq!(replay(&plotted(vec![starts(), plain("a"), plain("b")])).crisis, None);
}
#[tokio::test]
async fn a_failed_roll_does_not_end_a_crisis() {
    let m = fake(Judgement { handled: true, attempt: Some(attempt(Difficulty::Normal, false)), ..j() });
    let g = plotted(vec![starts()]);
    let go = |roll| { let (g, m) = (&g, &m); async move { play(g, "I beat out the flames", m, &|_| {}, BUDGET, [roll, 1], None).await.unwrap().turn.judgement.handled } };
    assert_eq!((go(30).await, go(100).await), (true, false));
}
#[tokio::test]
async fn a_failed_roll_finds_nothing_and_starts_no_crisis() {
    let g = plotted(vec![plain("ok"); 9]);
    let (fact, place) = (g.world.facts[0].id.clone(), g.world.facts[0].places[0].clone());
    let m = fake(Judgement { place, observed: vec![fact.clone()], event: Some("fire".into()), attempt: Some(attempt(Difficulty::Normal, false)), ..j() });
    let go = |roll| { let (g, m) = (&g, &m); async move { let j = play(g, "I look closely", m, &|_| {}, BUDGET, [roll, 1], None).await.unwrap().turn.judgement; (j.observed, j.event) } };
    assert_eq!((go(30).await, go(100).await), ((vec![fact], Some("fire".into())), (vec![], None)));
}
#[tokio::test]
async fn money_counted_in_the_last_turn_is_shown_as_counted() {
    let g = free(rich(), vec![t("I win", j(), tally(Tally { items: vec![count("medal", 1)], ..Default::default() }))]);
    let seen = std::sync::Mutex::new(String::new());
    let m = Ask(|c: &Call| { *seen.lock().unwrap() += &c.prompt; Ok(json!({ "notes": [], "tally": null }).to_string()) });
    let _ = storyajar::memory::jot(&g, &plain("I pocket it"), &m).await;
    let seen = seen.lock().unwrap();
    assert!(seen.contains("Already counted in the turn before") && seen.split("Already counted").nth(1).unwrap().contains("medal"));
}
#[test]
fn acts_follow_each_other_and_bring_their_own_events() {
    let end = Judgement { met: met(&[1]), finished: true, ..j() };
    assert!(!checked(&plotted(vec![plain("ok"); 4]), end.clone()).finished && checked(&plotted(vec![plain("ok"); 5]), end.clone()).finished); // an act lasts at least five turns, so its events get a chance
    let g = plotted([vec![plain("ok"); 5], vec![judged("I leave town", end.clone())]].concat());
    assert_eq!((replay(&g).act, replay(&g).act_turns), (1, 0));
    let ids = |g: &Game| beats(g, &replay(g)).into_iter().map(|b| b.id).collect::<Vec<_>>();
    assert_eq!((ids(&plotted(vec![])), ids(&g)), (xs(&["fire"]), xs(&["guest"])));
    let s = replay(&g.until(5));
    let b = brief(&g.until(5), &s, &step(&g, &s, &end), &end, None, false);
    assert!(b.contains("A new act opens") && b.contains("About two") && !b.contains("About one") && !b.contains("End of two"));
    assert!(!World { rules: None, ..plotted(vec![]).world }.problems().is_empty());
}
#[test]
fn an_act_with_a_day_begins_on_that_day_even_if_the_story_is_behind() {
    let mut g = plotted(vec![]);
    let mut last = g.world.acts[1].clone();
    (last.id, last.title, last.text, last.day) = ("three".into(), "Title three".into(), "About three".into(), Some(30));
    g.world.acts[1].day = Some(20);
    g.world.acts.push(last);
    assert!(g.world.problems().is_empty());
    let days = |n: i64| t("I wait for days", j(), Review { tally: Some(Tally { minutes: n * 24 * 60, ..Default::default() }), ..Default::default() });
    let then = |mut g: Game, n| { g.turns = vec![days(n)]; let j = checked(&g, j()); g.turns.push(judged("I look around", j)); replay(&g).act };
    assert_eq!([18, 19, 28, 29].map(|n| then(g.clone(), n)), [0, 1, 1, 2]); // the clock starts in the evening of day 1
    let mut early = g.clone();
    early.turns = vec![plain("ok"); 5];
    let end = Judgement { met: met(&[1]), ..j() };
    assert!(!checked(&early, end.clone()).finished); // everything is done, and the day of the next act hasn't come
    let told = |g: &Game, x: &Judgement| { let s = replay(g); brief(g, &s, &step(g, &s, x), x, None, false) };
    (early.turns[4], early.world.acts[1].until) = (days(28), vec!["The bridge fell".into()]);
    let b = told(&early, &checked(&early, j()));
    assert!(b.contains("End of one") && !b.contains("bridge"), "{b}");
    early.turns[4] = days(29);
    let b = told(&early, &checked(&early, end)); // the first act was settled just now, the second was slept through
    assert!(!b.contains("End of one") && b.contains("The bridge fell"), "{b}");
    let mut late = g.clone();
    late.turns = vec![judged("I wait", Judgement { event: Some("fire".into()), ..j() }), days(19)];
    assert_eq!(replay(&late.until(1)).crisis.map(|c| c.left), Some(2));
    assert_eq!(replay(&late).crisis, None); // an emergency doesn't last for days
    g.world.acts[2].day = Some(20);
    assert_eq!(g.world.problems().len(), 1);
}
#[tokio::test]
async fn nobody_from_a_later_act_reaches_the_story_early_and_a_crowd_is_not_told_in_full_every_turn() {
    let mut w = plotted(vec![]).world;
    for n in 0..30 {
        let mut c = w.characters[0].clone();
        (c.id, c.name, c.voice, c.role) = (format!("extra{n}"), format!("Extra{n:02}"), format!("voice{n:02}"), format!("role{n:02}"));
        (c.beliefs, c.lies, c.act) = (vec![], vec![], (n >= 15).then(|| "two".into()));
        w.characters.push(c);
    }
    let late = Fact { id: "secret20".into(), text: "The late secret".into(), known_by: xs(&["extra20"]), open: Some("The late question".into()), ..w.facts[0].clone() };
    w.facts.push(late);
    assert!(w.problems().is_empty(), "{:?}", w.problems());
    let end = Judgement { met: met(&[1]), finished: true, ..j() };
    let sent = async |turns: Vec<Turn>, input: &str| {
        let seen = std::sync::Mutex::new((String::new(), String::new()));
        let m = Ask(|c: &Call| { let mut s = seen.lock().unwrap(); if c.role == Role::Act { s.1 += &format!("{}\n===\n{}", c.system, c.prompt); return Ok("Fine.".into()); } s.0 += &c.system; Ok(serde_json::to_string(&j()).unwrap()) });
        let _ = try_say(&on(w.clone(), turns), input, &m).await.unwrap();
        seen.into_inner().unwrap()
    };
    let (judge, told) = sent(vec![], "I ask for Extra03").await;
    assert!(judge.contains("role03") && !judge.contains("voice03") && !judge.contains("role20") && !judge.contains("The late secret"));
    let (system, prompt) = told.split_once("===").unwrap();
    assert!(system.contains("role03") && !system.contains("voice03") && !told.contains("role20") && !told.contains("voice20") && !told.contains("The late question"));
    assert!(prompt.contains("voice03") && !prompt.contains("voice04"));
    let (_, told) = sent([vec![plain("ok"); 5], vec![judged("I leave town", end)]].concat(), "I look around").await;
    assert!(told.contains("role20") && told.contains("hasn't met: Extra") && told.contains("The late question"));
    let mut early = w.clone();
    early.events[0].who = Some("extra20".into());
    assert_eq!(early.problems().len(), 1);
}
#[tokio::test]
async fn someone_speaking_with_an_expression_counts_as_being_there() {
    let m = saying(Judgement { present: vec![], hearers: vec![], speakers: vec![], ..j() }, |_| Ok("Jay(startled) | \"It's me.\"".into()));
    assert_eq!(say(&free(hero(), vec![]), "I wait", &m).await.witnesses, xs(&["jay"]));
}

/// No dice, no overwhelming power: a love story whose maker set the way it is played.
fn romance(events_wait: bool) -> Rules {
    let gauges = json!([{ "id": "fondness", "text": "a kind word moves it by 3", "start": 10, "max": 100 }]);
    let play = json!({ "tell": "Answers are short and end on a look.", "choices": "One is honest, one teases, one changes the subject.", "counts": "A quarrel costs 10 fondness.", "eventsWait": events_wait });
    Rules { hero: None, gauges: serde_json::from_value(gauges).unwrap(), play: serde_json::from_value(play).unwrap(), ..hero() }
}
#[test]
fn a_story_without_dice_or_a_mighty_hero_can_begin() {
    let problems = |r: Rules| World { rules: Some(r), ..letters() }.problems();
    assert_eq!(problems(romance(true)), Vec::<String>::new());
    let mut high = romance(true);
    high.gauges[0].start = 101;
    assert_eq!(problems(high).len(), 1);
    assert_eq!(problems(Rules { play: Some(Play { tell: Some(" ".into()), ..Default::default() }), ..rules() }).len(), 1);
}
#[test]
fn a_gauge_with_a_max_rises_and_falls_and_rest_does_not_fill_it() {
    let turn = |by| Tally { shifts: vec![count("fondness", by), count("fame", 5)], rest: Rest::Full, whys: vec![Label { name: "fondness".into(), text: "Sharing the last umbrella".into() }], ..Default::default() };
    let after = |by| now(&free(romance(true), vec![t("I wait", j(), tally(turn(by)))])).gauges[0].now;
    assert_eq!((after(3), after(-4), after(-50), after(i64::MAX)), (13, 6, 0, 100));
    let g = free(romance(true), vec![t("I wait", j(), tally(turn(3)))]);
    let grown = sheet::grown(g.lang(), &now(&g.until(0)), &now(&g), Some(&turn(3)));
    assert!(grown.len() == 1 && grown[0].contains("Sharing the last umbrella") && grown[0].ends_with("fondness 10 → 13"), "{grown:?}");
    assert!(sheet::diff(g.lang(), &romance(true), &now(&g.until(0)), &now(&g)).is_empty());
    let asked = &notes_schema(letters().lang(), Some(&romance(true)))["properties"]["tally"]["properties"];
    assert!(asked.get("shifts").is_some() && asked.get("spent").is_none());
}
#[tokio::test]
async fn what_the_maker_wrote_reaches_each_step_and_the_fixed_rules_stay() {
    let said = |r: Rules| async move {
        let g = free(r, vec![]);
        let seen = std::sync::Mutex::new(String::new());
        let m = Ask(|c: &Call| { *seen.lock().unwrap() += &c.system; Ok(json!({ "choices": [], "notes": [] }).to_string()) });
        let _ = offer(&g, &plain("I look"), &m).await;
        let _ = storyajar::memory::jot(&g, &plain("I look"), &m).await;
        (act_rules(&g, &replay(&g), None), seen.into_inner().unwrap())
    };
    let (told, counted) = said(romance(true)).await;
    assert!(told.contains("end on a look") && told.contains("Never write words, thoughts"));
    assert!(counted.contains("one teases") && !counted.contains("head-on") && counted.contains("costs 10 fondness"));
    let (told, counted) = said(hero()).await;
    assert!(!told.contains("How stories are told in this world") && counted.contains("head-on") && !counted.contains("shifts"));
}
#[test]
fn events_that_wait_only_come_when_the_player_goes_to_them() {
    let world = |wait| { let g = plotted(vec![plain("ok"); 12]); let rules = Rules { play: Some(Play { events_wait: wait, ..Default::default() }), ..rules() }; on(World { rules: Some(rules), ..g.world }, g.turns) };
    let event = |wait, chosen: Option<&str>| checked(&world(wait), Judgement { event: chosen.map(Into::into), ..j() }).event;
    assert_eq!((event(false, None), event(true, None), event(true, Some("fire"))), (Some("fire".into()), None, Some("fire".into())));
    let g = world(true);
    let s = replay(&g);
    assert!(brief(&g, &s, &step(&g, &s, &j()), &j(), None, false).contains("stand still and wait"));
}

#[test]
fn an_act_ends_only_when_everything_it_waits_for_has_happened() {
    let with = |turns| { let mut g = plotted(turns); g.world.acts[0].until = xs(&["The debt is paid", "Someone left town"]); g };
    let says = |ns: &[usize]| Judgement { met: met(ns), ..j() };
    assert!(checked(&with(vec![plain("ok"); 6]), says(&[1, 2])).finished);
    let half = checked(&with(vec![plain("ok"); 6]), Judgement { finished: true, ..says(&[1, 1, 7]) });
    assert!(!half.finished && half.met.iter().all(|m| m.n == 1)); // the model may not end an act by saying so
    let g = with([vec![plain("ok"); 2], vec![judged("I pay", says(&[1]))], vec![plain("ok"); 3]].concat());
    assert_eq!(replay(&g).met, vec![1]);
    assert!(checked(&g, says(&[2])).finished); // the first stayed true
    assert!(checked(&g, Judgement { met: vec![Met { n: 2, proof: " ".into() }], ..j() }).met.is_empty());
    let one: Act = serde_json::from_value(json!({ "id": "a", "title": "A", "text": "A", "until": "It is over" })).unwrap();
    assert_eq!(one.until, xs(&["It is over"]));
    let mut g = plotted(vec![]);
    g.world.acts[0].until.clear();
    assert!(g.world.problems().iter().any(|x| x.contains("never ends")));
}
#[test]
fn events_an_act_never_got_to_can_still_happen_later() {
    let end = judged("I leave town", Judgement { met: met(&[1]), finished: true, ..j() });
    let mut g = plotted([vec![plain("ok"); 5], vec![end]].concat());
    g.world.events.insert(0, Event { act: Some("one".into()), ..event("debt", None) });
    let ids = |g: &Game| beats(g, &replay(g)).into_iter().map(|b| b.id).collect::<Vec<_>>();
    assert_eq!(ids(&g), xs(&["guest", "debt"])); // what belongs here comes first, and an old emergency stays in its act
}
fn over(after: usize) -> Game {
    let end = |t| judged(t, Judgement { met: met(&[1]), finished: true, ..j() });
    plotted([vec![plain("ok"); 5], vec![end("one ends")], vec![plain("ok"); 5], vec![end("two ends")], vec![plain("ok"); after]].concat())
}
#[tokio::test]
async fn going_on_after_the_ending_opens_a_new_act() {
    let m = Ask(|c: &Call| Ok(if c.system.contains("author of an adventure") {
        assert!(!format!("{}{}", c.system, c.prompt).contains(&letters().facts[0].text)); // the narrator reads what it makes
        json!({ "title": "A debt", "text": "Someone wants it back", "until": ["It is paid"] })
    } else if c.system.contains("You are the clerk") { json!({ "notes": [], "tally": null }) }
    else if c.system.contains("three things they could do next") { json!({ "choices": [] }) }
    else { json!({ "disclosed": [], "raised": [], "left": [], "slips": [] }) }.to_string()));
    let made = async |g: &Game| review(&g.until(g.turns.len() - 1), g.turns.last().unwrap(), &m).await.unwrap().act;
    assert!(made(&over(0)).await.is_some()); // right behind the last act, with no empty turns between
    let mut g = over(3); // a story from before that rule, already past its last act
    let told = |g: &Game| { let s = replay(g); brief(g, &s, &step(g, &s, &j()), &j(), None, false) };
    let quit = plotted(vec![plain("ok"), judged("Let's end the story here", Judgement { exit: true, ..j() })]);
    assert!(told(&quit).contains("days after the larger story") && !told(&quit).contains("About one")); // stopping midway is an ending too
    let back = plotted([quit.turns, vec![plain("ok")]].concat());
    assert!(told(&back).contains("About one")); // and going on picks the story up again
    let act = made(&g).await.expect("no new act");
    let mut last = g.clone();
    last.world = ending(last.world);
    assert_eq!(made(&last).await, None);
    g.turns.last_mut().unwrap().review = Some(Review { act: Some(act), ..Default::default() });
    let s = replay(&g);
    assert_eq!((g.act(&s).map(|a| a.title.as_str()), s.act_turns, g.over(&s)), (Some("A debt"), 0, false));
    let next = step(&g, &s, &j());
    assert!(brief(&g, &s, &next, &j(), None, false).contains("A new act opens"));
    g.turns.push(plain("ok"));
    let states: Vec<State> = (0..=g.turns.len()).map(|n| replay(&g.until(n))).collect();
    let opened: Vec<usize> = (0..g.turns.len()).filter(|&i| g.opens(&states[i], &states[i + 1]).is_some()).collect();
    assert_eq!(opened, vec![5, 15]);
    assert!(g.act(&replay(&g.until(14))).is_none()); // rewinding takes the new act away again
    g.turns.extend(vec![plain("ok"); 4]);
    assert!(checked(&g, Judgement { met: met(&[1]), ..j() }).finished);
}
fn ending(w: World) -> World { World { rules: Some(Rules { play: Some(Play { ends: true, ..Default::default() }), ..rules() }), ..w } }
/// The instructions for the last turn, as the narrator got them.
fn told_last(g: &Game) -> String {
    let (before, j) = (g.until(g.turns.len() - 1), &g.turns.last().unwrap().judgement);
    let s = replay(&before);
    brief(&before, &s, &step(&before, &s, j), j, None, false)
}
#[test]
fn the_last_act_is_only_a_knot_unless_the_world_ends_there() {
    for after in [0, 1, 4] {
        let g = over(after);
        let told = told_last(&g);
        assert!(told.contains("the story has not ended"), "{after}: {told}");
        assert!(!told.contains("end on one quiet scene") && !told.contains("days after the larger story"), "{after}: {told}");
        assert!(!g.over(&replay(&g)));
    }
    let last = |after| { let g = over(after); on(ending(g.world), g.turns) };
    assert!(told_last(&last(0)).contains("end on one quiet scene") && told_last(&last(1)).contains("days after the larger story"));
    assert!(last(0).over(&replay(&last(0))) && !last(0).over(&replay(&last(0).until(11))));
}
#[test]
fn an_act_made_right_behind_the_last_one_opens_once_and_not_on_the_way_out() {
    let mut g = over(0);
    let act = Act { id: "more-3".into(), title: "A debt".into(), text: "Someone wants it back".into(), until: xs(&["It is paid"]), day: None, fit: false };
    g.turns.last_mut().unwrap().review = Some(Review { act: Some(act), ..Default::default() });
    let opened = |turns: Vec<Turn>| {
        let g = on(g.world.clone(), [g.turns.clone(), turns].concat());
        let states: Vec<State> = (0..=g.turns.len()).map(|n| replay(&g.until(n))).collect();
        (0..g.turns.len()).filter(|&i| g.opens(&states[i], &states[i + 1]).is_some()).collect::<Vec<_>>()
    };
    assert_eq!(opened(vec![plain("ok"), plain("ok")]), vec![5, 12]);
    let quit = judged("Let's end the story here", Judgement { exit: true, ..j() });
    assert!(told_last(&on(g.world.clone(), [g.turns.clone(), vec![quit.clone()]].concat())).contains("This is the end of the story"));
    assert_eq!(opened(vec![quit, plain("I come back"), plain("ok")]), vec![5, 13]);
}
#[test]
fn an_act_that_drags_on_brings_a_chance_to_settle_it() {
    let long = |n: usize| { let g = plotted(vec![plain("ok"); n]); let s = replay(&g); brief(&g, &s, &step(&g, &s, &j()), &j(), None, false).contains("gone unsettled for a long time") };
    assert_eq!((long(38), long(39), long(40), long(49)), (false, true, false, true));
}
#[test]
fn a_bond_stays_when_only_the_mood_changes() {
    let tie = |text: &str, bond: &str| plain_with(Tally { ties: vec![Tie { who: "Mara".into(), text: text.into(), bond: bond.into(), ..Default::default() }], ..Default::default() });
    let now = |turns| replay(&free(rich(), turns)).sheet.unwrap().ties.pop().unwrap().full();
    assert_eq!(now(vec![tie("nervous", "lovers"), tie("angry", "")]), "lovers; angry");
    assert_eq!(now(vec![tie("nervous", "lovers"), tie("cold", "strangers")]), "strangers; cold");
    let old: Tie = serde_json::from_value(json!({ "who": "Mara", "text": "wary" })).unwrap();
    assert_eq!(old.full(), "wary");
}
#[test]
fn a_name_learned_later_takes_over_the_entry_but_two_people_are_never_made_one() {
    let seen = |xs: &[(&str, &str, &str)]| plain_with(Tally { ties: xs.iter().map(|(who, was, bond)| Tie { who: (*who).into(), was: (*was).into(), text: "curious".into(), bond: (*bond).into() }).collect(), ..Default::default() });
    let now = |turns| replay(&free(rich(), turns)).sheet.unwrap().ties.into_iter().map(|t| (t.who, t.bond)).collect::<Vec<_>>();
    let met = || seen(&[("the fishmonger", "", "a regular"), ("the guard", "", "")]);
    let is = |xs: &[(&str, &str)]| xs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
    assert_eq!(now(vec![met(), seen(&[("Pell", "the fishmonger", "")])]), is(&[("the guard", ""), ("Pell", "a regular")]));
    let both = is(&[("the fishmonger", "a regular"), ("the guard", ""), ("Pell", "")]);
    assert_eq!(now(vec![met(), seen(&[("Pell", "fishmonger", "")])]), both); // not the name on the sheet
    assert_eq!(now(vec![met(), seen(&[("Pell", "", "")]), seen(&[("Pell", "the fishmonger", "")])]), both); // two people by now
    assert_eq!(now(vec![met(), seen(&[("Pell", "the fishmonger", ""), ("the fishmonger", "", "")])]).len(), 3); // both were there
    assert_eq!(now(vec![met(), seen(&[("Pell", "the fishmonger", ""), ("Moss", "the fishmonger", "")])]).len(), 4); // which of them?
    for (x, y) in [("the fishmonger", "the guard"), ("the guard", "the fishmonger")] { assert_eq!(now(vec![met(), seen(&[("Pell", x, ""), ("Pell", y, "")])]), both); } // one name, two people
    assert_eq!(now(vec![seen(&[("Moonsun", "", "a friend")]), seen(&[("the postmaster", "Moonsun", "")])]).len(), 2); // a character keeps the name the story gave them
}
fn plain_with(x: Tally) -> Turn { t("ok", j(), tally(x)) }
#[tokio::test]
async fn someone_without_a_bond_is_asked_about_once_they_show_up() {
    let see = |who: &str, bond: &str| t("ok", j(), tally(Tally { ties: vec![Tie { who: who.into(), text: "wary".into(), bond: bond.into(), ..Default::default() }], ..Default::default() }));
    let g = free(rich(), vec![see("Mara", ""), see("Rosa", "sister"), see("Otto", "")]);
    let seen = std::sync::Mutex::new(String::new());
    let m = Ask(|c: &Call| { *seen.lock().unwrap() += &c.prompt; Ok(json!({ "notes": [], "tally": null }).to_string()) });
    let _ = storyajar::memory::jot(&g, &plain("I wave at Mara and Rosa"), &m).await;
    assert!(seen.lock().unwrap().contains("not written down yet: Mara. "));
}
#[tokio::test]
async fn an_old_bond_in_the_ledger_is_there_when_bonds_are_written() {
    let old = t("ok", j(), Review { notes: vec![note(NoteKind::Bond, "Mara and the player became lovers", 0), note(NoteKind::Bond, "Otto swore loyalty", 0)], ..tally(Tally { ties: vec![Tie { who: "Mara".into(), text: "wary".into(), bond: "colleague".into(), ..Default::default() }], ..Default::default() }) });
    let g = free(rich(), [vec![old], vec![plain("ok"); 6]].concat());
    let seen = std::sync::Mutex::new(String::new());
    let m = Ask(|c: &Call| { *seen.lock().unwrap() += &c.prompt; Ok(json!({ "notes": [], "tally": null }).to_string()) });
    let _ = storyajar::memory::jot(&g, &plain("I wave at Mara"), &m).await;
    let seen = seen.lock().unwrap();
    assert!(seen.contains("- Mara and the player became lovers") && !seen.contains("Otto"));
}

#[test]
fn a_notice_stands_after_the_paragraph_it_happened_in_and_says_what_the_code_counted() {
    let story = Turn { lines: vec![line("moonsun", "One.\n\nTwo."), Line { speaker: None, text: "A clue".into(), fact: Some("two-days-early".into()) }, line("moonsun", "Three.")], ..t("I buy it", j(), Review::default()) };
    let told = |x: Tally| { let g = free(rules(), vec![Turn { review: Some(tally(x)), ..story.clone() }]); let l = replay(&Game { turns: vec![], ..g.clone() }); notice::notices(&g, &l, &replay(&g), &g.turns[0]) };
    let at = |name: &str, after| Spot { name: name.into(), after };
    let all = told(Tally { coins: vec![count("silver", -1), count("cinder", 30)], items: vec![count("bread", 2)], goals: xs(&["eat"]), spots: vec![at("silver", 1), at("Cinder", 2), at("bread", 3), at("eat", 9)], ..Default::default() });
    let short: Vec<_> = all.iter().map(|n| (n.kind, n.line, n.after)).collect();
    assert_eq!(short, [("money", Some(0), Some(1)), ("item", Some(2), Some(0)), ("goal", None, None)]); // the last payment, past the clue, and a paragraph that isn't there
    assert!(all[1].text.contains("bread"));
    let rolled = Turn { judgement: Judgement { ruling: Some(Ruling { stat: "might".into(), difficulty: Difficulty::Hard, chance: 40, roll: 90, tier: Tier::Fail, hurt: 0 }), ..j() }, review: Some(tally(Tally { spots: vec![at("Roll might, hard · failure", 2)], ..Default::default() })), ..story.clone() };
    let g = free(rules(), vec![rolled]);
    let n = &notice::notices(&g, &replay(&Game { turns: vec![], ..g.clone() }), &replay(&g), &g.turns[0])[0];
    assert_eq!((n.kind, n.text.as_str(), n.after), ("ruling", "might, hard · failure", Some(1)));
    assert!(told(Tally { coins: vec![count("silver", -3)], spots: vec![at("silver", 1)], ..Default::default() }).is_empty()); // the player can't pay, so nothing was paid
}
#[test]
fn a_hero_with_a_tiny_body_gets_up_again_too() {
    let r = Rules { body: 4, ..rules() };
    let mut s = Sheet { body: 0, ..sheet::fresh(&r, "") };
    sheet::apply(letters().lang(), &r, &mut s, Some(&Tally::default()), &[]);
    assert_eq!(s.body, 1);
}
#[test]
fn what_the_hero_starts_with_is_the_same_thing_later_however_long_its_name() {
    let (art, thing) = ("sword ".repeat(20).trim().to_string(), "lamp ".repeat(40).trim().to_string());
    let r = Rules { skills: Some("ranks".into()), known: vec![Label { name: art.clone(), text: "low".into() }], items: vec![thing.clone()], ..rules() };
    let mut s = sheet::fresh(&r, "");
    sheet::apply(letters().lang(), &r, &mut s, Some(&Tally { skills: vec![Label { name: art.clone(), text: "high".into() }], items: vec![count(&thing, -1)], ..Default::default() }), &[]);
    assert_eq!((s.skills, s.items), (vec![Label { name: art, text: "high".into() }], vec![]));
}
#[test]
fn a_goal_that_was_given_up_is_not_called_done() {
    let g = |won: &[&str]| free(rules(), vec![t("I take it", j(), tally(Tally { goals: xs(&["carry the crates"]), ..Default::default() })), t("Enough", j(), tally(Tally { done: xs(&["carry the crates"]), won: xs(won), ..Default::default() }))]);
    let kind = |g: Game| { let before = replay(&Game { turns: g.turns[..1].to_vec(), ..g.clone() }); notice::notices(&g, &before, &replay(&g), &g.turns[1])[0].kind };
    assert_eq!((kind(g(&["carry the crates"])), kind(g(&[]))), ("done", "ended"));
}
#[test]
fn a_world_without_rules_has_no_notices_and_a_world_can_name_its_own() {
    let g = game(vec![plain("Hi")]);
    assert!(notice::notices(&g, &replay(&game(vec![])), &replay(&g), &g.turns[0]).is_empty());
    let named = |k: &str| { let mut r = rules(); r.play = Some(Play { labels: [(k.to_string(), "Quest".to_string())].into(), ..Default::default() }); free(r, vec![t("I take it", j(), tally(Tally { goals: xs(&["eat"]), ..Default::default() }))]) };
    let g = named("goal");
    assert_eq!(notice::notices(&g, &replay(&Game { turns: vec![], ..g.clone() }), &replay(&g), &g.turns[0])[0].label, "Quest");
    assert!(g.world.problems().is_empty() && !named("gaol").world.problems().is_empty());
    let mut g = named("ruling");
    g.turns[0].judgement.ruling = Some(Ruling { stat: "might".into(), difficulty: Difficulty::Hard, chance: 40, roll: 90, tier: Tier::Fail, hurt: 0 });
    assert_eq!(notice::notices(&g, &replay(&Game { turns: vec![], ..g.clone() }), &replay(&g), &g.turns[0])[0].label, "Quest");
}
#[tokio::test]
async fn what_a_place_looks_like_is_shown_on_arrival_and_the_judge_never_gets_it() {
    let world = |r| { let mut w = World { rules: r, ..letters() }; for p in &mut w.places { p.sight = Some("Sorting shelves to the ceiling.".into()); } w };
    let (seen, judge) = (std::sync::Mutex::new(String::new()), std::sync::Mutex::new(String::new()));
    let here = letters().places[0].id.clone(); let there = letters().places[1].id.clone();
    let been = |p: &str| vec![judged("I walk in", Judgement { place: p.into(), ..j() }), plain("I go back")];
    for (place, new, turns) in [(there.clone(), true, vec![]), (here, false, vec![]), (there.clone(), false, been(&there))] {
        let g = on(world(Some(rules())), turns);
        let place = &place;
        let m = Ask(|c: &Call| Ok(if c.schema.is_some() { *judge.lock().unwrap() += &format!("{}{}", c.system, c.prompt); json!(Judgement { place: place.clone(), ..j() }).to_string() } else { *seen.lock().unwrap() = format!("{}{}", c.system, c.prompt); "Fine.".into() }));
        say(&g, "I walk in", &m).await;
        let s = seen.lock().unwrap();
        assert!(s.contains("Sorting shelves"));
        assert_eq!((s.contains("What one sees on walking in here"), s.lines().last().unwrap().contains("comes to")), (new, new), "{place}");
    }
    assert!(!judge.lock().unwrap().contains("Sorting shelves"));
}
#[tokio::test]
async fn eval_fails_when_answers_keep_ending_as_a_menu_of_jobs() {
    let graded = |menus: usize| {
        let m = Ask(move |c: &Call| Ok(if c.system.contains("You mark a story chat record") {
            json!({ "marks": (1..=5).map(|n| json!({ "n": n, "what": "", "news": false, "event": false, "clash": false, "chore": false, "moved": false, "menu": n <= menus })).collect::<Vec<_>>() }).to_string()
        } else if c.system.contains("You are the judge") { json!(j()).to_string() } else if c.schema.is_some() { json!(Review::default()).to_string() } else { "Done.".into() }));
        async move { storyajar::eval::run_all(std::path::Path::new("nowhere"), &free(rules(), vec![]).world, std::sync::Arc::new(m), BUDGET, 1, Some("another list"), false).await.unwrap() }
    };
    assert!(graded(2).await);
    assert!(!graded(3).await);
}
#[tokio::test]
async fn offer_shows_recent_choices_so_it_does_not_repeat_them() {
    let prev = t("I check the hall", j(), Review { choices: xs(&["(Sell the silver cup) Buy this cup."]), ..Default::default() });
    let g = free(rules(), vec![prev]);
    let seen = std::sync::Mutex::new(String::new());
    let m = Ask(|c: &Call| { *seen.lock().unwrap() = c.prompt.clone(); Ok(json!({ "choices": [{ "act": "Open the sealed door", "say": null }] }).to_string()) });
    let out = offer(&g, &plain("I look at the gate"), &m).await.unwrap();
    assert_eq!(out, ["(Open the sealed door)"]);
    assert!(seen.lock().unwrap().contains("(Sell the silver cup) Buy this cup."));
}
