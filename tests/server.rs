//! HTTP, the model adapters and pictures.
mod common;
use std::{path::{Path, PathBuf}, sync::{Arc, Mutex}};

use anyhow::Result;
use character_chat::{art::*, config::Choice, model::*, schema::*, server::{Options, serve}, store::*};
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
async fn app(image: Option<Arc<dyn ImageModel>>, more: Vec<Choice>) -> App {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("worlds/letters")).unwrap();
    std::fs::write(dir.path().join("worlds/letters/world.json"), json!(drawn()).to_string()).unwrap();
    let model = Arc::new(Swap(Mutex::new(Arc::new(fake(j())))));
    let default = Choice { id: "default".into(), name: "Default".into(), group: "Default".into(), model: model.clone(), budget: 120_000 };
    let all: Vec<Choice> = std::iter::once(default.clone()).chain(more).collect();
    let (port, run) = serve(Options {
        models: Box::new(move || { let all = all.clone(); Box::pin(async move { all }) }), default, image, worlds: dir.path().join("worlds"), storage: Arc::new(Files(dir.path().join("sessions"))),
        ui: PathBuf::from("ui"), hosts: vec![], origins: vec!["http://my-ui.test".into()],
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
    assert_eq!((a.raw("/api/worlds", "evil.test").await, a.raw("/api/worlds", &me).await, a.raw("/", &me).await), (403, 200, 200));
    for p in ["/..%2fCargo.toml", "/%2e%2e/Cargo.toml", "/../Cargo.toml", "/api/sessions/..%2f..%2fCargo", "/api/worlds/letters/art/..%2fworld", "/api/worlds/..%2fletters/art/a"] { assert_eq!(a.raw(p, &me).await, 404, "{p}"); }
    assert_eq!(a.post("/api/sessions", json!({ "world": "../letters" })).await.status(), 400);
    assert_eq!(a.http.post(format!("{}/api/sessions", a.at)).header("content-type", "text/plain").body("{}").send().await.unwrap().status(), 415); // another site posing as a simple request
}
#[tokio::test]
async fn only_listed_models_can_be_chosen() {
    let used = Arc::new(Mutex::new(0));
    let n = used.clone();
    let m = Arc::new(Ask(move |c: &Call| { *n.lock().unwrap() += 1; Ok(if c.system.contains("You are the judge") { json!(j()).to_string() } else if c.schema.is_some() { json!({ "disclosed": [], "raised": [], "left": [], "slips": [], "notes": [], "choices": [], "fork": false }).to_string() } else { "B answers.".into() }) }));
    let a = app(None, vec![Choice { id: "b".into(), name: "B".into(), group: "My models".into(), model: m, budget: 9000 }]).await;
    assert_eq!(a.get("/api/models").await.json::<Value>().await.unwrap()[1], json!({ "id": "b", "name": "B", "group": "My models" }));
    let id = a.new_story().await;
    assert!(json!(a.say(&id, json!({ "text": "Hello", "model": "b" })).await).to_string().contains("B answers."));
    assert!(*used.lock().unwrap() > 0);
    assert_eq!(a.post(&format!("/api/sessions/{id}/say"), json!({ "text": "Hello", "model": "--dangerous" })).await.status(), 400);
}
#[tokio::test]
async fn once_drawn_the_speaker_comes_with_a_picture_address() {
    let go = Arc::new(Notify::new());
    let a = app(Some(Arc::new(Pen(|_: &str| PNG.to_vec(), Some(go.clone())))), vec![]).await;
    let id = a.new_story().await;
    let first = a.post("/api/worlds/letters/art", json!({})).await;
    assert_eq!(a.post("/api/worlds/letters/art", json!({})).await.status(), 409);
    go.notify_one();
    assert_eq!(rows(first).await.last().unwrap(), &json!({ "type": "done", "art": { "total": 2, "ready": 2, "stale": 0, "canDraw": true } }));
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
    draw(d, w, pen, stale, &|e| if matches!(e, Drawing::Failed { .. }) { *failed.lock().unwrap() += 1 }).await.unwrap();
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
    assert_eq!(*asked.lock().unwrap(), [portrait_prompt("navy raincoat", w.art.as_ref().map(|a| a.style.as_str()))]);
    assert_eq!(art_of(d.path(), &w, true), Art { total: 2, ready: 2, stale: 0, can_draw: true });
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
    let call = ImageCall { v: 1, kind: "portrait", prompt: "'; echo leaked #".into(), width: 8, height: 8 };
    assert_eq!(serde_json::from_slice::<Value>(&Command("cat".into()).draw(&call).await.unwrap()).unwrap(), json!(call));
    assert!(Command("echo out of memory >&2; exit 3".into()).draw(&call).await.unwrap_err().to_string().contains("out of memory"));
    let got = Mutex::new(String::new());
    let grow = |x: &str| *got.lock().unwrap() += x;
    let mut c = Call::new(Role::Act, "'; echo leaked #", "Hello");
    c.on_text = Some(&grow);
    let r = Script("cat; echo; echo second line".into()).call(c).await.unwrap().text;
    assert!(r.ends_with("\nsecond line") && r.contains("\"role\":\"act\"") && r == *got.lock().unwrap());
    assert!(Script("echo no key >&2; exit 1".into()).call(Call::new(Role::Act, "", "")).await.unwrap_err().to_string().contains("no key"));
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
    let m = OpenAi { url: format!("http://127.0.0.1:{port}/v1/"), model: "x".into(), key: None };
    let got = Mutex::new(String::new());
    let grow = |x: &str| *got.lock().unwrap() += x;
    let mut c = Call::new(Role::Act, "", "");
    c.on_text = Some(&grow);
    assert_eq!(m.call(c).await.unwrap(), Reply { text: "안녕".into(), tokens: 7 });
    assert_eq!(*got.lock().unwrap(), "안녕");
    assert_eq!(m.call(Call::new(Role::Judge, "", "").json(json!({}))).await.unwrap().text, "{\"a\":1}");
}
