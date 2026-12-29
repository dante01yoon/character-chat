//! The image connections against stand-ins that speak the same shapes. Nothing here leaves this computer.
use std::sync::{Arc, Mutex};

use axum::{Router, body::Bytes, extract::Request, http::StatusCode, response::{IntoResponse, Response}};
use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Value, json};
use storyajar::{art::*, config, image::*, model::Trouble};

const PNG: [u8; 7] = [0x89, 0x50, 0x4e, 0x47, 1, 2, 3];
const HARD: &str = "Gatekeeper \"Bear\"\nLook: a scar \\ %width% {a|b} 곰";

#[derive(Clone)]
struct Asked { line: String, key: Option<String>, kind: String, body: Bytes }
impl Asked { fn json(&self) -> Value { serde_json::from_slice(&self.body).unwrap() } fn text(&self) -> String { String::from_utf8_lossy(&self.body).into_owned() } }
type Log = Arc<Mutex<Vec<Asked>>>;
/// A server that remembers what it was asked, and answers with what `f` says.
async fn server(f: impl Fn(&str, usize) -> Response + Clone + Send + Sync + 'static) -> (String, Log) {
    let log = Log::default();
    let mine = log.clone();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    let app = Router::new().fallback(move |req: Request| { let (f, log) = (f.clone(), mine.clone()); async move {
        let (line, key, kind) = { let head = |k: &str| req.headers().get(k).and_then(|x| x.to_str().ok()).map(str::to_string); (format!("{} {}", req.method(), req.uri()), head("authorization"), head("content-type").unwrap_or_default()) };
        let body = axum::body::to_bytes(req.into_body(), usize::MAX).await.unwrap();
        let n = { let mut log = log.lock().unwrap(); log.push(Asked { line: line.clone(), key, kind, body }); log.iter().filter(|x| x.line == line).count() };
        f(&line, n)
    } });
    tokio::spawn(async move { axum::serve(l, app).await });
    (at, log)
}
fn ok(v: Value) -> Response { axum::Json(v).into_response() }
fn no(status: u16, v: Value) -> Response { (StatusCode::from_u16(status).unwrap(), axum::Json(v)).into_response() }
fn call(prompt: &str, references: Vec<std::path::PathBuf>) -> ImageCall { ImageCall { v: 1, kind: "scene", prompt: prompt.into(), width: 1536, height: 1024, references } }
fn lines(log: &Log) -> Vec<String> { log.lock().unwrap().iter().map(|x| x.line.clone()).collect() }
fn faces(n: usize) -> (tempfile::TempDir, Vec<std::path::PathBuf>) {
    let d = tempfile::tempdir().unwrap();
    let all = (0..n).map(|i| { let p = d.path().join(format!("{i}.png")); std::fs::write(&p, PNG).unwrap(); p }).collect();
    (d, all)
}
fn mine() -> Value { json!({
    "3": { "class_type": "KSampler", "inputs": { "seed": 1, "steps": 8, "positive": ["6", 0] } },
    "5": { "class_type": "EmptySD3LatentImage", "inputs": { "width": 512, "height": 512, "batch_size": 1 } },
    "6": { "class_type": "CLIPTextEncode", "inputs": { "text": "masterpiece. %prompt%" } },
    "7": { "class_type": "ImageResize", "inputs": { "width": 256, "height": 256 } },
    "8": { "class_type": "LoadImage", "inputs": { "image": "old.png" }, "_meta": { "title": "%reference%" } },
    "9": { "class_type": "LoadImage", "inputs": { "image": "other.png" }, "_meta": { "title": "%reference%" } }
}) }

#[test]
fn a_workflow_gets_the_prompt_the_size_and_a_new_seed_and_nothing_else_changes() {
    let w = Workflow::read(&mine().to_string()).unwrap();
    let v = w.fill(&call(HARD, vec![]), &[]);
    let mut want = mine();
    want["6"]["inputs"]["text"] = json!(format!("masterpiece. {HARD}"));
    want["5"]["inputs"] = json!({ "width": 1536, "height": 1024, "batch_size": 1 });
    want["3"]["inputs"]["seed"] = v["3"]["inputs"]["seed"].clone();
    assert_eq!(v, want);
    assert!(v["3"]["inputs"]["seed"].is_u64() && v["3"]["inputs"]["seed"] != w.fill(&call(HARD, vec![]), &[])["3"]["inputs"]["seed"]);
    let two = w.fill(&call("x", vec![]), &[json!("a"), json!("b")]);
    assert_eq!((&two["8"]["inputs"]["image"], &two["9"]["inputs"]["image"]), (&json!("a"), &json!("b")));
    assert_eq!(w.fill(&call("x", vec![]), &[json!("a")])["9"]["inputs"]["image"], "a"); // never someone else's picture that was left in the file
    // a file from SillyTavern has marks instead of numbers
    let st = Workflow::read(r#"{"5":{"inputs":{"width":"%width%","height":"%height%"}},"3":{"inputs":{"seed":"%seed%"}},"6":{"inputs":{"text":"%prompt%"}}}"#).unwrap().fill(&call("x", vec![]), &[]);
    assert!(st["5"]["inputs"] == json!({ "width": 1536, "height": 1024 }) && st["3"]["inputs"]["seed"].is_u64());
    for (bad, why) in [(r#"{"nodes":[],"links":[]}"#, "Export (API)"), (r#"{"6":{"inputs":{"text":"cat"}}}"#, "no %prompt%"), ("x", "isn't JSON")] { assert!(Workflow::read(bad).err().unwrap().to_string().contains(why), "{bad}"); }
    Workflow::own();
}
fn comfy(url: &str, v2: bool, edit: bool) -> Comfy { let w = || Workflow::read(&mine().to_string()).unwrap(); Comfy { url: url.into(), key: v2.then(|| "sk-hidden".into()), workflow: w(), edit: edit.then(w), v2 } }
#[tokio::test]
async fn comfyui_draws_through_its_own_routes() {
    let (at, log) = server(|line, n| match line {
        "POST /upload/image" => ok(json!({ "name": "face0.png", "subfolder": "", "type": "input" })),
        "POST /prompt" => ok(json!({ "prompt_id": "p1", "node_errors": {} })),
        "GET /history/p1" if n == 1 => ok(json!({})),
        "GET /history/p1" if n == 2 => no(500, json!({})), // a hiccup doesn't lose the picture
        "GET /history/p1" => ok(json!({ "p1": { "status": { "status_str": "success" }, "outputs": { "1": { "images": [{ "filename": "t.png", "subfolder": "", "type": "temp" }] }, "2": { "images": [{ "filename": "a b.png", "subfolder": "x", "type": "output" }] } } } })),
        "GET /view?filename=a+b.png&subfolder=x&type=output" => PNG.to_vec().into_response(),
        _ => no(404, json!({})),
    }).await;
    let (_d, face) = faces(1);
    assert_eq!(comfy(&at, false, true).draw(&call(HARD, face)).await.unwrap(), PNG);
    let sent = log.lock().unwrap()[1].json();
    assert!(sent["prompt"]["6"]["inputs"]["text"].as_str().unwrap().ends_with(HARD) && sent["prompt"]["8"]["inputs"]["image"] == "face0.png");
    assert_eq!(lines(&log).iter().filter(|x| x.starts_with("POST /prompt")).count(), 1);
    assert!(!lines(&log).iter().any(|x| x.contains("cancel") || x.contains("queue") || x.contains("interrupt")));
}
#[tokio::test]
async fn a_picture_nobody_waits_for_is_cancelled_and_only_that_one() {
    let (at, log) = server(|line, _| match line { "POST /prompt" => ok(json!({ "prompt_id": "p1" })), _ => ok(json!({})) }).await;
    let pen = comfy(&at, false, false);
    assert!(tokio::time::timeout(std::time::Duration::from_millis(400), pen.draw(&call("x", vec![]))).await.is_err());
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let all = lines(&log);
    assert!(all.contains(&"POST /api/jobs/p1/cancel".to_string()) && all.contains(&"POST /queue".to_string()) && !all.iter().any(|x| x.contains("interrupt")), "{all:?}");
    assert_eq!(log.lock().unwrap().iter().find(|x| x.line == "POST /queue").unwrap().json(), json!({ "delete": ["p1"] }));
}
#[tokio::test]
async fn comfyui_says_why_it_refused_or_failed() {
    let (at, _) = server(|line, _| match line {
        "POST /prompt" => no(400, json!({ "error": { "message": "Prompt outputs failed validation" }, "node_errors": { "1": { "errors": [{ "message": "Value not in list", "details": "unet_name: 'x.safetensors'" }] } } })), _ => ok(json!({})) }).await;
    let why = comfy(&at, false, false).draw(&call("x", vec![])).await.unwrap_err().to_string();
    assert!(why.contains("Value not in list") && why.contains("x.safetensors"), "{why}");
    let (at, _) = server(|line, _| match line { "POST /prompt" => ok(json!({ "prompt_id": "p" })), _ => ok(json!({ "p": { "status": { "status_str": "error", "messages": [["execution_error", { "exception_message": "out of memory " }]] }, "outputs": {} } })) }).await;
    assert!(comfy(&at, false, false).draw(&call("x", vec![])).await.unwrap_err().to_string().contains("out of memory"));
}
#[tokio::test]
async fn comfy_cloud_gets_the_key_and_the_address_of_the_picture_never_does() {
    let (store, stored) = server(|_, _| PNG.to_vec().into_response()).await;
    let away = store.clone();
    let (at, log) = server(move |line, n| match line {
        "POST /api/v2/assets" => no(201, json!({ "id": "a1" })),
        "POST /api/v2/jobs" => no(201, json!({ "id": "j", "status": "queued", "urls": { "self": "/api/v2/jobs/j", "cancel": "/api/v2/jobs/j/cancel" }, "outputs": [] })),
        "GET /api/v2/jobs/j" => ok(json!({ "id": "j", "status": if n < 3 { "running" } else { "succeeded" }, "urls": { "self": "/api/v2/jobs/j", "cancel": "/api/v2/jobs/j/cancel" }, "outputs": [{ "type": "image", "url": "/api/v2/assets/o/content" }] })),
        "GET /api/v2/assets/o/content" => (StatusCode::FOUND, [("location", format!("{away}/signed"))]).into_response(),
        _ => no(404, json!({})),
    }).await;
    let (_d, face) = faces(1);
    let r = comfy(&at, true, true).draw(&call(HARD, face)).await;
    assert!(r.is_err() && stored.lock().unwrap().is_empty()); // the stand-in is http on another port, which isn't followed
    let log = log.lock().unwrap();
    assert!(log.iter().all(|x| x.key.as_deref() == Some("Bearer sk-hidden")));
    let form = log[0].text();
    assert!(log[0].kind.starts_with("multipart/form-data") && form.find("content_type").unwrap() < form.find("file_path").unwrap() && form.find("file_path").unwrap() < form.find("name=\"file\"").unwrap(), "{form}");
    assert_eq!(log[1].json()["workflow"]["8"]["inputs"]["image"], json!({ "__type": "core/ASSET", "info": { "id": "a1" } }));
    assert!(!log.iter().any(|x| x.line.contains("cancel")));
}
#[tokio::test]
async fn comfy_cloud_draws_and_says_when_the_credit_is_gone() {
    let job = |status: &str| json!({ "status": status, "urls": { "self": "/api/v2/jobs/j", "cancel": "/c" }, "outputs": [{ "type": "image", "url": "/o" }] });
    let (at, _) = server(move |line, _| match line { "POST /api/v2/jobs" => no(201, job("queued")), "GET /o" => PNG.to_vec().into_response(), _ => ok(job("succeeded")) }).await;
    assert_eq!(comfy(&at, true, false).draw(&call("x", vec![])).await.unwrap(), PNG);
    let (at, log) = server(|_, _| no(402, json!({ "error": { "code": "insufficient_credits", "message": "No credits for sk-hidden" } }))).await;
    let why = comfy(&at, true, false).draw(&call("x", vec![])).await.unwrap_err().to_string();
    assert!(why.contains("402") && why.contains("No credits") && !why.contains("sk-hidden") && log.lock().unwrap().len() == 1, "{why}");
    let (at, _) = server(move |line, _| match line { "POST /api/v2/jobs" => no(201, job("queued")), _ => { let mut j = job("failed"); j["error"] = json!({ "message": "bad token sk-hidden" }); ok(j) } }).await;
    let why = comfy(&at, true, false).draw(&call("x", vec![])).await.unwrap_err().to_string();
    assert!(why.contains("bad token ***"), "{why}");
    let (at, _) = server(|_, _| no(201, json!({ "status": "queued", "urls": { "self": "http://127.0.0.1:1/x", "cancel": "http://127.0.0.1:1/c" } }))).await;
    assert!(comfy(&at, true, false).draw(&call("x", vec![])).await.unwrap_err().to_string().contains("another server"));
}
fn openai(url: &str) -> OpenAiImage { OpenAiImage { url: format!("{url}/v1/"), model: "gpt".into(), quality: Some("low".into()), key: Some("sk-hidden".into()), references: true } }
#[tokio::test]
async fn an_openai_address_draws_and_keeps_faces_with_edits() {
    let (at, log) = server(|line, _| match line { "POST /v1/images/generations" => ok(json!({ "data": [{ "b64_json": BASE64_STANDARD.encode(PNG) }] })), "POST /v1/images/edits" => ok(json!({ "data": [{ "url": "/file.png" }] })), "GET /file.png" => PNG.to_vec().into_response(), _ => no(404, json!({})) }).await;
    let pen = openai(&at);
    assert_eq!(pen.draw(&call(HARD, vec![])).await.unwrap(), PNG);
    assert_eq!(log.lock().unwrap()[0].json(), json!({ "model": "gpt", "prompt": HARD, "size": "1536x1024", "quality": "low" }));
    let (_d, two) = faces(2);
    assert_eq!(pen.draw(&call(HARD, two)).await.unwrap(), PNG);
    let form = log.lock().unwrap()[1].text();
    assert!(form.matches("name=\"image[]\"").count() == 2 && form.contains(HARD) && form.contains("1536x1024"));
}
#[tokio::test]
async fn a_refused_request_is_sent_once_and_never_shows_the_key() {
    for (status, body, want) in [(401, "bad key sk-hidden", "The key wasn't accepted."), (400, "your sk-hidden asked for something unsafe", "unsafe"), (500, "x", "500")] {
        let (at, log) = server(move |_, _| no(status, json!({ "error": { "message": body } }))).await;
        let why = format!("{:?}", openai(&at).draw(&call("x", vec![])).await.unwrap_err());
        assert!(why.contains(want) && !why.contains("sk-hidden") && log.lock().unwrap().len() == 1, "{why}");
    }
    let with_key = OpenAiImage { url: "http://me:sk-hidden@127.0.0.1:1/v1?key=sk-hidden".into(), ..openai("") };
    let why = format!("{:?}", with_key.draw(&call("x", vec![])).await.unwrap_err());
    assert!(why.contains("couldn't be reached") && !why.contains("hidden"), "{why}");
    assert!(matches!(with_key.trouble().await, Some(Trouble::Unreachable(x)) if !x.contains("hidden")));
    let (at, _) = server(|_, _| ok(json!({ "data": [{ "url": "http://127.0.0.1:1/other.png" }] }))).await;
    assert!(openai(&at).draw(&call("x", vec![])).await.unwrap_err().to_string().contains("isn't safe"));
}
#[tokio::test]
async fn a_connection_is_checked_without_drawing() {
    let (at, log) = server(|line, _| if line.ends_with("/system_stats") { ok(json!({})) } else { no(if line.contains("jobs") { 404 } else { 401 }, json!({})) }).await;
    assert!(comfy(&at, false, false).trouble().await.is_none() && comfy(&at, true, false).trouble().await.is_none());
    assert!(matches!(openai(&at).trouble().await, Some(Trouble::Refused(_))));
    assert_eq!(lines(&log), ["GET /system_stats", "GET /api/v2/jobs/none", "GET /v1/models"]);
}
#[test]
fn the_settings_file_takes_the_old_line_and_the_new_table() {
    let d = tempfile::tempdir().unwrap();
    let load = |text: &str| { std::fs::write(d.path().join("chat.toml"), text).unwrap(); config::load(d.path()) };
    let of = |text: &str| { let p = load(text).unwrap().image.unwrap(); (p.name, p.note, json!(p.pays), p.image.references()) };
    assert_eq!(of("image = \"codex\"").0, "ChatGPT subscription");
    assert_eq!(of("image = \"python3 my-image.py\""), ("Your own command".into(), "".into(), json!("unknown"), false));
    std::fs::write(d.path().join("mine.json"), mine().to_string()).unwrap();
    assert_eq!(of("[image]\ncomfy = \"http://127.0.0.1:8188\"\nworkflow = \"mine.json\"\nedit = \"mine.json\""), ("ComfyUI".into(), "127.0.0.1:8188, mine.json".into(), json!("free"), true));
    assert_eq!(of("[image]\nhiggsfield = \"z_image\"").2, "credit");
    assert_eq!(of("[image]\nurl = \"https://api.openai.com/v1\"\nmodel = \"m\""), ("Image server".into(), "api.openai.com, m".into(), json!("money"), true));
    let p = load("[images.\"Mine\"]\ncommand = \"x\"\nprice = 0.5").unwrap();
    assert!(p.image.is_none() && p.pens[0].id == "My images:Mine" && p.pens[0].price == Some(0.5));
    for (bad, why) in [("[image]\ncomfy = \"https://cloud.comfy.org\"", "needs a key"), ("[image]\ncodex = true\ncommand = \"x\"", "exactly one"), ("[image]\ncomfy = \"http://127.0.0.1:1\"\nworkflow = \"none.json\"", "none.json"),
        ("[image]\nurl = \"https://a.test\"\nmodel = \"m\"\nkey_env = \"NO_SUCH_KEY_HERE\"", "NO_SUCH_KEY_HERE"), ("[image]\nkey = \"sk\"", "unknown field")] { let e = format!("{:#}", load(bad).err().unwrap()); assert!(e.contains(why), "{e}"); }
}
#[test]
fn only_comfys_own_addresses_count_as_the_cloud() {
    for x in ["https://cloud.comfy.org", "https://my-app.run.comfy.app/"] { assert!(is_cloud(x), "{x}"); }
    for x in ["http://127.0.0.1:8188", "https://cloud.comfy.org.evil.test", "https://evilrun.comfy.app", "x"] { assert!(!is_cloud(x), "{x}"); }
    assert!(is_here("http://localhost:1/v1") && is_here("http://[::1]:1") && !is_here("http://127.0.0.1.evil.test") && !is_here("http://192.168.0.5"));
}
