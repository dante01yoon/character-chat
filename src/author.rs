//! Makes worlds from text.
use std::{path::Path, time::Duration};

use anyhow::{Result, bail};
use serde::Deserialize;
use serde_json::json;

use crate::{lang::Lang, model::*, schema::*};

const LONG: Duration = Duration::from_secs(1800); // a model on your own computer takes this long for a whole world

fn rules(l: &Lang, adventure: bool) -> String {
    let base = l.prompt("world", &[("events", &l.prompt("events", &[]))]);
    if adventure { format!("{base}\n{}", l.prompt("adventure", &[])) } else { base }
}
/// Writes a world from an excerpt, setting notes or a few lines of wishes. With `adventure`, also writes the rules for a world where anything goes.
pub async fn make(source: &str, adventure: bool, model: &dyn Model) -> Result<World> {
    let l = Lang::of(source);
    let source = l.say("source", &[("source", &source)]);
    let mut prompt = source.clone();
    let mut why = Vec::new();
    for _ in 0..3 {
        let mut call = Call::new(Role::Write, rules(l, adventure), &prompt).json(world_schema(l, adventure));
        (call.careful, call.timeout) = (true, LONG);
        let text = model.call(call).await?.text;
        match World::parse(&text) {
            Ok(w) => return Ok(w),
            Err(e) => { prompt = format!("{source}\n\n{}", l.say("fix", &[("json", &text), ("why", &e.join("\n"))])); why = e; }
        }
    }
    bail!("The world still doesn't fit after three attempts.\n{}", why.join("\n"))
}

#[derive(Deserialize)]
struct Events { events: Vec<Event> }
/// Adds only events to an existing world. Nothing else in it changes.
pub async fn add_events(w: &World, model: &dyn Model) -> Result<World> {
    let schema = json!({ "type": "object", "properties": { "events": world_schema(w.lang(), false)["properties"]["events"] }, "required": ["events"], "additionalProperties": false });
    let system = w.lang().say("events_only", &[("events", &w.lang().prompt("events", &[]))]);
    let mut call = Call::new(Role::Write, system, serde_json::to_string(w)?).json(schema);
    (call.careful, call.timeout) = (true, LONG);
    let w = World { events: parsed::<Events>(model, call).await?.0.events, ..w.clone() };
    let bad = w.problems();
    if w.events.is_empty() || !bad.is_empty() { bail!("The new events don't fit the world.\n{}", bad.join("\n")); }
    Ok(w)
}
pub fn save(dir: &Path, w: &World) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    Ok(std::fs::write(dir.join("world.json"), serde_json::to_string_pretty(w)? + "\n")?)
}
