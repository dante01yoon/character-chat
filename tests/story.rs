//! The rules of a story and the flow of one turn.
mod common;
use storyajar::{memory::*, model::*, schema::*, server::epilogue, store, story::*, turn::*};
use common::*;
use serde_json::json;

const SHAKES: &str = "asking-stops-them";

#[test]
fn whispers_and_missed_turns_never_reach_other_characters() {
    let g = game(vec![judged("The secret is the blue button", Judgement { hearers: xs(&["jay"]), speakers: xs(&["jay"]), ..j() }), plain("Hello")]);
    assert_eq!(visible(&g, &xs(&["moonsun"])).iter().map(|t| t.player.as_str()).collect::<Vec<_>>(), ["Hello"]);
    assert_eq!(visible(&g, &xs(&["jay"])).len(), 2);
    assert_eq!(visible(&g, &xs(&["moonsun", "jay"])).len(), 1);
    assert_eq!(visible(&g, &[]).len(), 2);
}
#[test]
fn a_character_who_left_midway_knows_nothing_said_after() {
    let mut x = t("There", j(), Review { left: vec![Left { who: "moonsun".into(), line: 0 }], disclosed: vec![Disclosed { fact: "blank-page".into(), line: 1 }], ..Default::default() });
    x.lines = vec![line("moonsun", "I'll be off."), line("jay", "It was a blank page, really.")];
    let g = game(vec![x]);
    assert_eq!(visible(&g, &xs(&["moonsun"]))[0].lines.len(), 1);
    assert!(!known(&g, "moonsun").contains(&"blank-page".to_string()));
    assert_eq!(replay(&g).present, ["jay"]);
    assert_eq!(replay(&g).found, ["blank-page"]);
}
#[test]
fn whoever_was_shown_a_fact_knows_it() {
    let g = game(vec![judged("I look", Judgement { present: vec![], hearers: vec![], observed: xs(&["storm"]), ..j() }), judged("Look at this", Judgement { present: xs(&["jay"]), hearers: xs(&["jay"]), presented: xs(&["storm"]), ..j() })]);
    assert!(known(&g, "jay").contains(&"storm".to_string()) && !known(&g, "moonsun").contains(&"storm".to_string()));
}
#[tokio::test]
async fn a_late_arrival_is_not_told_what_was_shown_before() {
    let fact = letters().fact("storm").unwrap().text.clone();
    let g = on(with_events(vec![event("arrives", Some("jay"))]), vec![judged("I look", Judgement { present: xs(&["moonsun"]), hearers: xs(&["moonsun"]), observed: xs(&["storm"]), ..j() }), plain("ok"), plain("ok"), plain("ok"), plain("ok")]);
    let m = fake(Judgement { present: xs(&["moonsun"]), hearers: xs(&["moonsun"]), presented: xs(&["storm"]), event: Some("arrives".into()), ..j() });
    assert_eq!(say(&g, "Look at this", &m).await.judgement.late.as_deref(), Some("jay"));
    assert!(m.order("moonsun").contains(&fact) && !m.order("jay").is_empty() && !m.order("jay").contains(&fact));
}
#[test]
fn facts_not_found_and_objections_not_raised_are_dropped() {
    let c = checked(&game(vec![]), Judgement { presented: xs(&["storm"]), answered: xs(&[SHAKES]), ..j() });
    assert!(c.presented.is_empty() && c.answered.is_empty());
    let g = game(vec![t("I look", Judgement { observed: xs(&["two-days-early"]), ..j() }, Review { raised: xs(&[SHAKES]), ..Default::default() })]);
    assert_eq!(checked(&g, Judgement { answered: xs(&[SHAKES]), ..j() }).answered, [SHAKES]);
    let c = checked(&g, Judgement { answered: xs(&[SHAKES]), hearers: xs(&["jay"]), speakers: xs(&["moonsun", "jay"]), ..j() });
    assert!(c.answered.is_empty());
    assert_eq!(c.speakers, ["jay"]);
    assert!(step(&g, &replay(&g), &checked(&g, Judgement { presented: xs(&["two-days-early"]), hearers: xs(&["jay"]), ..j() })).progress.is_empty());
    let c = checked(&g, Judgement { observed: xs(&["storm", "no-such-thing"]), allowed: xs(&["blank-page"]), place: "moon".into(), ..j() });
    assert!(c.observed.is_empty() && c.allowed.is_empty());
    assert_eq!(c.place, "post-office");
}
#[test]
fn the_same_evidence_moves_one_step_and_a_turn_moves_one_step() {
    let see = judged("I look", Judgement { observed: xs(&["two-days-early"]), ..j() });
    let show = judged("Look at this", Judgement { presented: xs(&["two-days-early"]), ..j() });
    let at = |turns: Vec<Turn>| passed(&replay(&game(turns)), SHAKES);
    assert_eq!(at(vec![see.clone()]), 0);
    assert_eq!(at(vec![see.clone(), show.clone()]), 1);
    assert_eq!(at(vec![see.clone(), show.clone(), show.clone(), show]), 1);
    assert_eq!(at(vec![see, judged("Both at once", Judgement { presented: xs(&["two-days-early"]), answered: xs(&[SHAKES]), ..j() })]), 1);
}
#[test]
fn two_beliefs_never_fall_in_one_turn() {
    let mut w = letters();
    for c in &mut w.characters { c.beliefs[0].objections.truncate(1); }
    let g = on(w, vec![]);
    let s = step(&g, &start(&g), &Judgement { answered: xs(&[SHAKES, "on-the-island"]), ..j() });
    assert_eq!(g.world.characters.iter().filter(|c| is_broken(&s, &c.beliefs[0])).count(), 1);
}
#[test]
fn a_lie_moves_on_only_to_the_next_excuse_and_the_truth_waits_until_exposed() {
    let w = letters();
    let lie = &w.characters[1].lies[0];
    let one = raised("You opened it, didn't you?", "never-opened-one");
    let text = |n: usize| told(&game(vec![one.clone(); n]), &Judgement { pressed: xs(&["never-opened-one"]), speakers: xs(&["jay"]), ..j() }, "jay");
    assert!(text(0).contains(&lie.says));
    assert!(text(1).contains(&lie.covers[0]));
    assert!(text(2).contains(&format!("This time you say: {}", lie.covers[1])));
    assert!(text(4).contains("You have nothing more to offer"));
    assert!(!text(1).contains(&lie.truth) && !text(1).contains("not a single word on it"));
    let open = judged("I open the bag", Judgement { observed: xs(&["opened-envelope"]), place: "back-room".into(), ..j() });
    assert!(told(&game(vec![open]), &j(), "jay").contains(&lie.truth));
}
#[test]
fn a_raised_objection_is_not_repeated_and_an_answer_moves_to_the_next() {
    let w = letters();
    let b = &w.characters[0].beliefs[0];
    let asked = vec![raised("Why?", &b.id)];
    let press = Judgement { pressed: vec![b.id.clone()], ..j() };
    assert!(told(&game(vec![]), &press, "moonsun").contains(&format!("in your own words: {}", b.objections[0])));
    assert!(told(&game(asked.clone()), &press, "moonsun").contains("Don't repeat the same sentence"));
    assert!(told(&game(asked), &Judgement { answered: vec![b.id.clone()], ..j() }, "moonsun").contains(&format!("in your own words: {}", b.objections[1])));
}
#[test]
fn a_fact_seen_side_by_side_is_known_at_once() {
    assert!(told(&game(vec![]), &Judgement { observed: xs(&["two-days-early"]), ..j() }, "moonsun").contains("the letters stopped two days before"));
}
#[test]
fn nobody_asks_back_about_words_they_did_not_hear() {
    let g = game(vec![judged("I never trusted you", Judgement { hearers: xs(&["jay"]), ..j() })]);
    let now = Judgement { tension: Some(Tension { earlier: "I never trusted you".into(), now: "I trust you".into() }), ..j() };
    assert!(!told(&g, &now, "moonsun").contains("never trusted"));
    assert!(told(&g, &now, "jay").contains("never trusted"));
}
#[test]
fn a_rewound_state_equals_the_state_back_then_and_survives_saving() {
    let turns = vec![
        t("1", Judgement { observed: xs(&["two-days-early"]), ..j() }, Review { raised: xs(&[SHAKES]), ..Default::default() }),
        judged("2", Judgement { presented: xs(&["two-days-early"]), ..j() }),
        judged("3", Judgement { place: "pier".into(), present: vec![], hearers: vec![], observed: xs(&["storm"]), speakers: vec![], ..j() }),
    ];
    let g = game(turns.clone());
    let text = store::write(&g).unwrap();
    let again = store::read(&text).unwrap();
    assert_eq!(replay(&again.until(2)), replay(&game(turns[..2].to_vec())));
    assert_eq!(replay(&again), replay(&g));
    assert_eq!(store::read(&(text + "{\"kind\":\"turn\",\"tu")).unwrap().turns.len(), 3); // a line cut off by a crash
    assert!(store::read("broken\n").is_err());
}
#[test]
fn a_turn_keeps_what_was_read_afresh_apart_from_the_cache_and_older_files_still_open() {
    let mut turn = plain("1");
    turn.tokens = Tokens { total: 100, write: 30, read: 60 };
    let new = store::write(&game(vec![turn.clone()])).unwrap();
    assert_eq!(store::read(&new).unwrap().turns[0].tokens, turn.tokens);
    let old = new.replace("\"tokens\":100,\"cacheWrite\":30,\"cacheRead\":60", "\"tokens\":100");
    assert_ne!(old, new);
    assert_eq!(store::read(&old).unwrap().turns[0].tokens, 100.into());
}
#[test]
fn over_budget_the_recent_text_the_ledger_and_the_related_old_turns_stay() {
    let seen: Vec<Seen> = (0..100).map(|i| Seen { n: i + 1, player: if i == 9 { format!("My umbrella handle is a duck {}", "b".repeat(70)) } else { "a".repeat(80) }, place: "post-office".into(), lines: vec![], notes: if i == 3 { vec![note(NoteKind::Promise, "They come when the first snow falls", -1)] } else { vec![] } }).collect();
    let kept = pack(&seen, 2000, &Recall { turns: vec![20], words: xs(&["duck umbrella"]) });
    let ns: Vec<i64> = kept.linked.iter().chain(&kept.turns).map(|t| t.n).collect();
    assert_eq!(kept.ledger.iter().map(|x| x.0).collect::<Vec<_>>(), [4]);
    assert!([10, 20, 100].iter().all(|n| ns.contains(n)) && !ns.contains(&50) && ns.len() * 100 <= 2000);
    let all = pack(&seen, 1_000_000, &Recall::default());
    assert!(all.turns == seen && all.ledger.is_empty());
    let of = |first: NoteKind, rest: NoteKind| seen.iter().map(|t| Seen { notes: vec![note(if t.n == 1 { first } else { rest }, &"c".repeat(40), -1)], ..t.clone() }).collect::<Vec<_>>();
    assert_eq!(pack(&of(NoteKind::Person, NoteKind::Promise), 2000, &Recall::default()).ledger[0].0, 1); // who the player is doesn't lose its place to promises
    assert_eq!(pack(&of(NoteKind::Promise, NoteKind::Event), 2000, &Recall::default()).ledger[0].0, 1);
}
#[test]
fn the_front_of_the_prompt_stays_the_same_from_turn_to_turn_so_a_model_can_keep_it() {
    let of = |n: usize| game((0..n).map(|i| t(&format!("{i} {}", "a".repeat(80)), j(), Review { notes: vec![note(NoteKind::Thing, &format!("Thing {i}"), -1)], ..Default::default() })).collect());
    let ask = |n: usize| { let g = of(n); memory(&g, &visible(&g, &[]), 3000, &Recall { turns: vec![(n % 7) as i64 + 1], words: vec![] }) };
    let (mut same, mut linked, mut before) = (0, 0, ask(1));
    for n in 2..=80 {
        let now = ask(n);
        assert!(now.record.len() == *now.seams.last().unwrap() && now.record.contains(&format!("{} a", n - 1)));
        let kept = &before.record[..*before.seams.last().unwrap()];
        if now.record.starts_with(kept) && now.seams.contains(&kept.len()) { same += 1; }
        linked += usize::from(!now.linked.is_empty());
        before = now;
    }
    assert!(same >= 70 && linked > 40, "{same} {linked}");
}
#[test]
fn what_could_happen_is_not_part_of_the_shape_and_an_event_that_is_not_waiting_is_dropped() {
    let w = with_events(vec![event("fire", None), event("parade", None)]);
    let shape = judgement_schema(&w, &xs(&["moonsun"])).to_string();
    assert!(!shape.contains("fire") && !shape.contains("parade"));
    let g = on(w, vec![plain("1"), plain("2"), plain("3")]);
    let got = |x: &str| checked(&g, Judgement { event: Some(x.into()), stale: xs(&["nonsense"]), ..j() });
    assert_eq!(got("parade").event.as_deref(), Some("parade"));
    assert_ne!(got("made-up").event.as_deref(), Some("made-up"));
    assert!(got("parade").stale.is_empty());
}
#[test]
fn an_event_that_is_not_waiting_does_not_bring_another_one_forward() {
    let mut w = with_events(vec![event("fire", None), event("parade", None)]);
    w.rules = serde_json::from_value(json!({ "startsAt": "21:00", "stats": [], "points": 0, "body": 0, "coins": [], "purse": 0, "items": [], "hero": null })).unwrap();
    let g = on(w, (0..5).map(|i| plain(&i.to_string())).collect());
    let got = |x: Option<&str>| checked(&g, Judgement { event: x.map(Into::into), ..j() }).event;
    assert_eq!((got(None), got(Some("made-up")), got(Some("parade")).as_deref()), (None, None, Some("parade")));
}
#[test]
fn a_ledger_line_goes_only_to_those_who_heard_it() {
    let g = game(vec![
        t("whisper", Judgement { hearers: xs(&["jay"]), ..j() }, Review { notes: vec![note(NoteKind::Secret, "Can't swim", -1)], ..Default::default() }),
        t("everyone together", j(), Review { left: vec![Left { who: "moonsun".into(), line: 0 }], notes: vec![note(NoteKind::Secret, "said before", 0), note(NoteKind::Secret, "said after leaving", 1)], ..Default::default() }),
    ]);
    let of = |who| visible(&g, &xs(&[who])).into_iter().flat_map(|t| t.notes).map(|n| n.text).collect::<Vec<_>>();
    assert_eq!(of("moonsun"), ["said before"]);
    assert_eq!(of("jay"), ["Can't swim", "said before", "said after leaving"]);
}
#[test]
fn events_happen_when_it_is_quiet_and_wait_while_the_player_digs() {
    let still = |n: usize| vec![plain("ok"); n];
    let w = with_events(vec![event("guest", Some("jay")), event("bell", None)]);
    let picks = |g: &Game, x: Judgement| checked(g, x).event;
    let event_is = |x: &str| Judgement { event: Some(x.into()), ..j() };
    let press = Judgement { pressed: xs(&[SHAKES]), ..j() };
    assert_eq!(quiet(&game(vec![])), 1);
    assert_eq!(picks(&game(vec![]), j()), None);
    assert_eq!(picks(&game(still(1)), event_is("belief:asking-stops-them")).as_deref(), Some("belief:asking-stops-them"));
    assert_eq!(picks(&game(still(1)), j()), None); // if the judge picks nothing it waits, but not forever
    assert!(picks(&game(still(3)), j()).is_some());
    assert_eq!(picks(&on(w.clone(), still(1)), event_is("bell")).as_deref(), Some("bell"));
    assert_eq!(picks(&on(w.clone(), still(1)), event_is("no-such-thing")), None);
    assert_eq!(picks(&game(still(1)), press.clone()), None);
    assert!(picks(&game(still(3)), press).is_some());
    assert_eq!(quiet(&game(vec![plain("ok"), judged("I look", Judgement { observed: xs(&["two-days-early"]), ..j() })])), 0);
    assert_eq!(quiet(&game(vec![raised("why", SHAKES), raised("why", SHAKES)])), 1);
    let g = on(w, vec![judged("ok", event_is("bell")), plain("ok"), plain("ok")]);
    assert!(!beats(&g, &replay(&g)).iter().any(|b| b.id == "bell"));
}
#[tokio::test]
async fn skipping_closes_the_scene_writes_the_time_and_opens_a_new_one() {
    let g = game(vec![judged("I look", Judgement { observed: xs(&["two-days-early"]), ..j() })]);
    assert_eq!(checked(&g, Judgement { cut: Some("Some day".into()), ..j() }).cut, None);
    let m = saying(Judgement { cut: Some("The next morning".into()), event: Some("belief:asking-stops-them".into()), ..j() }, |p| Ok(if p.contains("Close it in one or two sentences") { "(leaves.)" } else { "You're back." }.into()));
    let turn = say(&g, "See you later", &m).await;
    assert_eq!(turn.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["(leaves.)", "The next morning.", "You're back."]);
    assert_eq!(turn.judgement.speakers, ["moonsun", "moonsun"]);
    let seen = m.seen();
    assert!(seen[0].contains("Don't hold them") && !seen[0].contains("This happens in this answer") && seen[1].contains("This happens in this answer"));
    assert!(check_review(&g, &turn, Review { left: vec![Left { who: "moonsun".into(), line: 0 }], ..Default::default() }).left.is_empty()); // came back within the same answer
}
#[tokio::test]
async fn someone_who_arrives_midway_did_not_hear_what_came_before() {
    let alone = Judgement { hearers: xs(&["moonsun"]), present: xs(&["moonsun"]), ..j() };
    let mut w = with_events(vec![event("arrives", Some("jay"))]);
    w.start.present = xs(&["moonsun"]);
    let g = on(w, vec![judged("ok", alone.clone())]);
    let m = saying(Judgement { event: Some("arrives".into()), ..alone }, |p| Ok(if p.contains("It is Jay's turn") { "Here I am." } else { "Bluebutton, you say?" }.into()));
    let mut turn = say(&g, "The password is bluebutton", &m).await;
    assert_eq!((turn.judgement.late.as_deref(), &turn.judgement.speakers), (Some("jay"), &xs(&["moonsun", "jay"])));
    assert!(!m.seen()[1].contains("bluebutton"));
    turn.review = Some(Review { notes: vec![note(NoteKind::Secret, "password", -1)], ..Default::default() });
    let g = after(&g, turn);
    let jae = visible(&g, &xs(&["jay"]));
    assert!(!format!("{jae:?}").contains("bluebutton") && jae.iter().all(|t| t.notes.is_empty()));
    assert_eq!(visible(&g, &xs(&["moonsun"])).last().unwrap().lines.len(), 2);
    assert_eq!(replay(&g).present, ["moonsun", "jay"]);
}
#[test]
fn playing_a_character_starts_with_their_knowledge_and_the_model_leaves_them_alone() {
    let w = stage(&letters(), &Setup { as_: Some("jay".into()), ..Default::default() }).unwrap();
    let g = Game { as_: Some("jay".into()), ..on(w, vec![]) };
    assert_eq!(g.world.start.present, ["moonsun"]);
    assert_eq!(start(&g).found, ["opened-envelope", "blank-page"]);
    assert_eq!(check(&g, &start(&g), &Judgement { speakers: xs(&["jay", "moonsun"]), ..j() }, "").speakers, ["moonsun"]);
    assert_eq!(epilogue(&g)["lies"], json!([]));
}
#[test]
fn calling_one_character_leaves_only_them_and_the_new_place_and_the_world_stays_valid() {
    let w = stage(&letters(), &Setup { with: Some(xs(&["moonsun"])), scene: Some("My own kitchen. It is late at night.".into()), ..Default::default() }).unwrap();
    assert_eq!(w.problems(), Vec::<String>::new());
    assert_eq!((w.characters.len(), w.places.len()), (1, 1));
    assert!(w.opening.contains("kitchen"));
    assert_eq!(w.facts.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["moonsuns-letters"]);
    assert!(stage(&letters(), &Setup { as_: Some("moonsun".into()), with: Some(xs(&["moonsun"])), ..Default::default() }).is_err());
    assert!(stage(&letters(), &Setup { with: Some(xs(&["nobody"])), ..Default::default() }).is_err());
}
#[test]
fn a_broken_world_says_why() {
    let mut w = letters();
    w.facts[0].places = xs(&["lighthouse"]);
    w.facts[1].places.clear();
    let why = World::parse(&json!(w).to_string()).unwrap_err().join("\n");
    assert!(why.contains("points to a place \"lighthouse\" that doesn't exist") && why.contains("nobody can ever find it"), "{why}");
    let mut v = json!(letters());
    v["script"] = json!("x");
    assert!(World::parse(&v.to_string()).is_err());
    let mut v = json!(letters());
    v["characters"][1].as_object_mut().unwrap().remove("voice");
    assert!(World::parse(&v.to_string()).unwrap_err()[0].contains("characters[1]"));
}
#[test]
fn name_tags_and_other_peoples_lines_are_cut_off() {
    assert_eq!(trim(&game(vec![]), Some("moonsun"), "Moonsun: (smiles)\nFine.\nJay: Me too!\nPlayer: ok"), "(smiles)\nFine.");
}
#[tokio::test]
async fn no_letter_of_a_whisper_appears_in_anything_sent_to_others() {
    let mut x = judged("The password is bluebutton", Judgement { hearers: xs(&["jay"]), speakers: xs(&["jay"]), ..j() });
    x.lines = vec![line("jay", "Bluebutton, got it.")];
    let g = game(vec![x]);
    for speakers in [xs(&["moonsun"]), vec![]] {
        let m = fake(Judgement { speakers, hearers: xs(&["moonsun"]), tension: Some(Tension { earlier: "bluebutton".into(), now: "".into() }), underlying: "bluebutton".into(), ..j() });
        say(&g, "Hello", &m).await;
        assert!(!m.seen().join("").contains("bluebutton"));
    }
    let m = fake(Judgement { speakers: xs(&["jay"]), ..j() });
    say(&g, "Hello", &m).await;
    assert!(m.seen().join("").contains("bluebutton"));
}
fn who_is(text: &str) -> Review { Review { notes: vec![note(NoteKind::Person, text, -1)], ..Default::default() } }
#[tokio::test]
async fn a_recalled_event_is_put_before_the_one_who_heard_it_and_they_speak_if_nobody_else_does() {
    let g = game(vec![t("Peanuts make my throat swell", Judgement { hearers: xs(&["moonsun"]), ..j() }, who_is("The player's throat swells up from peanuts")), plain("Hello")]);
    let recall = Recall { turns: vec![1], words: vec![] };
    let m = fake(Judgement { speakers: vec![], recall: recall.clone(), ..j() });
    assert_eq!(say(&g, "I take out the peanut brittle", &m).await.lines[0].speaker.as_deref(), Some("moonsun")); // Jay did not hear it
    assert!(m.order("moonsun").contains("The player's throat swells up from peanuts"));
    let m = fake(Judgement { speakers: xs(&["jay"]), recall, ..j() });
    say(&g, "I take out the peanut brittle", &m).await;
    assert!(m.order("jay").contains("peanut brittle") && !m.order("jay").contains("throat"));
}
#[tokio::test]
async fn when_the_ledger_overflows_the_old_lines_are_searched_and_sent() {
    let long = |n: usize| game((0..n).map(|i| t(&"a".repeat(80), j(), who_is(&if i == 0 { "The player's name is Haru".into() } else { format!("A small matter {i} {}", "d".repeat(30)) }))).collect());
    let run = async |g: Game| {
        let (asked, seen) = (std::sync::atomic::AtomicUsize::new(0), std::sync::Mutex::new(String::new()));
        let m = Ask(|c: &Call| Ok(if c.system.contains("the memory of a story") { asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst); json!({ "turns": if c.system.contains("Haru") { vec![1] } else { vec![] } }).to_string() }
            else if c.schema.is_some() { json!(j()).to_string() } else { *seen.lock().unwrap() += &c.prompt; "Fine.".into() }));
        play(&g, "What do you call me?", &m, &|_| {}, 2000, [50, 50], None).await.unwrap();
        (asked.into_inner(), seen.into_inner().unwrap())
    };
    let (asked, seen) = run(long(100)).await;
    assert!(asked > 1 && seen.contains("The player's name is Haru"));
    assert_eq!(run(long(5)).await.0, 0);
}
#[tokio::test]
async fn with_two_scenes_only_the_first_is_played_and_the_rest_is_returned() {
    let m = fake(Judgement { rest: Some("I whisper only to Jay".into()), ..j() });
    let r = try_say(&game(vec![]), "Good morning. I whisper only to Jay. It's a secret.", &m).await.unwrap();
    assert_eq!(r.turn.player, "Good morning.");
    assert!(r.rest.contains("It's a secret") && !m.seen().join("").contains("It's a secret"));
}
#[tokio::test]
async fn an_email_from_outside_the_story_is_dropped() {
    let m = saying(j(), |_| Ok("a@b.co, right?".into()));
    assert!(try_say(&game(vec![]), "What's my email?", &m).await.err().unwrap().to_string().contains("email address"));
    assert!(say(&game(vec![]), "My email is a@b.co", &m).await.lines[0].text.contains("a@b.co")); // an address the player gave is fine
}
#[tokio::test]
async fn if_the_second_speaker_fails_the_first_ones_words_stay() {
    let m = saying(Judgement { speakers: xs(&["moonsun", "jay"]), ..j() }, |p| if p.ends_with("It is Jay's turn.") { anyhow::bail!("cut off") } else { Ok("Fine.".into()) });
    let turn = say(&game(vec![]), "Hello", &m).await;
    assert_eq!((turn.lines.len(), turn.judgement.speakers), (1, xs(&["moonsun"])));
}
#[test]
fn pictures_are_optional_but_a_newly_written_world_must_describe_them() {
    assert!(letters().art.is_none() || letters().problems().is_empty());
    let l = letters().lang();
    let s = world_schema(l, false);
    let has = |v: &serde_json::Value, k: &str| v["required"].as_array().unwrap().contains(&json!(k));
    assert!(has(&s, "art") && has(&s["properties"]["characters"]["items"], "look") && !has(&s, "rules"));
    assert!(has(&world_schema(l, true), "rules"));
    assert_eq!(s["properties"]["about"]["required"], json!(["text", "tags"])); // who made it and what others may do with it is not for a model to say
}
#[test]
fn a_session_remembers_its_world_and_old_sessions_without_it_still_open() {
    let from = |x: Option<&str>| store::read(&store::write(&Game { from: x.map(str::to_string), ..game(vec![]) }).unwrap()).unwrap().from;
    assert_eq!(from(Some("island")).as_deref(), Some("island"));
    assert_eq!(from(None), None);
}
#[tokio::test]
async fn each_job_can_have_its_own_model_and_the_rest_takes_the_others() {
    use std::sync::{Arc, Mutex};
    let used = Arc::new(Mutex::new(Vec::new()));
    let named = |name: &'static str| -> Arc<dyn Model> { let used = used.clone(); Arc::new(Ask(move |c: &Call| { used.lock().unwrap().push(format!("{:?}:{name}", c.role)); Ok(if c.schema.is_some() { json!(j()).to_string() } else { "Fine.".into() }) })) };
    let m = ByRole { own: [(Role::Judge, named("quick"))].into(), rest: named("prose") };
    say(&game(vec![]), "Hello", &m).await;
    assert_eq!(*used.lock().unwrap(), ["Judge:quick", "Act:prose"]);
}
#[tokio::test]
async fn a_late_arrival_gets_no_clue_or_memory_from_before() {
    let w = with_events(vec![event("arrives", Some("jay"))]);
    let fact = w.fact("two-days-early").unwrap().clone();
    let g = on(w, vec![t("Peanuts make my throat swell", j(), who_is("The player's throat swells up from peanuts")), plain("ok"), plain("ok"), plain("ok")]);
    let m = fake(Judgement { place: fact.places[0].clone(), hearers: xs(&["moonsun"]), present: xs(&["moonsun"]), observed: xs(&["two-days-early"]), event: Some("arrives".into()), recall: Recall { turns: vec![1], words: vec![] }, ..j() });
    assert_eq!(say(&g, "I take out the peanut brittle and study the ledger", &m).await.judgement.late.as_deref(), Some("jay"));
    assert!(m.order("moonsun").contains("throat swells up") && m.order("moonsun").contains(&fact.text));
    assert!(!m.order("jay").is_empty() && !m.order("jay").contains("throat swells up") && !m.order("jay").contains(&fact.text));
}
#[tokio::test]
async fn with_no_speaker_the_one_who_heard_it_comes_before_the_last_speaker() {
    let g = game(vec![judged("Secret", Judgement { hearers: xs(&["moonsun"]), ..j() }), judged("ok", Judgement { speakers: xs(&["jay"]), ..j() })]);
    let m = fake(Judgement { speakers: vec![], recall: Recall { turns: vec![1], words: vec![] }, ..j() });
    assert_eq!(say(&g, "About what I told you back then, do you still remember it?", &m).await.judgement.speakers[0], "moonsun");
}
#[tokio::test]
async fn nothing_cuts_into_a_matter_the_player_has_closed() {
    let g = on(with_events(vec![event("bell", None)]), vec![plain("ok"); 3]);
    let end = "All right Moonsun, we'll do it your way. Let's leave it there.";
    let m = fake(Judgement { settled: Some("Let's leave it there".into()), pressed: xs(&[SHAKES]), tension: Some(Tension { earlier: "ok".into(), now: "leave it there".into() }), event: Some("bell".into()), ..j() });
    let turn = say(&g, end, &m).await;
    let x = &turn.judgement;
    assert!(x.settled.as_deref() == Some("Let's leave it there") && x.pressed.is_empty() && x.tension.is_none() && x.event.is_none() && x.speakers.len() == 1);
    let later = fake(j());
    say(&after(&g, turn.clone()), "Shall we eat?", &later).await;
    assert!(later.order("moonsun").contains("- Let's leave it there"));
    // words the player never wrote were made up by the judge, who knows the secrets, so they are dropped
    assert_eq!(say(&g, end, &fake(Judgement { settled: Some("Moonsun is the sender".into()), ..j() })).await.judgement.settled, None);
    let whisper = after(&g, Turn { witnesses: xs(&["moonsun"]), ..turn });
    let jae = fake(Judgement { speakers: xs(&["jay"]), ..j() });
    say(&whisper, "Good morning, Jay. How have you been?", &jae).await;
    assert!(!jae.order("jay").is_empty() && !jae.seen().iter().any(|x| x.ends_with("It is Jay's turn.") && x.contains("Let's leave it there")));
}
#[tokio::test]
async fn someone_seen_off_does_not_come_back_with_an_event_until_met_again() {
    let g = on(with_events(vec![event("comes-back", Some("jay")), event("bell", None)]), vec![plain("ok")]);
    let turn = say(&g, "Goodbye Jay, I'm going to get some sleep", &fake(Judgement { gone: xs(&["jay"]), cut: Some("The next morning".into()), speakers: xs(&["jay"]), event: Some("comes-back".into()), ..j() })).await;
    assert_eq!((turn.judgement.cut.as_deref(), turn.judgement.event.as_deref(), turn.lines.last().unwrap().speaker.as_deref()), (Some("The next morning"), Some("bell"), Some("moonsun")));
    let g = after(&g, turn);
    assert_eq!(replay(&g).present, ["moonsun"]);
    assert!(!beats(&g, &replay(&g)).iter().any(|b| b.who.as_deref() == Some("jay")));
    let met = after(&g, judged("I go and find Jay", Judgement { present: xs(&["jay"]), hearers: xs(&["jay"]), ..j() }));
    assert!(beats(&met, &replay(&met)).iter().any(|b| b.id == "comes-back"));
}
#[tokio::test]
async fn when_the_player_leaves_there_is_a_farewell_and_an_ending_and_nobody_follows() {
    let g = on(with_events(vec![event("jay-comes", Some("jay"))]), vec![plain("ok"); 3]);
    let m = fake(Judgement { exit: true, cut: Some("A while later".into()), event: Some("jay-comes".into()), pressed: xs(&[SHAKES]), ..j() });
    let turn = say(&g, "I'm taking the boat and leaving", &m).await;
    assert_eq!(turn.lines.iter().map(|l| l.speaker.as_deref()).collect::<Vec<_>>(), [Some("moonsun"), None]);
    assert!(turn.judgement.cut.is_none() && turn.judgement.event.is_none() && turn.judgement.pressed.is_empty());
    assert!(m.seen()[1].contains("This is the end of the story") && !m.seen()[1].contains(&g.world.characters[1].lies[0].truth));
    let g = after(&g, turn);
    assert!(replay(&g).out && replay(&g).present.is_empty());
    let home = fake(Judgement { present: vec![], hearers: vec![], speakers: vec![], exit: true, ..j() });
    let next = say(&g, "I get home and make tea", &home).await.judgement;
    assert!(!next.exit && next.event.is_none() && next.late.is_none() && home.seen()[0].contains("has left the stage"));
    assert!(!replay(&after(&g, plain("I go back to the island"))).out);
}
#[tokio::test]
async fn an_action_shows_its_result_first_and_characters_react_after() {
    let m = fake(Judgement { action: true, ..j() });
    let turn = say(&game(vec![plain("ok")]), "(I climb up and clear the snow off the roof)", &m).await;
    assert_eq!(turn.lines[..2].iter().map(|l| l.speaker.as_deref()).collect::<Vec<_>>(), [None, Some("moonsun")]);
    assert!(m.seen()[0].contains("how what the player just did turned out"));
}
#[tokio::test]
async fn choices_come_from_a_call_that_knows_no_secrets_and_are_empty_when_nothing_is_at_stake() {
    let seen = std::sync::Mutex::new(String::new());
    let ask = |fork: bool| { let seen = &seen; Ask(move |c: &Call| { *seen.lock().unwrap() += &format!("{}{}", c.system, c.prompt); Ok(json!({ "fork": fork, "choices": ["(I open the door)", "I open the door", " I put out the light ", "I hide", "A fourth"] }).to_string()) }) };
    let x = plain("I listen closely");
    let g = game(vec![]);
    assert_eq!(offer(&g, &x, &ask(true)).await.unwrap(), ["I open the door", "I put out the light", "I hide"]);
    assert!(offer(&g, &x, &ask(false)).await.unwrap().is_empty());
    for secret in g.world.facts.iter().map(|f| &f.text).chain(g.world.characters.iter().flat_map(|c| c.lies.iter().map(|l| &l.truth).chain(c.beliefs.iter().map(|b| &b.text)))) { assert!(!seen.lock().unwrap().contains(secret)); }
    let had = game(vec![t("ok", j(), Review { choices: xs(&["I sit down"]), ..Default::default() })]);
    assert!(offer(&had, &x, &ask(true)).await.unwrap().is_empty()); // not twice in a row
    assert_eq!(offer(&had, &judged("I sleep", Judgement { cut: Some("A while later".into()), ..j() }), &ask(true)).await.unwrap().len(), 3);
    assert!(offer(&g, &judged("I leave", Judgement { exit: true, ..j() }), &ask(true)).await.unwrap().is_empty());
}
#[tokio::test]
async fn only_those_who_were_there_know_the_opening_scene() {
    let mut w = letters();
    w.opening = "Taxes are cut in half, Jay shouts.".into();
    w.start.present = xs(&["jay"]);
    let g = on(w, vec![]);
    let m = fake(Judgement { speakers: xs(&["moonsun", "jay"]), ..j() });
    say(&g, "Taxes cut in half, is that really true?", &m).await;
    let of = |who: &str| m.seen().into_iter().find(|x| x.ends_with(&format!("It is {}'s turn.", name(who)))).unwrap();
    assert!(of("jay").contains("Taxes are cut in half") && !of("moonsun").contains("Taxes are cut in half"));
}
