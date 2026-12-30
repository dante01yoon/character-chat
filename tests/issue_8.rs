//! A disk that is full for a moment writes a part of a row and then fails.
mod common;
use std::sync::{Arc, atomic::{AtomicBool, Ordering::SeqCst}};
use anyhow::Result;
use common::*;
use futures::future::BoxFuture;
use storyajar::{schema::{Review, Setup}, store::*};

struct Full(Files, AtomicBool);
impl Storage for Full {
    fn list(&self) -> BoxFuture<'_, Result<Vec<String>>> { self.0.list() }
    fn read<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<Option<String>>> { self.0.read(id) }
    fn write<'a>(&'a self, id: &'a str, text: &'a str) -> BoxFuture<'a, Result<()>> { self.0.write(id, text) }
    fn append<'a>(&'a self, id: &'a str, text: &'a str) -> BoxFuture<'a, Result<()>> { Box::pin(async move {
        if !self.1.swap(false, SeqCst) { return self.0.append(id, text).await; }
        self.0.append(id, &text[..10]).await?;
        anyhow::bail!("No space left on device")
    }) }
    fn remove<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<()>> { self.0.remove(id) }
}

#[tokio::test]
async fn every_turn_saved_after_a_failed_save_is_there_after_a_restart() {
    for review_fails in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let disk = Arc::new(Full(Files(dir.path().into()), false.into()));
        let store = Store::new(disk.clone(), "worlds".into());
        let s = store.create(&Setup { world: "letters".into(), ..Default::default() }).await.unwrap();
        store.add_turn(&s, 0, plain("one")).await.unwrap();
        disk.1.store(true, SeqCst);
        let failed = if review_fails { store.add_review(&s, 0, Review::default()).await } else { store.add_turn(&s, 1, plain("two")).await };
        assert!(failed.is_err());

        let mut want = vec!["one"];
        for text in ["two, again", "three"] {
            store.add_turn(&s, want.len(), plain(text)).await.unwrap();
            want.push(text);
            let opened = Store::new(disk.clone(), "worlds".into()).get(&s.id).await; // what a restart finds
            let game = opened.unwrap_or_else(|e| panic!("cannot reopen after {want:?} (review_fails: {review_fails}): {e:#}")).unwrap().game();
            assert_eq!(game.turns.iter().map(|t| t.player.as_str()).collect::<Vec<_>>(), want, "review_fails: {review_fails}");
        }
    }
}
