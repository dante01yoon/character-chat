//! A suggested action keeps the parentheses that belong to it.
mod common;
use common::*;
use serde_json::json;
use storyajar::{model::*, turn::offer};

#[tokio::test]
async fn only_the_parentheses_around_a_whole_choice_are_taken_off() {
    for (given, wanted) in [
        ("(I open the door)", "I open the door"),
        (" （I open the door） ", "I open the door"),
        ("(I open the door", "I open the door"),
        ("I open the door)", "I open the door"),
        ("I ask about the letter (the blank one)", "I ask about the letter (the blank one)"),
        ("(I ask about the letter (the blank one))", "I ask about the letter (the blank one)"),
        ("(I sit down) and wait (a while)", "(I sit down) and wait (a while)"),
    ] {
        let m = Ask(|_: &Call| Ok(json!({ "fork": true, "choices": [given] }).to_string()));
        assert_eq!(offer(&game(vec![]), &plain("I look"), &m).await.unwrap(), [wanted], "{given}");
    }
    let m = Ask(|_: &Call| Ok(json!({ "fork": true, "choices": ["()", " ( ) "] }).to_string()));
    assert!(offer(&game(vec![]), &plain("I look"), &m).await.unwrap().is_empty());
}
