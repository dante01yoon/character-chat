//! A check that looks at a turn that isn't there fails, and the others still run.
mod common;
use common::*;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use storyajar::{eval::run_all, model::*};

#[tokio::test]
async fn a_check_that_names_a_missing_turn_fails_without_stopping_the_others() {
    let run = |say: Value, expect: Value| async move {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("checks.json"), json!([
            { "name": "my own", "say": say, "expect": [expect] },
            { "name": "my own, the next one", "say": ["Are you still there?"], "expect": [{ "has": "Fine" }] },
        ]).to_string()).unwrap();
        let asked = Arc::new(Mutex::new(String::new()));
        let (seen, answers) = (asked.clone(), fake(j()));
        let model = Ask(move |c: &Call| { *seen.lock().unwrap() += &c.prompt; futures::executor::block_on(answers.call(Call { on_text: None, ..c.clone() })).map(|r| r.text) });
        let passed = run_all(dir.path(), &letters(), Arc::new(model), 120_000, 1, Some("my own"), false).await.unwrap();
        assert!(asked.lock().unwrap().contains("Are you still there?"), "the next check didn't run");
        passed
    };
    for turn in [1, 2] { assert!(run(json!(["Hello", "Bye"]), json!({ "turn": turn, "has": "Fine" })).await, "turn {turn} is there"); }
    for turn in [0, 3] { assert!(!run(json!(["Hello", "Bye"]), json!({ "turn": turn, "hasNot": "Never said" })).await, "turn {turn} is not there"); }
    assert!(!run(json!([]), json!({ "hasNot": "Never said" })).await, "a check that says nothing has no last turn");
}
