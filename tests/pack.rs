//! Templates come from strangers.
mod common;
use std::io::{Cursor, Write};

use character_chat::{pack::*, turn::act_rules};
use common::*;
use serde_json::json;
use zip::{ZipWriter, write::SimpleFileOptions};

const PNG: [u8; 7] = [0x89, 0x50, 0x4e, 0x47, 1, 2, 3];
fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = ZipWriter::new(Cursor::new(vec![]));
    for (n, d) in files { z.start_file(*n, SimpleFileOptions::default()).unwrap(); z.write_all(d).unwrap(); }
    z.finish().unwrap().into_inner()
}

#[test]
fn only_a_world_and_real_pictures_get_out_of_a_template() {
    let dir = tempfile::tempdir().unwrap();
    let worlds = dir.path().join("worlds");
    std::fs::create_dir(&worlds).unwrap();
    let world = json!(letters()).to_string();
    let bad = zip(&[("my town/world.json", world.as_bytes()), ("my town/art/a.png", &PNG), ("my town/art/b.png", b"<svg onload=x>"), ("my town/art/../../../out.png", &PNG), ("../out.png", &PNG), ("my town/run.sh", b"rm"), ("__MACOSX/my town/world.json", b"{}")]);
    let (id, _, story) = unpack(&worlds, &bad).unwrap();
    assert!(id == "my-town" && story.is_none());
    let names = |p: &str| { let mut x: Vec<String> = std::fs::read_dir(worlds.join(p)).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect(); x.sort(); x };
    assert_eq!((names("my-town"), names("my-town/art"), names("")), (vec!["art".into(), "world.json".into()], vec!["a.png".into()], vec!["my-town".to_string()]));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}
#[test]
fn a_broken_or_oversized_template_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let world = json!(letters()).to_string();
    let big = vec![0u8; 11 * 1024 * 1024]; // tiny once compressed
    for files in [vec![("a/world.json", b"{}" as &[u8])], vec![("a/world.json", world.as_bytes()), ("a/story.jsonl", b"{}" as &[u8])], vec![("a/readme.txt", b"hi" as &[u8])], vec![("a/world.json", world.as_bytes()), ("a/art/x.png", &big)]] {
        assert!(unpack(dir.path(), &zip(&files)).is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
#[test]
fn a_note_reaches_whoever_plays_the_character_and_about_never_does() {
    let mut w = letters();
    w.characters[0].note = Some("Never laughs.".into());
    w.about = Some(serde_json::from_value(json!({ "author": "Somebody", "rating": "15+" })).unwrap());
    let g = on(w, vec![]);
    let text = act_rules(&g, &character_chat::story::replay(&g), Some(&g.world.characters[0].id));
    assert!(text.contains("Never laughs.") && !text.contains("Somebody"));
}
