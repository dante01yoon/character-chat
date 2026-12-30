mod common;
use common::*;
use std::sync::Mutex;
use serde_json::json;
use storyajar::{model::{Call, Role}, schema::*};

/// In an adventure the narrator writes the answer, so what the judge recalled has to reach the narrator too.
#[tokio::test]
async fn the_narrator_of_an_adventure_is_reminded_of_what_the_judge_recalled() {
    let rules: Rules = serde_json::from_value(json!({ "startsAt": "09:00", "stats": [], "points": 0, "body": 0, "coins": [{ "id": "coin", "worth": 1 }], "purse": 10, "items": [] })).unwrap();
    let paid = "Moonsun paid back the ten coins she had borrowed.";
    let then = t("Here, count them.", j(), Review { notes: vec![note(NoteKind::Promise, paid, -1)], ..Default::default() });
    let game = on(World { rules: Some(rules), ..letters() }, vec![then, plain("Nice weather.")]);

    let judgement = Judgement { speakers: vec![], recall: Recall { turns: vec![1], words: vec![] }, ..j() };
    let told = Mutex::new(String::new());
    let model = Ask(|call: &Call| match call.role {
        Role::Judge => Ok(serde_json::to_string(&judgement).unwrap()),
        Role::Act => { *told.lock().unwrap() = call.prompt.to_string(); Ok("The shop is quiet.".into()) }
        _ => Ok("{}".into()),
    });
    let turn = say(&game, "Moonsun, when will you pay back the ten coins?", &model).await;
    assert!(turn.lines.iter().all(|l| l.speaker.is_none()), "only the narrator answers here");
    let told = told.into_inner().unwrap();
    assert!(told.contains(&format!("- [1] {paid}")), "the narrator should be handed the note of the turn the judge recalled");
    assert!(told.contains("Someone who wasn't there doesn't know of them"), "in words meant for a narrator, who speaks for everyone");
}
