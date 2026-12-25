//! The HTTP server, usable without a screen. docs/API.md explains it.
use std::{convert::Infallible, path::PathBuf, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering::SeqCst}}};

use anyhow::Result;
use axum::{Router, body::{Body, to_bytes}, extract::{Request, State as Shared}, http::{HeaderMap, HeaderValue, Method, StatusCode, header}, response::{IntoResponse, Response}};
use futures::future::BoxFuture;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio_stream::{StreamExt, wrappers::UnboundedReceiverStream};

use crate::{art::*, config::Choice, model::Model, schema::*, sheet, store::*, story::*, turn::*};

pub type Models = Box<dyn Fn() -> BoxFuture<'static, Vec<Choice>> + Send + Sync>;
pub struct Options {
    /// The first is the default.
    pub models: Models,
    pub default: Choice,
    pub image: Option<Arc<dyn ImageModel>>,
    pub worlds: PathBuf,
    pub storage: Arc<dyn Storage>,
    pub ui: PathBuf,
    pub hosts: Vec<String>,
    pub origins: Vec<String>,
}
struct App { o: Options, port: u16, store: Store, known: Mutex<Vec<Choice>>, /// Many people run on a single graphics card, so only one world is drawn at a time
    drawing: AtomicBool }

/// Callers are told what they did wrong. Our own faults are only logged.
struct Bad(StatusCode, String);
fn bad<T>(why: impl Into<String>) -> Result<T, Bad> { Err(Bad(StatusCode::BAD_REQUEST, why.into())) }
fn none<T>(why: &str) -> Result<T, Bad> { Err(Bad(StatusCode::NOT_FOUND, why.into())) }
impl From<anyhow::Error> for Bad { fn from(e: anyhow::Error) -> Self { eprintln!("{e:#}"); Bad(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on the server.".into()) } }
fn reply(status: StatusCode, x: Value) -> Response { (status, axum::Json(x)).into_response() }
const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'!').remove(b'~').remove(b'*').remove(b'\'').remove(b'(').remove(b')');
fn encode(x: &str) -> String { utf8_percent_encode(x, COMPONENT).to_string() }

/// One JSON object per line. Work goes on to the end even if the receiver disconnects.
fn stream() -> (UnboundedSender<Value>, Response) {
    let (tx, rx) = unbounded_channel::<Value>();
    let body = Body::from_stream(UnboundedReceiverStream::new(rx).map(|x| Ok::<_, Infallible>(format!("{x}\n"))));
    (tx, ([(header::CONTENT_TYPE, "application/x-ndjson; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], body).into_response())
}

/// Portrait addresses.
type Faces = Arc<dyn Fn(Option<&str>) -> Value + Send + Sync>;
impl App {
    fn faces(&self, g: &Game) -> Faces {
        let have = g.from.as_ref().map(|f| portraits(&self.o.worlds.join(f))).unwrap_or_default();
        let from = g.from.clone().unwrap_or_default();
        Arc::new(move |id| id.and_then(|x| have.get(&nfc(x)).map(|p| json!(format!("/api/worlds/{}/art/{}?v={}", encode(&from), encode(x), p.1)))).unwrap_or(Value::Null))
    }
    fn view(&self, id: &str, g: &Game) -> Value {
        let (face, w, l) = (self.faces(g), &g.world, g.lang());
        let mut states = vec![start(g)];
        for t in &g.turns { let s = &states[states.len() - 1]; states.push(settle(g, step(g, s, &t.judgement), t)); }
        let s = &states[g.turns.len()];
        let choices: Vec<String> = g.turns.last().and_then(|t| t.review.as_ref()).map(|r| r.choices.iter().map(|c| if c.starts_with('(') { c.clone() } else { format!("({c})") }).collect()).unwrap_or_default();
        let changes = |i: usize| match (&w.rules, &states[i].sheet, &states[i + 1].sheet) { (Some(r), Some(a), Some(b)) => sheet::diff(l, r, a, b), _ => vec![] };
        let clock = |s: &State| w.rules.as_ref().zip(s.sheet.as_ref()).map(|(r, x)| format!("{}, {}", sheet::clock(l, r, x), x.spot));
        json!({
            "id": id, "title": w.title, "opening": w.opening, "place": w.place(&s.place).map(|p| &p.name),
            "present": s.present.iter().map(|x| json!({ "id": x, "name": g.name_of(Some(x)), "portrait": face(Some(x)) })).collect::<Vec<_>>(),
            "me": g.as_.as_ref().and_then(|x| w.character(x)).map(|c| json!({ "id": c.id, "name": c.name, "portrait": face(Some(&c.id)), "role": c.role, "wants": c.wants, "voice": c.voice, "secrets": c.lies.iter().map(|l| &l.truth).collect::<Vec<_>>() })),
            "found": s.found.iter().filter_map(|x| w.fact(x)).map(|f| json!({ "id": f.id, "text": f.text })).collect::<Vec<_>>(),
            "cast": g.cast().map(|c| json!({ "name": c.name, "portrait": face(Some(&c.id)) })).collect::<Vec<_>>(),
            "ended": s.out, "choices": choices,
            "sheet": w.rules.as_ref().zip(s.sheet.as_ref()).map(|(r, x)| json!({ "clock": sheet::clock(l, r, x), "spot": x.spot, "body": x.body, "bodyMax": x.body_max, "money": (!r.coins.is_empty()).then(|| sheet::money(l, r, x.purse)), "stats": x.stats.iter().map(|(k, n)| json!({ "id": k, "value": n })).collect::<Vec<_>>(), "items": x.items, "marks": x.marks, "goals": x.goals, "ties": x.ties })),
            "turns": g.turns.iter().enumerate().map(|(i, t)| json!({
                "player": t.player, "clock": clock(&states[i]), "ruling": t.judgement.ruling.as_ref().map(|r| json!({ "stat": r.stat, "difficulty": r.difficulty, "tier": r.tier })), "changes": changes(i),
                "lines": t.lines.iter().map(|l| { let mut v = json!({ "speaker": l.speaker, "text": l.text, "name": g.name_of(l.speaker.as_deref()), "portrait": face(l.speaker.as_deref()) }); if let Some(f) = &l.fact { v["fact"] = json!(f); } v }).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })
    }
    /// Only what is on the list. Received text never goes into a command as is.
    async fn chosen(&self, id: Option<&str>) -> Result<Choice, Bad> {
        let Some(id) = id else { return Ok(self.o.default.clone()) };
        let have = |xs: &[Choice]| xs.iter().find(|m| m.id == id).cloned();
        let known = have(&self.known.lock().unwrap_or_else(|e| e.into_inner()));
        if let Some(m) = known { return Ok(m); }
        have(&self.models().await).map_or_else(|| bad("That model isn't available right now. Choose another one."), Ok)
    }
    async fn models(&self) -> Vec<Choice> {
        let all = (self.o.models)().await;
        *self.known.lock().unwrap_or_else(|e| e.into_inner()) = all.clone();
        all
    }
    /// Rereads the turn if that hasn't been done. Call it while holding s.turn.
    async fn reread(&self, s: &Session, n: usize, model: &dyn Model) -> Result<()> {
        let g = s.game();
        if n == 0 || n > g.turns.len() || g.turns[n - 1].review.is_some() { return Ok(()); }
        let r = review(&g.until(n - 1), &g.turns[n - 1], model).await?;
        self.store.add_review(s, n - 1, r).await
    }

    async fn say(self: &Arc<Self>, s: Arc<Session>, body: &Value) -> Result<Response, Bad> {
        let len = s.game().turns.len();
        let text = body["text"].as_str().unwrap_or("").trim().to_string();
        if text.is_empty() || text.chars().count() > 8000 { return bad("A message is 1 to 8000 letters."); }
        let after = match &body["after"] { Value::Null => len, x => x.as_u64().map_or(usize::MAX, |n| n as usize) };
        if after > len { return bad(format!("after must be between 0 and {len}.")); }
        let model = match &body["model"] { Value::Null => None, x => Some(x.as_str().unwrap_or("")) };
        let choice = self.chosen(model).await?;
        if s.busy.swap(true, SeqCst) { return Err(Bad(StatusCode::CONFLICT, "Still answering the last message.".into())); }
        let (tx, res) = stream();
        let app = self.clone();
        tokio::spawn(async move {
            let send = |x: Value| { let _ = tx.send(x); };
            send(json!({ "type": "thinking" }));
            let model = &*choice.model;
            let played = async {
                let _one = s.turn.lock().await;
                app.reread(&s, after, model).await?;
                let g = s.game().until(after);
                let face = app.faces(&g);
                let emit = |e: Emit| { let mut v = json!(e); if let Emit::Speaker { speaker, .. } = &e { v["portrait"] = face(speaker.as_deref()); } let _ = tx.send(v); };
                let p = play(&g, &text, model, &emit, choice.budget, dice()).await?;
                app.store.add_turn(&s, after, p.turn).await?;
                anyhow::Ok(p.rest)
            }.await;
            s.busy.store(false, SeqCst);
            match played {
                Err(e) => send(json!({ "type": "error", "message": e.to_string(), "text": text })),
                Ok(rest) => {
                    send(json!({ "type": "done", "rest": rest, "session": app.view(&s.id, &s.game()) }));
                    let _one = s.turn.lock().await;
                    match app.reread(&s, s.game().turns.len(), model).await { Ok(()) => send(json!({ "type": "session", "session": app.view(&s.id, &s.game()) })), Err(e) => eprintln!("reread failed: {e:#}") }
                }
            }
        });
        Ok(res)
    }

    /// Finishes and saves the drawing even if the screen disconnects.
    fn paint(self: &Arc<Self>, dir: PathBuf, w: World, stale: bool) -> Result<Response, Bad> {
        let Some(image) = self.o.image.clone() else { return bad("No image model is connected. See docs/ADAPTERS.md.") };
        if self.drawing.swap(true, SeqCst) { return Err(Bad(StatusCode::CONFLICT, "Already drawing.".into())); }
        let (tx, res) = stream();
        let app = self.clone();
        tokio::spawn(async move {
            let r = draw(&dir, &w, &*image, stale, &|e| { let _ = tx.send(json!(e)); }).await;
            app.drawing.store(false, SeqCst);
            let _ = tx.send(match r { Ok(()) => json!({ "type": "done", "art": art_of(&dir, &w, true) }), Err(e) => json!({ "type": "error", "message": e.to_string() }) });
        });
        Ok(res)
    }

    async fn file(&self, path: &str) -> Response {
        let name = if path == "/" { "index.html" } else { &path[1..] };
        let safe = !name.starts_with('.') && !name.contains("..") && name.contains('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
        let Some(bytes) = (if safe { tokio::fs::read(self.o.ui.join(name)).await.ok() } else { None }) else { return (StatusCode::NOT_FOUND, "Not found").into_response() };
        let kind = match name.rsplit('.').next() { Some("html") => "text/html; charset=utf-8", Some("css") => "text/css; charset=utf-8", Some("js" | "mjs") => "text/javascript; charset=utf-8", Some("json" | "map") => "application/json", Some("svg") => "image/svg+xml", Some("png") => "image/png", Some("ico") => "image/x-icon", Some("woff2") => "font/woff2", _ => "application/octet-stream" };
        ([(header::CONTENT_TYPE, kind), (header::CONTENT_SECURITY_POLICY, "default-src 'self'; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-inline'; img-src 'self' data:")], bytes).into_response()
    }

    async fn route(self: &Arc<Self>, req: Request) -> Result<Response, Bad> {
        let (parts, body) = req.into_parts();
        let path = parts.uri.path().to_string();
        let Ok(segs) = path[1..].split('/').map(|x| percent_decode_str(x).decode_utf8().map(|x| x.into_owned())).collect::<Result<Vec<_>, _>>() else { return none("Not found.") };
        if segs[0] != "api" { return Ok(self.file(&path).await); }
        let post = parts.method == Method::POST;
        if !post && parts.method != Method::GET { return none("Not found."); }
        let body: Value = if !post { Value::Null } else {
            if !parts.headers.get(header::CONTENT_TYPE).is_some_and(|x| x.to_str().is_ok_and(|x| x.starts_with("application/json"))) { return Err(Bad(StatusCode::UNSUPPORTED_MEDIA_TYPE, "content-type must be application/json.".into())); }
            let Ok(bytes) = to_bytes(body, 64 * 1024).await else { return Err(Bad(StatusCode::PAYLOAD_TOO_LARGE, "The request is too large.".into())) };
            match serde_json::from_slice(&bytes) { Ok(x) => x, Err(_) => return bad("Could not read the JSON.") }
        };
        let ok = |x: Value| Ok(reply(StatusCode::OK, x));
        let segs: Vec<&str> = segs[1..].iter().map(String::as_str).collect();
        match (post, segs.as_slice()) {
            (false, ["worlds"]) => ok(worlds(&self.o.worlds)?.iter().map(|f| match &f.world {
                Ok(w) => json!({ "id": f.id, "title": w.title, "opening": w.opening, "characters": w.characters.iter().map(|c| json!({ "id": c.id, "name": c.name, "role": c.role })).collect::<Vec<_>>(), "art": art_of(&self.o.worlds.join(&f.id), w, self.o.image.is_some()), "rules": w.rules.as_ref().map(|r| json!({ "points": r.points, "stats": r.stats, "hero": r.hero })), "errors": [] }),
                Err(e) => json!({ "id": f.id, "title": f.id, "opening": null, "characters": [], "art": null, "rules": null, "errors": e }),
            }).collect()),
            (false, ["models"]) => ok(self.models().await.iter().map(|m| json!({ "id": m.id, "name": m.name, "group": m.group })).collect()),
            (false, ["sessions"]) => {
                let mut out = Vec::new();
                for id in self.store.list().await? {
                    let Ok(Some(s)) = self.store.get(&id).await else { continue };
                    let g = s.game();
                    out.push(json!({ "id": id, "title": g.world.title, "as": g.as_.as_deref().map(|x| g.name_of(Some(x))), "with": g.cast().map(|c| &c.name).collect::<Vec<_>>(), "turns": g.turns.len() }));
                }
                ok(json!(out))
            }
            (true, ["sessions"]) => {
                let setup: Setup = match serde_json::from_value(body) { Ok(x) => x, Err(e) => return bad(format!("A new story doesn't have this shape. {e}")) };
                match self.store.create(&setup).await { Ok(s) => Ok(reply(StatusCode::CREATED, self.view(&s.id, &s.game()))), Err(e) => bad(e.to_string()) }
            }
            (_, ["worlds", id, "art", rest @ ..]) => {
                let Some(Listed { world: Ok(w), id }) = worlds(&self.o.worlds)?.into_iter().find(|w| w.id == *id) else { return none("There is no such world.") };
                let dir = self.o.worlds.join(id);
                match (post, rest) {
                    (true, []) => self.paint(dir, w, body["stale"] == true),
                    (false, [who]) => {
                        let Some(bytes) = portraits(&dir).get(&nfc(who)).and_then(|p| std::fs::read(&p.0).ok()) else { return none("No such image.") };
                        let Some(kind) = kind_of(&bytes) else { return none("No such image.") };
                        Ok(([(header::CONTENT_TYPE, format!("image/{kind}").as_str()), (header::X_CONTENT_TYPE_OPTIONS, "nosniff"), (header::CACHE_CONTROL, "private, max-age=31536000, immutable")], bytes).into_response())
                    }
                    _ => none("Not found."),
                }
            }
            (_, ["sessions", id, rest @ ..]) => {
                let Some(s) = self.store.get(id).await? else { return none("Not found.") };
                match (post, rest) {
                    (false, []) => ok(self.view(&s.id, &s.game())),
                    (true, ["say"]) => self.say(s, &body).await,
                    (false, ["curtain"]) => {
                        if !s.busy.load(SeqCst) { let _one = s.turn.lock().await; if let Err(e) = self.reread(&s, s.game().turns.len(), &*self.o.default.model).await { eprintln!("reread failed: {e:#}"); } }
                        ok(epilogue(&s.game()))
                    }
                    _ => none("Not found."),
                }
            }
            _ => none("Not found."),
        }
    }
}

/// What is revealed after the curtain. Spoilers.
pub fn epilogue(g: &Game) -> Value {
    let s = replay(g);
    let turns = || g.turns.iter().enumerate();
    json!({
        "beliefs": g.cast().flat_map(|c| c.beliefs.iter().map(|b| json!({ "who": c.name, "text": b.text, "passed": passed(&s, &b.id), "of": b.objections.len(), "broken": is_broken(&s, b) }))).collect::<Vec<_>>(),
        "lies": g.cast().flat_map(|c| c.lies.iter().map(|l| json!({ "who": c.name, "said": l.says, "truth": l.truth, "told": s.covers.get(&l.id).unwrap_or(&0), "exposed": s.exposed.contains(&l.id) }))).collect::<Vec<_>>(),
        "missed": g.world.facts.iter().filter(|f| !s.found.contains(&f.id)).map(|f| &f.text).collect::<Vec<_>>(),
        "slips": turns().flat_map(|(i, t)| t.review.iter().flat_map(move |r| r.slips.iter().map(move |x| json!({ "turn": i + 1, "text": x })))).collect::<Vec<_>>(),
        "unchecked": turns().filter(|(_, t)| t.review.is_none()).map(|(i, _)| i + 1).collect::<Vec<_>>(),
        "asked": g.turns.iter().map(|t| &t.judgement.underlying).collect::<Vec<_>>(),
    })
}

async fn handle(Shared(app): Shared<Arc<App>>, req: Request) -> Response {
    let get = |h: &HeaderMap, k| h.get(k).and_then(|x: &HeaderValue| x.to_str().ok()).map(str::to_string);
    let (origin, host) = (get(req.headers(), header::ORIGIN), get(req.headers(), header::HOST).unwrap_or_default());
    let ours = |x: &str| x == format!("127.0.0.1:{}", app.port) || x == format!("localhost:{}", app.port) || app.o.hosts.iter().any(|h| h == x);
    let own = origin.as_ref().is_none_or(|o| ours(o.trim_start_matches("https://").trim_start_matches("http://")));
    let friend = !own && origin.as_ref().is_some_and(|o| app.o.origins.contains(o));
    let mut res = if !ours(&host) || !(own || friend) { reply(StatusCode::FORBIDDEN, json!({ "error": "This address isn't allowed. See ORIGINS and HOSTS in docs/API.md." })) }
        else if req.method() == Method::OPTIONS { StatusCode::NO_CONTENT.into_response() }
        else { app.route(req).await.unwrap_or_else(|Bad(status, why)| reply(status, json!({ "error": why }))) };
    if friend && let Some(o) = origin.and_then(|o| HeaderValue::from_str(&o).ok()) {
        let h = res.headers_mut();
        h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, o);
        h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("content-type"));
        h.insert(header::VARY, HeaderValue::from_static("origin"));
    }
    res
}

/// Opens only on this computer. Returns the port and the work that runs until the end.
pub async fn serve(o: Options, port: u16) -> Result<(u16, impl Future<Output = Result<()>>)> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    let port = listener.local_addr()?.port();
    let app = Arc::new(App { store: Store::new(o.storage.clone(), o.worlds.clone()), known: Mutex::new(vec![o.default.clone()]), drawing: AtomicBool::new(false), port, o });
    Ok((port, async move { Ok(axum::serve(listener, Router::new().fallback(handle).with_state(app)).await?) }))
}
