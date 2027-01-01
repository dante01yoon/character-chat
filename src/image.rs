//! Image models that need no script: ComfyUI, Comfy Cloud, the OpenAI shape and the Higgsfield CLI. Other services are in recipe.rs. docs/IMAGES.md says how to connect them.
use std::{path::Path, time::Duration};

use anyhow::{Context, Result, bail};
use base64::{Engine, prelude::BASE64_STANDARD};
use futures::future::BoxFuture;
use reqwest::{Client, RequestBuilder, StatusCode, Url, header::{CONTENT_TYPE, RETRY_AFTER}, redirect::Policy};
use serde_json::{Value, json};

use crate::{art::{ImageCall, ImageModel, MAX, TIMEOUT, kind_of, run}, model::{HIGGSFIELD, Trouble, answers, signed_in}};

/// Follows only to a safe address or back to the same server.
fn client() -> Client {
    let near = |a: &Url, b: Option<&Url>| a.scheme() == "https" || b.is_some_and(|b| a.origin() == b.origin());
    Client::builder().redirect(Policy::custom(move |a| if a.previous().len() < 5 && near(a.url(), a.previous().last()) { a.follow() } else { a.stop() })).build().unwrap_or_default()
}
/// Why a server refused, in its own words.
fn reason(body: &[u8]) -> String {
    let said = said(&serde_json::from_slice(body).unwrap_or_default());
    if said.is_empty() { String::from_utf8_lossy(body).trim().to_string() } else { said }
}
pub(crate) fn said(v: &Value) -> String {
    let node = v["node_errors"].as_object().or(v["error"]["details"]["node_errors"].as_object()).and_then(|m| m.values().next()).map(|n| &n["errors"][0]);
    let of = [v["error"]["message"].as_str(), v["error"].as_str(), v["message"].as_str(), node.and_then(|n| n["message"].as_str()), node.and_then(|n| n["details"].as_str()),
        v["detail"].as_str(), v["detail"][0]["msg"].as_str(), v["errors"][0].as_str(), v["promptFeedback"]["blockReason"].as_str(), v["candidates"][0]["finishReason"].as_str()];
    of.into_iter().flatten().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")
}
/// Sends one request once. The address and the key never get into the reason of a failure.
pub(crate) async fn ask(req: RequestBuilder, key: Option<&str>, most: usize) -> Result<Vec<u8>, Failed> {
    let lost = |e: reqwest::Error| Failed { status: None, wait: None, why: if e.is_timeout() { "The image didn't arrive in time.".into() } else { "The image server couldn't be reached.".into() } };
    let mut res = req.send().await.map_err(lost)?;
    let wait = res.headers().get(RETRY_AFTER).and_then(|x| x.to_str().ok()?.parse().ok());
    let (status, mut out) = (res.status(), Vec::new());
    while let Some(x) = res.chunk().await.map_err(lost)? {
        out.extend_from_slice(&x);
        if out.len() > most { return Err(Failed { status: Some(status), wait: None, why: "What arrived is too large.".into() }); }
    }
    if status.is_success() { return Ok(out); }
    let said = reason(&out);
    Err(Failed { status: Some(status), wait, why: if status == StatusCode::UNAUTHORIZED { "The key wasn't accepted.".into() } else { format!("The image server answered with {}. {}", status.as_u16(), told(&said, key)) } })
}
/// What a server said, fit to be shown.
pub(crate) fn told(said: &str, key: Option<&str>) -> String { key.map_or(said.to_string(), |k| said.replace(k, "***")).trim().chars().take(300).collect() }
#[derive(Debug)]
pub(crate) struct Failed { pub status: Option<StatusCode>, why: String, /// Seconds after which the server wants to be asked again.
    pub wait: Option<u64> }
impl Failed { /// Whether asking the same again may go better.
    pub(crate) fn passing(&self) -> bool { self.status.is_none_or(|s| s.is_server_error() || s == StatusCode::TOO_MANY_REQUESTS) } }
impl std::fmt::Display for Failed { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str(&self.why) } }
impl std::error::Error for Failed {}

fn signed(req: RequestBuilder, key: Option<&str>) -> RequestBuilder { match key { Some(k) => req.bearer_auth(k), None => req } }
/// Gets a finished picture. The key goes only to the server it belongs to.
pub(crate) async fn fetch(url: &str, base: Option<&Url>, key: Option<&str>) -> Result<Vec<u8>> {
    let url = match base { Some(b) => b.join(url), None => Url::parse(url) }.context("The address of the image is broken.")?;
    let ours = base.is_some_and(|b| b.origin() == url.origin());
    if url.scheme() != "https" && !ours { bail!("The address of the image isn't safe."); }
    Ok(ask(signed(client().get(url).timeout(TIMEOUT), key.filter(|_| ours)), key, MAX).await?)
}
/// A form with files. `parts` keep their order, because Comfy reads nothing after the file.
pub(crate) fn form(req: RequestBuilder, parts: &[(&str, &str)], files: &[(&str, Vec<u8>)]) -> RequestBuilder {
    let edge = format!("storyajar{:032x}", rand::random::<u128>());
    let mut out = Vec::new();
    for (k, v) in parts { out.extend(format!("--{edge}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").bytes()); }
    for (i, (k, data)) in files.iter().enumerate() {
        let kind = kind_of(data).unwrap_or("png");
        out.extend(format!("--{edge}\r\nContent-Disposition: form-data; name=\"{k}\"; filename=\"face{i}.{kind}\"\r\nContent-Type: image/{kind}\r\n\r\n").bytes());
        out.extend(data);
        out.extend(b"\r\n");
    }
    out.extend(format!("--{edge}--\r\n").bytes());
    req.header(CONTENT_TYPE, format!("multipart/form-data; boundary={edge}")).body(out)
}
pub(crate) fn read_all(call: &ImageCall) -> Result<Vec<Vec<u8>>> { call.references.iter().map(|p| std::fs::read(p).context("Could not read a portrait.")).collect() }
pub fn is_here(url: &str) -> bool {
    Url::parse(url).ok().and_then(|u| u.host_str().map(|h| h == "localhost" || h.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_ok_and(|x| x.is_loopback()))).unwrap_or(false)
}

/// Any address in the shape of OpenAI's: `/images/generations`, and `/images/edits` when there are faces to keep.
pub struct OpenAiImage { pub url: String, pub model: String, pub quality: Option<String>, pub key: Option<String>, pub references: bool }
impl ImageModel for OpenAiImage {
    fn references(&self) -> bool { self.references }
    fn trouble(&self) -> BoxFuture<'_, Option<Trouble>> { Box::pin(answers(&self.url, "models", self.key.as_deref())) }
    fn draw<'a>(&'a self, call: &'a ImageCall) -> BoxFuture<'a, Result<Vec<u8>>> {
        Box::pin(async move {
            let (base, size) = (self.url.trim_end_matches('/'), format!("{}x{}", call.width, call.height));
            let mut parts = vec![("model", self.model.as_str()), ("prompt", &call.prompt), ("size", &size)];
            if let Some(q) = &self.quality { parts.push(("quality", q)); }
            let req = if call.references.is_empty() { client().post(format!("{base}/images/generations")).json(&parts.iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<serde_json::Map<_, _>>()) }
                else { form(client().post(format!("{base}/images/edits")), &parts, &read_all(call)?.into_iter().map(|x| ("image[]", x)).collect::<Vec<_>>()) };
            let body = ask(signed(req.timeout(TIMEOUT), self.key.as_deref()), self.key.as_deref(), 2 * MAX).await?;
            let v: Value = serde_json::from_slice(&body).context("The image server sent something other than JSON.")?;
            match (v["data"][0]["b64_json"].as_str(), v["data"][0]["url"].as_str()) {
                (Some(x), _) => BASE64_STANDARD.decode(x).context("The image is broken."),
                (_, Some(url)) => fetch(url, Url::parse(&self.url).ok().as_ref(), self.key.as_deref()).await,
                _ => bail!("The image server sent no image."),
            }
        })
    }
}

/// A workflow exported from ComfyUI, with `%prompt%` where the prompt goes.
pub struct Workflow(Value);
impl Workflow {
    /// The one in the box: Z-Image Turbo.
    pub fn own() -> Workflow { Workflow(serde_json::from_str(include_str!("workflow.json")).expect("workflow.json")) }
    pub fn read(text: &str) -> Result<Workflow> {
        let v: Value = serde_json::from_str(text).context("The workflow isn't JSON.")?;
        if v["nodes"].is_array() { bail!("The workflow was saved for the editor. In ComfyUI, use File > Export (API) and save it again."); }
        if !v.as_object().is_some_and(|m| m.values().any(|n| n["inputs"].as_object().is_some_and(|i| i.values().any(|x| x.as_str().is_some_and(|x| x.contains("%prompt%")))))) { bail!("The workflow has no %prompt%. In ComfyUI, write %prompt% where the description of the picture goes, and export it again."); }
        Ok(Workflow(v))
    }
    /// Values are replaced inside the JSON, so quotes and line breaks can't break it. `faces` go to the nodes titled `%reference%`, in order.
    pub fn fill(&self, call: &ImageCall, faces: &[Value]) -> Value {
        let (mut v, mut nth) = (self.0.clone(), 0);
        for node in v.as_object_mut().into_iter().flat_map(|m| m.values_mut()) {
            let face = node["_meta"]["title"] == "%reference%";
            let Some(inputs) = node["inputs"].as_object_mut() else { continue };
            let empty = ["width", "height", "batch_size"].iter().all(|k| inputs.get(*k).is_some_and(Value::is_number)); // other nodes with a size only resize
            for (k, x) in inputs.iter_mut() {
                let mark = x.as_str() == Some(&format!("%{k}%"));
                match k.as_str() {
                    "seed" | "noise_seed" if x.is_number() || x == "%seed%" => *x = json!(rand::random::<u32>()),
                    "width" if empty || mark => *x = json!(call.width),
                    "height" if empty || mark => *x = json!(call.height),
                    _ => if let Some(t) = x.as_str().filter(|t| t.contains("%prompt%")) { *x = json!(t.replace("%prompt%", &call.prompt)); }
                }
            }
            if face && let Some(f) = faces.get(nth).or(faces.last()) { inputs.insert("image".into(), f.clone()); nth += 1; }
        }
        v
    }
}

/// `v2` is how Comfy Cloud and Comfy deployments are called. A ComfyUI of your own has routes of its own.
pub struct Comfy { pub url: String, pub key: Option<String>, pub workflow: Workflow, /// Draws after the pictures it is given.
    pub edit: Option<Workflow>, pub v2: bool }
pub fn is_cloud(url: &str) -> bool { Url::parse(url).ok().and_then(|u| u.host_str().map(|h| h == "cloud.comfy.org" || h.ends_with(".run.comfy.app"))).unwrap_or(false) }

/// Cancels this one job, and nobody else's, if the picture is no longer waited for.
struct Job(Vec<RequestBuilder>);
impl Drop for Job {
    fn drop(&mut self) { if let Ok(rt) = tokio::runtime::Handle::try_current() { for x in self.0.drain(..) { rt.spawn(x.timeout(Duration::from_secs(10)).send()); } } }
}
impl Comfy {
    fn key(&self) -> Option<&str> { self.key.as_deref() }
    async fn send(&self, req: RequestBuilder) -> Result<Value> {
        let body = ask(signed(req.timeout(Duration::from_secs(60)), self.key()), self.key(), 2 * MAX).await?;
        serde_json::from_slice(&body).context("ComfyUI sent something other than JSON.")
    }
    /// Asking again costs nothing, so a hiccup here doesn't throw away a picture that is being made.
    async fn look(&self, url: Url) -> Result<Value> {
        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            match self.send(client().get(url.clone())).await {
                Err(e) if e.downcast_ref::<Failed>().is_some_and(Failed::passing) => {}
                x => return x,
            }
        }
    }
    async fn hand_over(&self, base: &Url, face: Vec<u8>) -> Result<Value> {
        if self.v2 {
            let kind = format!("image/{}", kind_of(&face).unwrap_or("png"));
            let a = self.send(form(client().post(base.join("/api/v2/assets")?), &[("content_type", &kind), ("file_path", "face.png")], &[("file", face)])).await?;
            return Ok(json!({ "__type": "core/ASSET", "info": { "id": a["id"] } }));
        }
        let a = self.send(form(client().post(base.join("/upload/image")?), &[], &[("image", face)])).await?;
        let (name, folder) = (a["name"].as_str().context("ComfyUI didn't take the portrait.")?, a["subfolder"].as_str().unwrap_or(""));
        Ok(json!(if folder.is_empty() { name.to_string() } else { format!("{folder}/{name}") }))
    }
    async fn make(&self, call: &ImageCall) -> Result<Vec<u8>> {
        let base = Url::parse(&self.url)?;
        let mut faces = Vec::new();
        for x in read_all(call)? { faces.push(self.hand_over(&base, x).await?); }
        let graph = if faces.is_empty() { &self.workflow } else { self.edit.as_ref().unwrap_or(&self.workflow) }.fill(call, &faces);
        if self.v2 {
            let mut job = self.send(client().post(base.join("/api/v2/jobs")?).json(&json!({ "workflow": graph }))).await.map_err(|e| match e.downcast_ref::<Failed>() {
                Some(f) if f.status == Some(StatusCode::PAYMENT_REQUIRED) || f.why.to_lowercase().contains("subscription") => anyhow::anyhow!("Comfy runs a workflow only with a subscription and credits left. With credits alone, choose Comfy Router. It draws with the same key."),
                _ => e,
            })?;
            let link = |k: &str| base.join(job["urls"][k].as_str().context("Comfy sent no address for the job.")?).context("address");
            let (me, stop) = (link("self")?, link("cancel")?);
            if [&me, &stop].iter().any(|x| x.origin() != base.origin()) { bail!("Comfy sent an address on another server."); } // the key goes there
            let mut left = Job(vec![signed(client().post(stop), self.key())]);
            while matches!(job["status"].as_str(), Some("queued" | "running" | "canceling")) { job = self.look(me.clone()).await?; }
            left.0.clear();
            if job["status"] != "succeeded" { bail!("Comfy couldn't make the image. {}", told(&reason(job.to_string().as_bytes()), self.key())); }
            let url = job["outputs"].as_array().into_iter().flatten().filter(|o| o["type"] == "image").find_map(|o| o["url"].as_str()).context("The workflow saved no image. It needs a Save Image node.")?;
            return fetch(url, Some(&base), self.key()).await;
        }
        let sent = self.send(client().post(base.join("/prompt")?).json(&json!({ "prompt": graph }))).await?;
        let id = sent["prompt_id"].as_str().context("ComfyUI sent no number for the job.")?;
        // an older ComfyUI knows only the second, which takes it out of the queue. /interrupt could stop someone else's
        let mut left = Job([client().post(base.join(&format!("/api/jobs/{id}/cancel"))?), client().post(base.join("/queue")?).json(&json!({ "delete": [id] }))].map(|x| signed(x, self.key())).into());
        let done = loop { let mut h = self.look(base.join(&format!("/history/{id}"))?).await?; if h[id].is_object() { break h[id].take(); } };
        left.0.clear();
        if done["status"]["status_str"] == "error" {
            let why = done["status"]["messages"].as_array().into_iter().flatten().find(|m| m[0] == "execution_error").and_then(|m| m[1]["exception_message"].as_str()).unwrap_or("");
            bail!("ComfyUI couldn't make the image. {}", told(why, self.key()));
        }
        let images: Vec<&Value> = done["outputs"].as_object().into_iter().flat_map(|m| m.values()).flat_map(|o| o["images"].as_array().into_iter().flatten()).collect();
        let one = images.iter().find(|x| x["type"] == "output").or(images.first()).context("The workflow saved no image. It needs a Save Image node.")?;
        let mut url = base.join("/view")?;
        for k in ["filename", "subfolder", "type"] { url.query_pairs_mut().append_pair(k, one[k].as_str().unwrap_or("")); }
        fetch(url.as_str(), Some(&base), self.key()).await
    }
}
impl ImageModel for Comfy {
    fn references(&self) -> bool { self.edit.is_some() }
    // asks after a job that doesn't exist: a good key gets a 404
    fn trouble(&self) -> BoxFuture<'_, Option<Trouble>> { Box::pin(answers(&self.url, if self.v2 { "api/v2/jobs/none" } else { "system_stats" }, self.key())) }
    fn draw<'a>(&'a self, call: &'a ImageCall) -> BoxFuture<'a, Result<Vec<u8>>> {
        Box::pin(async move { tokio::time::timeout(TIMEOUT, self.make(call)).await.context("The image didn't arrive in time.")? })
    }
}

/// Your own Higgsfield plan, through its installed CLI.
pub struct Higgsfield { pub model: String, pub references: bool }
impl ImageModel for Higgsfield {
    fn references(&self) -> bool { self.references }
    fn trouble(&self) -> BoxFuture<'_, Option<Trouble>> { Box::pin(signed_in(&HIGGSFIELD, ["account", "status"], &["Notauthenticated", "Sessionexpired"])) }
    fn draw<'a>(&'a self, call: &'a ImageCall) -> BoxFuture<'a, Result<Vec<u8>>> {
        Box::pin(async move {
            let mut cmd = tokio::process::Command::new(HIGGSFIELD.command);
            // 4:3 because not every model there knows 3:2. The screen crops it
            cmd.args(["generate", "create", &self.model, "--aspect_ratio", if call.width > call.height { "4:3" } else { "1:1" }, "--wait"]);
            for x in &call.references { cmd.arg("--image").arg(x as &Path); }
            let (out, ok, why) = run(cmd, &call.prompt).await?;
            if !ok { bail!("Higgsfield couldn't make the image. {}", why.chars().take(300).collect::<String>()); }
            let out = String::from_utf8_lossy(&out);
            let url = out.split(|c: char| c.is_whitespace() || "\"'<>".contains(c)).rfind(|x| x.starts_with("https://")).context("Higgsfield sent no image.")?;
            fetch(url, None, None).await
        })
    }
}
