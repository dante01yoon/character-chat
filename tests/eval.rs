//! What a check looks at, and what it sends.
mod common;
use common::*;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use storyajar::{eval::run_all, model::*, schema::*};

/// Runs one check in which the model answers the first half of a message with "First." and the rest with "Second."
async fn check(budget: usize, expect: Value) -> (bool, String) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("checks.json"), json!([{ "name": "my own", "say": ["Hello", "Open it. Then leave."], "filler": 40, "expect": [expect] }]).to_string()).unwrap();
    let sent = Arc::new(Mutex::new(String::new()));
    let (seen, plain) = (sent.clone(), fake(j()));
    let model = Ask(move |c: &Call| Ok(if c.system.contains("You are the judge") { json!(Judgement { rest: c.prompt.contains("Open it.").then(|| "Then leave.".into()), ..j() }).to_string() }
        else if c.schema.is_some() { futures::executor::block_on(plain.call(Call { on_text: None, ..c.clone() }))?.text }
        else { *seen.lock().unwrap() = c.prompt.clone(); if c.prompt.contains("Player: Open it.\n") && !c.prompt.contains("Then leave.") { "First." } else { "Second." }.into() }));
    let passed = run_all(dir.path(), &letters(), Arc::new(model), budget, 1, Some("my own"), false).await.unwrap();
    let sent = sent.lock().unwrap().clone();
    (passed, sent)
}
#[tokio::test]
async fn an_answer_in_two_turns_is_read_whole_after_small_talk() {
    for word in ["First", "Second"] { assert!(check(120_000, json!({ "turn": 2, "has": word })).await.0, "{word}"); }
}
#[tokio::test]
async fn the_budget_of_the_settings_counts() {
    let (all, some) = (check(120_000, json!({ "has": "Second" })).await.1, check(1000, json!({ "has": "Second" })).await.1);
    assert!(some.len() + 1000 < all.len(), "{} {}", some.len(), all.len());
}
