use std::fs;
use storyajar::store::worlds;

#[test]
fn world_list_reports_rules_after_an_early_closing_brace() {
    let dir = tempfile::tempdir().unwrap();
    let harbor = dir.path().join("harbor");
    fs::create_dir(&harbor).unwrap();
    let file = harbor.join("world.json");
    let mut text = include_str!("../worlds/harbor/world.json").trim_end().to_owned();
    text.push('\n');
    fs::write(&file, &text).unwrap();
    let listed = worlds(dir.path(), None).unwrap();
    assert!(listed[0].world.as_ref().unwrap().rules.is_some());

    let (before, _) = text.split_once("\"rules\"").unwrap();
    text.insert(before.rfind(',').unwrap(), '}');
    fs::write(&file, text).unwrap();
    let listed = worlds(dir.path(), None).unwrap();
    assert!(matches!(&listed[0].world, Err(errors) if !errors.is_empty()),
        "the world list accepted a file with rules outside the world object");
}
