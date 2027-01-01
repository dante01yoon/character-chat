//! The HTTP server, usable without a screen. docs/API.md explains it.
use std::{convert::Infallible, path::PathBuf, sync::{Arc, Mutex, atomic::Ordering::SeqCst}};

use anyhow::Result;
use axum::{Router, body::{Body, to_bytes}, extract::{Request, State as Shared}, http::{HeaderMap, HeaderValue, Method, StatusCode, header}, response::{IntoResponse, Response}};
use futures::future::BoxFuture;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde_json::{Value, json};
use tokio::sync::{mpsc::{UnboundedSender, unbounded_channel}, watch};
use tokio_stream::{StreamExt, wrappers::UnboundedReceiverStream};

use crate::{art::*, config::{Choice, Pen}, connect::Connection, get::{Refused, Stories}, lang::{LANGS, Lang}, model::{Model, Tuned}, notice, pack, schema::*, sheet, store::*, story::*, turn::*};

pub type Models = Box<dyn Fn() -> BoxFuture<'static, Vec<Choice>> + Send + Sync>;
pub type Pens = Box<dyn Fn() -> BoxFuture<'static, Vec<Pen>> + Send + Sync>;
/// With `true` it looks anew.
pub type Connections = Box<dyn Fn(bool) -> BoxFuture<'static, Vec<Arc<Connection>>> + Send + Sync>;
/// The most pictures one agreement of the player can stand for while a story goes on.
const FILL: usize = 50;
pub struct Options {
    /// The first is the default.
    pub models: Models,
    pub default: Choice,
    /// What the models come from, for the page that says what is ready and what is missing.
    pub connections: Connections,
    /// Every way to draw that can be chosen now. The connected one comes first.
    pub images: Pens,
    /// Draws when a request doesn't choose.
    pub image: Option<Pen>,
    pub worlds: PathBuf,
    pub storage: Arc<dyn Storage>,
    pub ui: PathBuf,
    pub hosts: Vec<String>,
    pub origins: Vec<String>,
    pub stories: Stories,
}
struct App { o: Options, port: u16, store: Store, known: Mutex<Vec<Choice>>, /// Many people run on a single graphics card, so only one picture is drawn at a time
    pen: tokio::sync::Mutex<()>, /// The world being drawn, and what stops it.
    drawing: Mutex<Option<(String, Arc<tokio::sync::Notify>)>> }

/// Callers are told what they did wrong. Our own faults are only logged.
struct Bad(StatusCode, String);
fn bad<T>(why: impl Into<String>) -> Result<T, Bad> { Err(Bad(StatusCode::BAD_REQUEST, why.into())) }
fn none<T>(why: &str) -> Result<T, Bad> { Err(Bad(StatusCode::NOT_FOUND, why.into())) }
impl From<anyhow::Error> for Bad { fn from(e: anyhow::Error) -> Self { eprintln!("{e:#}"); Bad(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on the server.".into()) } }
impl From<Refused> for Bad { fn from(Refused(status, why): Refused) -> Self { Bad(status, why.into()) } }
fn reply(status: StatusCode, x: Value) -> Response { (status, axum::Json(x)).into_response() }
const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'!').remove(b'~').remove(b'*').remove(b'\'').remove(b'(').remove(b')');
fn encode(x: &str) -> String { utf8_percent_encode(x, COMPONENT).to_string() }

fn offer(m: &Choice) -> Value { json!({ "id": m.id, "name": m.name, "group": m.group, "efforts": m.model.efforts(), "more": m.more }) }

/// One JSON object per line. Work goes on to the end even if the receiver disconnects.
fn stream() -> (UnboundedSender<Value>, Response) {
    let (tx, rx) = unbounded_channel::<Value>();
    let body = Body::from_stream(UnboundedReceiverStream::new(rx).map(|x| Ok::<_, Infallible>(format!("{x}\n"))));
    (tx, ([(header::CONTENT_TYPE, "application/x-ndjson; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], body).into_response())
}

/// Everything said about an answer so far, then the rest as it comes.
fn follow(mut rows: watch::Receiver<Vec<Value>>) -> Response {
    let (tx, res) = stream();
    tokio::spawn(async move {
        let mut at = 0;
        loop {
            let new = rows.borrow_and_update()[at..].to_vec();
            at += new.len();
            for x in new { if tx.send(x).is_err() { return; } }
            if rows.changed().await.is_err() { return; }
        }
    });
    res
}

/// An address changes with its picture, so a browser may keep it.
fn shown(bytes: Vec<u8>) -> Result<Response, Bad> {
    let Some(kind) = kind_of(&bytes) else { return none("No such image.") };
    Ok(([(header::CONTENT_TYPE, format!("image/{kind}").as_str()), (header::X_CONTENT_TYPE_OPTIONS, "nosniff"), (header::CACHE_CONTROL, "private, max-age=31536000, immutable")], bytes).into_response())
}
/// Portrait addresses.
type Faces = Arc<dyn Fn(Option<&str>) -> Value + Send + Sync>;
/// The picture of the event that happens, or of the place the player has just come to.
fn scene(face: &Faces, event: Option<&str>, place: Option<&str>) -> Value {
    let of = |x: Option<&str>| x.map_or(Value::Null, |x| face(Some(&format!("~{x}"))));
    Some(of(event)).filter(|x| !x.is_null()).unwrap_or_else(|| of(place))
}
/// The pictures of the turns by their index, and what is being drawn for this session.
fn easel(s: &Session) -> Value {
    let (g, e) = (s.game(), s.easel());
    let keys: Vec<String> = (0..g.turns.len()).map(|n| turn_key(&g, n)).collect();
    let name = |id: &str| match id.strip_prefix('~') { Some(_) => json!({ "kind": "place" }), None => json!({ "kind": "portrait", "name": g.name_of(Some(id)) }) };
    json!({
        "pictures": keys.iter().map(|k| e.pictures.iter().rev().find(|x| x.starts_with(k)).map(|x| format!("/api/sessions/{}/art/{x}", encode(&s.id)))).collect::<Vec<_>>(),
        "scene": e.scene.as_ref().and_then(|x| Some(json!({ "turn": keys.iter().position(|k| *k == x.key)?, "drawing": x.why.is_none(), "why": x.why }))),
        "fill": e.fill.as_ref().map(|f| json!({ "with": f.pen.id, "name": f.pen.name, "left": f.left, "max": f.max, "on": f.why.is_none() && f.left > 0, "why": f.why, "drawing": f.now.iter().map(|x| name(x)).collect::<Vec<_>>() })),
    })
}
impl App {
    fn faces(&self, g: &Game) -> Faces {
        let have = g.from.as_ref().map(|f| portraits(&self.o.worlds.join(f))).unwrap_or_default();
        let from = g.from.clone().unwrap_or_default();
        Arc::new(move |id| id.and_then(|x| have.get(&nfc(x)).map(|p| json!(format!("/api/worlds/{}/art/{}?v={}", encode(&from), encode(x), p.1)))).unwrap_or(Value::Null))
    }
    fn view(&self, session: &Session) -> Value {
        let (id, g, art) = (&session.id, &session.game(), easel(session));
        let (face, w, l) = (self.faces(g), &g.world, g.lang());
        let mut states = vec![start(g)];
        for t in &g.turns { let s = &states[states.len() - 1]; states.push(settle(g, step(g, s, &t.judgement), t)); }
        let s = &states[g.turns.len()];
        let choices: Vec<String> = g.turns.last().and_then(|t| t.review.as_ref()).map(|r| r.choices.iter().map(|c| if c.starts_with('(') { c.clone() } else { format!("({c})") }).collect()).unwrap_or_default();
        let changes = |i: usize| match (&w.rules, &states[i].sheet, &states[i + 1].sheet) { (Some(r), Some(a), Some(b)) => sheet::diff(l, r, a, b), _ => vec![] };
        let growth = |i: usize| match (&states[i].sheet, &states[i + 1].sheet) { (Some(a), Some(b)) => sheet::grown(l, a, b, g.turns[i].review.as_ref().and_then(|r| r.tally.as_ref())), _ => vec![] };
        let notices = |i: usize| notice::notices(g, &states[i], &states[i + 1], &g.turns[i]);
        let ties = |i: usize| match (&states[i].sheet, &states[i + 1].sheet) { (Some(a), Some(b)) => sheet::tied(a, b).map(|t| json!({ "who": t.who, "bond": t.bond, "text": t.text })).collect(), _ => vec![] };
        let people = |xs: &[String]| xs.iter().map(|x| json!({ "id": x, "name": g.name_of(Some(x)), "portrait": face(Some(x)) })).collect::<Vec<_>>();
        // the screen has been shown everyone who was there before this turn or stayed after it. Someone only the judge saw come and go stays unnamed
        let there = |i: usize, j: &Judgement| people(&j.present.iter().filter(|x| states[i].present.contains(x) || !j.exit && !j.gone.contains(x)).cloned().collect::<Vec<_>>());
        let titled = |d: &Danger, how: &str| w.event(&d.event).and_then(|e| e.crisis.as_ref()).map(|c| json!({ "title": c.title, "how": how }));
        let crisis = |a: &State, b: &State, t: &Turn| match (&a.crisis, crisis_end(a, &t.judgement), &b.crisis) {
            (Some(d), Some(met), _) => titled(d, if met { "met" } else { "lost" }),
            (None, _, Some(d)) => titled(d, "began"),
            _ => None,
        };
        let clock = |s: &State| w.rules.as_ref().zip(s.sheet.as_ref()).map(|(r, x)| format!("{}, {}", sheet::clock(l, r, x), x.spot));
        json!({
            "id": id, "lang": l.id, "title": w.title, "opening": w.opening, "place": w.place(&s.place).map(|p| &p.name),
            "present": people(&s.present),
            "me": g.as_.as_ref().and_then(|x| w.character(x)).map(|c| json!({ "id": c.id, "name": c.name, "portrait": face(Some(&c.id)), "role": c.role, "wants": c.wants, "voice": c.voice, "secrets": c.lies.iter().map(|l| &l.truth).collect::<Vec<_>>() })),
            "found": s.found.iter().filter_map(|x| w.fact(x)).map(|f| json!({ "id": f.id, "text": f.text })).collect::<Vec<_>>(),
            "cast": g.cast().map(|c| json!({ "name": c.name, "portrait": face(Some(&c.id)), "moods": c.moods.iter().map(|m| (m.clone(), face(Some(&format!("{}~{m}", c.id))))).filter(|x| !x.1.is_null()).collect::<serde_json::Map<_, _>>() })).collect::<Vec<_>>(),
            "extras": g.from.as_ref().map(|f| portraits(&self.o.worlds.join(f))).unwrap_or_default().keys().filter_map(|k| Some((k.strip_prefix('@')?.to_string(), face(Some(k))))).collect::<serde_json::Map<_, _>>(),
            "ended": s.out, "choices": choices, "art": { "scene": art["scene"], "fill": art["fill"] }, "cover": face(Some("~cover")),
            "act": g.act(s).map(|a| json!({ "n": s.act + 1, "of": s.acts, "title": a.title })), "over": g.over(s),
            "crisis": s.crisis.as_ref().and_then(|d| Some((d, w.event(&d.event)?.crisis.as_ref()?))).map(|(d, c)| json!({ "title": c.title, "left": d.left, "of": c.turns })),
            "sheet": w.rules.as_ref().zip(s.sheet.as_ref()).map(|(r, x)| json!({ "clock": sheet::clock(l, r, x), "spot": x.spot, "body": x.body, "bodyMax": x.body_max, "money": (!r.coins.is_empty()).then(|| sheet::money(l, r, x.purse)), "stats": x.stats.iter().map(|(k, n)| json!({ "id": k, "value": n })).collect::<Vec<_>>(), "items": x.items, "gauges": x.gauges.iter().map(|g| json!({ "id": g.id, "now": g.now, "max": g.max, "moves": g.moves, "text": r.gauges.iter().find(|y| y.id == g.id).map(|y| y.lead()) })).collect::<Vec<_>>(), "traits": x.traits, "skills": x.skills, "marks": x.marks, "goals": x.goals, "ties": x.ties })),
            "turns": g.turns.iter().enumerate().map(|(i, t)| json!({
                "player": t.player, "key": t.key, "picture": art["pictures"][i], "clock": clock(&states[i]), "act": g.opens(&states[i], &states[i + 1]).map(|a| json!({ "n": states[i + 1].act + 1, "title": a.title })), "over": g.over(&states[i + 1]) && !g.over(&states[i]),
                "crisis": crisis(&states[i], &states[i + 1], t),
                "scene": scene(&face, t.judgement.event.as_deref(), (states[i].place != states[i + 1].place).then_some(t.place.as_str())), "ruling": t.judgement.ruling.as_ref().map(|r| json!({ "stat": r.stat, "difficulty": r.difficulty, "tier": r.tier })), "growth": growth(i), "changes": changes(i), "ties": ties(i), "present": there(i, &t.judgement), "notices": notices(i),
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
        let effort = match &body["effort"] { Value::Null => None, x => Some(x.as_str().unwrap_or("").to_string()) };
        if effort.as_ref().is_some_and(|e| !choice.model.efforts().contains(e)) { return bad("This model doesn't have that effort. Choose another one."); }
        let Ok(length) = serde_json::from_value::<Option<Length>>(body["length"].clone()) else { return bad("length is short, normal or long."); };
        let key: String = body["key"].as_str().unwrap_or("").chars().take(64).collect();
        if s.busy.swap(true, SeqCst) { return Err(Bad(StatusCode::CONFLICT, "Still answering the last message.".into())); }
        if body["of"].as_u64().is_some_and(|n| n as usize != s.game().turns.len()) { s.busy.store(false, SeqCst); return Err(Bad(StatusCode::CONFLICT, "This story went on in another window. See what is new, then send yours again.".into())); }
        let (tx, rows) = watch::channel(Vec::new());
        let tx = Arc::new(tx);
        *s.live() = Some(Live { text: text.clone(), after, key: key.clone(), rows: rows.clone() });
        let res = follow(rows.clone());
        let app = self.clone();
        tokio::spawn(async move {
            let send = |x: Value| tx.send_modify(|v| v.push(x));
            send(json!({ "type": "thinking" }));
            let model = &*choice.model;
            let alive = { let tx = tx.clone(); tokio::spawn(async move { loop { tokio::time::sleep(std::time::Duration::from_secs(20)).await; tx.send_modify(|v| v.push(json!({ "type": "thinking" }))); } }) }; // a silent connection gets cut on the way
            let played = async {
                let _one = s.turn.lock().await;
                app.reread(&s, after, model).await?;
                let g = s.game().until(after);
                let face = app.faces(&g);
                let emit = |e: Emit| {
                    let mut v = json!(e);
                    match &e {
                        Emit::Speaker { speaker, .. } => v["portrait"] = face(speaker.as_deref()),
                        Emit::Ruling { stat, difficulty, tier } => { let c = notice::roll(g.lang(), stat, *difficulty, *tier); v["notice"] = json!({ "kind": c.kind, "label": c.label, "text": c.text }); }
                        Emit::Scene { place, event } => { let x = scene(&face, event.as_deref(), place.as_deref()); if x.is_null() { return; } v = json!({ "type": "scene", "scene": x }); }
                        _ => {}
                    }
                    send(v);
                };
                let p = play(&g, &text, &Tuned { model, effort }, &emit, choice.budget, dice(), length).await?;
                app.store.add_turn(&s, after, Turn { key, ..p.turn }).await?;
                app.fill(&s);
                anyhow::Ok(p.rest)
            }.await;
            alive.abort();
            s.busy.store(false, SeqCst);
            match played {
                Err(e) => send(json!({ "type": "error", "message": e.to_string(), "text": text })),
                Ok(rest) => {
                    send(json!({ "type": "done", "rest": rest, "session": app.view(&s) }));
                    let _one = s.turn.lock().await;
                    match app.reread(&s, s.game().turns.len(), model).await { Ok(()) => send(json!({ "type": "session", "session": app.view(&s) })), Err(e) => eprintln!("reread failed: {e:#}") }
                }
            }
            let mut now = s.live();
            if now.as_ref().is_some_and(|x| x.rows.same_channel(&rows)) { *now = None; } // the next answer may have begun already
        });
        Ok(res)
    }

    /// Goes on to the end even if the screen disconnects, so that a story is never left locked.
    async fn remove(self: &Arc<Self>, s: Arc<Session>) -> Result<Response, Bad> {
        if s.busy.swap(true, SeqCst) { return Err(Bad(StatusCode::CONFLICT, "Still answering the last message.".into())); }
        let app = self.clone();
        tokio::spawn(async move {
            let _one = s.turn.lock().await;
            { let mut e = s.easel(); e.fill = None; if let Some(x) = &e.scene { x.stop.notify_one(); } }
            let done = app.store.remove(&s).await;
            if done.is_err() { s.busy.store(false, SeqCst); }
            done
        }).await.map_err(anyhow::Error::from)??;
        Ok(reply(StatusCode::OK, json!({})))
    }

    /// Only a way to draw that is on the list, or the connected one.
    async fn pen(&self, with: &Value) -> Result<Pen, Bad> {
        match with {
            Value::Null => self.o.image.clone().map_or_else(|| bad("No image model is connected. See docs/ADAPTERS.md."), Ok),
            x => (self.o.images)().await.into_iter().find(|p| Some(p.id.as_str()) == x.as_str()).map_or_else(|| bad("That way of drawing isn't available right now. Choose another one."), Ok),
        }
    }
    /// The world as its author wrote it. Pictures are drawn from that one, so that every language shares them.
    fn world(&self, id: &str) -> Result<Option<World>> { Ok(worlds(&self.o.worlds, None)?.into_iter().find(|w| w.id == id).and_then(|w| w.world.ok())) }

    /// Finishes and saves the drawing even if the screen disconnects.
    async fn paint(self: &Arc<Self>, id: String, w: World, body: &Value) -> Result<Response, Bad> {
        let pen = self.pen(&body["with"]).await?;
        let Ok(kinds) = serde_json::from_value::<Option<Vec<Kind>>>(body["kinds"].clone()) else { return bad("kinds is a list of portrait and place.") };
        let max = match &body["max"] { Value::Null => usize::MAX, x => match x.as_u64() { Some(n) => n as usize, None => return bad("max must be a number.") } };
        let order = Order { kinds: kinds.unwrap_or(vec![Kind::Portrait]), stale: body["stale"] == true, max };
        let stop = Arc::new(tokio::sync::Notify::new());
        {
            let mut now = self.drawing.lock().unwrap_or_else(|e| e.into_inner());
            if now.is_some() { return Err(Bad(StatusCode::CONFLICT, "Already drawing.".into())); }
            *now = Some((id.clone(), stop.clone()));
        }
        let (tx, res) = stream();
        let (app, dir) = (self.clone(), self.o.worlds.join(id));
        tokio::spawn(async move {
            let r = draw(&dir, &w, &*pen.image, &order, &app.pen, &stop, &|e| { let _ = tx.send(json!(e)); }).await;
            *app.drawing.lock().unwrap_or_else(|e| e.into_inner()) = None;
            let _ = tx.send(match r { Ok(()) => json!({ "type": "done", "art": art_of(&dir, &w, app.o.image.is_some()) }), Err(e) => json!({ "type": "error", "message": e.to_string() }) });
        });
        Ok(res)
    }

    /// Draws one turn. The story goes on meanwhile, and the picture is there when it is done.
    async fn sketch(self: &Arc<Self>, s: Arc<Session>, body: &Value) -> Result<Response, Bad> {
        let g = s.game();
        let Some(n) = body["turn"].as_u64().map(|n| n as usize).filter(|n| *n < g.turns.len()) else { return bad("turn is the place of a turn in turns, from 0.") };
        if !self.store.keeps_pictures(&s).await? { return bad("This server doesn't keep pictures of scenes."); }
        let pen = self.pen(&body["with"]).await?;
        let dir = g.from.as_ref().map(|f| self.o.worlds.join(f)).filter(|_| pen.image.references());
        if scene_call(&g, n, None).is_none() { return bad("There is nothing to draw."); }
        let (key, stop) = (turn_key(&g, n), Arc::new(tokio::sync::Notify::new()));
        {
            let mut e = s.easel();
            if let Some(x) = e.scene.as_ref().filter(|x| x.why.is_none()) {
                if (0..g.turns.len()).any(|n| turn_key(&g, n) == x.key) { return Err(Bad(StatusCode::CONFLICT, "Already drawing.".into())); }
                x.stop.notify_one(); // its turn was rewound away, so nobody waits for it
            }
            e.scene = Some(Sketch { key: key.clone(), why: None, stop: stop.clone() });
        }
        let (app, now) = (self.clone(), s.clone());
        tokio::spawn(async move {
            let work = async {
                let _one = app.pen.lock().await;
                let g = now.game(); // the wait can be long, and nobody wants to pay for a turn that was rewound away meanwhile
                let Some(n) = (0..g.turns.len()).find(|n| turn_key(&g, *n) == key) else { return Ok(None) };
                let Some(call) = scene_call(&g, n, dir.as_deref()) else { return Ok(None) }; // only now, because what was drawn meanwhile may have changed the portraits
                if now.gone().await { return Ok(None); }
                picture(&*pen.image, &call).await.map(Some)
            };
            let r = tokio::select! { r = work => Some(r), _ = stop.notified() => None };
            let r = match r { Some(Ok(Some((data, kind)))) => app.store.hang(&now, &key, (&data, kind)).await, Some(Err(e)) => Err(e), _ => Ok(()) };
            let mut e = now.easel();
            if e.scene.as_ref().is_some_and(|x| Arc::ptr_eq(&x.stop, &stop)) { e.scene = r.err().map(|x| Sketch { key, why: Some(x.to_string()), stop }); }
        });
        Ok(reply(StatusCode::ACCEPTED, easel(&s)))
    }

    /// Draws what the last turn lacks, if the player turned that on. It goes to the folder of the world, for every story there.
    fn fill(self: &Arc<Self>, s: &Arc<Session>) {
        let g = s.game();
        let Some(from) = g.from.clone().filter(|_| s.easel().fill.as_ref().is_some_and(|f| f.why.is_none() && f.left > 0)) else { return };
        let Ok(Some(w)) = self.world(&from) else { return };
        let dir = self.o.worlds.join(from);
        let (todo, mark): (Vec<String>, _) = { let mut e = s.easel(); let Some(f) = &mut e.fill else { return }; let xs: Vec<String> = wanted(&g).into_iter().filter(|x| needs(&dir, &w, x, false) && !f.now.contains(x)).take(f.left).collect(); f.now.extend(xs.clone()); (xs, f.mark.clone()) };
        let (app, s) = (self.clone(), s.clone());
        tokio::spawn(async move {
            for id in todo {
                let _one = app.pen.lock().await;
                let mut pen = None;
                if !s.gone().await && needs(&dir, &w, &id, false) && let Some(f) = s.easel().fill.as_mut().filter(|f| Arc::ptr_eq(&f.mark, &mark) && f.why.is_none() && f.left > 0) { f.left -= 1; pen = Some(f.pen.clone()); } // counted when it is sent, because a failure can cost as much
                let r = match pen { Some(p) => draw_one(&dir, &w, &id, false, &*p.image).await, None => Ok(()) };
                let mut e = s.easel();
                let Some(f) = e.fill.as_mut().filter(|f| Arc::ptr_eq(&f.mark, &mark)) else { continue }; // turned off or changed meanwhile
                f.now.retain(|x| *x != id);
                let why = r.err().map(|e| e.to_string());
                if let (Some(a), Some(b)) = (&f.last, &why) && alike(a, b) { f.why = why.clone(); }
                f.last = why;
            }
        });
    }
    async fn set_fill(self: &Arc<Self>, s: &Arc<Session>, body: &Value) -> Result<Response, Bad> {
        let Some(max) = body["max"].as_u64().map(|n| n as usize).filter(|n| *n <= FILL) else { return bad(format!("max is the most pictures to draw, up to {FILL}. 0 turns it off.")) };
        if max == 0 { s.easel().fill = None; return Ok(reply(StatusCode::OK, easel(s))); }
        let pen = self.pen(&body["with"]).await?;
        s.easel().fill = Some(Fill { mark: Default::default(), pen, left: max, max, now: vec![], last: None, why: None });
        self.fill(s); // what is on the screen now
        Ok(reply(StatusCode::OK, easel(s)))
    }

    /// A world to hand to someone else, with a played story in it only if one is given.
    async fn template(&self, id: String, story: Option<Game>) -> Result<Response, Bad> {
        let (dir, name) = (self.o.worlds.join(&id), format!("{}{}.zip", encode(&id), if story.is_some() { "-story" } else { "" }));
        let data = tokio::task::spawn_blocking(move || pack::pack(&dir, story.as_ref())).await.map_err(anyhow::Error::from)?.or_else(|e| bad(format!("{e:#}")))?;
        Ok(([(header::CONTENT_TYPE, "application/zip".to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename*=UTF-8''{name}")), (header::CACHE_CONTROL, "no-store".into())], data).into_response())
    }

    async fn add(&self, data: impl AsRef<[u8]> + Send + 'static) -> Result<Response, Bad> {
        let dir = self.o.worlds.clone();
        let (id, w, story) = tokio::task::spawn_blocking(move || pack::unpack(&dir, data.as_ref())).await.map_err(anyhow::Error::from)?.or_else(|e| bad(format!("{e:#}")))?;
        Ok(reply(StatusCode::CREATED, json!({ "id": id, "title": w.title, "session": match story { Some(g) => Some(self.store.add(g).await?.id.clone()), None => None } })))
    }

    async fn file(&self, path: &str) -> Response {
        let name = if path == "/" { "index.html" } else { &path[1..] };
        let safe = name.contains('.') && !name.contains("..") && name.split('/').all(|x| !x.is_empty() && !x.starts_with('.') && x.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))); // built screens keep their files in folders
        let Some(bytes) = (if safe { tokio::fs::read(self.o.ui.join(name)).await.ok() } else { None }) else { return (StatusCode::NOT_FOUND, "Not found").into_response() };
        let kind = match name.rsplit('.').next() { Some("html") => "text/html; charset=utf-8", Some("css") => "text/css; charset=utf-8", Some("js" | "mjs") => "text/javascript; charset=utf-8", Some("json" | "map") => "application/json", Some("svg") => "image/svg+xml", Some("png") => "image/png", Some("jpg" | "jpeg") => "image/jpeg", Some("webp") => "image/webp", Some("gif") => "image/gif", Some("mp3") => "audio/mpeg", Some("wasm") => "application/wasm", Some("ico") => "image/x-icon", Some("woff2") => "font/woff2", _ => "application/octet-stream" };
        ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "no-store"), (header::CONTENT_SECURITY_POLICY, &format!("default-src 'self'; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'self' {}", self.o.origins.join(" ")))], bytes).into_response()
    }

    async fn route(self: &Arc<Self>, req: Request) -> Result<Response, Bad> {
        let (parts, body) = req.into_parts();
        let path = parts.uri.path().to_string();
        let Ok(segs) = path[1..].split('/').map(|x| percent_decode_str(x).decode_utf8().map(|x| x.into_owned())).collect::<Result<Vec<_>, _>>() else { return none("Not found.") };
        if segs[0] != "api" { return Ok(self.file(&path).await); }
        if parts.method == Method::DELETE {
            let segs: Vec<&str> = segs[1..].iter().map(String::as_str).collect();
            if let ["worlds", id, "art"] = segs.as_slice() {
                let now = self.drawing.lock().unwrap_or_else(|e| e.into_inner());
                let Some((_, stop)) = now.as_ref().filter(|x| x.0 == *id) else { return none("Nothing is being drawn.") };
                stop.notify_one();
                return Ok(reply(StatusCode::OK, json!({})));
            }
            let ["sessions", id, rest @ ..] = segs.as_slice() else { return none("Not found.") };
            let Some(s) = self.store.get(id).await? else { return none("Not found.") };
            return match rest {
                [] => self.remove(s).await,
                ["art"] => { { let mut e = s.easel(); if let Some(x) = e.scene.take() { x.stop.notify_one(); } } Ok(reply(StatusCode::OK, easel(&s))) }
                ["art", name] => if self.store.unhang(&s, name).await? { Ok(reply(StatusCode::OK, easel(&s))) } else { none("No such image.") },
                _ => none("Not found."),
            };
        }
        let post = parts.method == Method::POST;
        if !post && parts.method != Method::GET { return none("Not found."); }
        let zip = post && parts.headers.get(header::CONTENT_TYPE).is_some_and(|x| x == "application/zip");
        if zip && path == "/api/worlds" {
            let Ok(data) = to_bytes(body, pack::MAX).await else { return Err(Bad(StatusCode::PAYLOAD_TOO_LARGE, "The template is too large.".into())) };
            return self.add(data).await;
        }
        let body: Value = if !post { Value::Null } else {
            if !parts.headers.get(header::CONTENT_TYPE).is_some_and(|x| x.to_str().is_ok_and(|x| x.starts_with("application/json"))) { return Err(Bad(StatusCode::UNSUPPORTED_MEDIA_TYPE, "content-type must be application/json.".into())); }
            let Ok(bytes) = to_bytes(body, 64 * 1024).await else { return Err(Bad(StatusCode::PAYLOAD_TOO_LARGE, "The request is too large.".into())) };
            match serde_json::from_slice(&bytes) { Ok(x) => x, Err(_) => return bad("Could not read the JSON.") }
        };
        let ok = |x: Value| Ok(reply(StatusCode::OK, x));
        let asked = |k: &str| parts.uri.query()?.split('&').find_map(|x| x.strip_prefix(k)?.strip_prefix('=')).and_then(|x| Some(percent_decode_str(x).decode_utf8().ok()?.into_owned()));
        let segs: Vec<&str> = segs[1..].iter().map(String::as_str).collect();
        match (post, segs.as_slice()) {
            (false, ["worlds"]) => { let first: Vec<Listed> = worlds(&self.o.worlds, None)?; ok(worlds(&self.o.worlds, asked("lang").as_deref())?.iter().zip(&first).map(|(f, first)| match &f.world {
                Ok(w) => json!({ "id": f.id, "lang": w.lang().id, "title": w.title, "about": w.about, "opening": w.opening, "characters": w.characters.iter().map(|c| json!({ "id": c.id, "name": c.name, "role": c.role })).collect::<Vec<_>>(), "places": w.places.iter().map(|p| json!({ "id": p.id, "name": p.name })).collect::<Vec<_>>(), "art": art_of(&self.o.worlds.join(&f.id), first.world.as_ref().unwrap_or(w), self.o.image.is_some()), "cover": portraits(&self.o.worlds.join(&f.id)).get("~cover").map(|p| format!("/api/worlds/{}/art/~cover?v={}", encode(&f.id), p.1)), "rules": w.rules.as_ref().map(|r| json!({ "points": r.points, "stats": r.stats, "hero": r.hero })), "errors": [] }),
                Err(e) => json!({ "id": f.id, "lang": null, "title": f.id, "about": null, "opening": null, "characters": [], "places": [], "art": null, "rules": null, "errors": e }),
            }).collect()) }
            (true, ["worlds"]) => {
                let Some(from) = body["from"].as_str() else { return bad("from must be the address of a story.") };
                self.add(self.o.stories.fetch(from).await?).await
            }
            // a picture or a link on another site sends no Origin, and these make the engine call out or start a program
            (false, ["stories", _] | ["ready"] | ["images"] | ["connections"] | ["models"] | ["sessions", _, "curtain"]) if !parts.headers.contains_key(header::ORIGIN) && parts.headers.get("sec-fetch-site").is_some_and(|x| x != "same-origin" && x != "none") => Err(Bad(StatusCode::FORBIDDEN, "Another site can't ask for this.".into())),
            (false, ["stories", from]) => ok(json!(self.o.stories.about(from).await?)),
            (false, ["ready"]) => {
                let lang = asked("lang").and_then(|x| Lang::get(&x)).unwrap_or(&LANGS[0]);
                let trouble = self.chosen(asked("model").as_deref()).await?.model.trouble().await;
                ok(json!({ "problem": trouble.map(|t| t.say(lang)), "models": lang.word("models_page") }))
            }
            (false, ["images"]) => {
                let lang = asked("lang").and_then(|x| Lang::get(&x)).unwrap_or(&LANGS[0]);
                ok(futures::future::join_all((self.o.images)().await.into_iter().map(|p| async move {
                    let (trouble, price) = tokio::join!(p.image.trouble(), async { if p.price.is_some() { p.price } else { p.image.price().await } });
                    json!({ "id": p.id, "name": p.name, "note": p.note, "pays": p.pays, "price": price, "faces": p.image.references(), "problem": trouble.map(|t| t.say(lang)) })
                })).await.into())
            }
            (false, ["models"]) => ok(self.models().await.iter().map(offer).collect()),
            (false, ["connections"]) => {
                let lang = asked("lang").and_then(|x| Lang::get(&x)).unwrap_or(&LANGS[0]);
                let all = (self.o.connections)(asked("again").is_some()).await;
                self.models().await; // so that what the page offers can be chosen
                ok(all.iter().map(|c| json!({ "id": c.id, "name": c.name, "kind": c.kind, "pays": c.pays, "state": c.trouble.as_ref().map_or("ready", |t| t.kind()), "problem": c.trouble.as_ref().map(|t| t.say(lang)), "models": c.models.iter().map(offer).collect::<Vec<_>>() })).collect())
            }
            (false, ["sessions"]) => {
                let mut out = Vec::new();
                for id in self.store.list().await? {
                    let Ok(Some(s)) = self.store.get(&id).await else { continue };
                    let g = s.game();
                    out.push(json!({ "id": id, "world": g.from, "title": g.world.title, "as": g.as_.as_deref().map(|x| g.name_of(Some(x))), "with": g.cast().map(|c| &c.name).collect::<Vec<_>>(), "turns": g.turns.len() }));
                }
                ok(json!(out))
            }
            (true, ["sessions"]) => {
                let setup: Setup = match serde_json::from_value(body) { Ok(x) => x, Err(e) => return bad(format!("A new story doesn't have this shape. {e}")) };
                match self.store.create(&setup).await { Ok(s) => Ok(reply(StatusCode::CREATED, self.view(&s))), Err(e) => bad(e.to_string()) }
            }
            (false, ["worlds", id, "template"]) => {
                let Some(id) = worlds(&self.o.worlds, None)?.into_iter().map(|w| w.id).find(|w| w == id) else { return none("There is no such world.") };
                self.template(id, None).await
            }
            (_, ["worlds", id, "art", rest @ ..]) => {
                let Some(Listed { world: Ok(w), id }) = worlds(&self.o.worlds, None)?.into_iter().find(|w| w.id == *id) else { return none("There is no such world.") };
                let dir = self.o.worlds.join(&id);
                match (post, rest) {
                    (true, []) => self.paint(id, w, &body).await,
                    (false, [who]) => {
                        let Some(bytes) = portraits(&dir).get(&nfc(who)).and_then(|p| std::fs::read(&p.0).ok()) else { return none("No such image.") };
                        shown(bytes)
                    }
                    _ => none("Not found."),
                }
            }
            (_, ["sessions", id, rest @ ..]) => {
                let Some(s) = self.store.get(id).await? else { return none("Not found.") };
                match (post, rest) {
                    (false, []) => {
                        let answering = s.live().as_ref().map(|x| json!({ "text": x.text, "after": x.after, "key": x.key })); // read first, so an answer that ends right now is already in the story
                        let mut v = self.view(&s);
                        v["answering"] = json!(answering);
                        ok(v)
                    }
                    (false, ["live"]) => {
                        let live = s.live().clone();
                        live.map_or_else(|| none("Nothing is being answered."), |x| Ok(follow(x.rows)))
                    }
                    (false, ["template"]) => { let g = s.game(); self.template(g.from.clone().unwrap_or("story".into()), Some(g)).await }
                    (true, ["say"]) => self.say(s, &body).await,
                    (false, ["art"]) => ok(easel(&s)),
                    (true, ["art"]) => self.sketch(s, &body).await,
                    (false, ["art", name]) => { let Some(bytes) = self.store.picture(&s, name).await? else { return none("No such image.") }; shown(bytes) }
                    (true, ["fill"]) => self.set_fill(&s, &body).await,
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
        h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, DELETE"));
        h.insert(header::VARY, HeaderValue::from_static("origin"));
    }
    res
}

/// Opens only on this computer. Returns the port and the work that runs until the end.
pub async fn serve(o: Options, port: u16) -> Result<(u16, impl Future<Output = Result<()>>)> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    let port = listener.local_addr()?.port();
    let app = Arc::new(App { store: Store::new(o.storage.clone(), o.worlds.clone()), known: Mutex::new(vec![o.default.clone()]), pen: Default::default(), drawing: Default::default(), port, o });
    Ok((port, async move { Ok(axum::serve(listener, Router::new().fallback(handle).with_state(app)).await?) }))
}
