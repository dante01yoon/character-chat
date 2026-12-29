//! Any image service, written down in settings instead of code. docs/IMAGES.md explains the marks.
use std::{collections::BTreeMap, time::Duration};

use anyhow::{Context, Result, bail};
use base64::{Engine, prelude::BASE64_STANDARD};
use futures::future::BoxFuture;
use reqwest::{Client, Method, RequestBuilder, StatusCode, Url, redirect::Policy};
use serde_json::{Map, Value, json};

use crate::{art::{ImageCall, ImageModel, MAX, TIMEOUT, kind_of}, image::{Failed, ask, fetch, form, read_all, said, told}, model::{Trouble, answers}};

pub struct Recipe {
    pub url: String,
    /// Where to send it instead when there are portraits.
    pub edit: Option<String>,
    pub key: Option<String>,
    pub headers: BTreeMap<String, String>,
    pub body: Value,
    /// Sends the body as a form instead of JSON.
    pub form: bool,
    /// Where the picture is in the answer: names and numbers with dots, `*` for any. Without it, the answer is the picture.
    pub image: Option<String>,
    /// Where the answer has the address to ask again at, if the picture isn't there yet.
    pub poll: Option<String>,
    /// Comfy Router tells the price and whether the key is good without drawing.
    pub router: bool,
}

/// Whether a value has a portrait in it. A list inside it repeats its own items, so that one doesn't count.
fn holds(v: &Value) -> bool {
    match v { Value::String(s) => s.contains("%reference"), Value::Object(m) => m.values().any(holds), _ => false }
}
fn anywhere(v: &Value) -> bool { match v { Value::Array(a) => a.iter().any(anywhere), Value::Object(m) => m.values().any(anywhere), _ => holds(v) } }
/// Writes a picture into the body. An item of a list that has a portrait in it is repeated for each, and what is left empty without one is left out.
pub fn fill(v: &Value, call: &ImageCall, faces: &[Vec<u8>]) -> Option<Value> {
    Some(match v {
        Value::String(s) if s == "%width%" => json!(call.width),
        Value::String(s) if s == "%height%" => json!(call.height),
        Value::String(s) => {
            let mut s = s.replace("%width%", &call.width.to_string()).replace("%height%", &call.height.to_string()).replace("%aspect%", if call.width > call.height { "3:2" } else { "1:1" });
            if s.contains("%reference") {
                let face = faces.first()?;
                let (kind, data) = (format!("image/{}", kind_of(face).unwrap_or("png")), BASE64_STANDARD.encode(face));
                s = s.replace("%reference%", &format!("data:{kind};base64,{data}")).replace("%reference_type%", &kind).replace("%reference_base64%", &data);
            }
            json!(s.replace("%prompt%", &call.prompt)) // last, because a prompt may have a mark in it
        }
        Value::Array(a) => {
            let out: Vec<Value> = a.iter().flat_map(|x| if holds(x) { faces.iter().filter_map(|f| fill(x, call, std::slice::from_ref(f))).collect() } else { Vec::from_iter(fill(x, call, faces)) }).collect();
            if out.is_empty() && !a.is_empty() { return None; }
            json!(out)
        }
        Value::Object(m) => {
            let out: Map<String, Value> = m.iter().filter_map(|(k, x)| Some((k.clone(), fill(x, call, faces)?))).collect();
            if out.is_empty() && !m.is_empty() { return None; }
            json!(out)
        }
        x => x.clone(),
    })
}
/// The first text at a place. Where a list ends the way, its first text counts.
fn at<'a>(v: &'a Value, way: &str) -> Option<&'a str> {
    if way.is_empty() { return v.as_str().or_else(|| v.as_array()?.iter().find_map(Value::as_str)).filter(|x| !x.is_empty()); }
    let (step, rest) = way.split_once('.').unwrap_or((way, ""));
    match v {
        Value::Array(a) if step == "*" => a.iter().find_map(|x| at(x, rest)),
        Value::Array(a) => at(a.get(step.parse::<usize>().ok()?)?, rest),
        _ => at(v.get(step)?, rest),
    }
}

impl Recipe {
    /// Refuses what could send the key astray, when the server starts.
    pub fn checked(self) -> Result<Recipe> {
        let url = Url::parse(&self.url).context("The address of an image model is broken.")?;
        if url.scheme() != "https" && !crate::image::is_here(&self.url) { bail!("An image service needs an https address."); }
        if let Some(e) = &self.edit && Url::parse(e).context("The address in edit is broken.")?.origin() != url.origin() { bail!("The address in edit must be on the same server as url, because the key goes there."); }
        for (k, v) in &self.headers {
            if reqwest::header::HeaderName::from_bytes(k.as_bytes()).is_err() { bail!("{k} can't be the name of a header."); }
            if v.contains("%key%") && self.key.is_none() { bail!("The header {k} has %key% in it, so key_env must name the environment variable that holds the key."); }
        }
        Ok(self)
    }
    /// Follows nothing: a redirect would take the key along, or send the picture a second time.
    fn request(&self, method: Method, url: &str, once: &str) -> RequestBuilder {
        let mut req = Client::builder().redirect(Policy::none()).build().unwrap_or_default().request(method, url).timeout(TIMEOUT);
        for (k, v) in &self.headers { req = req.header(k, v.replace("%once%", once).replace("%key%", self.key.as_deref().unwrap_or(""))); }
        match &self.key { Some(k) if !self.headers.values().any(|v| v.contains("%key%")) => req.bearer_auth(k), _ => req }
    }
    /// Sends it once. Only where `%once%` keeps the service from drawing it a second time, it asks again for a picture that got lost on the way.
    async fn send(&self, url: &str, body: &Value) -> Result<Vec<u8>, Failed> {
        let (once, safe) = (format!("{:032x}", rand::random::<u128>()), self.headers.values().any(|v| v.contains("%once%")));
        let mut lost = 0;
        loop {
            let req = self.request(Method::POST, url, &once);
            let req = if self.form {
                let text: Vec<(&str, String)> = body.as_object().into_iter().flatten().map(|(k, v)| (k.as_str(), v.as_str().map_or(v.to_string(), str::to_string))).collect();
                form(req, &text.iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>(), &[])
            } else { req.json(body) };
            let failed = match ask(req, self.key.as_deref(), 2 * MAX).await { Err(f) if safe && (f.passing() || f.status == Some(StatusCode::CONFLICT)) => f, x => return x }; // Router says 409 while the first is still being drawn
            lost += failed.status.is_none() as u32;
            match failed.wait { Some(s) if s <= 30 => tokio::time::sleep(Duration::from_secs(s.max(1))).await, None if failed.status.is_none() && lost < 3 => tokio::time::sleep(Duration::from_secs(1)).await, _ => return Err(failed) }
        }
    }
    async fn make(&self, call: &ImageCall) -> Result<Vec<u8>> {
        let faces = read_all(call)?;
        let url = self.edit.as_ref().filter(|_| !faces.is_empty()).unwrap_or(&self.url);
        let got = self.send(url, &fill(&self.body, call, &faces).unwrap_or(Value::Null)).await?;
        let Some(place) = &self.image else { return Ok(got) };
        let (base, mut v) = (Url::parse(&self.url)?, serde_json::from_slice::<Value>(&got).context("The image server sent something other than JSON.")?);
        let found = loop {
            if let Some(x) = at(&v, place) { break x.to_string(); }
            let over = v["status"].as_str().is_some_and(|s| ["fail", "cancel", "abort", "error", "succe", "complet"].iter().any(|x| s.to_lowercase().contains(x)));
            let Some(next) = self.poll.as_ref().filter(|_| !over).and_then(|p| at(&v, p)) else { bail!("The image server sent no image. {}", told(&said(&v), self.key.as_deref())) };
            let next = base.join(next)?;
            if next.origin() != base.origin() { bail!("The image server sent an address on another server."); } // the key goes there
            tokio::time::sleep(Duration::from_millis(500)).await;
            match ask(self.request(Method::GET, next.as_str(), ""), self.key.as_deref(), 2 * MAX).await {
                Ok(x) => v = serde_json::from_slice(&x).context("The image server sent something other than JSON.")?,
                Err(f) if f.passing() => {}
                Err(f) => return Err(f.into()),
            }
        };
        let found = if found.starts_with('/') && !found.starts_with("/9j/") { base.join(&found)?.to_string() } else { found }; // a JPEG in base64 begins with a slash too
        let address = found.starts_with("http://") || found.starts_with("https://");
        for left in (0..3).rev().filter(|_| address) { // the picture is paid for by now, and asking for the file costs nothing
            match fetch(&found, Some(&base), None).await { Err(e) if left > 0 && e.downcast_ref::<Failed>().is_some_and(Failed::passing) => tokio::time::sleep(Duration::from_secs(1)).await, x => return x }
        }
        BASE64_STANDARD.decode(found.rsplit(',').next().unwrap_or("")).context("The image is broken.")
    }
    /// The list price of a scene with one portrait. Router answers without drawing, and nothing of a story is sent.
    async fn quote(&self) -> Option<f64> {
        let call = ImageCall { v: 1, kind: "scene", prompt: "A lighthouse".into(), width: 1536, height: 1024, references: vec![] };
        let body = fill(&self.body, &call, &[b"\x89PNG".to_vec()])?;
        let got = ask(self.request(Method::POST, &format!("{}/estimate", self.url), "").timeout(Duration::from_secs(5)).json(&body), self.key.as_deref(), MAX).await.ok()?;
        let v: Value = serde_json::from_slice(&got).ok()?;
        let dollars = |k: &str| v[k].as_str()?.parse::<f64>().ok().filter(|x| *x > 0.);
        // some models are only quoted between nothing and a dollar, which says nothing
        dollars("amount").or_else(|| dollars("max_amount").zip(dollars("min_amount")).filter(|(most, least)| *most <= least * 2.).map(|x| x.0))
    }
}
impl ImageModel for Recipe {
    fn references(&self) -> bool { anywhere(&self.body) }
    fn trouble(&self) -> BoxFuture<'_, Option<Trouble>> {
        Box::pin(async { if !self.router { return None; } answers(&Url::parse(&self.url).ok()?.join("/v2").ok()?.to_string(), "models?limit=1", self.key.as_deref()).await })
    }
    fn price(&self) -> BoxFuture<'_, Option<f64>> { Box::pin(async { if self.router { self.quote().await } else { None } }) }
    fn draw<'a>(&'a self, call: &'a ImageCall) -> BoxFuture<'a, Result<Vec<u8>>> {
        Box::pin(async move { tokio::time::timeout(TIMEOUT, self.make(call)).await.context("The image didn't arrive in time.")? })
    }
}
