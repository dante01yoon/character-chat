//! World and session files. Only names from the listing are ever opened.
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{Arc, Mutex, MutexGuard, atomic::{AtomicBool, Ordering::SeqCst}}};

use anyhow::{Context, Result, bail};
use futures::future::BoxFuture;

use crate::{config::Pen, lang::{LANGS, Lang}, schema::*, story::stage};

pub struct Listed { pub id: String, pub world: Result<World, Vec<String>> }
/// The file of a world in another language than its original, which is world.json.
pub fn edition(l: &Lang) -> String { format!("world.{}.json", l.id) }
/// The worlds in the folder, each in language `lang` if it has an edition in it and in its original otherwise.
pub fn worlds(dir: &Path, lang: Option<&str>) -> Result<Vec<Listed>> {
    let wish = LANGS.iter().find(|l| Some(l.id) == lang).map(edition); // only a name from our own list ever becomes part of a path
    let file = |id: &str| wish.as_deref().filter(|f| dir.join(id).join(f).is_file()).unwrap_or("world.json").to_string();
    let mut ids: Vec<String> = std::fs::read_dir(dir).with_context(|| format!("could not open the worlds folder: {}", dir.display()))?.flatten().filter(|d| d.path().is_dir()).map(|d| d.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')).collect();
    ids.sort();
    Ok(ids.into_iter().map(|id| Listed { world: std::fs::read_to_string(dir.join(&id).join(file(&id))).map_err(|e| vec![format!("could not read {}. {e}", file(&id))]).and_then(|t| World::parse(&t)), id }).collect())
}

/// Where sessions live. A session is a name and one block of text. Implement this to keep them in a database or a cloud.
pub trait Storage: Send + Sync {
    fn list(&self) -> BoxFuture<'_, Result<Vec<String>>>;
    fn read<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<Option<String>>>;
    /// Replaces the whole text. If it is interrupted, either the old or the new text must be left intact.
    fn write<'a>(&'a self, id: &'a str, text: &'a str) -> BoxFuture<'a, Result<()>>;
    fn append<'a>(&'a self, id: &'a str, text: &'a str) -> BoxFuture<'a, Result<()>>;
    /// Takes it off the list. A story can be months of play, so keep a copy if you can.
    /// Its pictures go with it.
    fn remove<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<()>>;

    // Pictures the player had drawn for a session. Leave these three out and stories work as before, without such pictures.
    /// The names of the pictures of a session, in any order. None if this storage keeps none, and then none is drawn.
    fn pictures<'a>(&'a self, _id: &'a str) -> BoxFuture<'a, Result<Option<Vec<String>>>> { Box::pin(async { Ok(None) }) }
    fn picture<'a>(&'a self, _id: &'a str, _name: &'a str) -> BoxFuture<'a, Result<Option<Vec<u8>>>> { Box::pin(async { Ok(None) }) }
    /// Keeps a picture under a new name, or takes it away if there is no data. Names hold only letters, digits, `-` and one `.`.
    fn keep_picture<'a>(&'a self, _id: &'a str, _name: &'a str, _data: Option<&'a [u8]>) -> BoxFuture<'a, Result<()>> { Box::pin(async { bail!("This storage keeps no pictures.") }) }
}
pub struct Files(pub PathBuf);
impl Files {
    fn at(&self, id: &str) -> PathBuf { self.0.join(format!("{id}.jsonl")) }
    fn art(&self, id: &str) -> PathBuf { self.0.join(format!("{id}.art")) }
}
impl Storage for Files {
    fn list(&self) -> BoxFuture<'_, Result<Vec<String>>> {
        Box::pin(async { Ok(std::fs::read_dir(&self.0).map(|d| d.flatten().filter_map(|f| f.file_name().to_string_lossy().strip_suffix(".jsonl").filter(|x| !x.starts_with('.')).map(str::to_string)).collect()).unwrap_or_default()) })
    }
    fn read<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<Option<String>>> {
        Box::pin(async move {
            let bytes = match tokio::fs::read(self.at(id)).await {
                Ok(x) => x,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e.into()),
            };
            Ok(Some(match String::from_utf8(bytes) {
                Ok(text) => text,
                // Leave a cut row unterminated so Store::get repairs it before the next append.
                Err(e) if e.utf8_error().error_len().is_none() => String::from_utf8_lossy(e.as_bytes()).into_owned(),
                Err(e) => return Err(e.into()),
            }))
        })
    }
    fn write<'a>(&'a self, id: &'a str, text: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            tokio::fs::create_dir_all(&self.0).await?;
            let tmp = self.0.join(format!("{id}.jsonl.tmp"));
            tokio::fs::write(&tmp, text).await?;
            Ok(tokio::fs::rename(&tmp, self.at(id)).await?)
        })
    }
    fn append<'a>(&'a self, id: &'a str, text: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            use tokio::io::AsyncWriteExt;
            let mut f = tokio::fs::OpenOptions::new().append(true).open(self.at(id)).await?;
            f.write_all(text.as_bytes()).await?;
            Ok(f.flush().await?)
        })
    }
    /// Only moves the file to `removed`. Move it back to play it again.
    fn remove<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let to = self.0.join("removed");
            tokio::fs::create_dir_all(&to).await?;
            for name in self.pictures(id).await?.unwrap_or_default() { // one by one, because the folder may be there from an earlier time
                let to = to.join(format!("{id}.art"));
                tokio::fs::create_dir_all(&to).await?;
                tokio::fs::rename(self.art(id).join(&name), to.join(&name)).await?;
            }
            let _ = tokio::fs::remove_dir(self.art(id)).await;
            Ok(tokio::fs::rename(self.at(id), to.join(format!("{id}.jsonl"))).await?)
        })
    }
    fn pictures<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<Option<Vec<String>>>> {
        Box::pin(async move { match std::fs::read_dir(self.art(id)) {
            Ok(d) => Ok(Some(d.flatten().map(|f| f.file_name().to_string_lossy().into_owned()).filter(|x| !x.starts_with('.') && !x.ends_with(".tmp")).collect())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Some(vec![])),
            Err(e) => Err(e.into()),
        } })
    }
    fn picture<'a>(&'a self, id: &'a str, name: &'a str) -> BoxFuture<'a, Result<Option<Vec<u8>>>> {
        Box::pin(async move { match tokio::fs::read(self.art(id).join(name)).await { Ok(x) => Ok(Some(x)), Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None), Err(e) => Err(e.into()) } })
    }
    fn keep_picture<'a>(&'a self, id: &'a str, name: &'a str, data: Option<&'a [u8]>) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let at = self.art(id).join(name);
            let Some(data) = data else { return Ok(tokio::fs::remove_file(at).await?) };
            tokio::fs::create_dir_all(self.art(id)).await?;
            let tmp = self.art(id).join(format!("{name}.tmp"));
            tokio::fs::write(&tmp, data).await?;
            Ok(tokio::fs::rename(tmp, at).await?)
        })
    }
}

fn row(e: &Entry) -> Result<String> { Ok(serde_json::to_string(e)? + "\n") }
pub fn turn_row(t: &Turn) -> Result<String> { row(&Entry::Turn { turn: Box::new(t.clone()) }) }
pub fn review_row(r: &Review) -> Result<String> { row(&Entry::Review { review: Box::new(r.clone()) }) }

pub fn read(text: &str) -> Result<Game> {
    let rows: Vec<&str> = text.lines().filter(|x| !x.is_empty()).collect();
    let mut game: Option<Game> = None;
    for (i, x) in rows.iter().enumerate() {
        match (serde_json::from_str::<Entry>(x), &mut game) {
            (Ok(Entry::Start { world, as_, from, me, drawn, v: 1 }), None) => game = Some(Game { world: *world, as_, from, me, drawn, turns: vec![] }),
            (Ok(Entry::Turn { turn }), Some(g)) => g.turns.push(*turn),
            (Ok(Entry::Review { review }), Some(g)) => if let Some(t) = g.turns.last_mut() { t.review = Some(*review); },
            (Err(_), Some(_)) if i + 1 == rows.len() => {} // a last row cut off while it was being written
            (Err(e), _) => return Err(e).with_context(|| format!("row {} of the session file is broken", i + 1)),
            _ => bail!("row {} of the session file is broken.", i + 1),
        }
    }
    game.context("The first row of the session file is broken.")
}
pub fn write(g: &Game) -> Result<String> {
    let mut out = row(&Entry::Start { v: 1, world: Box::new(g.world.clone()), as_: g.as_.clone(), from: g.from.clone(), me: g.me.clone(), drawn: g.drawn.clone() })?;
    for t in &g.turns { out += &turn_row(t)?; if let Some(r) = &t.review { out += &review_row(r)?; } }
    Ok(out)
}

pub struct Session {
    pub id: String,
    game: Mutex<Game>,
    /// true while answering. Nobody can speak twice at once in one story.
    pub busy: AtomicBool,
    /// Lets in one writer or rereader at a time.
    pub turn: tokio::sync::Mutex<()>,
    /// The answer being made, so that a screen that was reloaded can pick it up again.
    live: Mutex<Option<Live>>,
    easel: Mutex<Easel>,
    /// A save failed and may have left half a row behind. The next one writes the whole story.
    torn: AtomicBool,
    /// Lets in one change of the pictures at a time. true once the session is removed.
    wall: tokio::sync::Mutex<bool>,
}
/// The pictures of a session, and what is being drawn for it. Only `pictures` outlives the server.
#[derive(Default)]
pub struct Easel { pub pictures: Vec<String>, pub scene: Option<Sketch>, pub fill: Option<Fill> }
/// A picture of one turn that was asked for. `why` is set once it failed.
#[derive(Clone)]
pub struct Sketch { pub key: String, pub why: Option<String>, pub stop: Arc<tokio::sync::Notify> }
/// Drawing what is missing while the player goes on. `why` is set once it stopped by itself.
#[derive(Clone)]
pub struct Fill { pub mark: Arc<()>, pub pen: Pen, pub left: usize, pub max: usize, pub now: Vec<String>, pub last: Option<String>, pub why: Option<String> }
#[derive(Clone)]
pub struct Live { pub text: String, pub after: usize, pub key: String, pub rows: tokio::sync::watch::Receiver<Vec<serde_json::Value>> }
impl Session {
    pub fn live(&self) -> MutexGuard<'_, Option<Live>> { self.live.lock().unwrap_or_else(|e| e.into_inner()) }
    pub fn easel(&self) -> MutexGuard<'_, Easel> { self.easel.lock().unwrap_or_else(|e| e.into_inner()) }
    pub fn game(&self) -> Game { self.game.lock().unwrap_or_else(|e| e.into_inner()).clone() }
    pub async fn gone(&self) -> bool { *self.wall.lock().await }
    fn set(&self, turns: Vec<Turn>) { self.game.lock().unwrap_or_else(|e| e.into_inner()).turns = turns; }
}

pub struct Store { open: Mutex<HashMap<String, Arc<Session>>>, storage: Arc<dyn Storage>, worlds: PathBuf }
impl Store {
    pub fn new(storage: Arc<dyn Storage>, worlds: PathBuf) -> Self { Store { open: Default::default(), storage, worlds } }
    /// Returns the open one if there is one. If two requests open it together, only one remains.
    fn keep(&self, id: &str, game: Game, pictures: Vec<String>) -> Arc<Session> {
        self.open.lock().unwrap_or_else(|e| e.into_inner()).entry(id.into()).or_insert_with(|| Arc::new(Session { id: id.into(), game: Mutex::new(game), busy: Default::default(), turn: Default::default(), live: Mutex::new(None), easel: Mutex::new(Easel { pictures, ..Default::default() }), wall: Default::default(), torn: Default::default() })).clone()
    }
    pub async fn create(&self, setup: &Setup) -> Result<Arc<Session>> {
        let Some(found) = worlds(&self.worlds, setup.lang.as_deref())?.into_iter().find(|w| w.id == setup.world) else { bail!("There is no such world.") };
        let mut world = found.world.map_err(|e| anyhow::anyhow!(e.join("\n")))?;
        if setup.scene.as_deref().is_some_and(|x| !x.trim().is_empty()) { world = world.without_openings(); }
        let mut used = Vec::new();
        if !world.forks.is_empty() { for id in self.list().await? { // newest first
            if let Ok(Some(s)) = self.get(&id).await { let g = s.game(); if g.from.as_ref() == Some(&setup.world) { used.push(g.drawn); } }
        } }
        let drawn = world.draw(&used);
        let g = Game { world: stage(&world.mix(&drawn), setup)?, drawn, as_: setup.as_.clone(), from: Some(setup.world.clone()), me: setup.me.as_ref().map(|x| x.trim().to_string()).filter(|x| !x.is_empty()), turns: vec![] };
        self.add(g).await
    }
    pub async fn add(&self, g: Game) -> Result<Arc<Session>> {
        let id = format!("{}-{:08x}", jiff::Timestamp::now().strftime("%Y%m%d%H%M%S"), rand::random::<u32>());
        self.storage.write(&id, &write(&g)?).await?;
        Ok(self.keep(&id, g, vec![]))
    }
    pub async fn list(&self) -> Result<Vec<String>> {
        let mut xs = self.storage.list().await?;
        xs.sort_by(|a, b| b.cmp(a));
        Ok(xs)
    }
    pub async fn get(&self, id: &str) -> Result<Option<Arc<Session>>> {
        if let Some(s) = self.open.lock().unwrap_or_else(|e| e.into_inner()).get(id) { return Ok(Some(s.clone())); }
        if !self.list().await?.iter().any(|x| x == id) { return Ok(None); } // only names from the listing are opened
        let Some(text) = self.storage.read(id).await? else { return Ok(None) };
        let g = read(&text)?;
        if !text.ends_with('\n') { self.storage.write(id, &write(&g)?).await?; } // a broken last row would also break the next one appended to it
        let pictures = self.storage.pictures(id).await.unwrap_or_else(|e| { eprintln!("could not list the pictures of {id}: {e:#}"); None }).unwrap_or_default(); // the story itself is fine
        Ok(Some(self.keep(id, g, pictures)))
    }
    /// Call it while holding s.turn, with s.busy set, so that nothing is written to it afterwards.
    pub async fn remove(&self, s: &Session) -> Result<()> {
        let mut gone = s.wall.lock().await;
        self.storage.remove(&s.id).await?;
        *gone = true;
        self.open.lock().unwrap_or_else(|e| e.into_inner()).remove(&s.id);
        Ok(())
    }
    /// Hangs a picture beside the turn with this key, in place of the one that was there.
    pub async fn hang(&self, s: &Session, key: &str, (data, kind): (&[u8], &str)) -> Result<()> {
        let gone = s.wall.lock().await;
        if *gone { return Ok(()); }
        let name = format!("{key}-{:08x}.{kind}", rand::random::<u32>());
        self.storage.keep_picture(&s.id, &name, Some(data)).await?;
        let old: Vec<String> = { let mut e = s.easel(); let old = e.pictures.iter().filter(|x| x.starts_with(key)).cloned().collect(); e.pictures.push(name); old };
        for x in old { self.drop_one(s, &x).await?; }
        Ok(())
    }
    async fn drop_one(&self, s: &Session, name: &str) -> Result<()> {
        self.storage.keep_picture(&s.id, name, None).await?;
        s.easel().pictures.retain(|x| x != name);
        Ok(())
    }
    /// Takes a picture away for good. false if there is no such picture.
    pub async fn unhang(&self, s: &Session, name: &str) -> Result<bool> {
        let _one = s.wall.lock().await;
        if !s.easel().pictures.iter().any(|x| x == name) { return Ok(false); }
        self.drop_one(s, name).await?;
        Ok(true)
    }
    pub async fn keeps_pictures(&self, s: &Session) -> Result<bool> { Ok(self.storage.pictures(&s.id).await?.is_some()) }
    pub async fn picture(&self, s: &Session, name: &str) -> Result<Option<Vec<u8>>> {
        if !s.easel().pictures.iter().any(|x| x == name) { return Ok(None); } // only names from the listing are opened
        self.storage.picture(&s.id, name).await
    }
    /// Adds a row, or writes everything if there is none to add or the last save failed.
    async fn save(&self, s: &Session, row: Option<String>, g: &Game) -> Result<()> {
        let torn = s.torn.swap(true, SeqCst);
        match row { Some(x) if !torn => self.storage.append(&s.id, &x).await?, _ => self.storage.write(&s.id, &write(g)?).await? }
        s.torn.store(false, SeqCst);
        Ok(())
    }
    /// Adds a turn after turn `after`. If the player rewound, the later turns disappear now.
    pub async fn add_turn(&self, s: &Session, after: usize, t: Turn) -> Result<()> {
        let mut g = s.game();
        let grows = after == g.turns.len();
        g.turns.truncate(after);
        g.turns.push(t);
        self.save(s, grows.then(|| turn_row(&g.turns[after])).transpose()?, &g).await?;
        s.set(g.turns);
        Ok(())
    }
    /// Attaches the reread to turn `at`.
    pub async fn add_review(&self, s: &Session, at: usize, r: Review) -> Result<()> {
        let mut g = s.game();
        let Some(t) = g.turns.get_mut(at) else { return Ok(()) };
        t.review = Some(r.clone());
        self.save(s, (at + 1 == g.turns.len()).then(|| review_row(&r)).transpose()?, &g).await?;
        s.set(g.turns);
        Ok(())
    }
}
