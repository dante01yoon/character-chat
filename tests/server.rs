//! HTTP, the model adapters and pictures.
mod common;
use std::{path::Path, sync::{Arc, Mutex}};

use anyhow::Result;
use storyajar::{art::*, config::{self, Choice, Pays}, get::{HOME, Stories}, model::*, pack::{MAX, pack}, schema::*, server::{Options, serve}, store::*};
use common::*;
use futures::future::BoxFuture;
use serde_json::{Value, json};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::{TcpListener, TcpStream}, sync::Notify};

const PNG: [u8; 7] = [0x89, 0x50, 0x4e, 0x47, 1, 2, 3];

/// A model that can be replaced in the middle of a test.
struct Swap(Mutex<Arc<dyn Model>>);
impl Model for Swap { fn call<'a>(&'a self, c: Call<'a>) -> BoxFuture<'a, Result<Reply>> { let m = self.0.lock().unwrap().clone(); Box::pin(async move { m.call(Call { on_text: c.on_text, ..c }).await }) } }
struct Held(Arc<Notify>, Fake);
impl Model for Held { fn call<'a>(&'a self, c: Call<'a>) -> BoxFuture<'a, Result<Reply>> { Box::pin(async move { self.0.notified().await; self.0.notify_one(); self.1.call(c).await }) } }
struct Pen<F>(F, Option<Arc<Notify>>);
impl<F: Fn(&str) -> Vec<u8> + Send + Sync> ImageModel for Pen<F> { fn draw<'a>(&'a self, c: &'a ImageCall) -> BoxFuture<'a, Result<Vec<u8>>> { Box::pin(async move { if let Some(n) = &self.1 { n.notified().await; n.notify_one(); } Ok((self.0)(&c.prompt)) }) } }

fn drawn() -> World {
    let mut w = letters();
    w.characters[0].look = Some("grey hair".into());
    w.characters[1].look = Some("navy raincoat".into());
    w
}
struct App { at: String, port: u16, model: Arc<Swap>, dir: tempfile::TempDir, http: reqwest::Client }
async fn app(image: Option<Arc<dyn ImageModel>>, more: Vec<Choice>) -> App { app_with(image, more, HOME).await }
async fn app_with(image: Option<Arc<dyn ImageModel>>, more: Vec<Choice>, stories: &str) -> App {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("worlds/letters")).unwrap();
    std::fs::write(dir.path().join("worlds/letters/world.json"), json!(drawn()).to_string()).unwrap();
    std::fs::create_dir_all(dir.path().join("ui/assets")).unwrap();
    for f in ["index.html", "assets/app-1x.js"] { std::fs::write(dir.path().join("ui").join(f), "ui").unwrap(); }
    let model = Arc::new(Swap(Mutex::new(Arc::new(fake(j())))));
    let default = Choice { id: "default".into(), name: "Default".into(), group: "Default".into(), model: model.clone(), budget: 120_000, more: false };
    let all: Vec<Choice> = std::iter::once(default.clone()).chain(more).collect();
    let image = image.map(|image| config::Pen { id: "default".into(), name: "Test pen".into(), note: String::new(), pays: Pays::Free, price: None, image });
    let pens: Vec<config::Pen> = image.iter().cloned().collect();
    let (port, run) = serve(Options {
        images: Box::new(move || { let pens = pens.clone(); Box::pin(async move { pens }) }),
        models: Box::new(move || { let all = all.clone(); Box::pin(async move { all }) }), default, connections: Box::new(|_| Box::pin(async { vec![] })), image, worlds: dir.path().join("worlds"), storage: Arc::new(Files(dir.path().join("sessions"))),
        ui: dir.path().join("ui"), hosts: vec![], origins: vec!["http://my-ui.test".into()], stories: Stories::new(stories).unwrap(),
    }, 0).await.unwrap();
    tokio::spawn(run);
    App { at: format!("http://127.0.0.1:{port}"), port, model, dir, http: reqwest::Client::new() }
}
impl App {
    fn set(&self, m: impl Model + 'static) { *self.model.0.lock().unwrap() = Arc::new(m); }
    async fn post(&self, path: &str, body: Value) -> reqwest::Response { self.http.post(format!("{}{path}", self.at)).json(&body).send().await.unwrap() }
    async fn get(&self, path: &str) -> reqwest::Response { self.http.get(format!("{}{path}", self.at)).send().await.unwrap() }
    async fn new_story(&self) -> String { self.post("/api/sessions", json!({ "world": "letters" })).await.json::<Value>().await.unwrap()["id"].as_str().unwrap().into() }
    async fn say(&self, id: &str, body: Value) -> Vec<Value> { rows(self.post(&format!("/api/sessions/{id}/say"), body).await).await }
    /// Sends the address as it is, without tidying it.
    async fn raw(&self, path: &str, host: &str) -> u16 {
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).await.unwrap();
        s.write_all(format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).await.unwrap();
        out.split(' ').nth(1).unwrap().parse().unwrap()
    }
}
async fn rows(r: reqwest::Response) -> Vec<Value> { r.text().await.unwrap().lines().map(|x| serde_json::from_str(x).unwrap()).collect() }
fn sha(x: &[u8]) -> String { use sha2::Digest; sha2::Sha256::digest(x).iter().map(|b| format!("{b:02x}")).collect() }
fn players(v: &Value) -> Vec<&str> { v["turns"].as_array().unwrap().iter().map(|t| t["player"].as_str().unwrap()).collect() }

#[tokio::test]
async fn start_talk_rewind_talk_again_and_read_again() {
    let a = app(None, vec![]).await;
    let id = a.new_story().await;
    for x in ["one", "two", "three"] { assert_eq!(a.say(&id, json!({ "text": x })).await.last().unwrap()["type"], "session"); }
    let all = a.say(&id, json!({ "text": "new two", "after": 1 })).await;
    let done = all.iter().find(|e| e["type"] == "done").unwrap();
    assert_eq!(players(&done["session"]), ["one", "new two"]);
    let g = Store::new(Arc::new(Files(a.dir.path().join("sessions"))), "".into()).get(&id).await.unwrap().unwrap().game();
    assert_eq!(g.turns.iter().map(|t| t.player.as_str()).collect::<Vec<_>>(), ["one", "new two"]);
    assert!(g.turns.iter().all(|t| t.review.is_some()));
}
#[tokio::test]
async fn a_failure_rewinds_and_saves_nothing_and_nobody_talks_twice_at_once() {
    let a = app(None, vec![]).await;
    let id = a.new_story().await;
    a.say(&id, json!({ "text": "one" })).await;
    a.set(Ask(|_: &Call| anyhow::bail!("out of quota")));
    let bad = a.say(&id, json!({ "text": "two", "after": 0 })).await;
    assert_eq!((&bad.last().unwrap()["type"], &bad.last().unwrap()["text"]), (&json!("error"), &json!("two")));
    assert_eq!(players(&a.get(&format!("/api/sessions/{id}")).await.json().await.unwrap()), ["one"]);
    let go = Arc::new(Notify::new());
    a.set(Held(go.clone(), fake(j())));
    let slow = a.post(&format!("/api/sessions/{id}/say"), json!({ "text": "slow words" })).await;
    assert_eq!(a.post(&format!("/api/sessions/{id}/say"), json!({ "text": "cutting in" })).await.status(), 409);
    go.notify_one();
    assert_eq!(rows(slow).await.last().unwrap()["type"], "session");
}
#[tokio::test]
async fn a_removed_story_leaves_the_list_and_its_file_is_kept_aside() {
    let a = app(None, vec![]).await;
    let (id, other) = (a.new_story().await, a.new_story().await);
    a.say(&id, json!({ "text": "one" })).await;
    let path = format!("/api/sessions/{id}");
    let del = async |p: &str| a.http.delete(format!("{}{p}", a.at)).send().await.unwrap().status().as_u16();
    let go = Arc::new(Notify::new());
    a.set(Held(go.clone(), fake(j())));
    let slow = a.post(&format!("{path}/say"), json!({ "text": "slow words", "after": 0 })).await;
    assert_eq!(del(&path).await, 409);
    go.notify_one();
    rows(slow).await;
    let file = std::fs::read(a.dir.path().join(format!("sessions/{id}.jsonl"))).unwrap();
    for p in ["/api/sessions", "/api/worlds/letters", "/api/sessions/..%2fworlds", &format!("{path}/say")] { assert_eq!(del(p).await, 404, "{p}"); }
    assert_eq!(del(&path).await, 200);
    let left: Value = a.get("/api/sessions").await.json().await.unwrap();
    assert_eq!(left.as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap()).collect::<Vec<_>>(), [other.as_str()]);
    assert_eq!((a.get(&path).await.status().as_u16(), a.post(&format!("{path}/say"), json!({ "text": "two" })).await.status().as_u16(), del(&path).await), (404, 404, 404));
    assert_eq!(std::fs::read(a.dir.path().join(format!("sessions/removed/{id}.jsonl"))).unwrap(), file);
}
#[tokio::test]
async fn secrets_are_shown_only_behind_the_curtain() {
    let a = app(None, vec![]).await;
    let truth = letters().characters[1].lies[0].truth.clone();
    let id = a.new_story().await;
    let open = a.get(&format!("/api/sessions/{id}")).await.text().await.unwrap() + &a.get("/api/worlds").await.text().await.unwrap();
    assert!(!open.contains(&truth) && !open.contains("not a single word on it"));
    assert!(a.get(&format!("/api/sessions/{id}/curtain")).await.text().await.unwrap().contains(&truth));
}
#[tokio::test]
async fn other_sites_other_hosts_and_files_outside_the_folder_are_refused() {
    let a = app(None, vec![]).await;
    let from = async |origin: &str| a.http.post(format!("{}/api/sessions", a.at)).header("origin", origin).json(&json!({ "world": "letters" })).send().await.unwrap();
    assert_eq!(from("http://evil.test").await.status(), 403);
    let ok = from("http://my-ui.test").await;
    assert_eq!((ok.status().as_u16(), ok.headers()["access-control-allow-origin"].to_str().unwrap()), (201, "http://my-ui.test"));
    let me = format!("127.0.0.1:{}", a.port);
    assert_eq!((a.raw("/api/worlds", "evil.test").await, a.raw("/api/worlds", &me).await, a.raw("/", &me).await, a.raw("/assets/app-1x.js", &me).await), (403, 200, 200, 200));
    for p in ["/assets/../../worlds/letters/world.json", "/assets//app-1x.js", "/assets/.env.js", "/assets/%2e%2e/index.html", "//etc/hosts.txt", "/..%2fCargo.toml", "/%2e%2e/Cargo.toml", "/../Cargo.toml", "/api/sessions/..%2f..%2fCargo", "/api/worlds/letters/art/..%2fworld", "/api/worlds/..%2fletters/art/a"] { assert_eq!(a.raw(p, &me).await, 404, "{p}"); }
    assert_eq!(a.post("/api/sessions", json!({ "world": "../letters" })).await.status(), 400);
    assert_eq!(a.http.post(format!("{}/api/sessions", a.at)).header("content-type", "text/plain").body("{}").send().await.unwrap().status(), 415); // another site posing as a simple request
}
#[tokio::test]
async fn only_listed_models_can_be_chosen() {
    let used = Arc::new(Mutex::new(0));
    let n = used.clone();
    let m = Arc::new(Ask(move |c: &Call| { *n.lock().unwrap() += 1; Ok(if c.system.contains("You are the judge") { json!(j()).to_string() } else if c.schema.is_some() { json!({ "disclosed": [], "raised": [], "left": [], "slips": [], "notes": [], "choices": [], "fork": false }).to_string() } else { "B answers.".into() }) }));
    let a = app(None, vec![Choice { id: "b".into(), name: "B".into(), group: "My models".into(), model: m, budget: 9000, more: false }]).await;
    assert_eq!(a.get("/api/models").await.json::<Value>().await.unwrap()[1], json!({ "id": "b", "name": "B", "group": "My models", "efforts": [], "more": false }));
    let id = a.new_story().await;
    assert!(json!(a.say(&id, json!({ "text": "Hello", "model": "b" })).await).to_string().contains("B answers."));
    assert!(*used.lock().unwrap() > 0);
    assert_eq!(a.post(&format!("/api/sessions/{id}/say"), json!({ "text": "Hello", "model": "--dangerous" })).await.status(), 400);
}
#[tokio::test]
async fn the_player_can_choose_how_long_an_answer_is() {
    let seen = Arc::new(Mutex::new(vec![]));
    struct Ear(Arc<Mutex<Vec<String>>>, Arc<dyn Model>);
    impl Model for Ear {
        fn call<'a>(&'a self, call: Call<'a>) -> futures::future::BoxFuture<'a, anyhow::Result<Reply>> { if call.role == Role::Act { self.0.lock().unwrap().push(call.prompt.clone()); } self.1.call(call) }
    }
    let a = app(None, vec![Choice { id: "b".into(), name: "B".into(), group: "My models".into(), model: Arc::new(Ear(seen.clone(), Arc::new(fake(j())))), budget: 9000, more: false }]).await;
    let id = a.new_story().await;
    a.say(&id, json!({ "text": "Hello", "model": "b" })).await;
    assert!(!seen.lock().unwrap().iter().any(|p| p.contains("this time.")));
    a.say(&id, json!({ "text": "Hello", "model": "b", "length": "long" })).await;
    assert!(seen.lock().unwrap().last().unwrap().contains("four to six sentences"));
    assert_eq!(a.post(&format!("/api/sessions/{id}/say"), json!({ "text": "Hello", "model": "b", "length": "huge" })).await.status(), 400);
}
#[tokio::test]
async fn the_chosen_effort_changes_only_the_writing_of_the_answer() {
    struct Deep(Arc<Mutex<Vec<(Role, String)>>>, Arc<dyn Model>);
    impl Model for Deep {
        fn call<'a>(&'a self, call: Call<'a>) -> futures::future::BoxFuture<'a, anyhow::Result<Reply>> { self.0.lock().unwrap().push((call.role, call.effort().into())); self.1.call(call) }
        fn efforts(&self) -> Vec<String> { vec!["high".into()] }
    }
    let seen = Arc::new(Mutex::new(vec![]));
    let a = app(None, vec![Choice { id: "b".into(), name: "B".into(), group: "My models".into(), model: Arc::new(Deep(seen.clone(), Arc::new(fake(j())))), budget: 9000, more: false }]).await;
    let id = a.new_story().await;
    a.say(&id, json!({ "text": "Hello", "model": "b", "effort": "high" })).await;
    let seen = seen.lock().unwrap().clone();
    assert!(seen.iter().any(|x| x.0 == Role::Act) && seen.iter().all(|x| x.1 == if x.0 == Role::Act { "high" } else { "low" }), "{seen:?}");
    assert_eq!(a.post(&format!("/api/sessions/{id}/say"), json!({ "text": "Hello", "model": "b", "effort": "--dangerous" })).await.status(), 400);
}
#[tokio::test]
async fn a_reloaded_screen_picks_up_the_answer_being_made() {
    struct Slow(Arc<Notify>, Arc<dyn Model>);
    impl Model for Slow { fn call<'a>(&'a self, call: Call<'a>) -> futures::future::BoxFuture<'a, anyhow::Result<Reply>> { Box::pin(async move { if call.role == Role::Act { self.0.notified().await; } self.1.call(call).await }) } }
    let go = Arc::new(Notify::new());
    let a = app(None, vec![Choice { id: "b".into(), name: "B".into(), group: "My models".into(), model: Arc::new(Slow(go.clone(), Arc::new(fake(j())))), budget: 9000, more: false }]).await;
    let id = a.new_story().await;
    let look = async || a.get(&format!("/api/sessions/{id}")).await.json::<Value>().await.unwrap();
    assert_eq!((look().await["answering"].clone(), a.get(&format!("/api/sessions/{id}/live")).await.status().as_u16()), (Value::Null, 404));
    drop(a.post(&format!("/api/sessions/{id}/say"), json!({ "text": "Hello", "model": "b", "key": "k1" })).await); // the page is reloaded
    assert_eq!(look().await["answering"], json!({ "text": "Hello", "after": 0, "key": "k1" }));
    let again = a.get(&format!("/api/sessions/{id}/live")).await;
    go.notify_one();
    let seen = rows(again).await;
    assert!(seen[0]["type"] == "thinking" && seen.iter().any(|x| x["type"] == "text") && seen.last().unwrap()["type"] == "session", "{seen:?}");
    let now = look().await;
    assert_eq!(a.post(&format!("/api/sessions/{id}/say"), json!({ "text": "Bye", "after": 0, "of": 0, "model": "b" })).await.status(), 409); // from a window that hasn't seen the turn
    assert_eq!((now["turns"].as_array().unwrap().len(), now["turns"][0]["key"].as_str(), now["answering"].clone()), (1, Some("k1"), Value::Null));
}
#[tokio::test]
async fn a_story_opens_in_the_language_of_the_screen_when_there_is_one() {
    let a = app(None, vec![]).await;
    let mut zh = drawn();
    (zh.title, zh.common) = ("信".into(), "这里是一座小岛，每天早上都有没有署名的信。".into());
    std::fs::write(a.dir.path().join("worlds/letters/world.zh.json"), json!(zh).to_string()).unwrap();
    let first = drawn();
    for (lang, title, id) in [("zh", "信", "zh"), ("ko", first.title.as_str(), first.lang().id), ("..%2fzh", first.title.as_str(), first.lang().id)] {
        let list: Value = a.get(&format!("/api/worlds?lang={lang}")).await.json().await.unwrap();
        assert_eq!((list.as_array().unwrap().len(), &list[0]["id"], &list[0]["title"], &list[0]["lang"]), (1, &json!("letters"), &json!(title), &json!(id)));
        let new: Value = a.post("/api/sessions", json!({ "world": "letters", "lang": lang })).await.json().await.unwrap();
        assert_eq!((&new["title"], &new["lang"]), (&json!(title), &json!(id)));
    }
    let list: Value = a.get("/api/sessions").await.json().await.unwrap();
    assert!(list.as_array().unwrap().iter().all(|s| s["world"] == "letters"));
}
#[tokio::test]
async fn a_world_saved_as_a_template_can_be_added_and_played() {
    let a = app(None, vec![]).await;
    let art = a.dir.path().join("worlds/letters/art");
    std::fs::create_dir_all(&art).unwrap();
    std::fs::write(art.join("moonsun~화남.png"), PNG).unwrap();
    let file = a.get("/api/worlds/letters/template").await.bytes().await.unwrap();
    let add = async |body: Vec<u8>| a.http.post(format!("{}/api/worlds", a.at)).header("content-type", "application/zip").body(body).send().await.unwrap();
    assert_eq!(add(file.to_vec()).await.json::<Value>().await.unwrap()["id"], "letters-2"); // the one already here is left alone
    assert_eq!(std::fs::read(a.dir.path().join("worlds/letters-2/art/moonsun~화남.png")).unwrap(), PNG);
    assert_eq!(a.post("/api/sessions", json!({ "world": "letters-2" })).await.status(), 201);
    let id = a.new_story().await;
    a.say(&id, json!({ "text": "My secret word" })).await;
    let has = |zip: &[u8]| zip.windows(11).any(|x| x == b"story.jsonl"); // names are stored as they are
    let (plain, whole) = (a.get("/api/worlds/letters/template").await.bytes().await.unwrap(), a.get(&format!("/api/sessions/{id}/template")).await.bytes().await.unwrap());
    assert_eq!((has(&plain), has(&whole)), (false, true)); // the memory goes along only when asked for
    let got = add(whole.to_vec()).await.json::<Value>().await.unwrap();
    let copy = a.get(&format!("/api/sessions/{}", got["session"].as_str().unwrap())).await.json::<Value>().await.unwrap();
    assert!(got["session"] != json!(id) && copy["turns"][0]["player"] == "My secret word");
    assert_eq!(add(b"not a zip".to_vec()).await.status(), 400);
    assert_eq!(a.get("/api/worlds/..%2Fsessions/template").await.status(), 404);
}
/// Answers every address with what `f` says, and remembers what was asked for.
async fn far(f: impl Fn(&str) -> (u16, String, Vec<u8>) + Send + 'static) -> (String, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (at, asked) = (format!("http://{}", l.local_addr().unwrap()), Arc::new(Mutex::new(Vec::new())));
    let log = asked.clone();
    tokio::spawn(async move { loop {
        let (mut s, _) = l.accept().await.unwrap();
        let mut got = Vec::new();
        while !got.ends_with(b"\r\n\r\n") { let mut b = [0; 1024]; let n = s.read(&mut b).await.unwrap(); if n == 0 { break; } got.extend_from_slice(&b[..n]); }
        let Some(path) = String::from_utf8_lossy(&got).split(' ').nth(1).map(str::to_string) else { continue };
        log.lock().unwrap().push(path.clone());
        let (status, head, body) = f(&path);
        let _ = s.write_all(format!("HTTP/1.1 {status} x\r\n{head}Connection: close\r\n\r\n").as_bytes()).await;
        let _ = s.write_all(&body).await;
    } });
    (at, asked)
}
#[tokio::test]
async fn a_story_is_added_by_its_address_only_as_it_was_published() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("letters")).unwrap();
    std::fs::write(dir.path().join("letters/world.json"), json!(letters()).to_string()).unwrap();
    let file = pack(&dir.path().join("letters"), None).unwrap();
    let (other, other_asked) = far(|_| (200, String::new(), vec![])).await;
    let (at, asked) = far(move |path| {
        let (id, get) = path.strip_prefix("/api/stories/").map(|x| x.split_once('/').map_or((x, false), |x| (x.0, true))).unwrap();
        if id == "none" { return (404, String::new(), b"{}".to_vec()); }
        if id == "moved" || get && id == "moved-file" { return (302, format!("Location: {other}{path}\r\n"), vec![]); }
        if get { return (200, String::new(), file.clone()); }
        let size = match id { "huge" => MAX + 1, "more" => file.len() - 1, _ => file.len() };
        let sum = if id == "changed" { "0".repeat(64) } else { sha(&file) };
        (200, String::new(), json!({ "id": "../x", "title": "Letters", "about": "A page.", "author": { "name": "Ann", "url": null }, "license": "CC BY 4.0", "size": size, "sha256": sum, "download": "http://evil.test/x", "stars": 1 }).to_string().into_bytes())
    }).await;
    let a = app_with(None, vec![], &at).await;
    let add = async |from: String| { let r = a.post("/api/worlds", json!({ "from": from })).await; (r.status().as_u16(), r.json::<Value>().await.unwrap()) };
    let worlds = || std::fs::read_dir(a.dir.path().join("worlds")).unwrap().count();

    let card = a.get("/api/stories/good-one").await.json::<Value>().await.unwrap();
    assert_eq!((&card["id"], &card["title"], &card["author"]["name"], &card["license"]), (&json!("good-one"), &json!("Letters"), &json!("Ann"), &json!("CC BY 4.0")));
    assert_eq!(a.get(&format!("/api/stories/{}", format!("{at}/stories/good-one").replace(':', "%3A").replace('/', "%2F"))).await.status(), 200);
    assert_eq!(worlds(), 1); // looking adds nothing
    asked.lock().unwrap().clear();
    let (status, got) = add(format!("{at}/stories/good-one?from=friend#top")).await;
    assert_eq!((status, &got["id"], &got["session"]), (201, &json!("letters-2"), &Value::Null));
    assert_eq!(*asked.lock().unwrap(), ["/api/stories/good-one", "/api/stories/good-one/download"]);
    assert_eq!(worlds(), 2);

    for (id, status) in [("changed", 502), ("huge", 502), ("more", 502), ("moved", 502), ("moved-file", 502), ("none", 404)] { assert_eq!(add(format!("{at}/stories/{id}")).await.0, status, "{id}"); }
    assert!(!asked.lock().unwrap().contains(&"/api/stories/huge/download".to_string()));
    assert!(other_asked.lock().unwrap().is_empty());

    asked.lock().unwrap().clear();
    let host = at.trim_start_matches("http://");
    for from in ["https://evil.test/stories/good-one".into(), format!("https://{host}/stories/good-one"), format!("http://me:pw@{host}/stories/good-one"), format!("http://{host}@evil.test/stories/good-one"), format!("{at}/stories/../api/good-one"), format!("{at}/stories/good-one/download"), format!("{at}/stories/%2e%2e%2fgood"), format!("{at}/stories/Good"), format!("{at}/stories/ab"), format!("{at}/publish"), "file:///etc/passwd".into(), "../good-one".into(), String::new()] { assert_eq!(add(from.clone()).await.0, 400, "{from}"); }
    assert_eq!(a.post("/api/worlds", json!({})).await.status(), 400);
    let from = |r: reqwest::RequestBuilder, k: &str, v: &str| r.header(k, v).send();
    let body = json!({ "from": format!("{at}/stories/good-one") });
    assert_eq!(from(a.http.post(format!("{}/api/worlds", a.at)).json(&body), "origin", "https://evil.test").await.unwrap().status(), 403);
    assert_eq!(from(a.http.post(format!("{}/api/worlds", a.at)).body(body.to_string()), "content-type", "text/plain").await.unwrap().status(), 415); // what a plain form can send
    for x in ["stories/good-one", "models", "sessions/any/curtain"] { assert_eq!(from(a.http.get(format!("{}/api/{x}", a.at)), "sec-fetch-site", "cross-site").await.unwrap().status(), 403, "{x}"); }
    assert!(asked.lock().unwrap().is_empty()); // none of these left the engine
    assert_eq!(worlds(), 2);
    assert!(a.get("/").await.headers()["content-security-policy"].to_str().unwrap().contains("frame-ancestors 'self' http://my-ui.test")); // nor can a click be stolen
}
#[test]
fn stories_come_over_https_or_from_this_computer() {
    for x in [HOME, "http://127.0.0.1:8787", "http://localhost:1", "http://[::1]:1"] { assert!(Stories::new(x).is_ok(), "{x}"); }
    for x in ["http://storyajar.com", "http://127.0.0.1.evil.test", "ftp://localhost", "https://a.test/x", "https://me@a.test", "x"] { assert!(Stories::new(x).is_err(), "{x}"); }
}
#[tokio::test]
async fn once_drawn_the_speaker_comes_with_a_picture_address() {
    let go = Arc::new(Notify::new());
    let a = app(Some(Arc::new(Pen(|_: &str| PNG.to_vec(), Some(go.clone())))), vec![]).await;
    let id = a.new_story().await;
    let first = a.post("/api/worlds/letters/art", json!({})).await;
    assert_eq!(a.post("/api/worlds/letters/art", json!({})).await.status(), 409);
    go.notify_one();
    let art = rows(first).await.last().unwrap()["art"].clone();
    assert_eq!((&art["total"], &art["ready"], &art["stale"], &art["canDraw"]), (&json!(2), &json!(2), &json!(0), &json!(true))); // an older screen reads these
    let said = a.say(&id, json!({ "text": "Hello" })).await;
    let url = said.iter().find(|e| e["type"] == "speaker").unwrap()["portrait"].as_str().unwrap();
    assert_eq!(said.last().unwrap()["session"]["turns"][0]["lines"][0]["portrait"], url);
    let r = a.get(url).await;
    assert_eq!(r.headers()["content-type"], "image/png");
    assert_eq!(r.bytes().await.unwrap().as_ref(), PNG);
    assert_eq!(a.get("/api/worlds/letters/art/made").await.status(), 404);
}
async fn paint(d: &Path, w: &World, pen: &dyn ImageModel, stale: bool) -> usize {
    let failed = Mutex::new(0);
    let order = Order { kinds: vec![Kind::Portrait], stale, max: usize::MAX };
    draw(d, w, pen, &order, &Default::default(), &Default::default(), &|e| if matches!(e, Drawing::Failed { .. }) { *failed.lock().unwrap() += 1 }).await.unwrap();
    failed.into_inner().unwrap()
}
#[tokio::test]
async fn only_missing_pictures_are_drawn_and_a_persons_own_is_never_overwritten() {
    let (d, mut w) = (tempfile::tempdir().unwrap(), drawn());
    w.characters[0].id = "문선".into();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    let pen = Pen(move |p: &str| { log.lock().unwrap().push(p.to_string()); PNG.to_vec() }, None);
    std::fs::create_dir(d.path().join("art")).unwrap();
    std::fs::write(d.path().join("art/\u{1106}\u{116e}\u{11ab}\u{1109}\u{1165}\u{11ab}.webp"), "drawn by a person").unwrap(); // the name of 문선 the way a Mac spells it (NFD)
    paint(d.path(), &w, &pen, false).await;
    let (all, prompt) = (asked.lock().unwrap().clone(), portrait_prompt("navy raincoat", w.art.as_ref().map(|a| a.style.as_str())));
    assert!(all.len() == 1 && all[0].starts_with(&prompt) && all[0].contains("nobody who looks like a real person"), "{all:?}");
    let n = art_of(d.path(), &w, true);
    assert_eq!((n.total, n.ready, n.stale), (2, 2, 0)); // the rules aren't part of what made.json remembers, so older pictures stay up to date
    paint(d.path(), &w, &pen, true).await;
    assert_eq!(asked.lock().unwrap().len(), 1);
    for c in &mut w.characters { c.look = c.look.take().map(|x| x + ", hat"); }
    assert_eq!(art_of(d.path(), &w, true).stale, 1);
    paint(d.path(), &w, &pen, true).await;
    assert_eq!(asked.lock().unwrap().len(), 2);
    assert_eq!(std::fs::read_to_string(&portraits(d.path())["문선"].0).unwrap(), "drawn by a person");
}
#[tokio::test]
async fn one_failed_picture_does_not_stop_the_rest_and_non_pictures_are_not_saved() {
    let d = tempfile::tempdir().unwrap();
    let pen = Pen(|p: &str| if p.contains("grey hair") { b"<svg onload=x>".to_vec() } else { PNG.to_vec() }, None);
    assert_eq!(paint(d.path(), &drawn(), &pen, false).await, 1);
    assert_eq!(art_of(d.path(), &drawn(), true).ready, 1);
    let mut big = PNG.to_vec();
    big.resize(11 * 1024 * 1024, 0);
    assert_eq!((kind_of(&PNG), kind_of(&big)), (Some("png"), None));
}
#[tokio::test]
async fn the_command_adapter_reads_standard_input_and_reports_why_it_failed() {
    let call = ImageCall { v: 1, kind: "portrait", prompt: "'; echo leaked #".into(), width: 8, height: 8, references: vec![] };
    let pen = |line: &str| Command { line: line.into(), references: false };
    assert_eq!(String::from_utf8(pen("cat").draw(&call).await.unwrap()).unwrap(), r##"{"v":1,"kind":"portrait","prompt":"'; echo leaked #","width":8,"height":8}"##); // what scripts have always read
    assert!(pen("echo out of memory >&2 && exit 3").draw(&call).await.unwrap_err().to_string().contains("out of memory"));
    let got = Mutex::new(String::new());
    let grow = |x: &str| *got.lock().unwrap() += x;
    let mut c = Call::new(Role::Act, "'; echo leaked #", "Hello");
    c.on_text = Some(&grow);
    let r = Script { line: if cfg!(windows) { "cat& echo.& echo \"second line\"" } else { "cat; echo; echo '\"second line\"'" }.into(), efforts: vec![] }.call(c).await.unwrap().text;
    assert!(r.ends_with("\n\"second line\"") && r.contains("\"role\":\"act\"") && r == *got.lock().unwrap());
    assert!(Script { line: "echo no key >&2 && exit 1".into(), efforts: vec![] }.call(Call::new(Role::Act, "", "")).await.unwrap_err().to_string().contains("no key"));
}
#[tokio::test]
async fn connects_to_a_local_model_that_speaks_the_openai_shape() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move { loop {
        let (mut s, _) = l.accept().await.unwrap();
        let mut got = Vec::new();
        let body = loop {
            let mut b = [0; 4096];
            let n = s.read(&mut b).await.unwrap();
            got.extend_from_slice(&b[..n]);
            let text = String::from_utf8_lossy(&got).into_owned();
            if let Some((_, x)) = text.split_once("\r\n\r\n") && serde_json::from_str::<Value>(x).is_ok() { break x.to_string(); }
        };
        let parts = if body.contains("response_format") { ["thinking {\"a\"", ":1} end"] } else { ["안", "녕"] };
        let out: String = parts.iter().map(|x| format!("data: {}\n\n", json!({ "choices": [{ "delta": { "content": x } }] }))).collect::<String>() + "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":7}}\n\ndata: [DONE]\n";
        s.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n").await.unwrap();
        for piece in out.as_bytes().chunks(5) { s.write_all(piece).await.unwrap(); s.flush().await.unwrap(); } // one letter arrives split in two
    } });
    let m = OpenAi { url: format!("http://127.0.0.1:{port}/v1/"), model: "x".into(), key: None, efforts: vec![], service: false };
    let got = Mutex::new(String::new());
    let grow = |x: &str| *got.lock().unwrap() += x;
    let mut c = Call::new(Role::Act, "", "");
    c.on_text = Some(&grow);
    assert_eq!(m.call(c).await.unwrap(), Reply { text: "안녕".into(), tokens: 7.into() });
    assert_eq!(*got.lock().unwrap(), "안녕");
    assert_eq!(m.call(Call::new(Role::Judge, "", "").json(json!({}))).await.unwrap().text, "{\"a\":1}");
}

#[tokio::test]
async fn a_world_may_be_as_long_as_it_takes_and_an_answer_cut_short_says_so() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let asked = Arc::new(Mutex::new(Vec::<Value>::new()));
    let log = asked.clone();
    tokio::spawn(async move { loop {
        let (mut s, _) = l.accept().await.unwrap();
        let mut got = Vec::new();
        let body: Value = loop {
            let mut b = [0; 4096];
            let n = s.read(&mut b).await.unwrap();
            got.extend_from_slice(&b[..n]);
            if let Some((_, x)) = String::from_utf8_lossy(&got).split_once("\r\n\r\n") && let Ok(x) = serde_json::from_str(x) { break x; }
        };
        log.lock().unwrap().push(body);
        s.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"{\\\"a\\\":{}\"}}]}\n\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n").await.unwrap();
    } });
    let m = OpenAi { url: format!("http://127.0.0.1:{port}/v1"), model: "x".into(), key: None, efforts: vec![], service: false };
    for role in [Role::Write, Role::Judge] { assert!(m.call(Call::new(role, "", "").json(json!({}))).await.unwrap_err().to_string().contains("length limit")); }
    assert_eq!(m.call(Call::new(Role::Act, "", "")).await.unwrap().text, "{\"a\":{}");
    assert_eq!(asked.lock().unwrap().iter().map(|b| b["max_tokens"].as_i64()).collect::<Vec<_>>(), [None, Some(2000), Some(2000)]);
}
#[tokio::test]
async fn the_roll_is_sent_in_words_before_the_answer_and_again_with_the_turn() {
    let a = app(None, vec![]).await;
    let mut w = drawn();
    w.rules = serde_json::from_value(json!({ "startsAt": "21:00", "stats": [{ "id": "might", "text": "Strength", "start": 30 }], "points": 0, "body": 0, "coins": [], "purse": 0, "items": [], "hero": "Who are you?" })).unwrap();
    std::fs::write(a.dir.path().join("worlds/letters/world.json"), json!(w).to_string()).unwrap();
    a.set(fake(Judgement { attempt: Some(Attempt { stat: "might".into(), difficulty: Difficulty::Normal, danger: false }), ..j() }));
    let id = a.new_story().await;
    let sent = a.say(&id, json!({ "text": "I force the door" })).await;
    let nth = |kind: &str| sent.iter().position(|x| x["type"] == kind).unwrap();
    assert!(nth("ruling") < nth("text"));
    let (early, late) = (&sent[nth("ruling")]["notice"], &sent[nth("done")]["session"]["turns"][0]["notices"][0]);
    assert!(early["text"].as_str().unwrap().contains("might"));
    for k in ["kind", "label", "text"] { assert_eq!(early[k], late[k]); }
}
#[tokio::test]
async fn a_screen_gets_the_act_the_crisis_and_the_pictures_that_exist() {
    let a = app(None, vec![]).await;
    let mut w = drawn();
    w.characters[1].moods = xs(&["startled", "calm"]);
    w.rules = serde_json::from_value(json!({ "startsAt": "21:00", "stats": [], "points": 0, "body": 0, "coins": [], "purse": 0, "items": [], "hero": "Who are you?" })).unwrap();
    w.acts = serde_json::from_value(json!([{ "id": "one", "title": "The first night", "text": "About it", "until": "It is over" }])).unwrap();
    w.events = serde_json::from_value(json!([{ "id": "fire", "who": null, "act": "one", "text": "Smoke", "crisis": { "title": "Fire", "turns": 2, "solve": "put it out", "fails": "It burns down" } }])).unwrap();
    let dir = a.dir.path().join("worlds/letters");
    std::fs::write(dir.join("world.json"), json!(w).to_string()).unwrap();
    std::fs::create_dir_all(dir.join("art")).unwrap();
    for f in ["jay~startled.png", "~cover.png", "~fire.png", "@Gatekeeper.png"] { std::fs::write(dir.join("art").join(f), PNG).unwrap(); }
    let id = a.new_story().await;
    let get = |v: Value, k: &str| v[k].clone();
    let v: Value = a.get(&format!("/api/sessions/{id}")).await.json().await.unwrap();
    assert_eq!((get(v.clone(), "act"), get(v.clone(), "crisis")), (json!({ "n": 1, "of": 1, "title": "The first night" }), Value::Null));
    let moods = v["cast"][1]["moods"].as_object().unwrap();
    assert_eq!(moods.keys().collect::<Vec<_>>(), ["startled"]);
    assert_eq!(v["extras"].as_object().unwrap().len(), 1);
    for x in [&moods["startled"], &v["cover"], &v["extras"]["Gatekeeper"]] { assert_eq!(a.get(x.as_str().unwrap()).await.status(), 200); }
    a.set(fake(Judgement { event: Some("fire".into()), ..j() }));
    let mut sent = vec![];
    for _ in 0..3 { sent.push(a.say(&id, json!({ "text": "I look around the room" })).await); }
    let v: Value = a.get(&format!("/api/sessions/{id}")).await.json().await.unwrap();
    let how: Vec<&Value> = v["turns"].as_array().unwrap().iter().map(|t| &t["crisis"]["how"]).collect();
    let at = how.iter().position(|x| *x == "began").expect("the crisis never began");
    assert!(v["crisis"].is_null() || v["crisis"]["title"] == "Fire", "{at} {how:?}");
    let scene = v["turns"][at]["scene"].as_str().expect("the turn of an event shows the event's picture");
    assert!(scene.contains("fire"), "{scene}");
    let nth = |kind: &str| sent[at].iter().position(|x| x["type"] == kind);
    assert_eq!(sent[at][nth("scene").unwrap()]["scene"], scene);
    assert!(nth("scene") < nth("text"), "the picture has to come before the words, or it pushes them down");
    assert_eq!((&v["turns"][at]["notices"][0]["kind"], &v["turns"][at]["notices"][0]["text"]), (&json!("crisis"), &json!("Fire")));
    assert_eq!(a.get(scene).await.status(), 200);
}
#[tokio::test]
async fn each_turn_says_whose_view_changed_and_who_was_there() {
    let a = app(None, vec![]).await;
    let mut w = drawn();
    w.rules = serde_json::from_value(json!({ "startsAt": "21:00", "stats": [], "points": 0, "body": 0, "coins": [], "purse": 0, "items": [], "hero": "Who are you?", "gauges": [{ "id": "Fame", "text": "How well the town knows you. A brave act moves it by 5.", "start": 3, "max": 100 }] })).unwrap();
    std::fs::write(a.dir.path().join("worlds/letters/world.json"), json!(w).to_string()).unwrap();
    let id = a.new_story().await;
    // what the clerk reads from each answer, and who the judge puts in the scene
    let turn = async |text: &str, after: usize, ties: Value, here: &[&str], hears: &[&str]| -> Value {
        let judged = Judgement { present: xs(here), hearers: xs(hears), speakers: vec![], underlying: "what only the judge knows".into(), ..j() };
        a.set(Ask(move |c: &Call| Ok(if c.system.contains("You are the judge") { json!(judged).to_string() }
            else if c.system.contains("You are the clerk") { json!({ "notes": [], "tally": { "minutes": 5, "spot": "", "coins": [], "items": [], "marks": [], "goals": [], "done": [], "rest": "none", "ties": ties } }).to_string() }
            else if c.system.contains("three things they could do next") { json!({ "choices": [] }).to_string() }
            else if c.schema.is_some() { json!(Review::default()).to_string() } else { "Fine.".into() })));
        a.say(&id, json!({ "text": text, "after": after })).await.pop().unwrap()["session"].clone()
    };
    let tie = |who: &str, bond: &str, text: &str| json!({ "who": who, "bond": bond, "text": text });
    turn("one", 0, json!([tie("Moonsun", "stranger", "wary"), tie("a man in a hood", "stranger", "curious")]), &["moonsun", "jay"], &["moonsun"]).await;
    turn("two", 1, json!([tie("Moonsun", "", "wary")]), &["jay"], &["jay"]).await;
    let v = turn("three", 2, json!([tie("Moonsun", "", "amused")]), &["moonsun"], &["moonsun"]).await;
    let ties = |v: &Value| v["turns"].as_array().unwrap().iter().map(|t| t["ties"].clone()).collect::<Vec<_>>();
    let first = json!([tie("Moonsun", "stranger", "wary"), tie("a man in a hood", "stranger", "curious")]);
    assert_eq!(ties(&v), [first.clone(), json!([]), json!([tie("Moonsun", "stranger", "amused")])]); // said again unchanged is no change, and the bond that stayed comes along
    assert_eq!(v["turns"][2]["changes"], json!(["Moonsun: stranger; amused"])); // the words for people stay as they were
    let here = |v: &Value, i: usize| v["turns"][i]["present"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!((here(&v, 0), here(&v, 1), here(&v, 2)), (xs(&["moonsun", "jay"]), xs(&["jay"]), xs(&["moonsun"])));
    assert_eq!(v["turns"][0]["present"][0].as_object().unwrap().keys().collect::<Vec<_>>(), ["id", "name", "portrait"]); // not who overheard, and nothing else the judge wrote
    assert!(!v.to_string().contains("what only the judge knows") && !v.to_string().contains("hearers"));
    a.set(fake(Judgement { present: xs(&["moonsun", "jay"]), hearers: xs(&["moonsun"]), gone: xs(&["jay"]), ..j() }));
    let v = a.say(&id, json!({ "text": "four" })).await.pop().unwrap()["session"].clone();
    assert_eq!(here(&v, 3), xs(&["moonsun"])); // Jay wasn't there before or after, so only the judge knows he passed through
    let v = turn("another two", 1, json!([tie("Jay", "neighbour", "glad")]), &["jay"], &["jay"]).await; // rewinding takes later changes with it
    assert_eq!(ties(&v), [first, json!([tie("Jay", "neighbour", "glad")])]);
    assert_eq!(v["sheet"]["ties"].as_array().unwrap().iter().map(|t| t["text"].as_str().unwrap()).collect::<Vec<_>>(), ["wary", "curious", "glad"]);
    assert_eq!(v["sheet"]["gauges"], json!([{ "id": "Fame", "now": 3, "max": 100, "moves": true, "text": "How well the town knows you." }])); // what it means, not how the clerk counts it
}
#[tokio::test]
async fn a_story_without_adventure_rules_has_people_there_but_no_ties() {
    let a = app(None, vec![]).await;
    let id = a.new_story().await;
    let v = a.say(&id, json!({ "text": "one" })).await.pop().unwrap()["session"].clone();
    assert_eq!((&v["turns"][0]["ties"], v["turns"][0]["present"].as_array().unwrap().len()), (&json!([]), 2));
}

/// Remembers every request, and answers when it is let.
struct Brush { asked: Mutex<Vec<ImageCall>>, go: Option<Arc<Notify>>, faces: bool, fail: Mutex<Option<&'static str>> }
fn brush(go: Option<Arc<Notify>>, faces: bool) -> Arc<Brush> { Arc::new(Brush { asked: Default::default(), go, faces, fail: Default::default() }) }
impl Brush { fn asked(&self) -> Vec<ImageCall> { self.asked.lock().unwrap().clone() } }
impl ImageModel for Brush {
    fn references(&self) -> bool { self.faces }
    fn draw<'a>(&'a self, c: &'a ImageCall) -> BoxFuture<'a, Result<Vec<u8>>> { Box::pin(async move {
        self.asked.lock().unwrap().push(c.clone());
        if let Some(n) = &self.go { n.notified().await; }
        match *self.fail.lock().unwrap() { Some(why) => Err(anyhow::anyhow!(why)), None => Ok(PNG.to_vec()) }
    }) }
}
impl App {
    async fn see(&self, path: &str) -> Value { self.get(path).await.json().await.unwrap() }
    async fn delete(&self, path: &str) -> u16 { self.http.delete(format!("{}{path}", self.at)).send().await.unwrap().status().as_u16() }
    /// Waits until the pictures of a session are as `f` says.
    async fn until(&self, id: &str, f: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..200 { let x = self.see(&format!("/api/sessions/{id}/art")).await; if f(&x) { return x; } tokio::time::sleep(std::time::Duration::from_millis(20)).await; }
        panic!("never came: {}", self.see(&format!("/api/sessions/{id}/art")).await)
    }
}
#[tokio::test]
async fn a_scene_is_drawn_while_the_story_goes_on_and_stays_with_its_turn() {
    let (go, id);
    let pen = brush(Some({ go = Arc::new(Notify::new()); go.clone() }), false);
    let a = app(Some(pen.clone()), vec![]).await;
    id = a.new_story().await;
    let at = format!("/api/sessions/{id}/art");
    a.say(&id, json!({ "text": "One" })).await;
    for bad in [json!({}), json!({ "turn": 1 }), json!({ "turn": -1 }), json!({ "turn": 0, "with": "rm -rf" })] { assert_eq!(a.post(&at, bad.clone()).await.status(), 400, "{bad}"); }
    assert_eq!(a.post(&at, json!({ "turn": 0 })).await.status(), 202);
    assert_eq!(a.post(&at, json!({ "turn": 0 })).await.status(), 409); // two quick presses are one picture
    a.say(&id, json!({ "text": "Two" })).await; // nobody waits for it
    assert_eq!(a.see(&at).await["scene"], json!({ "turn": 0, "drawing": true, "why": null }));
    go.notify_one();
    let first = a.until(&id, |x| x["pictures"][0].is_string()).await["pictures"][0].as_str().unwrap().to_string();
    assert_eq!(a.get(&first).await.bytes().await.unwrap().as_ref(), PNG);
    assert_eq!(a.see(&format!("/api/sessions/{id}")).await["turns"][0]["picture"], first);
    assert_eq!(pen.asked().len(), 1);

    // drawn again, the old one stays until the new one is there. A failure leaves it
    *pen.fail.lock().unwrap() = Some("no credit left");
    a.post(&at, json!({ "turn": 0 })).await;
    go.notify_one();
    let x = a.until(&id, |x| x["scene"]["why"].is_string()).await;
    assert_eq!((&x["scene"]["why"], &x["pictures"][0]), (&json!("no credit left"), &json!(first)));
    *pen.fail.lock().unwrap() = None;
    a.post(&at, json!({ "turn": 0 })).await;
    go.notify_one();
    let second = a.until(&id, |x| x["scene"].is_null() && x["pictures"][0] != json!(first)).await["pictures"][0].as_str().unwrap().to_string();
    assert_eq!(a.get(&first).await.status(), 404);

    // stopped, nothing comes
    a.post(&at, json!({ "turn": 1 })).await;
    assert_eq!(a.delete(&at).await, 200);
    go.notify_one();
    assert_eq!(a.until(&id, |x| x["scene"].is_null()).await["pictures"], json!([second, null]));

    // another server finds it in the folder, and the story file knows nothing of it
    let files = Files(a.dir.path().join("sessions"));
    let text = files.read(&id).await.unwrap().unwrap();
    assert!(!text.contains("png") && files.pictures(&id).await.unwrap().unwrap().len() == 1 && files.list().await.unwrap() == [id.clone()]);
    let store = Store::new(Arc::new(files), a.dir.path().join("worlds"));
    assert!(second.ends_with(&store.get(&id).await.unwrap().unwrap().easel().pictures[0]));

    // a turn that was rewound away takes its picture with it
    a.say(&id, json!({ "text": "Another one", "after": 0 })).await;
    assert_eq!(a.see(&at).await["pictures"], json!([null]));
    a.post(&at, json!({ "turn": 0 })).await;
    go.notify_one(); // the permit left by the stopped one is used up here, so one more
    go.notify_one();
    let third = a.until(&id, |x| x["pictures"][0].is_string()).await["pictures"][0].as_str().unwrap().to_string();
    assert_eq!((a.delete(&third).await, a.delete(&third).await, a.delete(&format!("{at}/..%2f..%2fx")).await), (200, 404, 404));
    assert_eq!(a.see(&at).await["pictures"], json!([null]));
}
#[tokio::test]
async fn the_pictures_of_a_removed_story_are_kept_aside_with_it() {
    let go = Arc::new(Notify::new());
    let a = app(Some(brush(Some(go.clone()), false)), vec![]).await;
    let id = a.new_story().await;
    a.say(&id, json!({ "text": "One" })).await;
    a.post(&format!("/api/sessions/{id}/art"), json!({ "turn": 0 })).await;
    go.notify_one();
    a.until(&id, |x| x["pictures"][0].is_string()).await;
    a.post(&format!("/api/sessions/{id}/art"), json!({ "turn": 0 })).await; // still being drawn when the story goes
    let sessions = a.dir.path().join("sessions");
    std::fs::create_dir_all(sessions.join(format!("removed/{id}.art"))).unwrap(); // left from an earlier time
    std::fs::write(sessions.join(format!("removed/{id}.art/old.png")), PNG).unwrap();
    assert_eq!(a.delete(&format!("/api/sessions/{id}")).await, 200);
    go.notify_one();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert!(!sessions.join(format!("{id}.art")).exists());
    assert_eq!(std::fs::read_dir(sessions.join(format!("removed/{id}.art"))).unwrap().count(), 2);
}
/// Everything the player hasn't seen carries a word that must never reach the image model.
#[tokio::test]
async fn a_scene_is_made_only_from_what_is_on_the_screen() {
    let mut v = json!(drawn());
    fn hide(v: &mut Value, at: &str) {
        match v {
            Value::Object(m) => for (k, x) in m.iter_mut() { hide(x, k); },
            Value::Array(xs) => for x in xs { hide(x, at); },
            Value::String(x) if !["id", "place", "places", "present", "knownBy", "contradictedBy", "exposedBy", "who", "act", "name"].contains(&at) => *x = format!("SECRET {x}"),
            _ => {}
        }
    }
    hide(&mut v, "");
    let mut w: World = serde_json::from_value(v).unwrap();
    w.characters[0].look = Some("grey hair".into());
    w.characters[1].look = Some("navy raincoat".into());
    w.art = Some(ArtStyle { style: "ink".into() });
    for p in &mut w.places { p.sight = Some(format!("the sight of {}", p.id)); }
    w.places[1].name = "SECRET place".into();
    let judged = Judgement { underlying: "SECRET wish".into(), event: Some("SECRET-event".into()), stale: xs(&["SECRET"]), ..j() };
    let mut one = t("I knock", judged, Review { slips: xs(&["SECRET slip"]), ..Default::default() });
    one.lines.push(Line { speaker: None, text: "SECRET fact".into(), fact: Some("f".into()) });
    let mut two = plain("SECRET, said later");
    two.lines[0].text = "SECRET answer".into();
    let mut g = on(w, vec![one, two]);
    g.me = Some("SECRET past".into());
    g.world.characters[0].name = "Moonsun".into();
    let said = scene_call(&g, 0, None).unwrap().prompt;
    assert!(!said.contains("SECRET"), "{said}");
    assert!(["I knock", "Hm.", "grey hair", "the sight of post-office", "ink", "never recognisable", "nothing sexual"].iter().all(|x| said.contains(x)), "{said}");
    assert!(!said.contains("Jay") && !said.contains("navy raincoat"), "{said}"); // the judge knows Jay is here, but the screen hasn't named him
    g.turns[0].lines[0].text = "Jayne is behind you.".into();
    assert!(!scene_call(&g, 0, None).unwrap().prompt.contains("navy raincoat")); // someone else
    g.turns[0].lines[0].text = "Jay is behind you.".into();
    assert!(scene_call(&g, 0, None).unwrap().prompt.contains("navy raincoat"));
    g.as_ = Some("jay".into()); // now Jay is the player
    assert!(!scene_call(&g, 0, None).unwrap().prompt.contains("navy raincoat"));
}
#[tokio::test]
async fn a_scene_that_waited_is_not_paid_for_once_its_turn_or_its_story_is_gone() {
    let go = Arc::new(Notify::new());
    let pen = brush(Some(go.clone()), false);
    let a = app(Some(pen.clone()), vec![]).await;
    let (one, two) = (a.new_story().await, a.new_story().await);
    for id in [&one, &two] { a.say(id, json!({ "text": "One" })).await; }
    let batch = tokio::spawn(a.http.post(format!("{}/api/worlds/letters/art", a.at)).json(&json!({ "max": 1 })).send());
    while pen.asked().is_empty() { tokio::time::sleep(std::time::Duration::from_millis(5)).await; } // it holds the only pen
    for id in [&one, &two] { assert_eq!(a.post(&format!("/api/sessions/{id}/art"), json!({ "turn": 0 })).await.status(), 202); }
    a.say(&one, json!({ "text": "Another one", "after": 0 })).await;
    assert_eq!(a.delete(&format!("/api/sessions/{two}")).await, 200);
    go.notify_one();
    batch.await.unwrap().unwrap().text().await.unwrap();
    let at = format!("/api/sessions/{one}/art");
    a.post(&at, json!({ "turn": 0 })).await; // the next in line, so the others had their turn
    go.notify_one();
    a.until(&one, |x| x["pictures"][0].is_string()).await;
    assert_eq!(pen.asked().iter().map(|c| c.kind).collect::<Vec<_>>(), ["portrait", "scene"]);
}
/// A storage from before there were pictures.
struct Old(Files);
impl Storage for Old {
    fn list(&self) -> BoxFuture<'_, Result<Vec<String>>> { self.0.list() }
    fn read<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<Option<String>>> { self.0.read(id) }
    fn write<'a>(&'a self, id: &'a str, text: &'a str) -> BoxFuture<'a, Result<()>> { self.0.write(id, text) }
    fn append<'a>(&'a self, id: &'a str, text: &'a str) -> BoxFuture<'a, Result<()>> { self.0.append(id, text) }
    fn remove<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<()>> { self.0.remove(id) }
}
#[tokio::test]
async fn a_storage_without_pictures_still_keeps_stories_and_says_so_before_anything_is_drawn() {
    let a = app(None, vec![]).await;
    let id = a.new_story().await;
    let at = a.dir.path().join("sessions");
    for (storage, keeps) in [(Arc::new(Old(Files(at.clone()))) as Arc<dyn Storage>, false), (Arc::new(Files(at)), true)] {
        let store = Store::new(storage, a.dir.path().join("worlds"));
        assert_eq!(store.keeps_pictures(&*store.get(&id).await.unwrap().unwrap()).await.unwrap(), keeps);
    }
}
#[test]
fn a_place_never_takes_the_name_of_the_cover_or_of_an_event() {
    let d = tempfile::tempdir().unwrap();
    let mut w: World = serde_json::from_str(&std::fs::read_to_string("worlds/wrong-umbrella/world.json").unwrap()).unwrap();
    for p in &mut w.places { p.sight = Some("a hall".into()); }
    let (one, two) = (w.places[0].id.clone(), w.places[1].id.clone());
    assert!(needs(d.path(), &w, &format!("~{one}"), false));
    w.places[0].id = "cover".into();
    w.events[0].id = two.clone();
    assert!(!needs(d.path(), &w, "~cover", false) && !needs(d.path(), &w, &format!("~{two}"), false));
}
#[tokio::test]
async fn portraits_go_along_only_to_a_model_that_can_use_them() {
    for faces in [true, false] {
        let pen = brush(None, faces);
        let a = app(Some(pen.clone()), vec![]).await;
        let art = a.dir.path().join("worlds/letters/art");
        std::fs::create_dir_all(&art).unwrap();
        for x in ["moonsun.png", "jay.png"] { std::fs::write(art.join(x), PNG).unwrap(); }
        let id = a.new_story().await;
        a.say(&id, json!({ "text": "One" })).await;
        a.post(&format!("/api/sessions/{id}/art"), json!({ "turn": 0 })).await;
        a.until(&id, |x| x["pictures"][0].is_string()).await;
        let c = &pen.asked()[0];
        assert_eq!(c.references, if faces { vec![art.join("moonsun.png")] } else { vec![] }); // Jay said nothing
        assert_eq!((c.kind, c.width, c.height, c.prompt.contains("in this order: ")), ("scene", 1536, 1024, faces));
        assert_eq!(a.see("/api/images").await, json!([{ "id": "default", "name": "Test pen", "note": "", "pays": "free", "price": null, "faces": faces, "problem": null }]));
    }
}
#[tokio::test]
async fn what_is_missing_is_drawn_on_the_way_only_when_asked_and_only_so_often() {
    let pen = brush(None, false);
    let a = app(Some(pen.clone()), vec![]).await;
    let file = a.dir.path().join("worlds/letters/world.json");
    let mut w = drawn();
    for p in &mut w.places { p.sight = Some(format!("the sight of {}", p.id)); }
    std::fs::write(&file, json!(w).to_string()).unwrap();
    let other = w.places.iter().find(|p| p.id != "post-office").unwrap().id.clone();
    let id = a.new_story().await;
    let fill = format!("/api/sessions/{id}/fill");
    a.say(&id, json!({ "text": "One" })).await;
    assert_eq!((pen.asked().len(), a.see(&format!("/api/sessions/{id}")).await["art"]["fill"].clone()), (0, Value::Null)); // off until the player turns it on
    for bad in [json!({}), json!({ "max": 51 }), json!({ "max": -1 }), json!({ "max": 3, "with": "nothing" })] { assert_eq!(a.post(&fill, bad.clone()).await.status(), 400, "{bad}"); }
    assert_eq!(a.post(&fill, json!({ "max": 2, "with": "default" })).await.status(), 200);
    a.until(&id, |x| x["fill"]["left"] == 1 && x["fill"]["drawing"] == json!([])).await; // who is on the screen now
    a.set(fake(Judgement { place: other.clone(), present: xs(&["moonsun"]), ..j() }));
    a.say(&id, json!({ "text": "Two" })).await;
    let x = a.until(&id, |x| x["fill"]["left"] == 0 && x["fill"]["drawing"] == json!([])).await;
    assert_eq!(pen.asked().iter().map(|c| c.kind).collect::<Vec<_>>(), ["portrait", "place"]);
    assert!(pen.asked()[1].prompt.contains(&format!("the sight of {other}")) && x["fill"]["on"] == false);
    let now = a.see(&format!("/api/sessions/{id}")).await;
    assert!(now["turns"][1]["scene"].is_string() && now["turns"][0]["lines"][0]["portrait"].is_string(), "{now}");
    a.set(fake(Judgement { place: "post-office".into(), speakers: xs(&["jay"]), ..j() }));
    a.say(&id, json!({ "text": "Three" })).await; // the limit is reached
    assert_eq!(a.post(&fill, json!({ "max": 9 })).await.status(), 200);
    a.say(&id, json!({ "text": "Four" })).await;
    a.until(&id, |x| x["fill"]["drawing"] == json!([])).await;
    assert_eq!(pen.asked().iter().map(|c| c.kind).collect::<Vec<_>>(), ["portrait", "place", "place", "portrait"]); // the place it was turned on in, too. What is there is used again
    assert_eq!(a.post(&fill, json!({ "max": 0 })).await.json::<Value>().await.unwrap()["fill"], Value::Null);
}
#[tokio::test]
async fn those_who_speak_in_the_opening_are_drawn_as_soon_as_it_is_turned_on() {
    let pen = brush(None, false);
    let a = app(Some(pen.clone()), vec![]).await;
    let mut w = drawn();
    w.opening += &format!("\n{} | \"Come in.\"", w.characters[0].name);
    std::fs::write(a.dir.path().join("worlds/letters/world.json"), json!(w).to_string()).unwrap();
    let id = a.new_story().await;
    a.post(&format!("/api/sessions/{id}/fill"), json!({ "max": 9 })).await;
    a.until(&id, |x| x["fill"]["left"] == 8 && x["fill"]["drawing"] == json!([])).await;
    assert_eq!(pen.asked().iter().map(|c| c.prompt.contains("grey hair")).collect::<Vec<_>>(), [true]);
}
#[tokio::test]
async fn drawing_on_the_way_stops_after_the_same_failure_twice() {
    let pen = brush(None, false);
    *pen.fail.lock().unwrap() = Some("no credit left, request 81");
    let a = app(Some(pen.clone()), vec![]).await;
    let id = a.new_story().await;
    a.post(&format!("/api/sessions/{id}/fill"), json!({ "max": 9 })).await;
    assert_eq!(pen.asked().len(), 0); // nobody speaks in the opening
    for n in 0..4 { a.say(&id, json!({ "text": "Hello" })).await; a.until(&id, |x| x["fill"]["drawing"] == json!([])).await; assert_eq!(pen.asked().len(), (n + 1).min(2)); }
    let x = a.see(&format!("/api/sessions/{id}/art")).await;
    assert_eq!((&x["fill"]["on"], &x["fill"]["left"], &x["fill"]["why"]), (&json!(false), &json!(7), &json!("no credit left, request 81")));
}
#[tokio::test]
async fn a_failure_from_before_drawing_was_turned_off_says_nothing_about_the_new_one() {
    let go = Arc::new(Notify::new());
    let pen = brush(Some(go.clone()), false);
    *pen.fail.lock().unwrap() = Some("bad key");
    let a = app(Some(pen.clone()), vec![]).await;
    let id = a.new_story().await;
    let fill = format!("/api/sessions/{id}/fill");
    a.say(&id, json!({ "text": "One" })).await;
    for again in [json!({ "max": 0 }), json!({ "max": 7 })] { // turned off and on, or only changed
        let n = pen.asked().len();
        *pen.fail.lock().unwrap() = Some("bad key");
        a.post(&fill, json!({ "max": 9 })).await;
        while pen.asked().len() == n { tokio::time::sleep(std::time::Duration::from_millis(5)).await; }
        a.post(&fill, again).await;
        a.post(&fill, json!({ "max": 5 })).await;
        go.notify_one();
        let t = tokio::time::timeout(std::time::Duration::from_secs(3), async { while pen.asked().len() < n + 2 { tokio::time::sleep(std::time::Duration::from_millis(5)).await; } }).await;
        assert!(t.is_ok(), "never drawn with the new choice");
        go.notify_one();
        a.until(&id, |x| x["fill"]["drawing"] == json!([]) && x["fill"]["left"] == 4 && x["fill"]["on"] == true).await;
    }
}
#[tokio::test]
async fn a_scene_that_waited_takes_the_portraits_as_they_are_when_its_turn_comes() {
    let go = Arc::new(Notify::new());
    let pen = brush(Some(go.clone()), true);
    let a = app(Some(pen.clone()), vec![]).await;
    let art = a.dir.path().join("worlds/letters/art");
    let id = a.new_story().await;
    a.say(&id, json!({ "text": "One" })).await;
    let batch = tokio::spawn(a.http.post(format!("{}/api/worlds/letters/art", a.at)).json(&json!({ "max": 1 })).send());
    while pen.asked().is_empty() { tokio::time::sleep(std::time::Duration::from_millis(5)).await; }
    assert_eq!(a.post(&format!("/api/sessions/{id}/art"), json!({ "turn": 0 })).await.status(), 202);
    go.notify_one();
    batch.await.unwrap().unwrap().text().await.unwrap();
    go.notify_one();
    a.until(&id, |x| x["pictures"][0].is_string()).await;
    assert_eq!(pen.asked()[1].references, [art.join("moonsun.png")]);
}
#[tokio::test]
async fn a_batch_that_only_waits_for_its_turn_stops_at_once() {
    let (d, w, pen, turn, stop) = (tempfile::tempdir().unwrap(), drawn(), brush(None, false), tokio::sync::Mutex::new(()), Notify::new());
    let _busy = turn.lock().await; // someone else is drawing
    let said = Mutex::new(vec![]);
    let order = Order { kinds: vec![Kind::Portrait], stale: false, max: 9 };
    let emit = |e| said.lock().unwrap().push(e);
    let work = draw(d.path(), &w, &*pen, &order, &turn, &stop, &emit);
    let (r, _) = tokio::join!(tokio::time::timeout(std::time::Duration::from_secs(1), work), async { tokio::time::sleep(std::time::Duration::from_millis(50)).await; stop.notify_one(); });
    r.expect("still waiting").unwrap();
    assert_eq!(said.lock().unwrap().last(), Some(&Drawing::Stopped { done: 0, total: 2, why: None }));
}
#[tokio::test]
async fn a_batch_keeps_to_what_was_agreed_and_stops_when_told_or_when_it_makes_no_sense() {
    let (d, mut w) = (tempfile::tempdir().unwrap(), drawn());
    w.places[0].sight = Some("a counter".into());
    w.places[1].sight = Some("a pier".into());
    let bare = w.places.len() - 2;
    let n = art_of(d.path(), &w, true);
    assert_eq!((n.kinds[&Kind::Portrait], n.kinds[&Kind::Place]), (Stock { total: 2, ..Default::default() }, Stock { total: 2, bare, ..Default::default() }));
    let run = async |pen: &dyn ImageModel, kinds: Vec<Kind>, max: usize, stop: bool| {
        let said = Mutex::new(vec![]);
        let halt = Notify::new();
        if stop { halt.notify_one(); }
        draw(d.path(), &w, pen, &Order { kinds, stale: false, max }, &Default::default(), &halt, &|e| said.lock().unwrap().push(e)).await.unwrap();
        said.into_inner().unwrap()
    };
    let both = || vec![Kind::Portrait, Kind::Place];
    let pen = brush(None, false);
    assert_eq!(run(&*pen, both(), 9, true).await.last(), Some(&Drawing::Stopped { done: 0, total: 4, why: None }));
    *pen.fail.lock().unwrap() = Some("no credit left (request 12)");
    assert_eq!(run(&*pen, both(), 9, false).await.last(), Some(&Drawing::Stopped { done: 2, total: 4, why: Some("no credit left (request 12)".into()) }));
    assert_eq!(pen.asked().len(), 2);
    let pen = brush(None, false);
    run(&*pen, vec![Kind::Place], 1, false).await;
    assert_eq!((pen.asked().len(), pen.asked()[0].kind, art_of(d.path(), &w, true).kinds[&Kind::Place].ready), (1, "place", 1));
    assert!(pen.asked()[0].prompt.contains("a counter") && !pen.asked()[0].prompt.contains(&w.places[0].text));
}
/// A service with a key says itself what it has. What can't write a story stays out, and the key stays out of every message.
#[tokio::test]
async fn a_service_shows_its_models_and_never_its_key() {
    use storyajar::connect::{Service, list};
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url: &'static str = format!("http://{}/v1", l.local_addr().unwrap()).leak();
    let asked = Arc::new(Mutex::new(Vec::<Value>::new()));
    let log = asked.clone();
    tokio::spawn(async move { loop {
        let (mut s, _) = l.accept().await.unwrap();
        let mut got = Vec::new();
        let (head, body) = loop {
            let mut b = [0; 4096];
            let n = s.read(&mut b).await.unwrap();
            got.extend_from_slice(&b[..n]);
            let text = String::from_utf8_lossy(&got).into_owned();
            if let Some((h, x)) = text.split_once("\r\n\r\n") && (h.starts_with("GET") || serde_json::from_str::<Value>(x).is_ok()) { break (h.to_string(), x.to_string()); }
        };
        let good = head.to_lowercase().contains("bearer good-key");
        let (status, out) = if head.starts_with("GET /v1/models?all ") {
            if good { (200, json!({ "data": [
                { "id": "models/old", "created": 1, "reasoning": { "supported_efforts": ["high", "low", "odd"] } }, { "id": "new", "created": 2 }, { "id": "text-embedding-9" }, { "id": "draws", "type": "image" }, { "id": "no-shape", "supported_parameters": ["tools"] },
            ] }).to_string()) } else { (400, "bad-key is wrong".into()) }
        } else { log.lock().unwrap().push(serde_json::from_str(&body).unwrap()); (402, "No credit left for good-key".into()) };
        s.write_all(format!("HTTP/1.1 {status} x\r\nConnection: close\r\n\r\n{out}").as_bytes()).await.unwrap();
    } });
    let service: &'static Service = Box::leak(Box::new(Service { id: "x", name: "X", url, key: "X_KEY", page: "", ask: "?all" }));
    assert!(matches!(list(service, "bad-key").await, Err(Trouble::Refused(_))));
    let all = list(service, "good-key").await.unwrap_or_default();
    assert_eq!(all.iter().map(|x| (x.0.as_str(), x.1.as_str(), x.2.efforts())).collect::<Vec<_>>(), [("models/old", "old", vec!["low".to_string(), "high".into()]), ("new", "new", vec![])]);
    let why = all[0].2.call(Call::new(Role::Judge, "", "").json(json!({}))).await.unwrap_err().to_string();
    assert!(why.contains("402") && why.contains("No credit left") && !why.contains("good-key"), "{why}");
    let sent = asked.lock().unwrap()[0].clone();
    assert_eq!([&sent["reasoning_effort"], &sent["response_format"]["type"], &sent["max_tokens"], &sent["chat_template_kwargs"], &sent["stream_options"]], [&json!("low"), &json!("json_schema"), &Value::Null, &Value::Null, &Value::Null]);
}
