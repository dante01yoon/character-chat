//! A template: one zip with a world and its pictures, to hand to someone else. docs/WORLDS.md has the contract.
//! The file may come from a stranger, so only known names, real pictures and sane sizes get through.
use std::{collections::BTreeMap, io::{Cursor, Read, Write}, path::Path};

use anyhow::{Context, Result, bail};
use zip::{CompressionMethod::{Deflated, Stored}, ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{art::{kind_of, nfc, portraits}, lang::LANGS, schema::{Game, World}, store::{self, edition}, story::replay};

pub const MAX: usize = 300 * 1024 * 1024;
const TEXT: u64 = 5 * 1024 * 1024;
const STORY: u64 = 50 * 1024 * 1024;
const PICTURE: u64 = 10 * 1024 * 1024;
const FILES: usize = 2000;

fn sound(name: &str, text: &str) -> Result<World> { World::parse(text).map_err(|e| anyhow::anyhow!("{name} has problems.\n{}", e.join("\n"))) }

/// `story` is a played story to hand over as well, with everything said in it. Only when the player asked for that.
pub fn pack(dir: &Path, story: Option<&Game>) -> Result<Vec<u8>> {
    let id = dir.file_name().context("the world has no folder")?.to_string_lossy();
    let world = match (std::fs::read(dir.join("world.json")), story) { (Ok(x), _) => x, (Err(_), Some(g)) => serde_json::to_vec_pretty(&g.world)?, (Err(e), None) => return Err(e).context("could not read world.json") };
    sound("world.json", &String::from_utf8_lossy(&world))?;
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut add = |name: String, data: &[u8], how| -> Result<()> { zip.start_file(format!("{id}/{name}"), SimpleFileOptions::default().compression_method(how))?; Ok(zip.write_all(data)?) };
    add("world.json".into(), &world, Deflated)?;
    for name in LANGS.iter().map(edition) { if let Ok(x) = std::fs::read(dir.join(&name)) { sound(&name, &String::from_utf8_lossy(&x))?; add(name, &x, Deflated)?; } }
    if let Some(g) = story { add("story.jsonl".into(), store::write(g)?.as_bytes(), Deflated)?; }
    if let Ok(x) = std::fs::read(dir.join("checks.json")) { add("checks.json".into(), &x, Deflated)?; }
    for (name, (file, _)) in portraits(dir).into_iter().collect::<BTreeMap<_, _>>() {
        let data = std::fs::read(file)?;
        if let Some(kind) = kind_of(&data) { add(format!("art/{name}.{kind}"), &data, Stored)?; } // pictures are compressed already
    }
    Ok(zip.finish()?.into_inner())
}

/// Adds a template to the worlds folder under a name that is still free. Nothing is ever overwritten.
/// If a played story came with it, that is returned for the caller to keep.
pub fn unpack(worlds: &Path, data: &[u8]) -> Result<(String, World, Option<Game>)> {
    if data.len() > MAX { bail!("The template is larger than {} MB.", MAX / 1024 / 1024); }
    let mut zip = ZipArchive::new(Cursor::new(data)).context("This isn't a template. It must be a zip file with a world.json in it.")?;
    if zip.len() > FILES { bail!("The template has more than {FILES} files."); }
    let mut names = Vec::new();
    for i in 0..zip.len() {
        let f = zip.by_index_raw(i)?;
        // zips made by macOS don't say that their names are UTF-8
        names.push(String::from_utf8_lossy(f.name_raw()).into_owned());
    }
    let top = names.iter().filter_map(|n| n.strip_suffix("world.json")).filter(|p| (p.is_empty() || p.ends_with('/')) && !p.starts_with("__MACOSX")).min_by_key(|p| p.len()).context("There is no world.json in this file.")?.to_string();
    let mut left = MAX as u64;
    let mut read = |i: usize, most: u64| -> Result<Vec<u8>> {
        let mut out = Vec::new();
        zip.by_index(i)?.take(most.min(left) + 1).read_to_end(&mut out)?; // the size written in the zip can be a lie
        if out.len() as u64 > most.min(left) { bail!("{} is too large.", names[i]); }
        left -= out.len() as u64;
        Ok(out)
    };
    let at = |name: &str| names.iter().position(|n| n.strip_prefix(&top) == Some(name));
    let text = String::from_utf8(read(at("world.json").context("world.json")?, TEXT)?).context("world.json isn't text.")?;
    let world = sound("world.json", &text)?;
    let mut others = Vec::new();
    for name in LANGS.iter().map(edition) { if let Some(i) = at(&name) { let x = String::from_utf8(read(i, TEXT)?).with_context(|| format!("{name} isn't text."))?; sound(&name, &x)?; others.push((name, x)); } }
    let mut story = at("story.jsonl").map(|i| -> Result<Game> {
        let g = store::read(&String::from_utf8(read(i, STORY)?)?)?;
        if !g.world.problems().is_empty() { bail!("its world has problems"); }
        replay(&g); // if this can't be done, better now than on every visit
        Ok(g)
    }).transpose().context("The story in this file is broken.")?;

    let tmp = tempfile::Builder::new().prefix(".import-").tempdir_in(worlds)?;
    std::fs::write(tmp.path().join("world.json"), &text)?;
    for (name, x) in &others { std::fs::write(tmp.path().join(name), x)?; }
    if let Some(i) = at("checks.json") { std::fs::write(tmp.path().join("checks.json"), read(i, TEXT)?)?; }
    std::fs::create_dir(tmp.path().join("art"))?;
    for (i, n) in names.iter().enumerate() {
        let Some((name, _)) = n.strip_prefix(&top).and_then(|n| n.strip_prefix("art/")).and_then(|n| n.rsplit_once('.')) else { continue };
        if name.is_empty() || name.starts_with('.') || name.chars().count() > 80 || name.chars().any(|c| c.is_control() || r#"/\:*?"<>|"#.contains(c)) { continue; }
        let data = read(i, PICTURE)?;
        if let Some(kind) = kind_of(&data) { std::fs::write(tmp.path().join("art").join(format!("{}.{kind}", nfc(name))), data)?; }
    }
    let wish = top.trim_end_matches('/').rsplit('/').next().filter(|x| !x.is_empty()).unwrap_or(&world.title);
    let name: String = nfc(wish).chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).take(36).collect();
    let name = Some(name.trim_matches(['-', '_'])).filter(|x| !x.is_empty()).unwrap_or("world");
    let id = std::iter::once(name.to_string()).chain((2..1000).map(|n| format!("{name}-{n}"))).find(|x| !worlds.join(x).exists()).context("There are too many worlds with this name.")?;
    std::fs::rename(tmp.path(), worlds.join(&id))?;
    if let Some(g) = &mut story { g.from = Some(id.clone()); }
    Ok((id, world, story))
}
