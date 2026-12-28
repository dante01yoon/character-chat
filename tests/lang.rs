//! The languages stay in step, and sessions saved before the ids became English still open.
use std::collections::{BTreeMap, BTreeSet};

use storyajar::{eval::repeated, lang::*, memory::find, schema::*, store::edition, story::Seen};
use regex::Regex;
use serde_json::json;

fn lang(id: &str) -> &'static Lang { LANGS.iter().find(|l| l.id == id).unwrap() }
fn src() -> String { std::fs::read_dir("src").unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "rs")).map(|p| std::fs::read_to_string(p).unwrap()).collect() }

#[test]
fn every_language_has_the_same_keys_and_the_same_blanks() {
    let blank = Regex::new(r"\{([a-z_]+)\}").unwrap();
    let of = |l: &Lang| -> BTreeMap<String, BTreeSet<String>> { l.keys().into_iter().map(|(k, v)| (k, blank.captures_iter(&v).map(|c| c[1].to_string()).collect())).collect() };
    let first = of(&LANGS[0]);
    for l in LANGS.iter() {
        for (k, v) in of(l) { assert_eq!(first.get(&k), Some(&v), "{} {k}", l.id); }
        assert_eq!(of(l).len(), first.len(), "{}", l.id);
        for k in ["difficulty", "kind", "rest", "day"] { assert_eq!(l.list(k).len(), LANGS[0].list(k).len(), "{} {k}", l.id); }
    }
}
#[test]
fn every_name_in_the_lists_is_one_the_code_can_read() {
    for l in LANGS.iter() {
        for x in l.list("difficulty") { serde_json::from_value::<Difficulty>(json!(x)).unwrap(); }
        for x in l.list("kind") { serde_json::from_value::<NoteKind>(json!(x)).unwrap(); }
        for x in l.list("rest") { serde_json::from_value::<Rest>(json!(x)).unwrap(); }
    }
}
#[test]
fn every_key_the_code_uses_exists_and_no_key_is_left_over() {
    let src = src();
    let keys: BTreeSet<String> = LANGS[0].keys().into_iter().map(|(k, _)| k).collect();
    for c in Regex::new(r#"\.(?:say|word|list)\("([a-z_]+)""#).unwrap().captures_iter(&src) { assert!(keys.contains(&c[1]), "{}", &c[1]); }
    for k in keys.iter().map(|k| k.trim_end_matches(".md")) { assert!(src.contains(&format!("\"{k}\"")), "nothing uses {k}"); }
}
#[test]
fn a_korean_world_is_written_with_korean_descriptions_only() {
    fn walk(v: &serde_json::Value, bad: &mut Vec<String>) {
        if let Some(d) = v.get("description").and_then(|d| d.as_str()) && Lang::of(d).id != "ko" { bad.push(d.into()); }
        match v { serde_json::Value::Object(m) => m.values().for_each(|x| walk(x, bad)), serde_json::Value::Array(xs) => xs.iter().for_each(|x| walk(x, bad)), _ => {} }
    }
    let mut bad = vec![];
    walk(&world_schema(lang("ko"), true), &mut bad);
    assert_eq!(bad, Vec::<String>::new());
}
#[test]
fn the_language_is_read_from_the_text() {
    assert_eq!(Lang::of("A small island.").id, "en");
    assert_eq!(Lang::of("작은 섬이다. NPC와 HP가 있다.").id, "ko");
    assert_eq!(Lang::of("Una isla pequeña.").id, "en"); // no folder of its own: English instructions, answers in the player's language
    assert_eq!(Lang::of("").id, "en");
    assert_eq!(Lang::of("一座小岛。岛上有 NPC，也有 HP。").id, "zh");
    assert_eq!(Lang::of("劍聖의 內功은 一流를 넘어 化境에 이르렀다.").id, "ko"); // Han characters alone don't make a Korean text Chinese
    for x in ["小さな島です。港には船が三隻ある。", "おはよう", "はい", "カフェ", "東京の朝", "NPCとHPがある。", "「行くぞ」と彼は言った。He said nothing."] { assert_eq!(Lang::of(x).id, "ja", "{x}"); }
    for x in ["你好", "東京", "他把那家店叫做“優の良品”，大家每天早上都去那里买东西，从来没有人问过为什么。"] { assert_eq!(Lang::of(x).id, "zh", "{x}"); } // no kana, or only in a name it quotes
    assert_eq!(Lang::of("그는 웃으며 「さようなら」라고 말하고 배에 올랐다.").id, "ko");
    assert_eq!(Lang::of("The sign above the door says さようなら, and nobody on the island knows why.").id, "en");
}
/// Everything in which two editions of a world may not differ: ids, what they point to, numbers, and what only the picture model reads.
/// The names of stats, coins, gauges and traits are words on the screen, so they are translated. Their place in the list is what has to match.
fn shape(v: &serde_json::Value, path: &str) -> serde_json::Value {
    const SAME: [&str; 14] = ["id", "act", "who", "place", "present", "places", "knownBy", "contradictedBy", "exposedBy", "moods", "startsAt", "look", "version", "rating"];
    match v {
        serde_json::Value::Object(m) => m.iter().map(|(k, x)| {
            let keep = SAME.contains(&k.as_str()) && !path.starts_with(".rules.") || k == "startsAt" || path == ".art";
            (k.clone(), if keep && (!x.is_array() || x[0].is_string()) { x.clone() } else { shape(x, &format!("{path}.{k}")) })
        }).collect(),
        serde_json::Value::Array(xs) => xs.iter().map(|x| shape(x, path)).collect(),
        serde_json::Value::String(x) => json!(!x.trim().is_empty()),
        x => x.clone(),
    }
}
#[test]
fn every_edition_of_a_world_is_the_same_story_in_its_own_language() {
    let mut seen = 0;
    for dir in std::fs::read_dir("worlds").unwrap().map(|d| d.unwrap().path()).filter(|d| d.join("world.json").exists()) {
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).ok();
        let first = read("world.json").unwrap();
        for l in LANGS.iter() {
            let Some(text) = read(&edition(l)) else { continue };
            let at = format!("{} {}", dir.display(), l.id);
            let w = World::parse(&text).unwrap_or_else(|e| panic!("{at}: {e:?}"));
            assert_eq!(w.lang().id, l.id, "{at}");
            let (a, b): (serde_json::Value, serde_json::Value) = (serde_json::from_str(&first).unwrap(), serde_json::from_str(&text).unwrap());
            for (k, x) in a.as_object().unwrap() { assert_eq!(shape(x, &format!(".{k}")), shape(&b[k], &format!(".{k}")), "{at} {k}"); }
            assert_eq!(a.as_object().unwrap().len(), b.as_object().unwrap().len(), "{at}");
            if l.id != "ko" { assert!(!text.chars().any(|c| ('가'..='힣').contains(&c)), "{at}: Hangul left over"); }
            if l.id == "en" { assert!(!text.chars().any(|c| ('㐀'..='鿿').contains(&c)), "{at}: Han characters left over"); }
            for c in &w.characters { assert!(w.characters.iter().all(|x| x.id == c.id || x.name != c.name), "{at}: two people are called {}", c.name); }
            seen += 1;
        }
    }
    assert!(seen > 0);
}
#[test]
fn a_brace_inside_a_value_is_never_read_as_a_blank() {
    let l = lang("en");
    assert_eq!(l.say("count", &[("name", &"{n}"), ("n", &3)]), "{n} x3");
}
#[test]
fn old_sessions_with_korean_values_open_and_are_written_in_english() {
    let r: Ruling = serde_json::from_value(json!({ "stat": "힘", "difficulty": "어려움", "chance": 40, "roll": 10, "tier": "대가", "hurt": 0 })).unwrap();
    assert_eq!((r.difficulty, r.tier), (Difficulty::Hard, Tier::Cost));
    assert_eq!(json!(r)["tier"], "cost");
    assert_eq!(serde_json::from_value::<NoteKind>(json!("신상")).unwrap(), NoteKind::Person);
}
#[test]
fn the_word_search_meets_english_endings_and_korean_ones() {
    let seen = |text: &str| Seen { n: 1, player: text.into(), place: String::new(), lines: vec![], notes: vec![] };
    let all = [seen("The weather is fine"), seen("I promised to bring the lantern"), seen("등불을 가져오기로 약속했다")];
    let refs: Vec<&Seen> = all.iter().collect();
    assert_eq!(find(&refs, "Promises about lanterns")[0], 1);
    assert_eq!(find(&refs, "약속한 등불은")[0], 2);
}
#[test]
fn a_long_name_tag_is_not_counted_as_a_repeated_phrase() {
    let said = |xs: [&str; 3]| xs.map(|x| format!("It rains.\nOld woman with a folding stool | \"{x}\"")).to_vec();
    assert_eq!(repeated(&said(["Sit.", "No.", "Fine, then."]), 24), None);
    assert!(repeated(&said(["I never sell a stool on Sundays."; 3]), 24).is_some());
}
