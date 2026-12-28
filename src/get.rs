//! Getting a shared story by its address. docs/API.md explains it.
//! Only the id is taken from what was asked for. The addresses that are called are made here, always on the one host.
use std::{net::IpAddr, time::Duration};

use anyhow::{Result, bail, ensure};
use reqwest::{Client, Response, StatusCode, Url, redirect::Policy};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::pack::MAX;

pub const HOME: &str = "https://storyajar.com";
const CARD: u64 = 256 * 1024;

/// What the caller is told, and the status that fits it.
#[derive(Debug)]
pub struct Refused(pub StatusCode, pub &'static str);
impl std::fmt::Display for Refused { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str(self.1) } }
impl std::error::Error for Refused {}
fn far(why: &'static str) -> Refused { Refused(StatusCode::BAD_GATEWAY, why) }
fn lost(e: reqwest::Error) -> Refused { eprintln!("{e:?}"); far("The place this story comes from could not be reached. Try again later.") }

#[derive(Debug, Serialize, Deserialize)]
pub struct Author { pub name: String }
/// What is shown before anything is added.
#[derive(Debug, Serialize, Deserialize)]
pub struct Story { #[serde(skip_deserializing)] pub id: String, pub title: String, pub about: String, pub author: Author, pub license: String, pub size: u64, #[serde(skip_serializing)] pub sha256: String }

pub struct Stories { base: Url, http: Client }
impl Stories {
    pub fn new(base: &str) -> Result<Self> {
        let base = Url::parse(base)?;
        let host = base.host_str().unwrap_or_default().trim_matches(['[', ']']);
        let here = host == "localhost" || host.parse::<IpAddr>().is_ok_and(|x| x.is_loopback());
        ensure!(base.scheme() == "https" || base.scheme() == "http" && here, "STORIES must start with https://. Only an address on this computer may use http://.");
        if base.as_str() != format!("{}/", base.origin().ascii_serialization()) { bail!("STORIES is only a host, like {HOME}."); }
        let http = Client::builder().redirect(Policy::none()).user_agent(concat!("storyajar/", env!("CARGO_PKG_VERSION"))).connect_timeout(Duration::from_secs(10)).read_timeout(Duration::from_secs(30)).build()?;
        Ok(Self { base, http })
    }

    /// `from` is the address of a story's page, or only its id.
    fn id(&self, from: &str) -> Result<String, Refused> {
        let page = Url::parse(from).ok().filter(|u| u.origin() == self.base.origin() && u.username().is_empty() && u.password().is_none());
        let id = page.as_ref().map_or(Some(from), |u| u.path().strip_prefix("/stories/").map(|x| x.trim_end_matches('/')));
        id.filter(|x| (3..=48).contains(&x.len()) && x.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')).map(str::to_string)
            .ok_or(Refused(StatusCode::BAD_REQUEST, "This isn't the address of a story."))
    }

    async fn call(&self, path: String, most: Duration) -> Result<Response, Refused> {
        let mut at = self.base.clone();
        at.set_path(&path);
        let r = self.http.get(at).timeout(most).send().await.map_err(lost)?;
        match r.status() {
            StatusCode::OK => Ok(r),
            StatusCode::NOT_FOUND => Err(Refused(StatusCode::NOT_FOUND, "There is no such story.")),
            x => { eprintln!("{path}: {x}"); Err(far("The place this story comes from didn't give it. Try again later.")) }
        }
    }

    pub async fn about(&self, from: &str) -> Result<Story, Refused> {
        let id = self.id(from)?;
        let r = self.call(format!("/api/stories/{id}"), Duration::from_secs(20)).await?;
        let mut story: Story = serde_json::from_slice(&read(r, CARD).await?).map_err(|e| { eprintln!("{id}: {e}"); far("What came back isn't a story.") })?;
        story.id = id;
        Ok(story)
    }

    /// The zip, exactly as it was published. `pack::unpack` looks inside.
    pub async fn fetch(&self, from: &str) -> Result<Vec<u8>, Refused> {
        let story = self.about(from).await?;
        if story.size > MAX as u64 { return Err(far("The story is too large.")); }
        let data = read(self.call(format!("/api/stories/{}/download", story.id), Duration::from_secs(20 * 60)).await?, story.size).await?;
        let sum: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
        if !sum.eq_ignore_ascii_case(&story.sha256) { return Err(far("The file isn't the one that was published. Nothing was added.")); }
        Ok(data)
    }
}

/// The length a server announces can be a lie, so what arrives is counted.
async fn read(mut r: Response, most: u64) -> Result<Vec<u8>, Refused> {
    let mut out = Vec::new();
    while let Some(x) = r.chunk().await.map_err(lost)? {
        if (out.len() + x.len()) as u64 > most { return Err(far("The story is too large.")); }
        out.extend_from_slice(&x);
    }
    Ok(out)
}
