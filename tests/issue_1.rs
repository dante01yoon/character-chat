mod common;
use common::{game, plain};
use std::sync::Arc;
use storyajar::store::{self, Files, Store};

#[tokio::test]
async fn a_cut_inside_a_korean_letter_preserves_the_previous_turn() {
    let saved = store::write(&game(vec![plain("안녕하세요"), plain("편지를 읽는다")])).unwrap();
    let letter = saved.rfind("편지").unwrap() + "편".len();

    for cut in [letter, letter + 1] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("story.jsonl"), &saved.as_bytes()[..cut]).unwrap();
        let store = Store::new(Arc::new(Files(dir.path().into())), "worlds".into());
        let opened = store.get("story").await;
        assert!(opened.is_ok(), "cannot reopen after cut at byte {cut}: {:?}", opened.err());
        let story = opened.unwrap().unwrap().game();
        assert_eq!(story.turns.len(), 1);
        assert_eq!(story.turns[0].player, "안녕하세요");
    }
}
