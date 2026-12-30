//! What was lost is announced even if its limit grew in the same turn.
mod common;
use common::*;
use serde_json::json;
use storyajar::{notice::notices, schema::*, story::*};

/// The changes to the body and mana announced after a turn, from 100 of 100 and 50 of 50.
fn told(hurt: i64, tally: Tally) -> Vec<String> {
    let rules: Rules = serde_json::from_value(json!({ "startsAt": "21:00", "stats": [{ "id": "might", "text": "strength", "start": 10 }], "points": 0, "body": 100, "coins": [], "purse": 0, "items": [],
        "gauges": [{ "id": "mana", "text": "used up by spells", "start": 50 }] })).unwrap();
    let ruling = Ruling { stat: "might".into(), difficulty: Difficulty::Normal, chance: 60, roll: 90, tier: Tier::Fail, hurt };
    let turn = t("I hold the gate", Judgement { ruling: Some(ruling), ..j() }, Review { tally: Some(tally), ..Default::default() });
    let g = on(World { rules: Some(rules), ..letters() }, vec![turn]);
    notices(&g, &replay(&g.until(0)), &replay(&g), &g.turns[0]).into_iter().filter(|n| n.kind != "ruling").map(|n| n.text).collect()
}
fn count(name: &str, by: i64) -> Count { Count { name: name.into(), by } }

#[test]
fn a_wound_is_announced_even_if_the_limit_grew_in_the_same_turn() {
    assert_eq!(told(30, Tally { grows: vec![count("Body", 5)], ..Default::default() }), ["Body limit 100 → 105", "100 → 75"]);
}
#[test]
fn spent_mana_is_announced_even_if_the_limit_grew_in_the_same_turn() {
    assert_eq!(told(0, Tally { grows: vec![count("mana", 5)], spent: vec![count("mana", 20)], ..Default::default() }), ["mana limit 50 → 55", "50 → 35"]);
}
#[test]
fn a_value_that_only_rose_with_its_limit_is_announced_once() {
    assert_eq!(told(0, Tally { grows: vec![count("Body", 5), count("mana", 5)], ..Default::default() }), ["Body limit 100 → 105", "mana limit 50 → 55"]);
}
